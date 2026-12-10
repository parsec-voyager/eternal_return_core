extends Node
## What a map asks the renderer to draw (main.gd --map=<map> --test=res://tests/draw_counts.gd, with --autopilot=<s>
## and --dive=<heights a second> for a dive; in a window): every second the frame's draw calls, the triangles in them
## and the objects drawn (Godot's own counts of its last frame), and under the map the mesh nodes there are and how
## many are shown. At the end the means and the most of each. What binds a headset's frame on a map (it draws each
## call twice over, once an eye, and its GPU counts triangles dearer than a desktop's): a map of many small meshes
## shows here as draw calls, one of dense meshes as triangles.

const Args := preload("res://args.gd")

var main: Node
var flown := 0.0
var said := 0
var rows: Array = []
var shot := false


func _ready() -> void:
	main = get_parent()


## A mesh's triangles (its surfaces' indices, or corners, in threes). A mesh uploaded a surface at a time (a surface
## map's floor levels: mesh_data.rs's Upload) has no surfaces of its own (they're the renderer's), and carries its
## count as metadata instead.
func triangles_of(mesh: Mesh) -> int:
	if mesh.has_meta("triangles"):
		return mesh.get_meta("triangles")
	var count := 0
	if mesh is ArrayMesh:
		for surface in range(mesh.get_surface_count()):
			var indices: int = (mesh as ArrayMesh).surface_get_array_index_len(surface)
			count += (indices if indices > 0 else (mesh as ArrayMesh).surface_get_array_len(surface)) / 3
	return count


## The mesh nodes under the map, those shown, and the triangles of what's shown before the view culls any: the plain
## meshes' (a surface map's floor levels, a scene's objects) and the instanced ones' (the frames' pieces: each
## instance its mesh's)
func nodes() -> Array:
	var meshes := 0
	var shown := 0
	var plain := 0
	var instanced := 0
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		# The renderer's count of surfaces, not the mesh's own (empty for an uploaded one: see triangles_of())
		var drawn: bool = (node is MeshInstance3D and node.mesh != null \
				and RenderingServer.mesh_get_surface_count(node.mesh.get_rid()) > 0) \
			or (node is MultiMeshInstance3D and node.multimesh != null and node.multimesh.instance_count > 0)
		if drawn:
			meshes += 1
			if node.is_visible_in_tree():
				shown += 1
				if node is MeshInstance3D:
					plain += triangles_of(node.mesh)
				else:
					instanced += node.multimesh.instance_count * triangles_of(node.multimesh.mesh)
	return [meshes, shown, plain, instanced]


func _process(delta: float) -> void:
	if main.map == null:
		return
	flown += delta
	if int(flown) == said:
		return
	said = int(flown)
	var calls := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME)
	var triangles := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME)
	var objects := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_OBJECTS_IN_FRAME)
	var of := nodes()
	rows.append([calls, triangles, objects, of[0], of[1], of[2], of[3]])
	if said == 6:
		shoot()
	print("DRAW t %d: %d draw calls, %d triangles, %d objects; %d mesh nodes, %d shown, their triangles %d plain and %d instanced; %d fps" % [
		said, calls, triangles, objects, of[0], of[1], of[2], of[3], Engine.get_frames_per_second()])


## --shot=<file>: the view's picture as the flight ends (the HUD and the text hidden for it), to set beside another
## run's
func shoot() -> void:
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--shot=") and not shot:
			shot = true
			main.readout.visible = false
			main.hud.visible = false
			await RenderingServer.frame_post_draw
			await RenderingServer.frame_post_draw
			get_viewport().get_texture().get_image().save_png(argument.trim_prefix("--shot="))


func _exit_tree() -> void:
	if rows.size() < 3:
		return
	var use := rows.slice(2)
	var names := ["draw calls", "triangles drawn", "objects", "mesh nodes", "shown", "plain triangles", "instanced triangles"]
	var parts := []
	for k in range(names.size()):
		var total := 0.0
		var most := 0
		for row in use:
			total += row[k]
			most = maxi(most, row[k])
		parts.append("%s mean %d most %d" % [names[k], int(total / use.size()), most])
	print("DRAW SUMMARY %s: %s" % [main.map_path.get_file(), ", ".join(parts)])
