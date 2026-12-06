extends Node
## Selection on every kind of map node as on a surface map (main.gd --map=<a map> --test=res://tests/deselect_check.gd
## --profile=<a test's own> [--maps=<name>,...: more maps of godot/maps, flown in turn after it] [--tiles=synthetic:
## ALWAYS with an Earth map, whose real tiles are Google's], in a window: the Earth's tiles are selected for the view, and
## a headless run draws none). The map node is driven by the test itself, fly.gd and the controllers' node stopped (a
## controller connected flies and clicks nothing here): the drone moved by its free flight (fly(): straight at the
## surface by a share of its distance a frame, auto scale at work) and turned by its sticks (fly_controls(), as
## fly.gd's keys() hand it the sticks' effects), the camera turned as the drone's. Each map, its Auto
## Deselect and Select Nearest set as the panel sets them:
## - at the start: selected, as a surface map is (its flight was exported with the map's scaling config applied)
## - the click let go with Auto Deselect: nothing selected (flight_state()'s selection null, selected_name() ""), the
##   scene's default config applied (its auto scale off); auto scale and the horizon then set on again (the panel's), so
##   only the selection keeps them from measuring: flown to half its distance from the surface, the drone keeps its
##   size (its size over its distance doubles), and the horizon has no down (the drone's gravity, none on these maps)
## - aimed UNDER degrees under the horizon (the Earth: put there by look_from(); a fractal: straight at the closest point
##   drawn) and clicked: selected, the map's config applied; flown to half its distance again, its size halves with it
##   (its size over its distance holds), and the horizon's down (Horizon's Mesh on) is toward the surface
## - Auto Deselect off, the click let go: still selected
## - aimed OVER degrees over the horizon (a fractal: the first of a few ways round the drone it finds clear) and
##   clicked: nothing selected; and with Select Nearest on, a frame of flight selects it again
## - a follower (a second node of the map following its states, as the spectator view's does): selected as the pilot
##   is, let go as the pilot is let go, and a click of its own selects nothing
## Prints DESELECT lines, a check each, and DESELECT PASS or FAIL (with how many failed), then quits.

const Args := preload("res://args.gd")

## The view's angle under the horizon for the surface, and over it for the sky (degrees): steep enough under it for a
## sphere seen from a radius over it (its edge 30 degrees from straight down: 60 under the horizon just missed it)
const UNDER := 75.0
const OVER := 60.0
## The free flight's share of the distance a frame toward the surface, and how far it flies: to HALF of it
const SHARE := 0.02
const HALF := 0.5
## How near the drone's size over its distance must hold (selected) or double (let go): within this share
const SLACK := 0.15
## The longest a map is waited for (s), a turn of the view (s)
const LOAD_LIMIT := 20.0
const AIM_LIMIT := 8.0
## The Earth's view, as tests/earth_synthetic.gd puts it: north of the synthetic tiles' mountain, over their plain (m)
const EARTH_NORTH := 0.3
const EARTH_HEIGHT := 2500.0


## Godot's errors while the test runs (any error, or a warning of a map node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErSurfaceMap") or text.contains("ErEarth") \
				or text.contains("ErMandelbrot") or text.contains("ErSphere") or text.contains("ErFractal"):
			lock.lock()
			found.append(text)
			lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		if error:
			lock.lock()
			found.append(message.strip_edges())
			lock.unlock()


var main: Node
var errors := Errors.new()
var failures := 0
var title := ""
## Which sticks turn the map's view across and up, and which way (turn_to(): probed once a map)
var steering := {}


func _ready() -> void:
	main = get_parent()
	OS.add_logger(errors)
	run.call_deferred()


