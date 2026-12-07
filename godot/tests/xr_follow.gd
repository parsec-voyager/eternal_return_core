extends Node
## Head Moves Drone and orbit's pivot's mark, in the headset (main.gd --map=<a surface map>
## --test=res://tests/xr_follow.gd --profile=<a test's own>, via tools/quest_test.sh; no one need wear it: xr.gd is
## given a test's head, test_follow, in place of the headset's). With the panel's Head Moves Drone on, the head's
## steps are the drone's: a lean of LEAN m toward the selected map brings the drone nearer and, with auto scale,
## smaller with its height; a step aside moves it that far; the origin stays as far behind the drone's camera as the
## head is off it; and with it off again the drone stays where it is as the head moves. Then orbit's switch (the
## Quest controllers' right stick's click): the pivot's layer shows, out the way the map's center is ("XR SHOT
## follow_pivot"). Prints each step and XR FOLLOW PASS or FAIL.

const LEAN := 3.0

var main
var failures := 0


class Errors extends Logger:
	var found := 0

	func _log_error(_function: String, _file: String, _line: int, _code: String, _rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type != Logger.ERROR_TYPE_WARNING:
			found += 1

	func _log_message(_message: String, _error: bool) -> void:
		pass


var errors := Errors.new()


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("XR FOLLOW %s: %s%s" % ["ok" if ok else "WRONG", what, "" if ok or got == null else " (got %s)" % [got]])
	if not ok:
		failures += 1


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func run() -> void:
	# (the headset's log is followed from a few seconds in)
	await wait(9.0)
	OS.add_logger(errors)
	var map = main.map
	var xr = main.xr
	var ui = main.ui
	ui.change("app", "fly_with", "quest")
	ui.change("control_settings", "select_nearest", true)
	ui.change("control_settings", "auto_scale", true)
	ui.change("control_settings", "horizon", true)
	ui.change("control_settings", "horizon_mesh", false)
	ui.change("drone_physics", "gravity", 0.0)
	await wait(1.5)
	# The head stood in for, at the origin; then the switch
	xr.test_follow = Vector3.ZERO
	ui.change("app", "head_moves_drone", true)
	await wait(0.5)
	var height: float = map.height()
	var size: float = map.drone_scale()
	# A lean toward the map, in the drone camera's own axes (the head's place is in them), a centimeter a frame
	var steps := int(LEAN / 0.01)
	for i in range(steps):
		var toward: Vector3 = main.camera.global_transform.basis.orthonormalized().inverse() * -map.up()
		xr.test_follow += toward * 0.01
		await get_tree().process_frame
	await wait(0.5)
	var share: float = map.height() / height
	check("a lean of %.0f m toward the map: the drone nearer (its height %.2f of what it was)" % [LEAN, share], share < 0.85 and share > 0.5, share)
	check("and smaller with it (its height in its own meters as before)", absf((map.height() / map.drone_scale()) / (height / size) - 1.0) < 0.1,
		[map.height() / map.drone_scale(), height / size])
	var behind: Vector3 = main.camera.global_transform.translated_local(-xr.test_follow).origin
	check("the origin as far behind the drone's camera as the head is off it", xr.origin.global_transform.origin.distance_to(behind) < 0.02,
		[xr.origin.global_transform.origin, behind])
	# A step aside: the drone that far
	var up: Vector3 = map.up()
	var aside: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var before: Vector3 = -map.horizon_down()
	var meters := 0.0
	for i in range(50):
		xr.test_follow += main.camera.global_transform.basis.orthonormalized().inverse() * aside * 0.01
		meters += 0.01 * map.drone_scale()
		await get_tree().process_frame
	await wait(0.3)
	var went: float = (-map.horizon_down() - before).length()
	check("a step of half a meter aside: the drone that far (%.3f of %.3f world units)" % [went, meters], absf(went / meters - 1.0) < 0.25, [went, meters])
	# Off: the head moves, the drone stays
	ui.change("app", "head_moves_drone", false)
	await wait(0.3)
	before = -map.horizon_down()
	xr.test_follow += Vector3(0.3, 0.0, 0.0)
	await wait(0.5)
	check("switched off: the drone stays as the head moves", (-map.horizon_down() - before).length() < 1e-6 * maxf(before.length(), 1.0), (-map.horizon_down() - before).length())
	xr.test_follow = null

	# Orbit's pivot: the Quest's orbit switch on, the mark's layer shown out the way the map's center is
	check("orbit off: no mark", not xr.pivot_layer.visible, xr.pivot_layer.visible)
	xr.test_inputs = {"right_stick": true}
	await wait(0.2)
	xr.test_inputs = {}
	await wait(0.6)
	var pivot: Vector3 = map.hud().get("pivot", Vector3.ZERO)
	var way: Vector3 = xr.pivot_layer.transform.origin.normalized()
	var wanted: Vector3 = (xr.origin.global_transform.basis.orthonormalized().inverse() * pivot).normalized()
	check("orbit on: the mark's layer shown, the way the map's center is", xr.pivot_layer.visible and pivot != Vector3.ZERO and rad_to_deg(way.angle_to(wanted)) < 3.0,
		[xr.pivot_layer.visible, pivot, rad_to_deg(way.angle_to(wanted))])
	print("XR SHOT follow_pivot")
	await wait(3.0)
	xr.test_inputs = {"right_stick": true}
	await wait(0.2)
	xr.test_inputs = {}
	await wait(0.5)
	check("orbit off again: the mark gone", not xr.pivot_layer.visible, xr.pivot_layer.visible)
	OS.remove_logger(errors)
	print("XR FOLLOW %s: %d wrong, %d errors" % ["PASS" if failures == 0 and errors.found == 0 else "FAIL", failures, errors.found])
