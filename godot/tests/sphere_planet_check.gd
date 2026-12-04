extends Node
## The sphere maps' planet (main.gd --map=res://maps/sphere_cube_sierpinski_planet.sphere.json
## --test=res://tests/sphere_planet_check.gd --window, in a window: headless Godot draws nothing; with Godot's
## --rendering-method mobile, the Quest's renderer): each layout's Sierpinski map with the Blue Marble under it (MAPS,
## written by tools/sphere_map.py --planet=~/blender_tests/sphere/earth/bmng_07; --maps=<names>, comma separated,
## takes only those), the drone put over a place and held there (set_frozen), the camera held still too and aimed by
## this script, north up:
## - the globe, the whole Earth from two radii up (GLOBES: over Africa, over the Atlantic, over the Pacific across
##   longitude 180): known points' colors where they are, by latitude and longitude (POINTS: the ocean at 0N 30W, the
##   Sahara at 23N 13E, Greenland's ice at 72N 40W), each where it's on the side the camera sees
## - a tour of places 300 km up (TOUR, across longitude 180 and near the north pole among them), more tiles than the
##   atlas has slots, so the least recently used make way
## - over a place (PLACE, the Nile's delta) at 300, 30 and 3 km, looking down to the north: the plan's motif levels
##   (none from far, then more as the drone dives: the image's detail first, then the motif coming in), the planet
##   still under them, and the picture the same without the tile pass (its mask starting at the planet's handoff, as
##   the plan does)
## - at each, the tiles the view needs all in within LOAD_SECONDS of holding still (ErSphere.planet_state()), none
##   that couldn't be read, and (TIMED) the frame time with the planet and without it (set_planet(), the same view
##   back to back: the medians of PAIRS times of FRAMES frames each way, the display's sync off)
## - the map's attribution the pyramid's credit; no errors logged
## Saves the pictures with --out=<folder> (<map>_<view>.png), and each map's views as the add-on would draw them
## (<map>_views.json: tools/sphere_planet_reference.py draws them with the add-on's own shader and planet); with
## --reference=<that tool's folder>, each picture is the add-on's but for a few pixels (the sphere's limb, lines'
## edges). With ErSphere's --resolution=<share> under 1, all of it through the lower resolution pass (the pictures
## softer: not to be compared with the add-on's, nor with the tile pass, which is off under it). Prints each of those,
## then PLANET PASS or FAIL, and quits.

const Args := preload("res://args.gd")

const MAPS := ["res://maps/sphere_cube_sierpinski_planet.sphere.json", "res://maps/sphere_ico_sierpinski_planet.sphere.json"]
const SIZE := Vector2i(1280, 720)
## The Earth's mean radius (km): the sphere's radius is the planet's
const EARTH_KM := 6371.0
## name, latitude, longitude, what's there
const POINTS := [["ocean 0N 30W", 0.0, -30.0, "ocean"], ["Sahara 23N 13E", 23.0, 13.0, "desert"],
		["Greenland 72N 40W", 72.0, -40.0, "ice"]]
## The globe's views: name, the latitude and longitude the drone is over (GLOBE_KM up: two radii), and how many of
## POINTS it must see at least
const GLOBE_KM := 2.0 * EARTH_KM
const GLOBES :=[["globe_africa", 20.0, 0.0, 2], ["globe_atlantic", 40.0, -35.0, 3], ["globe_pacific", 10.0, 180.0, 0]]
## The tour, 300 km up: name, latitude, longitude
const TOUR_KM := 300.0
const TOUR := [["paris", 48.9, 2.3], ["tokyo", 35.7, 139.7], ["sydney", -33.9, 151.2], ["new_york", 40.7, -74.0],
		["rio", -22.9, -43.2], ["fiji", -17.5, 179.9], ["singapore", 1.3, 103.8], ["svalbard", 78.2, 15.6],
		["ushuaia", -54.8, -68.3], ["reykjavik", 64.1, -21.9]]