func check(what: String, ok: bool, detail := "") -> void:
	print("DESELECT %s %s: %s%s" % [title, "ok" if ok else "FAILED", what, "" if detail == "" else " (%s)" % detail])
	if not ok:
		failures += 1


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("DESELECT FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	# The test flies the map itself: nothing else does (fly.gd's flight and clicks, a controller's bindings)
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var paths: Array[String] = [main.map_path]
	for argument in Args.user():
		if argument.begins_with("--maps="):
			for name in argument.trim_prefix("--maps=").split(",", false):
				paths.append("res://maps/%s.json" % name)
	for path in paths:
		if path != main.map_path:
			main.load_map(path)
		title = path.get_file().trim_suffix(".json")
		await map_check()
	for error in errors.found:
		print("DESELECT error: %s" % error)
	if not errors.found.is_empty():
		failures += 1
	print("DESELECT PASS" if failures == 0 else "DESELECT FAIL (%d)" % failures)
	get_tree().quit(0 if failures == 0 else 1)


## A frame gone by, the camera turned as the drone is
func frame() -> float:
	await get_tree().process_frame
	main.camera.global_transform.basis = main.map.camera_basis()
	return get_process_delta_time()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await frame()


## The selection as a follower would be told it (flight_state()'s "selected": the map's name, or null)
func selection() -> Variant:
	var state = JSON.parse_string(main.map.flight_state())
	return state.get("selected") if state is Dictionary else "unread"


## A setting of the map's now (settings_json())
func setting(group: String, id: String) -> Variant:
	var settings = JSON.parse_string(main.map.settings_json())
	return settings.get(group, {}).get(id) if settings is Dictionary else null


## How far the drone is from what auto scale measures to (the Earth's: its nearest ground, Scale By's "surface")
func distance() -> float:
	return main.map.ground_distance() if main.map.has_method("ground_distance") else main.map.height()


## The view's angle over the horizon (degrees; under it negative): up from the surface below
func elevation() -> float:
	var view: Vector3 = -main.camera.global_transform.basis.z
	return rad_to_deg(asin(clampf(view.dot(main.map.up()), -1.0, 1.0)))


## The view turned elevation degrees over the horizon (under it negative), from the surface below: the Earth's put
## there by look_from(), another map's turned there by its sticks (way: the view to turn to, Godot's axes; none: that
## far from straight at the surface below or away from it, the horizontal part of the view kept). The angle it came to.
func aim(elevation_wanted: float, way := Vector3.ZERO) -> float:
	var map = main.map
	if map.has_method("look_from"):
		var at := RegEx.create_from_string("at (-?[\\d.]+), (-?[\\d.]+), (-?[\\d.]+) m").search(String(map.stats()))
		map.look_from(float(at.get_string(1)), float(at.get_string(2)), float(at.get_string(3)), 180.0, elevation_wanted)
		await frame()
		return elevation()
	if way == Vector3.ZERO:
		var up: Vector3 = map.up()
		var level: Vector3 = -main.camera.global_transform.basis.z
		level = (level - up * level.dot(up))
		if level.length() < 1e-3:
			level = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.FORWARD)
		way = level.normalized() * cos(deg_to_rad(elevation_wanted)) + up * sin(deg_to_rad(elevation_wanted))
	await turn_to(way.normalized())
	return elevation()


## The view turned onto way (Godot's axes) by the sticks that turn it across and up (steering: probed once a map),
## each by its angle in the camera's own frame (follow_check.gd's steer()), until it's within a degree of it, AIM_LIMIT s
## at most; the sticks let go then
func turn_to(way: Vector3) -> void:
	var map = main.map
	var dt := get_process_delta_time()
	if steering.is_empty():
		# Which stick turns the view across, which up, and which way (the camera sits on the drone as the scene's rig has
		# it, looking along the thrust on these maps: the yaw stick spins the picture, the roll stick turns it across): a
		# moment of each, the view's move in the camera's frame before it
		var moves := {}
		for stick in ["yaw", "roll", "pitch"]:
			var before: Basis = main.camera.global_transform.basis
			for k in range(10):
				map.fly_controls(PackedFloat64Array(), {stick: 0.3}, dt)
				await frame()
			var view: Vector3 = -main.camera.global_transform.basis.z
			moves[stick] = Vector2(view.dot(before.x), view.dot(before.y))
		var across := "yaw" if absf(moves["yaw"].x) > absf(moves["roll"].x) else "roll"
		var up := "pitch" if absf(moves["pitch"].y) > absf(moves["roll"].y) else "roll"
		steering = {"across": across, "across_sign": signf(moves[across].x), "up": up, "up_sign": signf(moves[up].y)}
		print("DESELECT %s steering: %s (the sticks' moments moved the view %s)" % [title, steering, moves])
	var turned := 0.0
	while turned < AIM_LIMIT:
		var b: Basis = main.camera.global_transform.basis
		var ahead := way.dot(-b.z)
		if rad_to_deg(acos(clampf(ahead, -1.0, 1.0))) <= 1.0:
			break
		var stick := func(angle: float) -> float:
			return 0.0 if absf(angle) <= 0.3 else signf(angle) * clampf(0.12 + 0.005 * absf(angle), 0.12, 0.3)
		var keys := {}
		keys[steering["across"]] = steering["across_sign"] * stick.call(rad_to_deg(atan2(way.dot(b.x), ahead)))
		keys[steering["up"]] = steering["up_sign"] * stick.call(rad_to_deg(atan2(way.dot(b.y), ahead)))
		map.fly_controls(PackedFloat64Array(), keys, dt)
		turned += await frame()
	# (the sticks let go: a frame at rest)
	map.fly_controls(PackedFloat64Array(), {}, dt)
	await frame()


