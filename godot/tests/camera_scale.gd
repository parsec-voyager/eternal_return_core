extends Node
## The Camera control (main.gd --map=<a map> --test=res://tests/camera_scale.gd --profile=<a test's own>, in a
## window): held, the drone camera's own size grows (the add-on's scale_camera()), the drone's size, place and speed
## as they were; the view is drawn at one over the drone's times the camera's (main.gd's render_scale: in the headset
## the viewer's size, the world looking smaller: the user's, 8 December 2026, "i want it to change the percieved
## scale of the user in vr, without changing the drone scale or speed"), the clip planes growing with it (Scale Lens
## Clip with Camera) so the drawn ones stay; the Scale readout the camera's. Held the other way, back. Prints each
## step and CAMERA PASS or FAIL.

const HELD := 60

var main: Node
var failures := 0
var held := 0.0


func _ready() -> void:
	main = get_parent()
	# (after the controls are read, before fly.gd uses them: tests/xr_panel.gd's way)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if held != 0.0:
		main.camera.extra["camera"] = held


func check(what: String, ok: bool, got = null) -> void:
	print("CAMERA %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


func scale_line() -> String:
	for line in String(main.map.readouts()).split("\n"):
		if line.begins_with("Scale:"):
			return line
	return ""


func run() -> void:
	var map = main.map
	main.gamepad.set_process(false)
	main.ui.change("drone_physics", "gravity", 0.0)
	main.camera.drone = true
	await frames(120)
	var drone: float = map.drone_scale()
	var where: Vector3 = main.camera.global_transform.origin
	var near: float = main.camera.near
	var readout := scale_line()
	check("at the start: the camera the drone's size", absf(map.view_scale() / drone - 1.0) < 1e-9, map.view_scale() / drone)
	held = 1.0
	await frames(HELD)
	held = 0.0
	main.camera.extra.erase("camera")
	await frames(10)
	var camera: float = map.view_scale() / map.drone_scale()
	check("held: the camera %.2f times the drone's size" % camera, camera > 1.2, camera)
	check("the drone's own size as it was", absf(map.drone_scale() / drone - 1.0) < 1e-6, map.drone_scale() / drone)
	check("the view drawn at one over the drone's times the camera's", absf(main.render_scale * map.view_scale() - 1.0) < 1e-6, main.render_scale)
	check("the drawn clip start as it was (Scale Lens Clip with Camera)", absf(main.camera.near / near - 1.0) < 1e-3, [main.camera.near, near])
	check("the Scale readout the camera's (%s, was %s)" % [scale_line(), readout], scale_line() != readout, scale_line())
	# Flown ahead the same: the drone's speed its own
	main.camera.extra = {"pitch": 0.0}
	held = -1.0
	await frames(HELD)
	held = 0.0
	main.camera.extra.erase("camera")
	await frames(10)
	camera = map.view_scale() / map.drone_scale()
	check("held the other way: back to about the drone's size (%.3f)" % camera, absf(camera - 1.0) < 0.1, camera)
	print("CAMERA %s: %d wrong" % ["PASS" if failures == 0 else "FAIL", failures])
	get_tree().quit()
