extends Node
## The Earth's sky's planet is where the tiles' globe is drawn, in every frame of a real flight (main.gd
## --map=res://maps/google_earth.earth.json --tiles=synthetic --test=res://tests/xr_air.gd via user://launch_args, in the
## headset; no Google). The sky (earth_sky.gdshader) draws a planet from the air's numbers: the eyes' distance from
## the Earth's center and the way up, at the scale the map is drawn at. The tiles are nodes, placed about the drone's
## camera and seen from the head. The two are one planet only if, from the head, the sky's center (the head less the
## air's distance along its way up) is the tiles' (the node's transform of where the center was placed). The user saw
## a blue orb beside the Earth three times (4 and 6 December 2026); every test of it was at rest, or flew the map from
## the test in another order than the app does. Here the app's own flight flies (fly.gd's sticks, the frame's nodes in
## their own order) and the two centers are compared after every frame (and the place the air's numbers are for with
## the head's: the sky takes each eye's own place from it, er_air_at): at rest, and flying away at full throttle
## and back (the drone free to grow with its distance: hundreds of millions of times), the head put off the drone's
## camera as a wearer's is (xr.gd's test_head: on a table it's at the camera exactly). Their directions from the head may differ by a quarter of a
## degree (the air's way up is the ground's own, the ellipsoid's, up to a fifth of a degree off the way from the
## center) and their distances by a thousandth. What the shader makes of them, a picture shows: tests/xr_earth.gd
## --near=1 (a drone grown until the Earth is a ball at arm's length, off the view's middle), against
## --sky-from-view, the way it was. "XR AIR PASS" or FAIL; --air-in-tick is the way it was (the air set in the
## map's tick alone).

const ANGLE := 0.25
const SHARE := 1.0e-3

var main
var failures := 0


## A script or node error is a failure, whatever the checks say (a line that failed to run checks nothing)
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
	OS.add_logger(errors)
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## How far apart the sky's planet and the tiles' globe are as the last frame drew them, from the head: the angle
## between the ways to their centers (degrees), and their distances' difference as a share
func apart() -> Vector2:
	var map = main.map
	var head: Vector3 = main.xr.head.global_transform.origin
	var sky: Vector3 = -map.air_up() * map.air().y
	var tiles: Vector3 = map.global_transform * map.center_placed() - head
	return Vector2(rad_to_deg(sky.angle_to(tiles)), absf(sky.length() - tiles.length()) / tiles.length())


## The most the two were apart over seconds of flight (the frames' own), and how the drone changed meanwhile
func phase(name: String, seconds: float) -> void:
	var map = main.map
	var worst := Vector2.ZERO
	var scale0: float = map.drone_scale()
	var place0: Array = JSON.parse_string(map.flight_state())["drone"]["position"]
	var frames := 0
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame
		var now := apart()
		worst = Vector2(maxf(worst.x, now.x), maxf(worst.y, now.y))
		frames += 1
	var place: Array = JSON.parse_string(map.flight_state())["drone"]["position"]
	var moved := Vector3(float(place[0]) - float(place0[0]), float(place[1]) - float(place0[1]), float(place[2]) - float(place0[2])).length()
	var at: float = (map.air_at() - main.xr.head.global_transform.origin).length()
	var ok := worst.x <= ANGLE and worst.y <= SHARE and at <= 0.002
	failures += 0 if ok else 1
	print("XR AIR %s: %s (%d frames, the drone's size x%.2f, moved %.0f km, %.1f m from the head to the camera): the sky's planet %.4f degrees off the tiles' at most, its distance %.4f%% off; the air's place %.1f mm from the head" % [
		"ok" if ok else "NOT", name, frames, map.drone_scale() / scale0, moved / 1000.0,
		(main.xr.head.global_transform.origin - main.camera.global_transform.origin).length(), worst.x, 100.0 * worst.y, 1000.0 * at])


func run() -> void:
	await wait(8.0)
	var map = main.map
	if not map.has_method("set_eyes"):
		print("XR AIR FAIL: the map isn't the Earth (%s)" % main.map_path)
		return
	# (the drone free to grow with its distance, as the user flies it: held to its start's size, a frame of flight is
	# a thousandth of the way to the Earth and nothing a frame late shows)
	main.ui.change("control_settings", "auto_scale", true)
	main.ui.change("control_settings", "auto_scale_max_at_start", false)
	main.ui.change("control_settings", "auto_scale_max_distance", 0.0)
	main.ui.change("control_settings", "select_nearest", true)
	main.camera.drone = true
	main.camera.sticks = [0.0, 0.0, 0.0, 0.0]
	await phase("at rest, the head at the camera", 2.0)
	# (a wearer's head: off the camera, as it never is lying on a table)
	main.xr.test_head = Vector3(0.4, 0.3, -0.5)
	await wait(0.2)
	await phase("at rest", 2.0)
	main.camera.sticks = [-1.0, 0.0, 0.0, 0.0]
	await phase("flying away at full throttle", 8.0)
	main.camera.sticks = [0.0, 0.3, 0.3, 0.0]
	await phase("coasting away, turning", 4.0)
	main.camera.sticks = [1.0, 0.0, 0.0, 0.0]
	await phase("flying back at full throttle", 6.0)
	main.camera.sticks = []
	await wait(1.0)
	OS.remove_logger(errors)
	failures += errors.found
	print("XR AIR %s" % ("PASS" if failures == 0 else "FAIL (%d, %d of them script errors)" % [failures, errors.found]))
	await wait(1.0)
