extends Node
## How big on screen the frames' triangles are (main.gd --map=<map> --test=res://tests/piece_sizes.gd [--at=<s>], in a
## window): at --at s (default 12) every shown chunk's pieces (its MultiMesh's instances) sorted into buckets by the
## angle a piece's longest side fills at its chunk's middle, seen from the camera (in pixels of a headset's eye, about
## 20 a degree), and each bucket's share of the frames' triangles printed: what a level of detail for small pieces (or
## dropping the smallest) could save. A chunk the camera is inside counts at its nearest (the biggest bucket).

const PIXELS_A_DEGREE := 20.0
const EDGES := [2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0]

var main: Node


func _ready() -> void:
	main = get_parent()
	var at := 12.0
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--at="):
			at = float(argument.trim_prefix("--at="))
	await get_tree().create_timer(at).timeout
	var eye: Vector3 = get_viewport().get_camera_3d().global_position
	var buckets := []
	buckets.resize(EDGES.size() + 1)
	buckets.fill(0)
	var kinds := {}
	var total := 0
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		if not (node is MultiMeshInstance3D and node.multimesh != null and node.is_visible_in_tree() and node.layers != 0):
			continue
		var multimesh: MultiMesh = node.multimesh
		if multimesh.instance_count == 0 or multimesh.mesh == null:
			continue
		var mesh: ArrayMesh = multimesh.mesh
		var each := 0
		for surface in range(mesh.get_surface_count()):
			var indices := mesh.surface_get_array_index_len(surface)
			each += (indices if indices > 0 else mesh.surface_get_array_len(surface)) / 3
		var triangles := each * multimesh.instance_count
		# A piece's longest side in the world: its mesh's, by its instance's scale and its node's
		var to_world: Transform3D = node.global_transform * multimesh.get_instance_transform(0)
		var side: float = mesh.get_aabb().get_longest_axis_size() * to_world.basis.get_scale().x
		var box: AABB = node.global_transform * multimesh.get_aabb()
		var away: float = maxf(box.get_center().distance_to(eye) - 0.5 * box.get_longest_axis_size(), 0.0)
		var middle: float = box.get_center().distance_to(eye)
		var pixels: float = rad_to_deg(2.0 * atan2(0.5 * side, maxf(middle, 1e-30))) * PIXELS_A_DEGREE
		var k := 0
		while k < EDGES.size() and pixels >= EDGES[k]:
			k += 1
		buckets[k] += triangles
		total += triangles
		kinds[each] = kinds.get(each, 0) + triangles
	var lines := []
	for k in range(buckets.size()):
		var name := ("under %d px" % EDGES[0]) if k == 0 else (("%d px and over" % EDGES[-1]) if k == EDGES.size() else "%d to %d px" % [EDGES[k - 1], EDGES[k]])
		lines.append("%s: %d (%.0f%%)" % [name, buckets[k], 100.0 * buckets[k] / maxi(total, 1)])
	print("PIECES %s: %d triangles in shown chunks; %s" % [main.map_path.get_file(), total, "; ".join(lines)])
	var by := kinds.keys()
	by.sort()
	var parts := []
	for each in by:
		parts.append("%d-triangle pieces %.0f%%" % [each, 100.0 * kinds[each] / maxi(total, 1)])
	print("PIECES by solid: %s" % ", ".join(parts))
	print("PIECES DONE")
	get_tree().quit()
