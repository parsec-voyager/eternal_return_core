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
## The scale control held (its effect, -1 to 1: the drone grown for the marks' part), and how near the map's center
## is brought (of the distance the view starts at: nearer than that its marks aren't drawn)
var growing := 0.0
const NEAR := 1.2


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
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	# (after xr.gd's controls, -10, before fly.gd reads them, 0: tests/xr_panel.gd's way)
	if growing != 0.0:
		main.camera.extra["scale"] = growing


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

	# The marks where their points are: the drone grown till the map's center is NEAR room meters from the head (a
	# torus to hold in the hand), orbit on. The pivot's mark and the horizon's down dot (without Horizon's Mesh: the
	# center too) both stand at the center, in the room's meters: each eye sees them there. Infinitely far, as they
	# were, each eye saw them the same way and so in another place on the shape (the user's screenshot).
	ui.change("control_settings", "auto_scale", false)
	await wait(0.3)
	growing = 1.0
	var until := Time.get_ticks_msec() + 25000
	while Time.get_ticks_msec() < until and map.horizon_down().length() * main.render_scale > NEAR * xr.head.near:
		await get_tree().process_frame
	growing = 0.0
	await wait(0.5)
	xr.test_inputs = {"right_stick": true}
	await wait(0.2)
	xr.test_inputs = {}
	await wait(0.6)
	var eyes: Vector3 = (xr.head.global_transform.origin - main.camera.global_transform.origin) / main.render_scale
	var to_local: Basis = xr.origin.global_transform.basis.orthonormalized().inverse()
	var center: Vector3 = xr.head.transform.origin + to_local * map.horizon_down_from(eyes) * main.render_scale
	var far: float = (center - xr.head.transform.origin).length()
	check("grown: the map's center %.2f m from the head, a little past where the view starts (%.2f m)" % [far, xr.head.near],
		far < 1.5 * NEAR * xr.head.near and far > xr.head.near, far)
	# HUD at Clip Start off: the marks of a place at the place itself, the rest as far as can be
	ui.change("app", "hud_at_clip_start", false)
	await wait(0.5)
	check("HUD at Clip Start off: the horizon's down dot stands at the center (%.3f m off)" % xr.dot_layers[0].transform.origin.distance_to(center),
		xr.dot_layers[0].visible and xr.dot_layers[0].transform.origin.distance_to(center) < 0.02 * far + 0.005, [xr.dot_layers[0].visible, xr.dot_layers[0].transform.origin, center])
	check("and orbit's pivot's mark too (%.3f m off)" % xr.pivot_layer.transform.origin.distance_to(center),
		xr.pivot_layer.visible and xr.pivot_layer.transform.origin.distance_to(center) < 0.02 * far + 0.005, [xr.pivot_layer.visible, xr.pivot_layer.transform.origin, center])
	var up_dot: Vector3 = xr.dot_layers[1].transform.origin - xr.head.transform.origin
	ui.change("drone_hud", "crosshairs", true)
	await wait(0.3)
	check("the up dot, the horizon, the screen's parts and the crosshairs as far as can be", up_dot.length() > 900.0 and is_inf(xr.horizon_layer.radius)
		and is_inf(xr.screen_layer.radius) and (xr.cross_layer.transform.origin - xr.head.transform.origin).length() > 900.0, [up_dot.length(), xr.horizon_layer.radius])
	# On (as it is from the start): every part of the HUD as far as the view starts, the marks too, the way their
	# places are
	ui.change("app", "hud_at_clip_start", true)
	await wait(0.5)
	var near: float = xr.head.near
	var toward: Vector3 = (center - xr.head.transform.origin).normalized()
	var stands: Vector3 = xr.head.transform.origin + toward * near
	check("HUD at Clip Start on: the down dot the way the center is, as far as the view starts (%.3f m off that)" % xr.dot_layers[0].transform.origin.distance_to(stands),
		xr.dot_layers[0].visible and xr.dot_layers[0].transform.origin.distance_to(stands) < 0.02 * near, [xr.dot_layers[0].transform.origin, stands])
	check("and orbit's pivot's mark too", xr.pivot_layer.visible and xr.pivot_layer.transform.origin.distance_to(stands) < 0.02 * near, [xr.pivot_layer.transform.origin, stands])
	up_dot = xr.dot_layers[1].transform.origin - xr.head.transform.origin
	check("the up dot the other way, as far (%.3f m for %.3f)" % [up_dot.length(), near], xr.dot_layers[1].visible
		and absf(up_dot.length() / near - 1.0) < 0.01 and up_dot.normalized().dot(toward) < -0.99, up_dot)
	check("the horizon and the screen's parts spheres that far about the head", absf(xr.horizon_layer.radius / near - 1.0) < 0.01
		and absf(xr.screen_layer.radius / near - 1.0) < 0.01 and xr.horizon_layer.transform.origin.distance_to(xr.head.transform.origin) < 0.001
		and xr.screen_layer.transform.origin.distance_to(xr.head.transform.origin) < 0.001, [xr.horizon_layer.radius, xr.screen_layer.radius])
	var cross: Vector3 = xr.cross_layer.transform.origin - xr.head.transform.origin
	check("the crosshairs that far ahead (%.3f m), as wide as before from the head" % cross.length(), xr.cross_layer.visible and absf(cross.length() / near - 1.0) < 0.01
		and absf(atan(xr.cross_layer.quad_size.x / 2.0 / near) / (xr.CROSS_REACH * xr.HUD.CROSSHAIR_LENGTH / xr.HUD.SHAPE_DEPTH) - 1.0) < 0.05, [cross, xr.cross_layer.quad_size])
	check("the dot as wide as before from the head (%.4f rad for %.4f)" % [atan(xr.dot_layers[0].quad_size.x / 2.0 / near), xr.HUD.DOT_ANGLE],
		absf(atan(xr.dot_layers[0].quad_size.x / 2.0 / near) / xr.HUD.DOT_ANGLE - 1.0) < 0.05, xr.dot_layers[0].quad_size)
	print("XR SHOT follow_clip_start")
	await wait(3.0)
	# The dots and the pivot's mark with the horizon: over its lines, under every other part of the HUD
	check("the dots and the pivot's mark over the horizon's lines and under the rest of the HUD's layers", xr.dot_layers[0].sort_order == xr.MARKS_ORDER
		and xr.dot_layers[1].sort_order == xr.MARKS_ORDER and xr.pivot_layer.sort_order == xr.MARKS_ORDER and xr.horizon_layer.sort_order < xr.MARKS_ORDER
		and xr.velocity_layer.sort_order > xr.MARKS_ORDER and xr.screen_layer.sort_order > xr.MARKS_ORDER and xr.cross_layer.sort_order > xr.MARKS_ORDER,
		[xr.dot_layers[0].sort_order, xr.pivot_layer.sort_order, xr.horizon_layer.sort_order, xr.velocity_layer.sort_order])
	# Translucent HUD: every layer's picture at half strength, and whole again
	ui.change("drone_hud", "translucent", true)
	await wait(0.6)
	var faint := true
	for layer in [xr.screen_layer, xr.horizon_layer, xr.cross_layer, xr.pivot_layer, xr.dot_layers[0], xr.dot_layers[1], xr.velocity_layer]:
		for child in layer.layer_viewport.get_children():
			if child is CanvasItem and not is_equal_approx(child.modulate.a, xr.HUD.OPACITY):
				faint = false
	check("Translucent HUD on: every layer's picture at hud.gd's OPACITY", faint)
	print("XR SHOT follow_translucent")
	await wait(3.0)
	ui.change("drone_hud", "translucent", false)
	await wait(0.6)
	check("off again: whole", is_equal_approx(xr.screen_canvas.modulate.a, 1.0) and is_equal_approx(xr.pivot_layer.layer_viewport.get_child(0).modulate.a, 1.0))
	# Grown a little more, the map's center nearer than the view starts: its marks gone, the up dot still there
	growing = 1.0
	until = Time.get_ticks_msec() + 15000
	while Time.get_ticks_msec() < until and map.horizon_down().length() * main.render_scale > 0.8 * xr.head.near:
		await get_tree().process_frame
	growing = 0.0
	await wait(0.6)
	var off: float = map.horizon_down().length() * main.render_scale
	check("grown till the center is %.2f m off, nearer than the view starts (%.2f m): the down dot and the pivot's mark gone, the up dot shown" % [off, xr.head.near],
		off < xr.head.near and not xr.dot_layers[0].visible and not xr.pivot_layer.visible and xr.dot_layers[1].visible,
		[off, xr.dot_layers[0].visible, xr.pivot_layer.visible, xr.dot_layers[1].visible])
	print("XR SHOT follow_near")
	await wait(3.0)
	OS.remove_logger(errors)
	print("XR FOLLOW %s: %d wrong, %d errors" % ["PASS" if failures == 0 and errors.found == 0 else "FAIL", failures, errors.found])
