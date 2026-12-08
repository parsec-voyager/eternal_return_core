extends Node
## The Camera control in the headset (main.gd --map=<a map> --test=res://tests/xr_camera.gd --profile=<a test's own>;
## tools/quest_test.sh): held, the camera's own size grows, the drone's stays; the map is drawn at one over the
## drone's times the camera's, so the world looks smaller to the viewer, the same from the eyes (the head's planes as
## they were: Scale Lens Clip with Camera); a picture before and after (XR SHOT camera_before, camera_after). XR CAMERA
## PASS or FAIL.

var main: Node
var failures := 0
var held := 0.0


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	# (after xr.gd's controls, -10, before fly.gd reads them, 0)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if held != 0.0:
		main.camera.extra["camera"] = held


func wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func check(what: String, ok: bool, got = null) -> void:
	print("XR CAMERA %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


func run() -> void:
	await wait(9.0)
	var map = main.map
	var xr = main.xr
	main.ui.change("app", "fly_with", "quest")
	main.ui.change("drone_physics", "gravity", 0.0)
	await wait(1.0)
	var drone: float = map.drone_scale()
	var near: float = xr.head.near
	var drawn: float = main.render_scale
	print("XR SHOT camera_before")
	await wait(3.0)
	held = 1.0
	await wait(1.5)
	held = 0.0
	await wait(0.5)
	var camera: float = map.view_scale() / map.drone_scale()
	check("held: the camera %.2f times the drone's size" % camera, camera > 1.5, camera)
	check("the drone's own size as it was", absf(map.drone_scale() / drone - 1.0) < 1e-6, map.drone_scale() / drone)
	check("the map drawn %.2f times smaller" % (drawn / main.render_scale), absf(drawn / main.render_scale / camera - 1.0) < 0.01, [drawn, main.render_scale])
	check("the view starting as near the eyes as before (%.3f m)" % xr.head.near, absf(xr.head.near / near - 1.0) < 1e-3, [xr.head.near, near])
	print("XR SHOT camera_after")
	await wait(3.0)
	print("XR CAMERA %s: %d wrong" % ["PASS" if failures == 0 else "FAIL", failures])
	print("XR CAMERA DONE")