## Flown by its free flight straight at the surface (by SHARE of its distance a frame) till it's HALF as far, so many
## frames (the distance itself is in units a loop relabels, which the drone's size over it isn't); that ratio then over
## before (1: in step with the distance, as auto scale keeps it; 1 / HALF: its size kept)
func fly_half() -> float:
	var map = main.map
	var start := distance()
	var ratio: float = map.drone_scale() / start
	var frames := ceili(log(HALF) / log(1.0 - SHARE))
	for k in range(frames):
		map.fly(-map.up() * SHARE * distance(), get_process_delta_time())
		await frame()
	# (a frame at rest, for auto scale's last step and the map's measures)
	map.fly(Vector3.ZERO, get_process_delta_time())
	await frame()
	var now := distance()
	var change: float = (map.drone_scale() / now) / ratio
	print("DESELECT %s flown from %s to %s in %d frames: the drone's size over its distance x%.3f (%s)" % [title, String.num_scientific(start), String.num_scientific(now), frames, change, map.stats()])
	return change


## The drone's size over its distance after fly_half() with its size kept: so many times its distance's share
func kept() -> float:
	return 1.0 / pow(1.0 - SHARE, ceili(log(HALF) / log(1.0 - SHARE)))


## A fractal's sky: of the directions DIRECTIONS (up from the closest point drawn first), the first a click at
## selects nothing (the ray meets nothing the camera draws within the clip end and the fog's reach: the fractal is
## everywhere round the drone, and no direction is known to be clear of it); how many were tried, or -1 for none
func fractal_sky() -> int:
	var map = main.map
	var ways: Array[Vector3] = [map.up()]
	for x in [-1.0, 0.0, 1.0]:
		for y in [-1.0, 0.0, 1.0]:
			for z in [-1.0, 0.0, 1.0]:
				if Vector3(x, y, z) != Vector3.ZERO:
					ways.append(Vector3(x, y, z).normalized())
	for k in range(ways.size()):
		await turn_to(ways[k])
		map.select_center()
		await frame()
		if selection() == null:
			print("DESELECT %s: the sky toward %s (%.0f degrees over the horizon), the %d-th way tried" % [title, ways[k], elevation(), k + 1])
			return k + 1
	return -1


