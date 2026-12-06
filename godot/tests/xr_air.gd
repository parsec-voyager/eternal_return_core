extends Node
## The Earth's air and sky are worked out for the frame that's drawn (main.gd --map=res://maps/google_earth.earth.json
## --tiles=synthetic --test=res://tests/xr_air.gd via user://launch_args, in the headset; no Google). The sky's planet
## (earth_sky.gdshader) is drawn from the air's numbers: the eyes' distance from the Earth's center at the scale the map
## is drawn at. The map set them in its own tick, from the frame before's eyes and scale; xr.gd places the head and
## scales the map after it. At rest the two agree, and every test of the sky was at rest; with the drone's size
## changing they don't, and the user saw a blue orb beside the Earth flying fast (6 December 2026, the second time).
## Here the drone grows by the scale control for some seconds: after each frame the air's distance must be the eyes'
## distance from the center times the map's scale as drawn, to a ten thousandth. "XR AIR PASS" or FAIL.

const GROW := 4.0
const WITHIN := 1.0e-4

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


## How far off the air's distance is from the eyes' own at the scale the map is drawn at now, as a share of it
func off() -> float:
	var wanted: float = main.map.eyes_from_center()
	return absf(main.map.air().y - wanted) / wanted


func run() -> void:
	await wait(8.0)
	var map = main.map
	if not map.has_method("set_eyes"):
		print("XR AIR FAIL: the map isn't the Earth (%s)" % main.map_path)
		return
	main.camera.set_process(false)
	var rest := 0.0
	for k in range(30):
		map.fly_controls(PackedFloat64Array(), {}, 1.0 / 72.0)
		await get_tree().process_frame
		rest = maxf(rest, off())
	var ok := rest <= WITHIN
	failures += 0 if ok else 1
	print("XR AIR %s: at rest the air's distance is the eyes' to %.4f%% of it" % ["ok" if ok else "NOT", 100.0 * rest])
	var worst := 0.0
	var first: float = map.drone_scale()
	var frames := 0
	var until := Time.get_ticks_msec() + GROW * 1000.0
	while Time.get_ticks_msec() < until:
		map.fly_controls(PackedFloat64Array(), {"scale": 1.0}, 1.0 / 72.0)
		await get_tree().process_frame
		worst = maxf(worst, off())
		frames += 1
	var grew: float = map.drone_scale() / first
	ok = worst <= WITHIN and grew > 1.5
	failures += 0 if ok else 1
	print("XR AIR %s: growing (%.1fx in %d frames, %.2f%% a frame) the air's distance is the eyes' to %.4f%% of it" % [
		"ok" if ok else "NOT", grew, frames, 100.0 * (pow(grew, 1.0 / maxi(frames, 1)) - 1.0), 100.0 * worst])
	await wait(1.0)
	OS.remove_logger(errors)
	failures += errors.found
	print("XR AIR %s" % ("PASS" if failures == 0 else "FAIL (%d, %d of them script errors)" % [failures, errors.found]))
	await wait(1.0)
