extends Node
## The host's own move of the drone, and orbit's pivot on the HUD (main.gd --map=<a surface map>
## --test=res://tests/drone_shift.gd --profile=<a test's own>, in a window). The headset's Head Moves Drone gives the
## head's steps to the drone as "shift_x", "shift_y", "shift_z" among a frame's controls (xr.gd's follow_head(),
## drone.rs's frame()): here they're given by hand to the flown drone. Leaning toward the selected map, LEAN drone
## meters a frame for FRAMES frames, the drone nears it and auto scale shrinks it with its height (its height in its
## own meters as it was), and it never goes through; a step aside moves it that far. Then orbit: with its switch on
## the HUD's settings carry the pivot, the way the map's center is, the screen's HUD draws its mark there (the
## picture with Orbit Pivot on and off differs about the view's middle) and not with orbit off. Prints each step and
## SHIFT PASS or FAIL.

const LEAN := 0.02
const FRAMES := 300

var main: Node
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
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("SHIFT %s: %s%s" % ["ok" if ok else "WRONG", what, "" if ok or got == null else " (got %s)" % [got]])
	if not ok:
		failures += 1


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


func shift(v: Vector3) -> Dictionary:
	return {"shift_x": v.x, "shift_y": v.y, "shift_z": v.z}


func picture() -> Image:
	main.hud.queue_redraw()
	await get_tree().process_frame
	await RenderingServer.frame_post_draw
	return get_viewport().get_texture().get_image()


func run() -> void:
	OS.add_logger(errors)
	var map = main.map
	main.gamepad.set_process(false)
	main.ui.change("control_settings", "select_nearest", true)
	main.ui.change("control_settings", "auto_scale", true)
	main.ui.change("drone_physics", "gravity", 0.0)
	# (the horizon to the map's center: its down is the way there from the camera, world units)
	main.ui.change("control_settings", "horizon", true)
	main.ui.change("control_settings", "horizon_mesh", false)
	# The drone flown, with no controller: its controls at rest, the shift its only move
	main.camera.drone = true
	await frames(90)
	var height: float = map.height()
	var size: float = map.drone_scale()
	for i in range(FRAMES):
		main.camera.extra = shift(-map.up() * LEAN * map.drone_scale())
		await get_tree().process_frame
	main.camera.extra = {}
	await frames(30)
	var share: float = map.height() / height
	check("leaning toward the map %.0f drone meters: nearer (its height %.2f of what it was)" % [LEAN * FRAMES, share], share < 0.8 and share > 0.3, share)
	check("and smaller with it (auto scale: its size %.2f of what it was, its height in its own meters as before)" % (map.drone_scale() / size),
		absf((map.height() / map.drone_scale()) / (height / size) - 1.0) < 0.1, [map.height() / map.drone_scale(), height / size])
	check("not through it", not map.under(), map.under())
	# A fast lean, a tenth of its height a frame: held at the surface as a flight is
	for i in range(60):
		main.camera.extra = shift(-map.up() * 0.1 * map.height())
		await get_tree().process_frame
	main.camera.extra = {}
	await frames(30)
	check("a fast lean at the map: still over it", not map.under() and map.height() > 0.0, [map.under(), map.height()])
	# Aside: the drone moves that far
	var up: Vector3 = map.up()
	var aside: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var before: Vector3 = -map.horizon_down()
	var meters := 0.0
	for i in range(30):
		main.camera.extra = shift(aside * 0.01 * map.drone_scale())
		meters += 0.01 * map.drone_scale()
		await get_tree().process_frame
	main.camera.extra = {}
	await frames(10)
	var went: float = (-map.horizon_down() - before).length()
	check("a step aside: the drone that far aside (%.3f of %.3f world units)" % [went, meters], absf(went / meters - 1.0) < 0.2, [went, meters])

	# Orbit's pivot: with the switch on, the way the map's center is
	main.ui.change("drone_hud", "orbit_pivot", true)
	await frames(5)
	check("orbit off: no pivot", map.hud().get("pivot", Vector3.ZERO) == Vector3.ZERO, map.hud().get("pivot"))
	main.camera.extra = {"orbit": 1.0}
	await frames(5)
	var pivot: Vector3 = map.hud().get("pivot", Vector3.ZERO)
	var down: Vector3 = map.horizon_down()
	check("orbit on: the pivot the way the map's center is (the horizon's down, without its Mesh)",
		pivot != Vector3.ZERO and down != Vector3.ZERO and rad_to_deg(pivot.angle_to(down)) < 1.0, [pivot, down])
	# On the screen's HUD: looked straight at, its mark is about the view's middle with Orbit Pivot on, not with it off
	main.camera.set_process(false)
	main.camera.global_transform.basis = Basis.looking_at(pivot.normalized(), Vector3.UP if absf(pivot.normalized().y) < 0.9 else Vector3.RIGHT)
	main.hud.horizon_parts = {"line": false, "dots": false, "rings": false}
	# (the map held as it is for the two pictures: its frames go on building)
	map.set_process(false)
	var with: Image = await picture()
	main.ui.change("drone_hud", "orbit_pivot", false)
	var without: Image = await picture()
	main.ui.change("drone_hud", "orbit_pivot", true)
	map.set_process(true)
	var size_px := with.get_size()
	var marked := 0
	var off := 0
	for y in range(0, size_px.y, 2):
		for x in range(0, size_px.x, 2):
			var a := with.get_pixel(x, y)
			var b := without.get_pixel(x, y)
			if absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) > 0.06:
				marked += 1
				if Vector2(x, y).distance_to(Vector2(size_px) / 2.0) > 0.08 * size_px.y:
					off += 1
	check("the pivot's mark drawn about the view's middle (%d pixels, %d of them elsewhere)" % [marked, off], marked > 50 and off == 0, [marked, off])
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--shots="):
			with.save_png(argument.trim_prefix("--shots=").path_join("pivot.png"))
	OS.remove_logger(errors)
	# Translucent HUD: every part of it at half strength (the picture changes), and whole again
	var whole: Image = await picture()
	main.ui.change("drone_hud", "translucent", true)
	await frames(5)
	var faint: Image = await picture()
	check("Translucent HUD on: the HUD at hud.gd's OPACITY, the picture another", is_equal_approx(main.hud.modulate.a, main.hud.OPACITY) and faint.get_data() != whole.get_data(),
		main.hud.modulate.a)
	main.ui.change("drone_hud", "translucent", false)
	await frames(5)
	check("off again: whole", is_equal_approx(main.hud.modulate.a, 1.0), main.hud.modulate.a)
	# A mark of a place nearer than the view starts isn't drawn
	var start: float = map.clip_start()
	check("a place nearer than the view starts has no mark, one past it has", not main.hud.placed(Vector3(0.0, 0.0, -0.5 * start)) and main.hud.placed(Vector3(0.0, 0.0, -2.0 * start)), start)
	print("SHIFT %s: %d wrong, %d errors" % ["PASS" if failures == 0 and errors.found == 0 else "FAIL", failures, errors.found])
	get_tree().quit()
