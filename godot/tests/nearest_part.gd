extends Node
## Auto scale keeps the drone its distance from the nearest part of the body, whichever part that is (main.gd
## --map=<a surface map> --test=res://tests/nearest_part.gd --profile=<a test's own> [--thrusts=<newtons,...>,
## default 30,100] [--fps=<n>, default 72] [--grid=<n>, default 4] [--only=<i>,<j>] [--trace], in a window). It
## measured to the point below the part the drone was over: flying along one strand of the knot with another a hair
## away, the drone stayed sized for the first (9 of its meters off) while the second was 0.03 of them away, and
## shrank 128 times in a frame when the search came round to it (6 December 2026). Each trial loads the map afresh
## (selected, auto scale on), moves the drone sideways in its view to one place of a grid across the body, and holds
## the thrust along its view for DIVE seconds. After every frame the nearest point of the surface as it's drawn, any
## part's, is asked for (the map's nearest_drawn()): in the drone's own meters it must stay over NEAR of what it was
## at the start, and the drone must never shrink more than SHRINK times in a frame. Prints a line a trial, then
## NEAREST PASS or FAIL.

const Args := preload("res://args.gd")
const DIVE := 4.0
const SPREAD := 0.5
## The least the nearest part may come to, as a share of the start's distance in the drone's meters; the most the
## drone may shrink in a frame (a step holds it to half the way there: twice a step, two steps a frame at the most)
const NEAR := 0.4
const SHRINK := 4.5
## The share of a dive's frames that may have no drawn surface to ask (a build not yet in after a change of world)
const UNASKED := 0.1

var main: Node
var thrusts: Array = [30.0, 100.0]
var fps := 72.0
var grid := 4
var failures := 0
var trials := 0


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
	var far: float = map.height()
	var aside := (basis.x * (i - (grid - 1) / 2.0) + basis.y * (j - (grid - 1) / 2.0)) * SPREAD * far / maxf(grid - 1, 1)
	map.fly(aside, 1.0 / 60.0)
	await frames(60)
	var name := "%s at %d, %d of the grid, %d N" % [main.map_path.get_file().get_basename(), i, j, int(thrust)]
	if map.side_met(-map.camera_basis().z) == 0 or map.nearest_drawn() <= 0.0:
		print("NEAREST %s: the view meets none of the body from there, not flown" % name)
		return
	trials += 1
	var first: float = map.nearest_drawn() / map.drone_scale()
	var least := first
	var least_at := 0.0
	var shrank := 1.0
	var shrank_at := 0.0
	var size: float = map.drone_scale()
	var loops := 0
	var unasked := 0
	var dt := 1.0 / fps
	var t := 0.0
	while t < DIVE:
		map.fly_controls(PackedFloat64Array(), {"thrust": thrust}, dt)
		t += dt
		await get_tree().process_frame
		# (no surface to ask for a moment: in a dive faster than its builds the last one, carried a hundred levels down,
		# is past a float's range and the next isn't in yet)
		if map.nearest_drawn() < 0.0:
			unasked += 1
			size = map.drone_scale()
			continue
		var now: float = map.nearest_drawn() / map.drone_scale()
		if "--trace" in Args.user():
			print("  %.3f s: %.4f drone m from the nearest part, the point below %.4f; %s" % [t, now, map.height() / map.drone_scale(), String(map.stats()).substr(0, 34)])
		if now < least:
			least = now
			least_at = t
		# (a loop's units change with the world: the drone's size in them is no shrink)
		var looped := int(String(map.stats()).get_slice("(", 1).get_slice(" ", 0))
		if looped == loops and size / map.drone_scale() > shrank:
			shrank = size / map.drone_scale()
			shrank_at = t
		loops = looped
		size = map.drone_scale()
	# (and the surface must be there to ask in all but a few frames: a smooth map's wasn't built at all from some 23
	# levels down, 7 December 2026, which this let by as "no surface to ask")
	var ok := least >= NEAR * first and shrank <= SHRINK and unasked <= UNASKED * DIVE * fps
	failures += 0 if ok else 1
	print("NEAREST %s %s: from %.2f drone m, the nearest part came to %.4f (at %.2f s); the drone shrank %.1fx in a frame at most (at %.2f s)%s" % [
		name, "ok" if ok else "FAIL", first, least, least_at, shrank, shrank_at, "" if unasked == 0 else "; %d frames with no surface to ask" % unasked])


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
	var ok: bool = failures == 0 and errors.found == 0 and trials >= 1
	print("NEAREST %s: %d of %d trials off, %d errors" % ["PASS" if ok else "FAIL", failures, trials, errors.found])
	get_tree().quit()
