extends Node
## The frames from afar (main.gd --map=<a map with frames> --test=res://tests/frames_far.gd --profile=<a test's own>,
## in a window; OUT=<folder> in the environment for the pictures). The drone is moved straight away from the map,
## twice as far each step, STEPS times (auto scale on: it stays its start's size, the map shrinking in the view), and
## from a few cells' lengths off the frames' coarsest level must still be drawn, every piece of it, and the levels drawn
## stay the same from there on (those kept whole): by its height alone a level
## is wanted only while its cells are a share of the drone's height, and a few of the coarsest cells' lengths off
## every frame of the map was gone at once (the user's, 7 December 2026: "i want them to always be visible"). Prints
## each step, the frame rate at the last, and FAR PASS or FAIL.

const STEPS := 8

var main: Node
var failures := 0


func _ready() -> void:
	main = get_parent()
	# (after the controls are read, before fly.gd uses them: tests/xr_panel.gd's way)
	process_priority = -5
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("FAR %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


## The frames' levels drawn now: level -> its pieces
func drawn() -> Dictionary:
	var out := {}
	var report = JSON.parse_string(str(main.map.frames_drawn()))
	if report is Dictionary:
		for level in report.get("shown", []):
			out[int(level["level"])] = int(level["posts"]) + int(level["beams"])
	return out


func run() -> void:
	var map = main.map
	main.gamepad.set_process(false)
	main.ui.change("control_settings", "auto_scale", true)
	main.ui.change("drone_physics", "gravity", 0.0)
	main.camera.drone = true
	await frames(400)
	var start := drawn()
	var coarsest: int = start.keys().min() if not start.is_empty() else -1
	check("as the map starts: frames drawn, the coarsest level %d with %d pieces" % [coarsest, start.get(coarsest, 0)], start.get(coarsest, 0) > 0, start)
	var whole := {}
	for step in range(STEPS):
		var target: float = map.height() * 2.0
		while map.height() < target:
			var away: Vector3 = map.up() * 0.02 * map.height()
			main.camera.extra = {"shift_x": away.x, "shift_y": away.y, "shift_z": away.z}
			await get_tree().process_frame
		main.camera.extra = {}
		await frames(150)
		var now := drawn()
		if step >= 2:
			# (a few cells' lengths off and further: the coarsest level, every piece, and whatever else is kept whole)
			check("%.0f drone m off: the coarsest level still drawn, every piece (%s)" % [map.height() / map.drone_scale(), str(now)],
				now.get(coarsest, 0) == start.get(coarsest, 0), now)
		if step == 4:
			whole = now
		elif step > 4:
			check("and the same levels as two steps nearer", now == whole, [now, whole])
	await frames(120)
	print("FAR %d frames a second at the last step" % Engine.get_frames_per_second())
	if OS.get_environment("OUT") != "":
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(OS.get_environment("OUT") + "/far.png")
	print("FAR %s: %d wrong" % ["PASS" if failures == 0 else "FAIL", failures])
	get_tree().quit()
