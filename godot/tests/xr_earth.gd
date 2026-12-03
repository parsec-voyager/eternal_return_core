extends Node
## The Earth's tiles in the headset (main.gd --map=res://maps/google_earth.earth.json --test=res://tests/xr_earth.gd via
## user://launch_args): the start's view from orbit, then the drone put at PLACES in turn (ErEarth.look_from()), each
## held HOLD s: every second the map's stats ("XR EARTH"), and once it has settled (or the hold's nearly over) a
## picture ("XR SHOT earth_<name>"); the Quest's own VrApi lines in logcat give the frame rate for each second. With
## --dive=<s>, then a descent from the last place, full throttle, that long. Then XR EARTH DONE. A billed request each
## run (Google's root): run it sparingly.

const Args := preload("res://args.gd")
## name, latitude, longitude, height (m), heading, pitch
const PLACES := [
	["matterhorn", 45.90, 7.66, 5500.0, 0.0, -20.0],
	["zermatt", 46.02, 7.75, 2000.0, 200.0, -10.0],
	["tokyo", 35.6595, 139.7005, 400.0, 30.0, -25.0],
]
const HOLD := 14.0

var main
var running := true


func _ready() -> void:
	main = get_parent()
	run.call_deferred()
	report.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func report() -> void:
	while running:
		var map = main.map
		if map != null and map.has_method("settled"):
			print("XR EARTH %d fps, ground %.1f m, settled %s: %s | %s" % [Engine.get_frames_per_second(), map.ground_distance(), map.settled(), map.stats(), map.attribution()])
		await wait(1.0)


## Held until the view has settled, at most seconds; then a picture
func hold(name: String, seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	await wait(3.0)
	while Time.get_ticks_msec() < until - 5000.0 and not main.map.settled():
		await get_tree().process_frame
	print("XR EARTH %s settled %s after %.1f s" % [name, main.map.settled(), seconds - (until - Time.get_ticks_msec()) / 1000.0])
	print("XR SHOT earth_%s" % name)
	await wait(maxf(5.0, (until - Time.get_ticks_msec()) / 1000.0))


func run() -> void:
	# The headset's clocks held at their sustained top, so the frame rate is the map's, not the runtime's saving
	var openxr = XRServer.find_interface("OpenXR")
	if openxr != null and openxr.is_initialized():
		openxr.set_cpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
		openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
	await wait(4.0)
	if not main.map.has_method("look_from"):
		print("XR EARTH FAIL: the map isn't the Earth (%s)" % main.map_path)
		running = false
		return
	await hold("orbit", HOLD)
	for place in PLACES:
		main.map.look_from(place[1], place[2], place[3], place[4], place[5])
		main.camera.global_transform.basis = main.map.camera_basis()
		await hold(place[0], HOLD)
	for argument in Args.user():
		if argument.begins_with("--dive="):
			print("XR EARTH diving for %s s" % argument.trim_prefix("--dive="))
			main.camera.sticks = [1.0, 0.0, 0.0, 0.0]
			main.camera.drone = true
			await wait(float(argument.trim_prefix("--dive=")))
			main.camera.sticks = []
			print("XR SHOT earth_dive")
			await wait(6.0)
	running = false
	print("XR EARTH DONE")
