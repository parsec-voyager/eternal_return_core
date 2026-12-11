extends Node
## The floor's levels are pushed back in depth finest nearest, by their numbers (main.gd --map=<a surface map> --test=
## res://tests/floor_order.gd --profile=<a test's own> [--speed=<share of the height a frame, 0.02>] [--frames=<n>]
## [--glide=<share sideways a frame>], in a window): the drone flown down toward the surface, selected, auto scale
## shrinking it through loops; each frame the levels shown with their pushes as their nodes have them
## (floor_pushes()): a level with a bigger push than another and a bigger number is a finer level behind a coarser
## one, its design hidden under the coarser one's bars. ORDER PASS if none in any frame, else the first few are
## printed. (A level's number is its size, whatever world it was built in. From 9 to 11 December 2026 this held the
## pushes to the node's scale over k to the number instead, taken for the size, and the host ranked by that: both
## wrong together, the test passing on the very thing the user saw. What tells is the picture:
## tests/xr_loops.gd --only=floor in a fast dive, its pops.)

const Args := preload("res://args.gd")

var main: Node
var speed := 0.02
var glide := 0.0
var frames_total := 1800


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--speed="):
			speed = float(argument.trim_prefix("--speed="))
		elif argument.begins_with("--frames="):
			frames_total = int(argument.trim_prefix("--frames="))
		elif argument.begins_with("--glide="):
			glide = float(argument.trim_prefix("--glide="))
	run.call_deferred()


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var map = main.map
	for i in range(60):
		map.fly_controls(PackedFloat64Array(), {}, 1.0 / 60.0)
		await get_tree().process_frame
	var up: Vector3 = map.up()
	var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var bad := 0
	var read := 0
	var shown := 0
	for f in range(1, frames_total + 1):
		map.fly(-up * speed * map.height() + ahead * glide * map.height(), 1.0 / 60.0)
		await get_tree().process_frame
		var flat: PackedFloat64Array = map.floor_pushes()
		var levels := []
		for i in range(0, flat.size(), 3):
			levels.append([flat[i], flat[i + 1], flat[i + 2]])
		if levels.size() < 2:
			continue
		read += 1
		shown += levels.size()
		levels.sort_custom(func(a, b): return a[1] < b[1])
		var wrong := false
		for i in range(1, levels.size()):
			if levels[i][0] > levels[i - 1][0]:
				wrong = true
		if wrong:
			bad += 1
			if bad <= 3:
				print("ORDER frame %d: (level, push, ln size) by push: %s" % [f, str(levels.map(func(l): return [int(l[0]), snappedf(l[1], 0.00001), snappedf(l[2], 0.01)]))])
	print("ORDER %d frames read (%d levels shown in all), %d with a finer level pushed behind a coarser" % [read, shown, bad])
	print("ORDER PASS" if bad == 0 and read > 100 else "ORDER FAIL")
	print("XR ORDER DONE")
	if Args.user().has("--quit-after") or main.xr == null:
		get_tree().quit()
