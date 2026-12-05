extends Node
## A following map draws the frames its pilot drew (the spectator view: TODO.md item 2's first check, run all three
## ways by tools/follow_compare.sh). main.gd --map=<map> --test=res://tests/follow_check.gd --out=<folder>, in a
## window (headless Godot draws nothing):
## - The pilot (with main.gd's --record-state=<file>, the whole flight written down): the drone flown by its own physics
##   and the map's scaling, by fly.gd's held sticks and controls (the same flight every run). A surface map's: the
##   drone thrust along its view for DIVE_TIME s, straight down at first, then turned DIVE_LOOK degrees under the
##   horizon (auto scale shrinks it as it nears the surface: an endless dive, through loops and recenters), then
##   backward along its last line until it's at the world and the height it started at. A scene's: the zoom control
##   held toward the selected object for SCENE_DIVE_TIME s (the drone shrinking about its origin, looping by the scale's
##   limits), turning a little, then the other way till the drone is its size at the start again. A sphere map with
##   frames flies as a surface map's; a shader sphere's (one without frames) is taken straight down by its descend(),
##   SPHERE_STEP octaves a frame, past 2^1000 to SPHERE_DEEP of the unit's halvings, then as fast back up to the globe
##   and its height at the start. A fractal's: the drone thrust along its view, turned each frame at the closest point
##   drawn, FRACTAL_OCTAVES deep, then, held with auto scale off, grown FRACTAL_CLIMB octaves a second to FRACTAL_PAST
##   loops above where it started, making digits up (not fly.gd's free flight, as tests/fractal_flight.gd: its camera
##   turns by itself, not as the drone a state has). At the named moments
##   (SHOTS: seconds into the dive, its bottom, the climb's middle and top) the drone is held where it is (fly.gd not
##   run: no step, the pose exactly as it was) until the map has
##   settled, the view saved (<name>.png, the HUD and the text hidden; a surface map's levels and frames drawn beside
##   it) and the state written, a line of states.jsonl ({"name": <name>, "state": <the state as the map wrote it>}).
## - The follower (--spectator --states=<the pilot's states.jsonl>): each named state in turn followed every frame
##   (fly.gd's following), from a standing start at each, until the map has settled, the view saved
##   (<name>_follow.png), and the map's own state then held against the pilot's: the drone, the world and the
##   selection exactly the pilot's (with the pilot's Clip Start: another rests the clip start elsewhere).
## - The replay (--replay-state=<the pilot's recording>, and --states: fly.gd plays the flight back in real time): each
##   frame's tick and the node's errors watched, each second whether anything is drawn, and at each named moment (the
##   pilot's held state) the view saved once settled (<name>_replay.png: having followed the whole flight there, as a
##   spectator does); it ends when the replay has.
## Each prints FOLLOW lines and ends FOLLOW PASS, or FOLLOW FAIL for an error of the script or the node (a follow()
## refused among them), a second with no level drawn (a surface map's), a picture of one flat color (on a map with
## frames or a scene only reported: the drone may be inside a giant post, a scene's objects all far off in its sky), a
## follower whose state isn't its pilot's, or a pilot's dive that never looped. The cost of the state is measured too: flight_state() on the pilot, follow() of a state of
## the world it's in on the follower (FOLLOW cost, microseconds a call, the script's call included).
## A Mandelbrot floor (ErMandelbrot, held over the set's edge by its own --over=<re>,<im>, its own --resolution=<share>
## fixed so both draw at one) and the Earth (ErEarth, on --tiles=synthetic ONLY: Google's are billed a session) dive as
## a surface map does, for their own times (MANDELBROT_DIVE_TIME, EARTH_DIVE_TIME). The Mandelbrot's depth is its zoom
## (decades), its dive past MANDELBROT_DEEP, where float64's digits end and only the exact reference orbits draw it;
## held, it has settled once no search, next orbit or drawing of one is under way (reference_state()), and its state's
## look is held against the pilot's too (a moving rainbow's by the pilot's clock, which makes each frame's state
## another: its replay pictures no named moment), and the cost measured again at the
## bottom, where its world's center is longest; its follower's first frame is pictured too (<name>_first.png, drawn by
## the reference made at once). The Earth's depth is the drone's size (decades smaller), from high over the ground down
## to it (--dive-look=10: a glide that keeps the horizon in view); held, it has settled once its selection covers the
## view and wants nothing more loaded (settled()); its flat pictures (EARTH_FLAT) and seconds with no tile shown are
## reported only. Either kind's follower says when what it draws last changed from a standing start.

const Args := preload("res://args.gd")