func map_check() -> void:
	var map = main.map
	steering = {}
	var fractal: bool = map.get_class() == "ErFractal"
	var waited := 0.0
	while waited < LOAD_LIMIT and not (map.has_method("has_flight") and map.has_flight() and map.height() > 0.0 and map.up() != Vector3.ZERO):
		waited += await frame()
	await wait(1.0)
	print("DESELECT %s: %s, %s" % [title, map.get_class(), map.stats()])
	check("the map has a flight", map.has_flight())
	if not map.has_flight():
		return
	var name: String = JSON.parse_string(map.flight_state())["map"]
	var named := func() -> String:
		return map.selected_name() if map.has_method("selected_name") else String(selection() if selection() is String else "")
	check("selected at the start", selection() == name and named.call() == name, "%s, %s" % [selection(), named.call()])
	main.ui.change("control_settings", "select_nearest", false)
	main.ui.change("control_settings", "auto_deselect", true)
	check("Auto Deselect set as the panel sets it", setting("control_settings", "auto_deselect") == true)
	if map.has_method("look_from"):
		# The Earth over the synthetic tiles' plain, as earth_synthetic.gd puts it (a jump: auto scale starts over)
		var at := RegEx.create_from_string("at (-?[\\d.]+), (-?[\\d.]+),").search(String(map.stats()))
		map.look_from(float(at.get_string(1)) + EARTH_NORTH, float(at.get_string(2)), EARTH_HEIGHT, 180.0, -UNDER)
		var until := Time.get_ticks_msec() + 15000.0
		while Time.get_ticks_msec() < until and not map.settled():
			await frame()
		print("DESELECT %s over the plain: %s" % [title, map.stats()])

	# Let go
	map.click_released()
	await frame()
	check("let go: nothing selected", selection() == null and named.call() == "", "%s, \"%s\"" % [selection(), named.call()])
	check("let go: the default config applied (its auto scale off)", setting("control_settings", "auto_scale") == false)
	main.ui.change("control_settings", "auto_scale", true)
	main.ui.change("control_settings", "horizon", true)
	main.ui.change("control_settings", "horizon_mesh", true)
	await frame()
	check("let go, auto scale and the horizon on: the horizon has no down", map.horizon_down() == Vector3.ZERO, str(map.horizon_down()))
	var change := await fly_half()
	check("let go: the drone keeps its size flying at the surface", absf(change / kept() - 1.0) < SLACK, "x%.3f, kept x%.3f" % [change, kept()])
	check("still nothing selected", selection() == null)

	# Aimed at the surface and clicked (a fractal's straight at the closest point drawn: the one place a cell is known
	# to be; on the porous Sierpinski tetrahedron a ray at a slant goes out through its holes)
	# (and any body's: a ray at a slant from high over a thin part, a torus's tube or a monkey's ear, goes by it)
	var under := 0.0
	if map.has_method("look_from"):
		under = await aim(-UNDER)
	else:
		under = await aim(-90.0, -map.up())
	map.select_center()
	await frame()
	check("aimed at the surface (%.0f degrees) and clicked: selected" % under, selection() == name and named.call() == name, "%s" % selection())
	check("the map's config applied (auto scale on)", setting("control_settings", "auto_scale") == true)
	# (the horizon level with the surface below, not the map's origin: a torus's center, a fractal's)
	main.ui.change("control_settings", "horizon", true)
	main.ui.change("control_settings", "horizon_mesh", true)
	await frame()
	var down: Vector3 = map.horizon_down()
	check("the horizon's down is toward the surface", down != Vector3.ZERO and down.normalized().dot(-map.up()) > 0.5, "%s, up %s" % [down, map.up()])
	change = await fly_half()
	check("selected: the drone's size falls with its distance", absf(change - 1.0) < SLACK, "x%.3f" % change)

	# Auto Deselect off
	main.ui.change("control_settings", "auto_deselect", false)
	map.click_released()
	await frame()
	check("Auto Deselect off, let go: still selected", selection() == name and named.call() == name, "%s" % selection())

	# At the sky (a fractal's looked for)
	if fractal:
		var tried := await fractal_sky()
		check("a way to the sky found and clicked at: nothing selected", tried > 0 and selection() == null and named.call() == "", "%d ways tried" % tried)
	else:
		var over := await aim(OVER)
		map.select_center()
		await frame()
		check("aimed at the sky (%.0f degrees over the horizon) and clicked: nothing selected" % over, selection() == null and named.call() == "", "%s" % selection())
	map.click_released()
	await frame()
	check("and let go: still nothing", selection() == null)
	main.ui.change("control_settings", "select_nearest", true)
	map.fly(Vector3.ZERO, get_process_delta_time())
	await frame()
	check("Select Nearest on, a frame of flight: selected again", selection() == name, "%s" % selection())
	main.ui.change("control_settings", "select_nearest", false)

	# A follower's selection is its pilot's: a second node of the map following this one's states (the spectator view's)
	var follower = ClassDB.instantiate(map.get_class())
	follower.map_path = main.map_path
	add_child(follower)
	waited = 0.0
	while waited < LOAD_LIMIT and not (follower.has_flight() and follower.flight_state() != ""):
		waited += await frame()
	var taken: String = follower.follow(map.flight_state())
	await frame()
	var followed = JSON.parse_string(follower.flight_state())
	check("a follower of the pilot selected: selected", taken == "" and followed is Dictionary and followed.get("selected") == name, "%s %s" % [taken, followed.get("selected") if followed is Dictionary else followed])
	main.ui.change("control_settings", "auto_deselect", true)
	map.click_released()
	await frame()
	taken = follower.follow(map.flight_state())
	await frame()
	followed = JSON.parse_string(follower.flight_state())
	check("the pilot let go: the follower's nothing selected too", taken == "" and followed is Dictionary and followed.get("selected") == null, "%s %s" % [taken, followed.get("selected") if followed is Dictionary else followed])
	if follower.has_method("click_released"):
		follower.select_center()
		await frame()
		followed = JSON.parse_string(follower.flight_state())
		check("and a click on the follower selects nothing (its selection is its pilot's)", followed is Dictionary and followed.get("selected") == null, "%s" % [followed.get("selected") if followed is Dictionary else followed])
	follower.queue_free()
	await frame()
