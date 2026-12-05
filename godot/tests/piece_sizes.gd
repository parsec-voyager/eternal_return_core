extends Node
## How big on screen the frames' triangles are (main.gd --map=<map> --test=res://tests/piece_sizes.gd [--at=<s>], in a
## window): at --at s (default 12) every shown chunk's pieces (its MultiMesh's instances) sorted into buckets by the
## angle a piece's longest side fills at its chunk's middle, seen from the camera (in pixels of a headset's eye, about
## 20 a degree), and each bucket's share of the frames' triangles printed: what a level of detail for small pieces (or
## dropping the smallest) could save. And by how much of its own light the fog leaves each piece (the clip end
## comes at 0.2%), with the pieces wholly past the clip end: what's kept that the fog has all but taken.

const PIXELS_A_DEGREE := 20.0
const EDGES := [2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0]
## The shares of a thing's own light left through the fog that the second sorting's buckets end at
const LEFT := [0.5, 0.1, 0.02, 0.005]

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
	var ahead := []
	ahead.resize(EDGES.size() + 1)
	ahead.fill(0)
	var kinds := {}
	var total := 0
	# (the fog's distance for the channel that carries farthest; 0 without fog)
	var sky: Dictionary = main.map.sky() if main.map.has_method("sky") else {}
	var fog := 0.0
	if sky.has("fog_extinction"):
		var extinction: Vector3 = sky["fog_extinction"]
		fog = main.map.fog_distance() * maxf(extinction.x, maxf(extinction.y, extinction.z))
	var clip_end: float = get_viewport().get_camera_3d().far
	var past := 0
	var fogged := []
	fogged.resize(LEFT.size() + 1)
	fogged.fill(0)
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
		total += triangles
		var forward: Vector3 = -get_viewport().get_camera_3d().global_transform.basis.z
		for i in range(multimesh.instance_count):
			var to: Vector3 = node.global_transform * multimesh.get_instance_transform(i).origin - eye
			var pixels: float = rad_to_deg(2.0 * atan2(0.5 * side, maxf(to.length(), 1e-30))) * PIXELS_A_DEGREE
			var k := 0
			while k < EDGES.size() and pixels >= EDGES[k]:
				k += 1
			buckets[k] += each
			# (those in a cone of 55 degrees about the view's middle, a headset eye's: what a chunk's culling can't tell)
			if to.normalized().dot(forward) > cos(deg_to_rad(55.0)):
				ahead[k] += each
		# Each piece's own light left through the fog where it stands, and whether it stands past the clip end
		if fog > 0.0:
			for i in range(multimesh.instance_count):
				var far: float = (node.global_transform * multimesh.get_instance_transform(i).origin).distance_to(eye)
				var left := exp(-far / fog)
				var f := 0
				while f < LEFT.size() and left < LEFT[f]:
					f += 1
				fogged[f] += each
				if far > clip_end + side:
					past += each
		kinds[each] = kinds.get(each, 0) + triangles
	var lines := []
	for k in range(buckets.size()):
		var name := ("under %d px" % EDGES[0]) if k == 0 else (("%d px and over" % EDGES[-1]) if k == EDGES.size() else "%d to %d px" % [EDGES[k - 1], EDGES[k]])
		lines.append("%s: %d (%.0f%%), ahead %d" % [name, buckets[k], 100.0 * buckets[k] / maxi(total, 1), ahead[k]])
	print("PIECES %s: %d triangles in shown chunks; %s" % [main.map_path.get_file(), total, "; ".join(lines)])
	if fog > 0.0:
		var shares := []
		for f in range(fogged.size()):
			var name := ("over %s%% left" % str(100.0 * LEFT[0])) if f == 0 else (("under %s%%" % str(100.0 * LEFT[-1])) if f == LEFT.size() else "%s to %s%%" % [str(100.0 * LEFT[f]), str(100.0 * LEFT[f - 1])])
			shares.append("%s: %d (%.0f%%)" % [name, fogged[f], 100.0 * fogged[f] / maxi(total, 1)])
		print("PIECES through the fog, by each piece's own light left: %s; wholly past the clip end: %d (%.0f%%)" % [
			"; ".join(shares), past, 100.0 * past / maxi(total, 1)])
	var by := kinds.keys()
	by.sort()
	var parts := []
	for each in by:
		parts.append("%d-triangle pieces %.0f%%" % [each, 100.0 * kinds[each] / maxi(total, 1)])
	print("PIECES by solid: %s" % ", ".join(parts))
	print("PIECES DONE")
	get_tree().quit()