## A surface map's dive: THRUST of the throttle for DIVE_TIME s, straight down for STRAIGHT s, then along a view turned
## DIVE_LOOK degrees under the horizon (--dive-look=<degrees>; each turn within AIM_LIMIT s); the climb back at the same
## throttle backward, CLIMB_LIMIT s at most
const THRUST := 1.0
const DIVE_TIME := 20.0
const STRAIGHT := 3.0
const DIVE_LOOK := 60.0
const AIM_LIMIT := 4.0
const CLIMB_LIMIT := 60.0
## A scene's: the zoom control held in for SCENE_DIVE_TIME s, then out as long, the drone turning by TURN of the yaw
## stick (its loops come at the scale's limits, a few decades in)
const SCENE_DIVE_TIME := 30.0
const TURN := 0.1
## The pictures: at these seconds into the dive (its last at the bottom), the climb's middle and its top
const SHOTS := [5.0, 10.0, 15.0]
## A held map has settled once no build waits or is under way and what's drawn hasn't changed for SETTLE frames, held
## at least HOLD_LEAST s (a scene's: that long); at most HOLD_LIMIT s (a follower's FOLLOW_LIMIT: it builds everything
## from a standing start)
const SETTLE := 12
const HOLD_LEAST := 1.0
const HOLD_LIMIT := 8.0
const FOLLOW_LIMIT := 25.0
## A picture is one flat color if its most common color covers more than FLAT of it, or it has fewer than COLORS colors
## (6 bits a channel, every STRIDE-th pixel)
const FLAT := 0.9
const COLORS := 16
const STRIDE := 7
## The cost's calls
const COST_CALLS := 2000
## A Mandelbrot's dive: its time, and the zoom (decades) it must pass, float64's digits (past them the view's points
## differ in bits float64 hasn't); the Earth's dive's time
const MANDELBROT_DIVE_TIME := 20.0
const MANDELBROT_DEEP := 17
const EARTH_DIVE_TIME := 20.0
## Why an Earth's picture may be one flat color (reported only): space all round it, or the synthetic tiles' ground,
## untextured, a meter off
const EARTH_FLAT := "space all round, or the synthetic tiles' untextured ground"
## A shader sphere's dive: SPHERE_STEP octaves a frame (descend()) to SPHERE_DEEP of the unit's halvings (past 2^1024,
## where a float64 ends), pictured at SPHERE_SHOTS of them on the way down, looking SPHERE_LOOK degrees under the horizon
const SPHERE_STEP := 12.0
const SPHERE_DEEP := 1100
const SPHERE_SHOTS := [30, 300, 600]
const SPHERE_LOOK := 25.0
## A fractal's: the dive at THRUST, the view turned each frame at the closest point drawn (by at most STEER_MOST of the
## yaw and pitch sticks), FRACTAL_OCTAVES deep (in loops of the lattice's factor: 24 of the Sierpinski tetrahedron's 2,
## 16 of the gem galaxy's 3), pictured a third and two thirds of the way down; the climb FRACTAL_CLIMB octaves a second
## to FRACTAL_PAST loops above the start; each leg FRACTAL_LIMIT s at most
const STEER_MOST := 0.3
const FRACTAL_OCTAVES := 24.0
const FRACTAL_CLIMB := 4.0
const FRACTAL_PAST := 4
const FRACTAL_LIMIT := 120.0


## Godot's errors while it flies (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErSurfaceMap") or text.contains("ErScene") \
				or text.contains("ErMandelbrot") or text.contains("ErEarth") or text.contains("ErSphere") \
				or text.contains("ErFractal"):
			lock.lock()
			found.append(text)
			lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		if error:
			lock.lock()
			found.append(message.strip_edges())
			lock.unlock()


