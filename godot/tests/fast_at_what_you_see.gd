extends Node
## A fast drone doesn't fly through the map it has selected, wherever on it it flies at (main.gd --map=<a surface map>
## --test=res://tests/fast_at_what_you_see.gd --profile=<a test's own> [--thrusts=<newtons,...>, default 100,300]
## [--fps=<n>, default 72] [--grid=<n>, default 4] [--only=<i>,<j>: one place of the grid] [--trace: a line a frame] [--shots=<folder>: the views ahead and back where one got through], in a window). fast_approach.gd flies straight at the nearest point of
## the surface; the user flew through what they'd selected all the same (6 December 2026): a drone flying at a body
## from the side meets a part of it that isn't the nearest, a face beside the one it skims, a hollow's far wall. Each
## trial loads the map afresh (selected, auto scale on), moves the drone sideways in its view to one place of a grid
## across the body, and holds the thrust along its view for DIVE seconds, a frame 1 / fps long. Where the view's ray
## meets the body at the start, it meets the side its polygons face; flown through, the ray ahead meets their other
## side, or nothing ahead and their other side behind. Prints a line a trial, then AT PASS or FAIL.

const Args := preload("res://args.gd")
const DIVE := 4.0
## The grid's width, in the drone's distance from the surface at the start
const SPREAD := 0.5

var main: Node
var thrusts: Array = [100.0, 300.0]
var fps := 72.0
var grid := 4
var through := 0
var trials := 0
var flown := 0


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
	for argument in Args.user():
		if argument.begins_with("--thrusts="):
			thrusts = Array(argument.trim_prefix("--thrusts=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--fps="):
			fps = float(argument.trim_prefix("--fps="))
		elif argument.begins_with("--grid="):
			grid = int(argument.trim_prefix("--grid="))
	OS.add_logger(errors)
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		main.map.fly(Vector3.ZERO, 1.0 / 60.0)
		await get_tree().process_frame


func trial(i: int, j: int, thrust: float) -> void:
	main.load_map(main.map_path)
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var map = main.map
	await frames(90)
	main.ui.change("control_settings", "auto_scale", true)
	var basis: Basis = map.camera_basis()
	var ahead := -basis.z
	var far: float = map.height()
	var aside := (basis.x * (i - (grid - 1) / 2.0) + basis.y * (j - (grid - 1) / 2.0)) * SPREAD * far / maxf(grid - 1, 1)
	map.fly(aside, 1.0 / 60.0)
	# (the surface built about the drone there, which the rays are asked of)
	await frames(60)
	var name := "%s at %d, %d of the grid, %d N" % [main.map_path.get_file().get_basename(), i, j, int(thrust)]
	var faces: int = map.side_met(ahead)
	if faces == 0:
		print("AT %s: the view meets none of the body from there, not flown" % name)
		return
	trials += 1
	var result := "held"
	var dt := 1.0 / fps
	var t := 0.0
	while t < DIVE:
		map.fly_controls(PackedFloat64Array(), {"thrust": thrust}, dt)
		t += dt
		await get_tree().process_frame
		ahead = -map.camera_basis().z
		var now: int = map.side_met(ahead)
		if "--trace" in Args.user():
			print("  %.3f s: ahead %d, behind %d, under %s, %.4f drone m from the surface, scale %s, %.1f m/s; %s" % [
				t, now, map.side_met(-ahead), map.under(), map.height() / map.drone_scale(), map.drone_scale(), map.velocity().length(), String(map.stats()).substr(0, 34)])
		if now == -faces or (now == 0 and map.side_met(-ahead) == -faces):
			result = "THROUGH at %.2f s (the body's other side %s; under the surface by its point below: %s, %.4f drone m from it)" % [
				t, "ahead" if now == -faces else "behind", map.under(), map.height() / map.drone_scale()]
			through += 1
			for argument in Args.user():
				if argument.begins_with("--shots="):
					for look in [["ahead", map.camera_basis()], ["back", map.camera_basis().rotated(map.camera_basis().y, PI)]]:
						main.camera.global_transform.basis = look[1]
						main.hud.visible = false
						await frames(30)
						main.camera.global_transform.basis = look[1]
						await RenderingServer.frame_post_draw
						get_viewport().get_texture().get_image().save_png(argument.trim_prefix("--shots=").path_join("%s_%s.png" % [name.replace(" ", "_").replace(",", ""), look[0]]))
			break
		if now == 0:
			result = "past it at %.2f s" % t
			break
	flown += 1 if result == "held" else 0
	print("AT %s: %s; %s" % [name, result, String(map.stats()).substr(0, 60)])


func run() -> void:
	var only := Vector2i(-1, -1)
	for argument in Args.user():
		if argument.begins_with("--only="):
			var at := argument.trim_prefix("--only=").split(",")
			only = Vector2i(int(at[0]), int(at[1]))
	for thrust in thrusts:
		for j in range(grid):
			for i in range(grid):
				if only.x < 0 or only == Vector2i(i, j):
					await trial(i, j, thrust)
	OS.remove_logger(errors)
	var ok: bool = through == 0 and errors.found == 0 and trials >= 1
	print("AT %s: %d of %d trials through, %d held to the end, %d errors" % ["PASS" if ok else "FAIL", through, trials, flown, errors.found])
	get_tree().quit()
