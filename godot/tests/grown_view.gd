extends Node
## The view of a drone grown very large (main.gd --map=<a map that doesn't loop: a surface map>
## --test=res://tests/grown_view.gd --profile=<a test's own>, in a window): the scale control held till the drone is GROWN times its size, where the camera's numbers must
## still be a drone's (the map is drawn at 1 / the drone's scale about the camera, main.gd's scale_view(): its clip
## planes as at the start, not the world's). Drawn in world units, a drone past 10^18 had clip planes whose squares
## overflowed a float32: Godot's "Plane cannot be normalized", "Vector3 cannot be normalized" and its light culler's
## create_frustum_points, a frame each, on the screen and in a spectator's view (the user's log, 7 December 2026).
## GROWN PASS if so; the log must hold none of those warnings either (the engine's own: counted by whoever runs this).

const GROWN := 1e25

var main: Node
var growing := 0.0
var failures := 0


func _ready() -> void:
	main = get_parent()
	# (after the controls are read, before fly.gd uses them: tests/xr_panel.gd's way)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if growing != 0.0:
		main.camera.extra["scale"] = growing


func check(what: String, ok: bool, got = null) -> void:
	print("GROWN %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


func run() -> void:
	main.gamepad.set_process(false)
	main.camera.drone = true
	main.ui.change("control_settings", "auto_scale", false)
	for i in range(120):
		await get_tree().process_frame
	var near: float = main.camera.near
	var far: float = main.camera.far
	var size: float = main.map.drone_scale()
	growing = 1.0
	var until := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < until and main.map.drone_scale() < size * GROWN:
		await get_tree().process_frame
	growing = 0.0
	for i in range(120):
		await get_tree().process_frame
	var grown: float = main.map.drone_scale()
	check("the drone grown %s times" % String.num_scientific(grown / size), grown >= size * GROWN, grown)
	check("the map drawn at 1 / the drone's scale", absf(main.render_scale * grown - 1.0) < 1e-6 and absf(main.map.scale.x * grown - 1.0) < 1e-4,
		[main.render_scale, main.map.scale.x])
	check("the camera's clip planes as at the start (%s .. %s)" % [String.num_scientific(main.camera.near), String.num_scientific(main.camera.far)],
		absf(main.camera.near / near - 1.0) < 0.01 and absf(main.camera.far / far - 1.0) < 0.01, [near, far])
	print("GROWN %s: %d wrong" % ["PASS" if failures == 0 else "FAIL", failures])
	get_tree().quit()
