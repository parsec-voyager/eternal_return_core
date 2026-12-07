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
## How near the Earth's ground --near grows the drone to (its own meters)
const NEAR := 0.7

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
	# --head=<x>,<y>,<z>: the head put that far off the drone's camera (meters, xr.gd's test_head: a wearer's head is
	# off it, a headset on a table isn't), and only the orbit's picture taken
	for argument in Args.user():
		if argument.begins_with("--head="):
			var at := argument.trim_prefix("--head=").split(",")
			main.xr.test_head = Vector3(float(at[0]), float(at[1]), float(at[2]))
			await hold("orbit_head", HOLD)
			running = false
			print("XR EARTH DONE")
			return
	# --away=<s>: flown away from the Earth at full throttle that long, the drone free to grow with its distance (the
	# user's flight: a frame is then a tenth of the way to the planet); a picture while it flies, one at rest after
	for argument in Args.user():
		if argument.begins_with("--away="):
			main.ui.change("control_settings", "auto_scale", true)
			main.ui.change("control_settings", "auto_scale_max_at_start", false)
			main.ui.change("control_settings", "auto_scale_max_distance", 0.0)
			main.ui.change("control_settings", "select_nearest", true)
			await wait(6.0)
			main.camera.drone = true
			main.camera.sticks = [-1.0, 0.0, 0.0, 0.0]
			main.ui.change("control_settings", "auto_brake", true)
			await wait(float(argument.trim_prefix("--away=")))
			main.camera.sticks = [0.0, 0.0, 0.0, 0.0]
			await wait(2.0)
			print("XR EARTH at rest: %s" % main.map.stats())
			print("XR SHOT earth_away_rest")
			await wait(7.0)
			main.camera.sticks = []
			running = false
			print("XR EARTH DONE")
			return
	# --near: the drone grown by the scale control until the Earth is a ball NEAR of its meters away (the user's
	# flight of 6 December 2026: "very large, and close enough to the earth for the lens start length to overlap"),
	# the head put off the camera so the Earth stands off the view's middle; then a picture. From there the view's
	# own origin (the one camera that holds both eyes' views: behind the head) is an angle off the head, and a sky
	# placed from it showed its planet beside the tiles' globe (main.gd --sky-from-view: as it was)
	var near := false
	var away := 0.0
	for argument in Args.user():
		if argument == "--near" or argument.begins_with("--near="):
			near = true
			away = float(argument.trim_prefix("--near=")) if argument.begins_with("--near=") else 0.0
	if near:
		await wait(6.0)
		# (--near=<s>: flown away from the Earth that long first, so it's a small ball at arm's length, not a big one)
		if away > 0.0:
			main.ui.change("control_settings", "auto_brake", true)
			main.camera.drone = true
			main.camera.sticks = [-1.0, 0.0, 0.0, 0.0]
			await wait(away)
			main.camera.sticks = [0.0, 0.0, 0.0, 0.0]
			await wait(2.0)
		main.camera.set_process(false)
		main.ui.change("control_settings", "auto_scale", false)
		var until := Time.get_ticks_msec() + 30000.0
		while Time.get_ticks_msec() < until and main.map.ground_distance() > NEAR * main.map.drone_scale():
			main.map.fly_controls(PackedFloat64Array(), {"scale": 1.0}, 1.0 / 72.0)
			await get_tree().process_frame
		main.xr.test_head = Vector3(0.45, 0.25, 0.0) if away == 0.0 else Vector3(0.2, 0.1, 0.0)
		for k in range(72):
			main.map.fly_controls(PackedFloat64Array(), {}, 1.0 / 72.0)
			await get_tree().process_frame
		print("XR EARTH near: the ground %.2f drone m away, the drone x%s, the lens's clip start %.2f drone m; the air's camera %s, the head %s" % [
			main.map.ground_distance() / main.map.drone_scale(), String.num_scientific(main.map.drone_scale()), main.map.clip_start() / main.map.drone_scale(),
			main.map.air_at(), main.xr.head.global_transform.origin])
		print("XR SHOT earth_near")
		var hold_until := Time.get_ticks_msec() + 7000.0
		while Time.get_ticks_msec() < hold_until:
			main.map.fly_controls(PackedFloat64Array(), {}, 1.0 / 72.0)
			await get_tree().process_frame
		running = false
		print("XR EARTH DONE")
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
