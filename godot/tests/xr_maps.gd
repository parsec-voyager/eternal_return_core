extends Node
## Every map in the headset (main.gd --test=res://tests/xr_maps.gd, written to user://launch_args: see args.gd): each
## loaded, its builds given SETTLE s, then its meshes counted (MeshInstance3D and MultiMeshInstance3D under the map with
## something to draw, and of those the ones shown) and "XR SHOT <map>" printed with SHOT s to take the headset's picture
## (adb exec-out screencap). Prints "XR MAPS PASS" if every map has something shown, else FAIL with the empty ones.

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
			var drawn: bool = (node is MeshInstance3D and node.mesh != null and node.mesh.get_surface_count() > 0) \
				or (node is MultiMeshInstance3D and node.multimesh != null and node.multimesh.instance_count > 0)
			if drawn:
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
