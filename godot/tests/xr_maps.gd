extends Node
## Every map in the headset (main.gd --test=res://tests/xr_maps.gd, written to user://launch_args: see args.gd): each
## loaded, its builds given SETTLE s, then its meshes counted (MeshInstance3D and MultiMeshInstance3D under the map with
## something to draw, and of those the ones shown) and "XR SHOT <map>" printed with SHOT s to take the headset's picture
## (adb exec-out screencap). Prints "XR MAPS PASS" if every map has something shown, else FAIL with the empty ones. On
## the Mac (no headset: tools/godot_test.sh <out> -- --window --test=res://tests/xr_maps.gd) it quits at the end.

const Args := preload("res://args.gd")
const SETTLE := 8.0
const SHOT := 3.0

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## Whether a mesh node has something to draw. A plain mesh's surfaces are asked of the renderer, not of the Mesh: a
## surface map's floor levels and its own surface are uploaded a surface at a time straight into the renderer's mesh
## behind an ArrayMesh (mesh_data.rs's Upload), whose own list of surfaces stays empty, so get_surface_count() on it
## is 0 for everything those maps draw (a substitution map without frames counted nothing). An empty one is 0 either way.
func has_something(node: Node) -> bool:
	if node is MeshInstance3D:
		return node.mesh != null and RenderingServer.mesh_get_surface_count(node.mesh.get_rid()) > 0
	return node is MultiMeshInstance3D and node.multimesh != null and node.multimesh.instance_count > 0


func run() -> void:
	var empty := []
	for path in main.maps:
		# (not the Earth: each load of it is a session of Google's, billed; tests/xr_earth.gd is its own)
		if path.ends_with(".earth.json"):
			continue
		main.load_map(path)
		await wait(SETTLE)
		var meshes := 0
		var shown := 0
		var stack: Array = [main.map]
		while not stack.is_empty():
			var node: Node = stack.pop_back()
			stack.append_array(node.get_children())
			if has_something(node):
				meshes += 1
				if node.is_visible_in_tree():
					shown += 1
		var name: String = path.get_file().trim_suffix(".json")
		print("XR MAP %s: %d meshes, %d shown, %d fps; %s" % [name, meshes, shown, Engine.get_frames_per_second(), main.map.stats() if main.map.has_method("stats") else ""])
		if shown == 0:
			empty.append(name)
		print("XR SHOT %s" % name)
		await wait(SHOT)
	print("XR MAPS %s%s" % ["PASS" if empty.is_empty() else "FAIL: nothing shown in ", ", ".join(empty)])
	if Args.user().has("--quit-after") or main.xr == null:
		get_tree().quit()