## Over a place: name, latitude, longitude; the heights (km), and how far under the horizon the view looks (degrees)
const PLACE := ["nile", 30.5, 31.2]
const HEIGHTS := [300.0, 30.0, 3.0]
const LOOK := 50.0
## The views timed with the planet and without
const TIMED := ["globe_africa", "nile_300km", "nile_30km", "nile_3km"]
## How long the view's tiles may take to load once the drone holds still, frames a view settles in, and the timing
const LOAD_SECONDS := 5.0
const SETTLE := 8
const SWITCH := 6
const FRAMES := 30
const PAIRS := 6
## A point's color: the mean of the pixels this far round it
const SPOT := 2
## Against the add-on's picture: a pixel more than LEVELS off (8-bit, any channel) is different, and DIFFERENT of the
## sphere's pixels may be; the attribution's rows at the bottom are left out
const LEVELS := 8
const DIFFERENT := 0.005
const LABEL_ROWS := 30
## The share of a picture's pixels that may be 1 of 255 apart with the tile pass and without (sphere_tiles_check.gd's)
const TILE_SLACK := 0.0001


## Godot's errors (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErSphere"):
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
var reference := ""
var maps: Array = MAPS
var errors := Errors.new()
var failed := false
## Each map's frame times, with the planet and without, for the summary; and its views for the add-on
var times := []
var views := []


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--reference="):
			reference = argument.trim_prefix("--reference=")
		elif argument.begins_with("--maps="):
			var names := argument.trim_prefix("--maps=").split(",")
			maps = MAPS.filter(func(path): return path.get_file().get_slice(".", 0) in names)
	OS.add_logger(errors)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	# fly.gd's autopilot, so a controller doesn't fly the drone: its glide does nothing to a held map
	main.camera.autopilot = 1.0e9
	main.camera.dive = 0.0
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("%s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


func frames(n: int) -> void:
	for i in n:
		await RenderingServer.frame_post_draw


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("PLANET FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	print("PLANET renderer %s, %s" % [RenderingServer.get_current_rendering_method(), RenderingServer.get_video_adapter_name()])
	var root := get_tree().root
	root.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	root.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_IGNORE
	root.content_scale_size = SIZE
	for path: String in maps:
		if not await start(path):
			continue
		views = []
		for globe: Array in GLOBES:
			await globe_view(globe)
		await tour()
		await place_views()
		if out != "":
			var file := FileAccess.open(out.path_join("%s_views.json" % main.map.selected_name()), FileAccess.WRITE)
			file.store_string(JSON.stringify(views, " "))
			file.close()
	for line: String in times:
		print(line)
	finish()


## The map at path loaded from its start, held, the text and the HUD hidden: whether it's a sphere with a planet
func start(path: String) -> bool:
	main.load_map(path)
	var map = main.map
	if map == null or map.get_class() != "ErSphere":
		check(false, "no sphere map loaded from %s" % path)
		return false
	# (held from the first frame, so every run draws the same views)
	map.set_frozen(true)
	await frames(SETTLE)
	if map.depth() < 0:
		check(false, "no sphere map loaded from %s" % path)
		return false
	var state: Dictionary = map.planet_state()
	if state.is_empty():
		check(false, "%s: no planet (%s)" % [path, map.stats()])
		return false
	main.show_text(false)
	main.hud.visible = false
	# The screen's fog is the map's sky's, not the planet's: off, so the pictures are the planet's and the motif's
	# alone, as the add-on's are drawn (tools/sphere_planet_reference.py)
	if main.fog != null:
		main.fog.visible = false
	var credit: String = map.attribution()
	check(credit.contains("NASA"), "%s: its attribution is the pyramid's credit (\"%s\")" % [map.selected_name(), credit])
	return true


## A direction from the sphere's center in Godot's axes, by latitude and longitude (the map's axes are the planet's:
## +z the north pole, +x longitude 0; Godot's are x, z, -y of the map's)
func direction(lat: float, lon: float) -> Vector3:
	var la := deg_to_rad(lat)
	var lo := deg_to_rad(lon)
	var m := Vector3(cos(la) * cos(lo), cos(la) * sin(lo), sin(la))
	return Vector3(m.x, m.z, -m.y)


## The sphere's radius (map units) and center (Godot's world, where the drone is the origin), from the drone's height
## and the way up; the map's radius is rho N
func sphere_center() -> Array:
	var map = main.map
	var radius: float = float(JSON.parse_string(FileAccess.get_file_as_string(main.map_path))["rho"]) * pow(2.0, map.depth())
	var up: Vector3 = map.up()
	return [radius, -up * (map.height() + radius)]


## The drone moved round the sphere's center to over a latitude and longitude, km up (the planet's radius the Earth's)
func over(lat: float, lon: float, km: float) -> void:
	var map = main.map
	var sphere := sphere_center()
	var radius: float = sphere[0]
	var center: Vector3 = sphere[1]
	var delta: Vector3 = center + direction(lat, lon) * (radius * (1.0 + km / EARTH_KM))
	map.set_frozen(false)
	map.fly(delta, 1.0 / 60.0)
	map.set_frozen(true)
	await frames(2)


## Down to km over the planet (its radius the Earth's), scaled about the point below
func down_to(km: float) -> void:
	var map = main.map
	var radius: float = sphere_center()[0]
	var octaves: float = log(float(map.height()) / (km / EARTH_KM * radius)) / log(2.0)
	while octaves > 0.001:
		var step := minf(octaves, 20.0)
		map.descend(step)
		octaves -= step
		await get_tree().process_frame


## The camera aimed from the drone: under the horizon by look degrees toward north (90: straight down, north up)
func aim(look: float) -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	camera.set_process(false)
	var up: Vector3 = map.up()
	var north := Vector3.UP - up * up.y
	if north.length() < 1e-6:
		north = Vector3.FORWARD
	north = north.normalized()
	if look >= 89.9:
		camera.look_at(camera.global_position - up, north)
	else:
		camera.look_at(camera.global_position + north * cos(deg_to_rad(look)) - up * sin(deg_to_rad(look)), up)


## Holding still until the planet's tiles in view are all in (or LOAD_SECONDS): the seconds it took, -1 if it didn't
func loaded(title: String) -> float:
	var map = main.map
	var began := Time.get_ticks_msec()
	var state: Dictionary = {}
	while (Time.get_ticks_msec() - began) / 1000.0 < LOAD_SECONDS + 1.0:
		await frames(1)
		state = map.planet_state()
		if state["missing"] == 0 and state["in_flight"] == 0:
			var seconds := (Time.get_ticks_msec() - began) / 1000.0
			await frames(SETTLE)
			check(seconds <= LOAD_SECONDS, "%s: %d tiles in view loaded in %.2f s (%d in the atlas, %d loaded so far, %d couldn't be read)" % [
					title, state["needed"], seconds, state["in"], state["loads"], state["failures"]])
			check(state["failures"] == 0, "%s: every tile read%s" % [title, "" if state["error"] == "" else " (%s)" % state["error"]])
			return seconds
	check(false, "%s: the view's tiles not all in after %.1f s (%s)" % [title, LOAD_SECONDS + 1.0, state])
	return -1.0


## The view's picture, saved as <map>_<name>.png with --out, its view kept for the add-on, compared with the add-on's
## with --reference; the motif's levels drawn (ErSphere.stats())
func picture(name: String) -> Image:
	var map = main.map
	var image := get_tree().root.get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s.png" % [map.selected_name(), name]))
	var state: Dictionary = map.planet_state()
	var data: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(main.map_path))
	views.append({"map": map.selected_name(), "name": name, "text": state["text"], "camera": Array(state["camera"]),
			"rays": Array(state["rays"]), "size": [SIZE.x, SIZE.y], "far": map.clip_end(), "rho": data["rho"],
			"motif": data["motif"], "planet": data["planet"], "planet_handoff": data["planet_handoff"],
			"planet_level_bias": data["planet_level_bias"], "sun": data["sky"]["sun"]["direction"], "levels": levels_drawn()})
	if reference != "":
		compare(name, image)
	return image


## How many of the motif's levels the frame's plan draws (ErSphere.stats(): the number before "levels to")
func levels_drawn() -> int:
	var head: String = main.map.stats().get_slice(" levels to", 0)
	return int(head.substr(head.rfind(" ") + 1))


## The picture against the add-on's of the same view: the same but for DIFFERENT of the sphere's pixels LEVELS apart
func compare(name: String, image: Image) -> void:
	var title := "%s %s" % [main.map.selected_name(), name]
	var path := reference.path_join("%s_%s.png" % [main.map.selected_name(), name])
	var theirs := Image.load_from_file(path) if FileAccess.file_exists(path) else null
	if theirs == null or theirs.get_size() != image.get_size():
		check(false, "%s: no picture of the add-on's to compare with at %s" % [title, path])
		return
	theirs.convert(Image.FORMAT_RGB8)
	var a := image.get_data()
	var b := theirs.get_data()
	var sky := 0
	var differ := 0
	var worst := 0
	var total := 0
	var sum := 0
	for y in SIZE.y - LABEL_ROWS:
		for x in SIZE.x:
			var i := 3 * (y * SIZE.x + x)
			if b[i] == 255 and b[i + 1] == 0 and b[i + 2] == 255:
				sky += 1
				continue
			total += 1
			var off := maxi(absi(a[i] - b[i]), maxi(absi(a[i + 1] - b[i + 1]), absi(a[i + 2] - b[i + 2])))
			sum += off
			worst = maxi(worst, off)
			if off > LEVELS:
				differ += 1
	check(total > 0 and differ <= DIFFERENT * total, "%s: against the add-on's picture, %d of %d sphere pixels more than %d levels apart (at most %d apart, %.2f on average)" % [
			title, differ, total, LEVELS, worst, sum / maxf(total, 1.0)])


## The whole Earth from two radii up over a place: the known points it sees, each the color it should be
func globe_view(globe: Array) -> void:
	var map = main.map
	await over(globe[1], globe[2], GLOBE_KM)
	aim(90.0)
	var title := "%s %s" % [map.selected_name(), globe[0]]
	await loaded(title)
	var image := picture(globe[0])
	var sphere := sphere_center()
	var radius: float = sphere[0]
	var center: Vector3 = sphere[1]
	var camera: Camera3D = main.camera
	var seen := 0
	for point: Array in POINTS:
		var at := center + direction(point[1], point[2]) * radius
		var normal := direction(point[1], point[2])
		# On the side the camera sees, inside the limb (its normal within 66 degrees of the way to the camera)
		var toward := (camera.global_position - at).normalized()
		if normal.dot(toward) < 0.4 or camera.is_position_behind(at):
			continue
		var pixel := camera.unproject_position(at)
		if pixel.x < SPOT or pixel.y < SPOT or pixel.x >= SIZE.x - SPOT or pixel.y >= SIZE.y - SPOT:
			continue
		var color := spot(image, pixel)
		seen += 1
		check(looks_like(color, point[3]), "%s: %s at (%d, %d) is %s, %s" % [title, point[0], pixel.x, pixel.y, color_text(color), point[3]])
	check(seen >= globe[3], "%s: sees %d of the known points (at least %d)" % [title, seen, globe[3]])
	if globe[0] in TIMED:
		await timing(title)


## The mean color of the pixels round one
func spot(image: Image, pixel: Vector2) -> Color:
	var sum := Color(0, 0, 0)
	var count := 0
	for dy in range(-SPOT, SPOT + 1):
		for dx in range(-SPOT, SPOT + 1):
			sum += image.get_pixel(int(pixel.x) + dx, int(pixel.y) + dy)
			count += 1
	return Color(sum.r / count, sum.g / count, sum.b / count)


func color_text(c: Color) -> String:
	return "(%d, %d, %d)" % [roundi(c.r * 255.0), roundi(c.g * 255.0), roundi(c.b * 255.0)]


## Whether a color (sRGB, shaded by the sun: a little darker away from it) is the ocean's deep blue, a desert's sand
## or ice's white
func looks_like(c: Color, kind: String) -> bool:
	match kind:
		"ocean":
			return c.b > c.r * 1.5 and c.b >= c.g and c.b < 0.6
		"desert":
			return c.r > c.b * 1.25 and c.r >= c.g and c.g >= c.b and c.r > 0.35
		"ice":
			return minf(c.r, minf(c.g, c.b)) > 0.55 and maxf(c.r, maxf(c.g, c.b)) - minf(c.r, minf(c.g, c.b)) < 0.2
	return false


## Places 300 km up, one after another: each view's tiles in, the atlas never past its slots, its least recently used
## tiles given up for the next view's
func tour() -> void:
	var map = main.map
	await over(TOUR[0][1], TOUR[0][2], GLOBE_KM)
	await down_to(TOUR_KM)
	for place: Array in TOUR:
		await over(place[1], place[2], TOUR_KM)
		aim(LOOK)
		await loaded("%s %s" % [map.selected_name(), place[0]])
		picture(place[0])
	var state: Dictionary = map.planet_state()
	check(state["loads"] > state["in"] and state["in"] <= 324, "%s: the tour loaded %d tiles in all, %d in the atlas now (its slots: 324)" % [
			map.selected_name(), state["loads"], state["in"]])


## Over the place at each height, looking down to the north: the tiles loaded, the motif's levels, the picture
func place_views() -> void:
	var map = main.map
	await over(PLACE[1], PLACE[2], HEIGHTS[0])
	var levels := []
	for km: float in HEIGHTS:
		await down_to(km)
		aim(LOOK)
		var name := "%s_%dkm" % [PLACE[0], int(km)]
		var title := "%s %s" % [map.selected_name(), name]
		await loaded(title)
		var with_tiles := picture(name)
		await tile_pass_alike(title, with_tiles)
		var state: Dictionary = map.planet_state()
		var count := levels_drawn()
		levels.append(count)
		var height_km: float = map.height() / sphere_center()[0] * EARTH_KM
		print("%s: %.2f km up, depth 2^%d, %d motif levels drawn from level %d, the planet %s: %s" % [
				title, height_km, map.depth(), count, state["first"], "under them" if state["under"] else "covered", map.stats()])
		check(absf(height_km / km - 1.0) < 0.05, "%s: the drone %.2f km up" % [title, height_km])
		check(state["under"], "%s: the planet under the levels drawn" % title)
		if name in TIMED:
			await timing(title)
	check(levels[0] <= levels[1] and levels[1] <= levels[2] and levels[2] > levels[0] and levels[2] > 0,
			"%s: the motif comes in as the drone dives (%s levels drawn at %s km)" % [map.selected_name(), levels, HEIGHTS])


## The view without the tile pass the same as with it (whose picture was taken), but for at most TILE_SLACK of its
## pixels 1 of 255 apart: the tile pass leaves out only levels that paint nothing there, the motif's levels starting
## at the planet's handoff in its mask as in the plan
func tile_pass_alike(title: String, with_tiles: Image) -> void:
	var map = main.map
	map.set_tile_pass(false)
	await frames(SWITCH)
	var without := get_tree().root.get_texture().get_image()
	without.convert(Image.FORMAT_RGB8)
	map.set_tile_pass(true)
	await frames(SWITCH)
	var a := with_tiles.get_data()
	var b := without.get_data()
	var differ := 0
	var worst := 0
	for i in range(0, a.size(), 3):
		var off := maxi(absi(a[i] - b[i]), maxi(absi(a[i + 1] - b[i + 1]), absi(a[i + 2] - b[i + 2])))
		if off > 0:
			differ += 1
			worst = maxi(worst, off)
	var pixels := a.size() / 3
	check(worst <= 1 and differ <= TILE_SLACK * pixels, "%s: without the tile pass, %d of %d pixels differ from with it, by at most %d of 255" % [
			title, differ, pixels, worst])


## The frame time with the planet and without it, back to back (with, without, without, with, ...)
func timing(title: String) -> void:
	var map = main.map
	var ms := {"with": [], "without": []}
	for pair in PAIRS:
		for on in ([true, false] if pair % 2 == 0 else [false, true]):
			map.set_planet(on)
			await frames(SWITCH)
			var began := Time.get_ticks_usec()
			await frames(FRAMES)
			ms["with" if on else "without"].append((Time.get_ticks_usec() - began) / (1000.0 * FRAMES))
	map.set_planet(true)
	await frames(SWITCH)
	var line := "PLANET TIMES %s (%dx%d, %s): %.2f ms a frame with the planet, %.2f ms without (medians of %d; %.1f to %.1f with, %.1f to %.1f without)" % [
			title, SIZE.x, SIZE.y, RenderingServer.get_current_rendering_method(), median(ms["with"]), median(ms["without"]),
			PAIRS, ms["with"].min(), ms["with"].max(), ms["without"].min(), ms["without"].max()]
	print(line)
	times.append(line)


func median(values: Array) -> float:
	var sorted := values.duplicate()
	sorted.sort()
	var n := sorted.size()
	return 0.0 if n == 0 else sorted[n / 2] if n % 2 == 1 else 0.5 * (sorted[n / 2 - 1] + sorted[n / 2])


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	print("PLANET %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