var main: Node
var out := ""
var states_path := ""
var dive_look := DIVE_LOOK
var errors := Errors.new()
var failed := false
var scene := false
var has_frames := false
## A Mandelbrot floor's flight, or the Earth's
var mandelbrot := false
var earth := false
## When what's drawn last changed in the latest settle() (s into it)
var changed := 0.0
## A sphere map's (ErSphere) or a fractal's (ErFractal)
var sphere := false
var fractal := false
## The flight's clock (s, holds left out), the scene's loops seen (its drone's scale jumping)
var flown := 0.0
var loops := 0
var last_scale := 0.0
## The replay's: its ticks (a surface map's tick_cost(), else the frame's time) and the worst after the first second,
## this second's, the seconds with no level drawn and with a flat picture
var worst := 0.0
var worst_at := 0.0
var worst_frame := 0.0
var second := {"frames": 0, "worst": 0.0}
var printed := 0.0
var bare := 0
var flat_seconds := 0
## The replay's follow() calls (fly.gd's): their sum and the worst (us), and when
var follow_sum := 0.0
var follow_worst := 0
var follow_worst_at := 0.0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--states="):
			states_path = argument.trim_prefix("--states=")
		elif argument.begins_with("--dive-look="):
			dive_look = float(argument.trim_prefix("--dive-look="))
	OS.add_logger(errors)
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("FOLLOW %s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("FOLLOW FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var map = main.map
	if map == null or not map.has_method("flight_state"):
		check(false, "no map that follows loaded from %s" % main.map_path)
		finish()
		return
	scene = map.get_class() == "ErScene"
	mandelbrot = map.get_class() == "ErMandelbrot"
	earth = map.get_class() == "ErEarth"
	has_frames = not scene and map.has_method("frames_drawn") and map.frames_drawn() != "null"
	sphere = map.get_class() == "ErSphere"
	fractal = map.get_class() == "ErFractal"
	var camera: Camera3D = main.camera
	if not camera.replay_states.is_empty():
		await replay()
	elif camera.spectator:
		await follow()
	else:
		await pilot()
	finish()


## The world's level now (a surface map's trace(): "n <levels> ..."), or the loops a scene's drone has made (a
## Mandelbrot's and the Earth's: kind_depth())
func depth() -> int:
	if mandelbrot or earth:
		return kind_depth()
	# (a sphere's world's n, a fractal's loops)
	if sphere:
		return main.map.depth()
	if fractal:
		return main.map.loops()
	return loops if scene else int(main.map.trace().split(" ")[1])


## A frame gone by; a scene's loops counted (its drone's scale jumping by more than ten times in a frame)
func frame() -> float:
	await get_tree().process_frame
	var scale: float = main.map.drone_scale()
	if last_scale > 0.0 and (scale > 10.0 * last_scale or scale < 0.1 * last_scale):
		loops += 1
	last_scale = scale
	return get_process_delta_time()


## The view turned by the pitch stick toward target degrees over the horizon (-90: straight down, as near as pitch alone
## turns it), the throttle held at throttle meanwhile (the flight's clock running if it flies), at most AIM_LIMIT s.
## Each stick past its deadzone: a tenth or so of its travel.
func aim(target: float, throttle: float) -> void:
	var camera: Camera3D = main.camera
	var aiming := 0.0
	var nearest := INF
	while aiming < AIM_LIMIT:
		var error := target - elevation()
		# (there, or past the nearest it comes)
		if absf(error) <= 0.5 or absf(error) > nearest + 0.5:
			break
		nearest = minf(nearest, absf(error))
		camera.sticks = [throttle, 0.0, signf(error) * clampf(0.12 + 0.005 * absf(error), 0.12, 0.3), 0.0]
		var step := await frame()
		aiming += step
		if throttle != 0.0:
			flown += step
	camera.sticks = [throttle, 0.0, 0.0, 0.0]
	print("FOLLOW aimed %.1f degrees under the horizon in %.1f s" % [-elevation(), aiming])


## The view's angle over the horizon (degrees; under it negative): up from the point below
func elevation() -> float:
	var up: Vector3 = main.map.up()
	var view: Vector3 = -main.camera.global_transform.basis.z
	return rad_to_deg(asin(clampf(view.dot(up), -1.0, 1.0)))


func pilot() -> void:
	# (a fractal's flight and a shader sphere's are their own)
	if fractal:
		await fractal_pilot()
		return
	if sphere and not has_frames:
		await sphere_pilot()
		return
	var map = main.map
	var camera: Camera3D = main.camera
	camera.drone = true
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	# The first point below and the drone sized
	while map.height() <= 0.0 or map.up() == Vector3.ZERO:
		await get_tree().process_frame
	for k in range(10):
		await frame()
	var start_depth := depth()
	var start_height: float = map.height()
	var start_scale: float = map.drone_scale()
	print("FOLLOW pilot: %s, %s, depth %d, height %s: %s" % [main.map_path, "a scene" if scene else "with frames" if has_frames else "a surface", start_depth, String.num_scientific(start_height), map.stats()])
	await shoot("start")
	measure_state_cost()
	var dive := [0.0, 0.0, 0.0, 0.0]
	if scene:
		dive = [0.0, TURN, 0.0, 0.0]
		camera.held = {"zoom": -1.0}
	else:
		# Straight down first, standing still: the line to the point below meets the surface from wherever the drone
		# is. With no gravity the drone flies the view's straight line, and on a line that meets the surface auto scale
		# makes the dive endless; turned to DIVE_LOOK from the start, far over a small map, it flew out through a
		# torus's hole and past the monkey.
		await aim(-90.0, 0.0)
		dive = [THRUST, 0.0, 0.0, 0.0]
	camera.sticks = dive
	var dive_time := SCENE_DIVE_TIME if scene else MANDELBROT_DIVE_TIME if mandelbrot else EARTH_DIVE_TIME if earth else DIVE_TIME
	var shots := SHOTS.duplicate()
	var began := flown
	var turned := scene
	while flown - began < dive_time:
		# A surface map's dive turned to DIVE_LOOK under the horizon once it's STRAIGHT s down, the surface all but
		# flat under it by then
		if not turned and flown - began >= STRAIGHT:
			turned = true
			await aim(-dive_look, THRUST)
			continue
		if not shots.is_empty() and flown - began >= shots[0]:
			await shoot("dive%02d" % int(shots.pop_front()))
			continue
		flown += await frame()
	await shoot("bottom")
	var bottom := depth()
	print("FOLLOW dive: %.0f s to depth %d (from %d): %s" % [dive_time, bottom, start_depth, map.stats()])
	if mandelbrot:
		# (the bottom's world: its center the longest it gets)
		measure_state_cost()
		check(bottom >= MANDELBROT_DEEP, "the dive went from zoom 1e%d to 1e%d (past float64's: 1e%d)" % [start_depth, bottom, MANDELBROT_DEEP])
	else:
		check(bottom > start_depth + (1 if scene else 3), "the dive went from depth %d to %d" % [start_depth, bottom])
	# Back out: a scene's zoom the other way till the drone is its size at the start again (its loops one way: they
	# jumped it back from the scale's lower limit, and nothing jumps it back up), a surface map's backward along its
	# last line
	var middle := false
	began = flown
	if scene:
		camera.held = {"zoom": 1.0}
		camera.sticks = [0.0, -TURN, 0.0, 0.0]
		var deepest: float = map.drone_scale()
		while map.drone_scale() < start_scale:
			if flown - began > CLIMB_LIMIT:
				check(false, "the zoom back took longer than %.0f s: %s" % [CLIMB_LIMIT, map.stats()])
				break
			if not middle and map.drone_scale() >= sqrt(deepest * start_scale):
				middle = true
				await shoot("up_middle")
				continue
			flown += await frame()
	else:
		camera.sticks = [-THRUST, 0.0, 0.0, 0.0]
		while not (depth() <= start_depth and map.height() >= start_height):
			if flown - began > CLIMB_LIMIT:
				check(false, "the climb back took longer than %.0f s: %s" % [CLIMB_LIMIT, map.stats()])
				break
			if not middle and depth() <= (start_depth + bottom) / 2:
				middle = true
				await shoot("up_middle")
				continue
			flown += await frame()
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	camera.held = {}
	print("FOLLOW climb: back to depth %d in %.0f s: %s" % [depth(), flown - began, map.stats()])
	await shoot("top")


## A shader sphere's flight: the view turned SPHERE_LOOK under the horizon, then straight down by descend(), SPHERE_STEP
## octaves a frame, through its loops to SPHERE_DEEP of the unit's halvings, pictured at SPHERE_SHOTS depths and the
## bottom; then straight up as fast to the globe and the height it started at (its zoom), pictured half way and at the
## top. The drone flown meanwhile with its sticks at rest (auto scale content: descend() scales it with its height).
func sphere_pilot() -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	camera.drone = true
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	while map.height() <= 0.0 or map.up() == Vector3.ZERO:
		await get_tree().process_frame
	for k in range(10):
		await frame()
	print("FOLLOW pilot: %s, a shader sphere (%s, %s), depth %d: %s" % [main.map_path, map.layout(), map.motif(), depth(), map.stats()])
	await aim(-SPHERE_LOOK, 0.0)
	var start_zoom: float = map.zoom()
	await shoot("start")
	measure_state_cost()
	var shots := SPHERE_SHOTS.duplicate()
	while depth() < SPHERE_DEEP:
		if not shots.is_empty() and depth() >= shots[0]:
			await shoot("dive%d" % shots.pop_front())
			continue
		map.descend(SPHERE_STEP)
		flown += await frame()
	await shoot("bottom")
	var bottom := depth()
	print("FOLLOW dive: to depth %d in %.1f s: %s" % [bottom, flown, map.stats()])
	check(bottom >= SPHERE_DEEP, "the dive went to depth %d" % bottom)
	var began := flown
	var middle := false
	# (octaves left to the start's height: its zoom's decades over log10(2), a hair more so it ends there)
	var left := func() -> float: return (map.zoom() - start_zoom) / log(2.0) * log(10.0) + 0.01
	while left.call() > 0.01:
		if not middle and depth() <= bottom / 2:
			middle = true
			await shoot("up_middle")
			continue
		map.descend(-minf(SPHERE_STEP, left.call()))
		flown += await frame()
	print("FOLLOW climb: back to depth %d in %.1f s: %s" % [depth(), flown - began, map.stats()])
	await shoot("top")


## A fractal's flight, tests/fractal_flight.gd's by the drone's own physics: thrust along the view, turned each frame
## at the closest point on what's drawn (steer()), auto scale shrinking the drone and the map's loops keeping it within
## the scene's scales, FRACTAL_OCTAVES deep, pictured a third and two thirds down and at the bottom; then, held where it
## is with auto scale off, the drone grown FRACTAL_CLIMB octaves a second, the loops climbing, back past where it started
## by FRACTAL_PAST loops (the anchor's random digits made up as it climbs: a follower draws the pilot's, not its own),
## pictured half way and at the top
func fractal_pilot() -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	# (the drone at rest till the dive: flown by fly.gd with its sticks held at rest, a controller's never)
	camera.drone = true
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	while map.height() <= 0.0 or int(JSON.parse_string(map.levels_drawn()).get("cells", 0)) == 0:
		await get_tree().process_frame
	print("FOLLOW pilot: %s, a fractal, %d loops: %s" % [main.map_path, depth(), map.stats()])
	await shoot("start")
	measure_state_cost()
	# (the lattice's factor, the map's: a loop's octaves)
	var factor := float(JSON.parse_string(FileAccess.get_file_as_string(main.map_path))["endless"]["factor"])
	var deep := ceili(FRACTAL_OCTAVES * log(2.0) / log(factor))
	var shots := [deep / 3, 2 * deep / 3]
	# Which way the yaw stick turns the view (the scene's rates and inverts have it): a moment of it, then at rest
	var right := camera.global_transform.basis.x
	camera.sticks = [0.0, STEER_MOST, 0.0, 0.0]
	for k in range(10):
		flown += await frame()
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	var yaw_sign := signf(-camera.global_transform.basis.z.dot(right))
	var began := flown
	while depth() < deep:
		if flown - began > FRACTAL_LIMIT:
			check(false, "the dive took longer than %.0f s: %s" % [FRACTAL_LIMIT, map.stats()])
			break
		if not shots.is_empty() and depth() >= shots[0]:
			await shoot("dive%02d" % shots.pop_front())
			continue
		var turn := steer(-map.up(), yaw_sign)
		camera.sticks = [THRUST, turn.x, turn.y, 0.0]
		flown += await frame()
	camera.sticks = [0.0, 0.0, 0.0, 0.0]
	await shoot("bottom")
	var bottom := depth()
	print("FOLLOW dive: %d loops in %.0f s: %s" % [bottom, flown - began, map.stats()])
	check(bottom >= deep, "the dive went %d loops deep" % bottom)
	# Back up: held where it is (fly.gd not run), auto scale off, the drone grown FRACTAL_CLIMB octaves a second (before
	# each frame's ticks, as fractal_flight.gd grows it), the camera turned as the drone is shown, as fly.gd turns it
	# (grow() holds the drone at its last step's pose, out of the blend between steps it was shown at: its turn moves a
	# little)
	map.set_setting("control_settings", "auto_scale", "false")
	began = flown
	var middle := false
	while depth() > -FRACTAL_PAST:
		if flown - began > FRACTAL_LIMIT:
			check(false, "the climb took longer than %.0f s: %s" % [FRACTAL_LIMIT, map.stats()])
			break
		if not middle and depth() <= bottom / 2:
			middle = true
			await shoot("up_middle")
			continue
		camera.set_process(false)
		map.grow(FRACTAL_CLIMB * get_process_delta_time())
		camera.global_transform.basis = map.camera_basis()
		flown += await frame()
	camera.set_process(true)
	map.set_setting("control_settings", "auto_scale", "true")
	print("FOLLOW climb: back to %d loops in %.0f s: %s" % [depth(), flown - began, map.stats()])
	await shoot("top")


## The yaw and pitch sticks (x, y) that turn the view toward way (a direction, Godot's axes), a frame of aim()'s turn:
## each by the angle to it in the camera's own frame (no turn within half a degree; past the nadir or behind, the right
## way all the same), the yaw stick's sign as yaw_sign says it turns the view right
func steer(way: Vector3, yaw_sign: float) -> Vector2:
	var b: Basis = main.camera.global_transform.basis
	var ahead := way.dot(-b.z)
	var stick := func(angle: float) -> float:
		return 0.0 if absf(angle) <= 0.5 else signf(angle) * clampf(0.12 + 0.005 * absf(angle), 0.12, STEER_MOST)
	return Vector2(yaw_sign * stick.call(rad_to_deg(atan2(way.dot(b.x), ahead))), stick.call(rad_to_deg(atan2(way.dot(b.y), ahead))))


## flight_state()'s cost (a pilot's every frame), the script's call included
func measure_state_cost() -> void:
	var began := Time.get_ticks_usec()
	var length := 0
	for k in range(COST_CALLS):
		length += String(main.map.flight_state()).length()
	var each := float(Time.get_ticks_usec() - began) / COST_CALLS
	print("FOLLOW cost: flight_state() %.1f us a call (%d bytes)" % [each, length / COST_CALLS])


## The drone held where it is (fly.gd not run) till the map settles, the view saved and the state written down
func shoot(title: String) -> void:
	main.camera.set_process(false)
	var held := await settle(HOLD_LIMIT)
	var image := await picture()
	var state: String = main.map.flight_state()
	report(title, held, image)
	if out != "":
		image.save_png(out.path_join("%s.png" % title))
		save_drawn(title)
		var file := FileAccess.open(out.path_join("states.jsonl"), FileAccess.READ_WRITE if FileAccess.file_exists(out.path_join("states.jsonl")) else FileAccess.WRITE)
		file.seek_end()
		file.store_string("{\"name\":\"%s\",\"state\":%s}\n" % [title, state])
		file.close()
	main.camera.set_process(true)


## What's drawn, in a line that changes whenever it does: the builds waiting and under way (the floor's, the frames'
## asked of their builder: "0 0 0" when none), a surface map's levels (each one's d, whether it has an object, how much
## of its colors it shows, its bars) and its frames; "" for a scene (a Mandelbrot's and the Earth's: kind_drawn())
func drawn() -> String:
	if scene:
		return ""
	if mandelbrot or earth:
		return kind_drawn()
	if sphere:
		return sphere_drawn()
	if fractal:
		return fractal_drawn()
	var levels = JSON.parse_string(main.map.levels_drawn())
	var frames = JSON.parse_string(main.map.frames_drawn()) if has_frames else null
	if not levels is Dictionary:
		return "?"
	var asked: int = int(frames.get("asked", 0)) if frames is Dictionary else 0
	var parts := ["%d %d %d" % [levels.get("waiting", 0), levels.get("running", 0), asked]]
	for level in levels.get("drawn", []):
		parts.append("%d:%s:%.3f:%d" % [int(level["d"]), level["object"], float(level["shown"]), int(level.get("bars", -1))])
	if has_frames:
		if frames is Dictionary:
			for level in frames.get("shown", []):
				parts.append("f%d:%d:%d" % [int(level["level"]), int(level["posts"]), int(level["beams"])])
			for level in frames.get("giants", []):
				parts.append("g%d:%d" % [int(level["level"]), int(level["faces"])])
			parts.append("w%d" % int(frames.get("windows", 0)))
	return " ".join(parts)


## A sphere's drawn(): the planet's tiles not all in yet as a build waiting, its frames' builds asked ("0 0 0" when
## neither), then its frames as a surface map's; the floor itself is the shader's, drawn whole every frame
func sphere_drawn() -> String:
	var frames = JSON.parse_string(main.map.frames_drawn()) if has_frames else null
	var asked: int = int(frames.get("asked", 0)) if frames is Dictionary else 0
	var parts := ["%d 0 %d" % [0 if main.map.settled() else 1, asked]]
	if frames is Dictionary:
		for level in frames.get("shown", []):
			parts.append("f%d:%d:%d" % [int(level["level"]), int(level["posts"]), int(level["beams"])])
		for level in frames.get("giants", []):
			parts.append("g%d:%d" % [int(level["level"]), int(level["faces"])])
		parts.append("w%d" % int(frames.get("windows", 0)))
	return " ".join(parts)


## A fractal's drawn(): its builds asked and not back as the builds waiting ("0 0 0" when none), then each level held
## and its cells
func fractal_drawn() -> String:
	var levels = JSON.parse_string(main.map.levels_drawn())
	if not levels is Dictionary:
		return "?"
	var parts := ["%d 0 0" % int(levels.get("asked", 0))]
	for level in levels.get("levels", []):
		parts.append("%d:%d" % [int(level["level"]), int(level["cells"])])
	return " ".join(parts)


## What a sphere or a fractal draws, for the replay's seconds with nothing drawn: a sphere's floor (none while there's no
## plan for the camera: stats()), a fractal's levels with cells
func floor_levels() -> int:
	if sphere:
		return 0 if main.map.stats().contains("no plan") else 1
	var count := 0
	var levels = JSON.parse_string(main.map.levels_drawn())
	for level in (levels.get("levels", []) if levels is Dictionary else []):
		count += 1 if int(level["cells"]) > 0 else 0
	return count


## Frames gone by till the map has settled (nothing waiting or under way, what's drawn the same for SETTLE frames, at
## least HOLD_LEAST s), at most limit s: how long it took (negative: it never settled)
func settle(limit: float) -> float:
	var held := 0.0
	var quiet := 0
	var before := ""
	while held < limit:
		held += await frame()
		var now := drawn()
		if now != before:
			changed = held
		quiet = quiet + 1 if now == before and (scene or (now + " ").begins_with("0 0 0 ")) else 0
		before = now
		if held >= HOLD_LEAST and quiet >= SETTLE:
			return held
	return -held


## A surface map's levels and frames drawn (levels_drawn(), frames_drawn(): what each was built from), beside its
## picture: <name>_levels.json, <name>_frames.json (a Mandelbrot's and the Earth's stats: <name>_stats.txt)
func save_drawn(title: String) -> void:
	if scene:
		return
	if mandelbrot or earth:
		var stats := FileAccess.open(out.path_join("%s_stats.txt" % title), FileAccess.WRITE)
		stats.store_string("%s\n%s\n" % [main.map.stats(), main.map.trace()])
		stats.close()
		return
	# (a sphere's frames alone, if it has them; a fractal's levels alone)
	var parts := (["frames"] if has_frames else []) if sphere else ["levels"] if fractal else ["levels", "frames"]
	for part in parts:
		var file := FileAccess.open(out.path_join("%s_%s.json" % [title, part]), FileAccess.WRITE)
		file.store_string(main.map.levels_drawn() if part == "levels" else main.map.frames_drawn())
		file.close()


## The view drawn without the HUD and the text
func picture() -> Image:
	var shown := [main.readout.visible, main.hud.visible]
	main.show_text(false)
	main.hud.visible = false
	await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	main.show_text(shown[0])
	main.hud.visible = shown[1]
	return image


## The share of a picture its most common color covers, and how many colors it has (6 bits a channel, every STRIDE-th
## pixel)
func colors_of(image: Image) -> Array:
	var colors := {}
	var data := image.get_data()
	var counted := 0
	for i in range(0, data.size() - 2, 3 * STRIDE):
		var key := ((data[i] >> 2) << 12) | ((data[i + 1] >> 2) << 6) | (data[i + 2] >> 2)
		colors[key] = colors.get(key, 0) + 1
		counted += 1
	var most := 0
	for count: int in colors.values():
		most = maxi(most, count)
	return [float(most) / float(maxi(counted, 1)), colors.size()]


## A picture's line: how long it was held, its colors, the depth and what's drawn
func report(title: String, held: float, image: Image) -> void:
	var c := colors_of(image)
	var flat: bool = c[0] > FLAT or c[1] < COLORS
	var line := "%s (held %.1f s%s): %d colors, the most common on %.1f%% of the view; depth %d; %s" % [
			title, absf(held), "" if held > 0.0 else ", NOT SETTLED", c[1], 100.0 * c[0], depth(), main.map.stats()]
	if flat and (has_frames or scene or earth):
		print("FOLLOW %s (flat: %s)" % [line, "a scene's sky all round, its objects far off" if scene else EARTH_FLAT if earth else "inside a piece of the frames"])
	else:
		check(not flat, line)


## The named states the pilot wrote down (name, state: its text as the map wrote it)
func named_states() -> Array:
	var out_states := []
	if not FileAccess.file_exists(states_path):
		return out_states
	for line in FileAccess.get_file_as_string(states_path).split("\n", false):
		var at := line.find(",\"state\":")
		if line.begins_with("{\"name\":\"") and at > 0:
			out_states.append([line.substr(9, at - 10), line.substr(at + 9, line.length() - at - 10)])
	return out_states


func follow() -> void:
	var camera: Camera3D = main.camera
	var states := named_states()
	check(not states.is_empty(), "%d named states in %s" % [states.size(), states_path])
	var measured := false
	for named in states:
		var title: String = named[0]
		camera.following = named[1]
		if mandelbrot and out != "":
			# (its first frame's, drawn by the reference made at once, before its own search has found a better one)
			await frame()
			var first := await picture()
			first.save_png(out.path_join("%s_first.png" % title))
		var held := await settle(FOLLOW_LIMIT)
		var image := await picture()
		if mandelbrot or earth:
			print("FOLLOW %s: what's drawn last changed %.2f s into the hold (%s)" % [title, changed, kind_drawn()])
		report(title + "_follow", held, image)
		if out != "":
			image.save_png(out.path_join("%s_follow.png" % title))
			save_drawn(title + "_follow")
		# The map's own state now: exactly the pilot's (the drone as drawn, the world, the selection)
		var theirs = JSON.parse_string(named[1])
		var ours = JSON.parse_string(main.map.flight_state())
		var same: bool = theirs is Dictionary and ours is Dictionary
		var differs := []
		for key in ["drone", "world", "selected", "kind", "map"] + kind_keys():
			if not same or str(theirs.get(key)) != str(ours.get(key)):
				differs.append(key)
		check(differs.is_empty(), "%s: the follower's state the pilot's%s" % [title, "" if differs.is_empty() else ", but its %s differs: %s against %s" % [differs, ours.get(differs[0]) if ours is Dictionary else "?", theirs.get(differs[0]) if theirs is Dictionary else "?"]])
		# (a Mandelbrot's at its bottom again: its world's center the longest it gets)
		if not measured or (mandelbrot and title == "bottom"):
			measured = true
			var began := Time.get_ticks_usec()
			for k in range(COST_CALLS):
				main.map.follow(named[1])
			print("FOLLOW cost: follow() %.1f us a call (its world the map's already)" % (float(Time.get_ticks_usec() - began) / COST_CALLS))


func replay() -> void:
	var camera: Camera3D = main.camera
	var map = main.map
	main.show_text(false)
	main.hud.visible = false
	# The pilot's named moments (with --states=): their states, each the same for the length of the pilot's hold there
	var named := {}
	for pair in named_states():
		named[pair[1]] = pair[0]
	var pictured := {}
	var before := ""
	var quiet := 0
	var held := 0.0
	# (a frame after a picture read back waited for the GPU: left out of the worst frame)
	var grabbed := false
	var t := 0.0
	var frames := 0
	print("FOLLOW replay: %d states over %.1f s, %d named moments" % [camera.replay_states.size(), camera.replay_end(), named.size()])
	while camera.replayed < camera.replay_end() + 1.0:
		var step := await frame()
		t += step
		frames += 1
		var tick := step * 1000.0
		if map.has_method("tick_cost"):
			tick = map.tick_cost()["total"]
		second["frames"] += 1
		second["worst"] = maxf(second["worst"], tick)
		follow_sum += camera.follow_usec
		if camera.follow_usec > follow_worst:
			follow_worst = camera.follow_usec
			follow_worst_at = t
		if t > 1.0 and not grabbed:
			worst_frame = maxf(worst_frame, step * 1000.0)
			if tick > worst:
				worst = tick
				worst_at = t
		grabbed = false
		# At a named moment, once settled, its picture as this follower drew it, having followed the whole flight there
		# (the replay waits for it: fly.gd paused)
		var title: String = named.get(camera.following, "")
		if title != "" and not pictured.has(title):
			var now := drawn()
			quiet = quiet + 1 if now == before and (scene or (now + " ").begins_with("0 0 0 ")) else 0
			before = now
			held += step
			if held >= HOLD_LEAST and quiet >= SETTLE:
				pictured[title] = true
				camera.set_process(false)
				var image := await picture()
				camera.set_process(true)
				grabbed = true
				report(title + "_replay", held, image)
				if out != "":
					image.save_png(out.path_join("%s_replay.png" % title))
					save_drawn(title + "_replay")
		else:
			before = ""
			quiet = 0
			held = 0.0
		if t - printed >= 1.0:
			printed = t
			var line := "t %.0f (replay %.1f s): %d frames, worst %s %.2f ms" % [t, camera.replayed, second["frames"], "frame" if scene else "tick", second["worst"]]
			second = {"frames": 0, "worst": 0.0}
			var empty := false
			if mandelbrot or earth:
				var shown := kind_second()
				line += shown[0]
				empty = shown[1]
			elif sphere or fractal:
				var count := floor_levels()
				line += ", %d levels drawn" % count
				empty = count == 0
			elif not scene:
				var levels = JSON.parse_string(map.levels_drawn())
				var count := 0
				for level in (levels.get("drawn", []) if levels is Dictionary else []):
					count += 1 if level["object"] else 0
				line += ", %d levels drawn" % count
				empty = count == 0
			await RenderingServer.frame_post_draw
			grabbed = true
			var c := colors_of(get_viewport().get_texture().get_image())
			var flat: bool = c[0] > FLAT or c[1] < COLORS
			line += ", %d colors (the most common %.0f%%)%s: %s" % [c[1], 100.0 * c[0], " FLAT" if flat else "", map.stats()]
			print("FOLLOW %s" % line)
			if flat:
				flat_seconds += 1
			if empty and t > 1.0:
				bare += 1
				check(false, "t %.0f: no level drawn" % t)
	# (a scene's tick is the frame's)
	var worsts := "the worst frame %.1f ms at %.1f s" % [worst, worst_at] if scene else "the worst tick %.2f ms at %.1f s, the worst frame %.1f ms" % [worst, worst_at, worst_frame]
	print("FOLLOW replay: %d frames in %.1f s (%.1f fps), %s" % [frames, t, frames / maxf(t, 1e-3), worsts])
	print("FOLLOW replay: %d of the %d named moments pictured (settled within the pilot's hold there)" % [pictured.size(), named.size()])
	print("FOLLOW cost: follow() each frame of the replay %.1f us on average, the worst %d us at %.1f s" % [follow_sum / maxf(frames, 1.0), follow_worst, follow_worst_at])
	check(bare == 0, "%d seconds with no level drawn" % bare)
	if has_frames or scene or earth:
		print("FOLLOW %d seconds with a flat picture (reported only: %s)" % [flat_seconds, "a scene's sky all round, its objects far off" if scene else EARTH_FLAT if earth else "inside a piece of the frames"])
	else:
		check(flat_seconds == 0, "%d seconds with a flat picture" % flat_seconds)


## ----- a Mandelbrot floor's and the Earth's -----

## A Mandelbrot's zoom (decades, rounded down); the Earth's drone's size, decades under a meter (rounded down)
func kind_depth() -> int:
	if mandelbrot:
		return floori(main.map.zoom())
	return floori(-log(main.map.drone_scale()) / log(10.0))


## What's drawn, in a line that changes whenever it does, "0 0 0" first once nothing is under way. A Mandelbrot's
## references (reference_state()): a search, the next orbit and the next reference's drawing under way, then the
## references drawn by so far and the length and bits of the latest. The Earth's tiles: settled() (the selection covers
## the view and wants nothing more loaded), then how many are shown and its stats but the tick's time
func kind_drawn() -> String:
	if mandelbrot:
		var r: Dictionary = main.map.reference_state()
		return "%d %d %d %d %d %d" % [int(r["searching"]), int(r["job"]), int(r["making"]), r["drawn"], r.get("length", 0), r.get("bits", 0)]
	return "%d 0 0 %d %s" % [0 if main.map.settled() else 1, main.map.tiles_shown(), String(main.map.stats()).get_slice(", tick", 0)]


## A state's keys besides the frame's that the follower's must have as the pilot's: a Mandelbrot's look
func kind_keys() -> Array:
	return ["look"] if mandelbrot else []


## The replay's second: its line's part, and whether nothing was drawn. A Mandelbrot's reference (its floor is always
## drawn); the Earth's tiles shown (none reported only: the synthetic tiles are a patch a few hundred kilometers across,
## out of the view from much of the planet)
func kind_second() -> Array:
	if mandelbrot:
		var r: Dictionary = main.map.reference_state()
		return [", reference %d long at %d bits" % [r.get("length", 0), r.get("bits", 0)], false]
	return [", %d tiles shown" % main.map.tiles_shown(), false]


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("FOLLOW error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	print("FOLLOW %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
