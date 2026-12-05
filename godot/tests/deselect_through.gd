extends Node
## A drone let go of a map flies through its surface, on every kind of map (main.gd --map=<a map>
## --test=res://tests/deselect_through.gd --profile=<a test's own> [--maps=<name>,...: more maps of godot/maps, in
## turn] [--tiles=synthetic: ALWAYS with an Earth map], in a window): the Earth, a sphere and the Mandelbrot floor
## kept a floor under the drone selected or not, where a surface map lets a deselected one through. The test flies
## the map itself (fly.gd's flight and the controllers stopped), straight down: nearer by a tenth of its distance a
## frame, then in one frame half as far again as the surface is:
## - selected: it doesn't come out under it (auto scale shrinks it, the floor and the stop at the surface hold it);
## - let go (the click let go with Auto Deselect): it's under it.
## Under: a sphere's or the Mandelbrot floor's height below 0; the Earth's drone that much nearer the planet's middle
## (its flight state's place, in meters from it) than the ground was far. A surface map or a fractal isn't judged
## (its height has no sign). Prints a line a map and THROUGH PASS or FAIL.

const Args := preload("res://args.gd")
const STEP := 0.1
const STEPS := 8
const EARTH_NORTH := 0.3
const EARTH_HEIGHT := 2500.0


class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type != Logger.ERROR_TYPE_WARNING:
			lock.lock()
			found.append("%s %s:%d %s %s" % [function, file, line, code, rationale])
			lock.unlock()

	func _log_message(_message: String, _error: bool) -> void:
		pass


var main: Node
var errors := Errors.new()
var failures := 0


func _ready() -> void:
	main = get_parent()
	OS.add_logger(errors)
	run.call_deferred()


func check(title: String, what: String, ok: bool, detail := "") -> void:
	print("THROUGH %s %s: %s%s" % [title, "ok" if ok else "FAIL", what, "" if detail == "" else " (%s)" % detail])
	failures += 0 if ok else 1


func frame() -> void:
	await get_tree().process_frame
	main.camera.global_transform.basis = main.map.camera_basis()


func distance() -> float:
	return main.map.ground_distance() if main.map.has_method("ground_distance") else main.map.height()


## How far the drone is from the planet's middle (the Earth's flight state: meters), else NAN
func radius() -> float:
	if not main.map.has_method("ground_distance"):
		return NAN
	var place: Array = JSON.parse_string(main.map.flight_state())["drone"]["position"]
	return Vector3(float(place[0]), float(place[1]), float(place[2])).length()


## The map loaded afresh, the Earth put over the synthetic tiles' plain
func start(path: String) -> void:
	main.load_map(path)
	for i in range(30):
		await frame()
	var map = main.map
	if map.has_method("look_from"):
		var at := RegEx.create_from_string("at (-?[\\d.]+), (-?[\\d.]+),").search(String(map.stats()))
		map.look_from(float(at.get_string(1)) + EARTH_NORTH, float(at.get_string(2)), EARTH_HEIGHT, 180.0, -75.0)
		var until := Time.get_ticks_msec() + 15000.0
		while Time.get_ticks_msec() < until and not map.settled():
			await frame()
	main.ui.change("control_settings", "select_nearest", false)
	main.ui.change("control_settings", "auto_deselect", true)
	await frame()


## Flown down toward the surface by a share of its distance a few frames, then in one frame half as far again as
## the surface is (an endless map's world is scaled anew as the drone nears it: a step is told in the distance it has
## then); whether it's under it now, and how that was told
func dive() -> Array:
	var map = main.map
	for k in range(STEPS):
		map.fly(-map.up() * STEP * distance(), get_process_delta_time())
		await frame()
	var far := distance()
	var from := radius()
	map.fly(-map.up() * 1.5 * far, get_process_delta_time())
	await frame()
	map.fly(Vector3.ZERO, get_process_delta_time())
	await frame()
	if not is_nan(from):
		return [from - radius() > 1.2 * far, "%.0f m nearer the planet's middle, the ground %.0f m away before the step" % [from - radius(), far]]
	return [map.height() < 0.0, "height %s from %s before the step" % [String.num_scientific(map.height()), String.num_scientific(far)]]


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var paths: Array[String] = [main.map_path]
	for argument in Args.user():
		if argument.begins_with("--maps="):
			for name in argument.trim_prefix("--maps=").split(",", false):
				paths.append("res://maps/%s.json" % name)
	for path in paths:
		var title := path.get_file().trim_suffix(".json")
		await start(path)
		# (a surface map's or a fractal's height has no sign, and a step that long goes through a torus's tube and out)
		if not main.map.get_class() in ["ErSphere", "ErMandelbrot", "ErEarth"]:
			print("THROUGH %s: a %s, not judged" % [title, main.map.get_class()])
			continue
		var held: Array = await dive()
		check(title, "selected, a step down past the surface: not under it", not held[0], held[1])
		await start(path)
		main.map.click_released()
		await frame()
		var selected = JSON.parse_string(main.map.flight_state()).get("selected")
		var let_go: Array = await dive()
		check(title, "let go, the same step: under it", selected == null and let_go[0], "selected %s; %s" % [selected, let_go[1]])
	OS.remove_logger(errors)
	for error in errors.found:
		print("THROUGH error: %s" % error)
	failures += 0 if errors.found.is_empty() else 1
	print("THROUGH PASS" if failures == 0 else "THROUGH FAIL (%d)" % failures)
	get_tree().quit()
