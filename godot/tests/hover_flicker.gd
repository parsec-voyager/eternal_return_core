extends Node
## Does the picture hold still when nothing moves, and how long do the frames take to come (main.gd --map=<a surface map>
## --test=res://tests/hover_flicker.gd [--deep=<levels, 16>] [--speed=<share of the height a frame, 0.05>] [--hover=<s, 20>]
## --profile=<a test's own>; in a window, or in the headset by tools/quest_test.sh): the drone selected and flown down
## toward the surface until it's DEEP levels down, then held still. The drone's view is drawn offscreen small each frame
## (as xr_loops.gd does) and each frame set against the one before: after SETTLE s a still drone's picture changes by
## nothing, and a floor that flickers (the user's knot and Darb maps, 9 December 2026) shows as frames that change by
## more than FLICKER. Also, from the moment the drone stops, how long the frames' pieces take to stop coming (their
## number in the stats unchanged for STABLE s). Prints HOVER lines, then HOVER PASS (at most ALLOWED flickering frames)
## or HOVER FAIL, and XR HOVER DONE for tools/quest_test.sh.

const Args := preload("res://args.gd")
const SIZE := Vector2i(256, 144)
const SETTLE := 6.0
const FLICKER := 0.004
const ALLOWED := 3
const STABLE := 3.0

var main: Node
var deep := 16
var speed := 0.05
var hover := 20.0
var view: SubViewport
var eye: Camera3D
var before: Image
var measuring := false
var frames := 0
var flickering := 0
var worst := 0.0
var shown := 0
var started := 0.0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--deep="):
			deep = int(argument.trim_prefix("--deep="))
		elif argument.begins_with("--speed="):
			speed = float(argument.trim_prefix("--speed="))
		elif argument.begins_with("--hover="):
			hover = float(argument.trim_prefix("--hover="))
	view = SubViewport.new()
	view.size = SIZE
	view.world_3d = get_viewport().world_3d
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	eye = Camera3D.new()
	view.add_child(eye)
	add_child(view)
	eye.make_current()
	# After the headset's place() (1000), before the frame's transforms go to the renderer
	process_priority = 1001
	run.call_deferred()


func pieces() -> int:
	var found := RegEx.create_from_string("frames (\\d+) levels (\\d+) pieces").search(String(main.map.stats()))
	return int(found.get_string(2)) if found != null else -1


func depth() -> int:
	return int(String(main.map.stats()).split(" ")[1])


func _process(_delta: float) -> void:
	var scale: float = main.render_scale
	eye.global_transform = main.camera.global_transform
	eye.keep_aspect = main.camera.keep_aspect
	eye.fov = main.camera.fov
	eye.near = main.map.clip_start() * scale
	eye.far = main.map.clip_end() * scale
	var image := view.get_texture().get_image()
	if image == null or image.is_empty():
		return
	image.convert(Image.FORMAT_RGB8)
	if measuring and before != null:
		var data := image.get_data()
		var old := before.get_data()
		var change := 0.0
		for i in range(0, data.size(), 12):
			change += absi(data[i] - old[i]) + absi(data[i + 1] - old[i + 1]) + absi(data[i + 2] - old[i + 2])
		change /= (data.size() / 12.0) * 3.0 * 255.0
		frames += 1
		worst = maxf(worst, change)
		if change > FLICKER:
			flickering += 1
			if shown < 4:
				shown += 1
				print("HOVER frame %d (%.1f s still): the picture changed by %.4f: %s" % [Engine.get_frames_drawn(), (Time.get_ticks_msec() / 1000.0) - started, change, String(main.map.stats()).substr(0, 170)])
	before = image


func run() -> void:
	main.camera.drone = false
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var map = main.map
	for i in range(90):
		await get_tree().process_frame
	var up: Vector3 = map.up()
	var count := 0
	while depth() < deep and count < 3000:
		count += 1
		main.camera.drone = false
		map.fly(-up * speed * map.height(), 1.0 / 60.0)
		await get_tree().process_frame
	print("HOVER down %d levels after %d frames: %s" % [depth(), count, String(map.stats()).substr(0, 120)])
	var reached_depth := depth()
	# held still: the frames' pieces come in (their number stops changing for STABLE s), the picture settles
	started = Time.get_ticks_msec() / 1000.0
	var last := pieces()
	var last_change := started
	var settled_at := -1.0
	var measured_from := started + SETTLE
	while Time.get_ticks_msec() / 1000.0 - started < SETTLE + hover:
		await get_tree().process_frame
		var now := Time.get_ticks_msec() / 1000.0
		var p := pieces()
		if p != last:
			last = p
			last_change = now
		if settled_at < 0.0 and now - last_change >= STABLE:
			settled_at = last_change - started
		measuring = now >= measured_from
	print("HOVER the frames' pieces: %s (%d pieces)" % ["stopped coming %.1f s after the drone stopped" % settled_at if settled_at >= 0.0 else "still coming after %.0f s" % (SETTLE + hover), last])
	print("HOVER %d frames still, %d changed by more than %.3f, the most %.4f" % [frames, flickering, FLICKER, worst])
	# (A hover short of the depth asked for isn't the test asked for: the descent gave up at 3000 frames)
	var reached := reached_depth >= deep
	if not reached:
		print("HOVER the descent stopped at %d levels of the %d asked for" % [reached_depth, deep])
	print("HOVER PASS" if flickering <= ALLOWED and frames > 100 and reached else "HOVER FAIL")
	print("XR HOVER DONE")
	set_process(false)
	if Args.user().has("--quit-after"):
		get_tree().quit()
