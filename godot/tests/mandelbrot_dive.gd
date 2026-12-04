extends Node
## A Mandelbrot floor's dive, timed and pictured (main.gd --map=<a .mandelbrot.json> --test=res://tests/mandelbrot_dive.gd
## --out=<folder> --length=<s> with --autopilot (longer), --dive and --over: the flight's own), the display's sync off.
## Every frame its time and the frame's process time (every node's: the map's tick, its reference's search and orbits)
## are kept. Printed every second ("DIVE"): the zoom, the frame rate, the worst frame and process time of that second,
## and the map's stats (its references counted). --pictures=<zoom>,...: the view kept (dive_<zoom>.png) as the zoom
## (log10) passes each. --handovers=<zoom>,...: past each, once the reference has to go (the floor's reference_state()),
## the drone held and the view drawn at a fixed resolution until the next reference is taken, the last picture of the
## old and the first of the new kept (handover_<zoom>_old.png, _new.png) and compared, and two of the new ("DIVE
## hand-over": the share of pixels that changed, and the same between two frames of one reference); frames held, and
## those a picture stalls, are left out of the timings. After --length seconds a summary ("DIVE SUMMARY": the frames'
## and the map's worst, and with a floor that has them, its references' counts and worst times, "DIVE REFERENCES") and
## quits.

const Args := preload("res://args.gd")
## Channels further apart than this (of 255) differ
const SLACK := 8
## Frames a hand-over is waited for (the search and the next orbit) before giving up
const HANDOVER_WAIT := 600

var main: Node
var out := ""
var length := 40.0
var pictures: Array = []
var handovers: Array = []
var flown := 0.0
var busy := false
## Frames left out of the timings from now (a picture's stall, read a frame late)
var skip := 0
var second_frames := 0
var second_worst := 0.0
var second_process := 0.0
var second_began := 0.0
var frames := 0
var timed := 0.0
var slow := 0
var worst_frame := 0.0
var worst_process := 0.0
var worst_at := ""


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--length="):
			length = float(argument.trim_prefix("--length="))
		elif argument.begins_with("--pictures="):
			pictures = Array(argument.trim_prefix("--pictures=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--handovers="):
			handovers = Array(argument.trim_prefix("--handovers=").split(",")).map(func(x): return float(x))
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	DirAccess.make_dir_recursive_absolute(out)


func _process(delta: float) -> void:
	var map = main.map
	if map == null or busy:
		return
	if flown == 0.0:
		# (nothing on the pictures that changes from one to the next)
		main.show_text(false)
		main.hud.show_fps = false
		main.hud.readouts_shown = false
	flown += delta
	# The process time read now is the last frame's
	var process := 1000.0 * Performance.get_monitor(Performance.TIME_PROCESS)
	if skip > 0:
		skip -= 1
	elif flown > 1.0:
		var ms := 1000.0 * delta
		frames += 1
		timed += delta
		second_frames += 1
		second_worst = maxf(second_worst, ms)
		second_process = maxf(second_process, process)
		if ms > 1000.0 / 60.0:
			slow += 1
		worst_frame = maxf(worst_frame, ms)
		if process > worst_process:
			worst_process = process
			worst_at = "%.1f s, zoom 1e%.1f" % [flown, map.zoom()]
	if flown - second_began >= 1.0:
		print("DIVE t %.0f s, zoom 1e%.1f: %.1f fps, worst frame %.1f ms, worst process %.2f ms | %s" % [flown, map.zoom(), second_frames / (flown - second_began), second_worst, second_process, map.stats()])
		second_began = flown
		second_frames = 0
		second_worst = 0.0
		second_process = 0.0
	if not pictures.is_empty() and map.zoom() >= pictures[0]:
		# (the frame last drawn)
		var zoom: float = pictures.pop_front()
		get_viewport().get_texture().get_image().save_png("%s/dive_%02d.png" % [out, int(zoom)])
		skip = 10
	if not handovers.is_empty() and map.zoom() >= handovers[0] and map.has_method("reference_state") and map.reference_state()["job_needed"]:
		busy = true
		await handover(handovers.pop_front())
		skip = 10
		busy = false
	if flown >= length:
		var fps := frames / timed if timed > 0.0 else 0.0
		print("DIVE SUMMARY: %d frames timed, %.1f fps, %d over 1/60 s (%.1f%%), worst frame %.1f ms, worst process %.2f ms (at %s) | %s" % [frames, fps, slow, 100.0 * slow / maxf(frames, 1), worst_frame, worst_process, worst_at, map.stats()])
		if map.has_method("reference_state"):
			print("DIVE REFERENCES: %s" % map.reference_state())
		get_tree().quit()


## The drone and its references held, and the view drawn at a fixed resolution, the old reference's picture kept; then
## the references let go until the one that has to go gives way: the old's picture and the new's first compared, and the
## new's first with a later one of its own
func handover(zoom: float) -> void:
	var map = main.map
	map.set_frozen(true)
	map.set_references_held(true)
	map.set_resolution(0.5, false)
	for i in 4:
		await RenderingServer.frame_post_draw
	var drawn: int = map.reference_state()["drawn"]
	var before := get_viewport().get_texture().get_image()
	var after: Image = null
	map.set_references_held(false)
	for i in HANDOVER_WAIT:
		await RenderingServer.frame_post_draw
		# (the first frame drawn by the new reference: a few after the engine took it, its drawing made a piece a frame)
		if map.reference_state()["drawn"] != drawn:
			after = get_viewport().get_texture().get_image()
			break
	if after != null:
		for i in 3:
			await RenderingServer.frame_post_draw
		var later := get_viewport().get_texture().get_image()
		before.save_png("%s/handover_%02d_old.png" % [out, int(zoom)])
		after.save_png("%s/handover_%02d_new.png" % [out, int(zoom)])
		print("DIVE hand-over at zoom 1e%.1f: %.3f%% of the pixels changed (two frames of the new reference: %.3f%%) | %s" % [map.zoom(), differing(before, after), differing(after, later), map.stats()])
	else:
		print("DIVE hand-over at zoom 1e%.1f: none within %d frames | %s" % [map.zoom(), HANDOVER_WAIT, map.stats()])
	map.set_resolution(0.5, true)
	map.set_frozen(false)


## The share of the pixels (percent) with a channel further apart than SLACK
func differing(a: Image, b: Image) -> float:
	a = a.duplicate()
	b = b.duplicate()
	a.convert(Image.FORMAT_RGB8)
	b.convert(Image.FORMAT_RGB8)
	var first := a.get_data()
	var second := b.get_data()
	if first.size() != second.size() or first.is_empty():
		return 100.0
	var count := 0
	for i in range(0, first.size(), 3):
		if absi(first[i] - second[i]) > SLACK or absi(first[i + 1] - second[i + 1]) > SLACK or absi(first[i + 2] - second[i + 2]) > SLACK:
			count += 1
	return 300.0 * count / first.size()
