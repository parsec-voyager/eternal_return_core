extends Node
## A Mandelbrot floor's ways of drawing, timed on the same view (main.gd --map=<a .mandelbrot.json>
## --test=res://tests/mandelbrot_modes.gd --out=<folder> --at=<s>,<s>,... with --autopilot and the flight's own): at
## each time the drone is held where it is and the view drawn at every pixel without and with skip-ahead, then at half
## and at a fifth of the resolution, then at half through a wide lens from a camera aside of the view's (as a headset's
## pass is taken from between its eyes), then (a floor with them) in its other looks at half: the rainbow palette, its
## filaments white and gray, the filaments told by the distance estimate on either palette, the rainbow cycling, and
## the looks again at every pixel without skip-ahead (as plain, where the frame waits on the GPU: what each costs it).
## Each is timed over FRAMES frames with the display's sync off, its picture kept (modes_<s>_<mode>.png); a look's first
## frame (its shader made) is timed too. Printed ("MODES"): each mode's frame time, and on how many pixels skip-ahead's
## picture differs from the plain one's, the half resolution's from the full, the one from aside from the half, each
## look's from the earth's or the rainbow's, and the cycling rainbow's from itself CYCLE_WAIT later. Quits after the
## last time.

const Args := preload("res://args.gd")
## name, resolution, skip-ahead, the pass's lens (the tangents of its half angles; 0: the view's own), and the look:
## palette, filament glow, smooth filaments, color speed (palettes a second)
const MODES := [
	["plain", 1.0, false, 0.0, "earth", 1.0, false, 0.0],
	["skip", 1.0, true, 0.0, "earth", 1.0, false, 0.0],
	["half", 0.5, true, 0.0, "earth", 1.0, false, 0.0],
	["fifth", 0.2, true, 0.0, "earth", 1.0, false, 0.0],
	["aside", 0.5, true, 1.5, "earth", 1.0, false, 0.0],
	["rainbow", 0.5, true, 0.0, "rainbow", 1.0, false, 0.0],
	["rainbow_gray", 0.5, true, 0.0, "rainbow", 0.0, false, 0.0],
	["rainbow_smooth", 0.5, true, 0.0, "rainbow", 1.0, true, 0.0],
	["earth_smooth", 0.5, true, 0.0, "earth", 1.0, true, 0.0],
	["cycling", 0.5, true, 0.0, "rainbow", 1.0, false, 0.5],
	# (every pixel without skip-ahead, as plain, each right after the other: where the frame waits on the GPU, what
	# each look costs it)
	["earth_full", 1.0, false, 0.0, "earth", 1.0, false, 0.0],
	["rainbow_full", 1.0, false, 0.0, "rainbow", 1.0, false, 0.0],
	["earth_smooth_full", 1.0, false, 0.0, "earth", 1.0, true, 0.0],
	["rainbow_smooth_full", 1.0, false, 0.0, "rainbow", 1.0, true, 0.0],
]
## Each look against the mode it changes one thing of
const COMPARED := [["rainbow", "half"], ["rainbow_gray", "rainbow"], ["rainbow_smooth", "rainbow"], ["earth_smooth", "half"], ["earth_full", "plain"], ["rainbow_full", "earth_full"], ["earth_smooth_full", "earth_full"]]
## How far apart the cycling rainbow's two pictures are (seconds: a quarter of its palette at 0.5 a second)
const CYCLE_WAIT := 0.5
## How far aside of the view's camera the aside mode's is (camera heights, the camera's axes)
const ASIDE := Vector3(0.1, 0.03, 0.02)
const FRAMES := 30
## A reference under way may still land: frames waited before the first mode
const SETTLE := 40
## Channels further apart than this (of 255) differ
const SLACK := 8

var main: Node
var out := ""
var at: Array = []
var flown := 0.0
var busy := false


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--at="):
			at = Array(argument.trim_prefix("--at=").split(",")).map(func(x): return float(x))
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0


func _process(delta: float) -> void:
	if busy:
		return
	flown += delta
	var map = main.map
	if at.is_empty() or flown < at[0] or map == null or not map.has_method("set_frozen"):
		return
	busy = true
	var time: float = at.pop_front()
	map.set_frozen(true)
	# (nothing on the pictures that changes from one to the next)
	var shown := [main.readout.visible, main.hud.show_fps, main.hud.readouts_shown]
	main.show_text(false)
	main.hud.show_fps = false
	main.hud.readouts_shown = false
	for i in SETTLE:
		await get_tree().process_frame
	DirAccess.make_dir_recursive_absolute(out)
	var pictures := {}
	var looks: bool = map.has_method("set_palette")
	var look := ["earth", 1.0, false, 0.0]
	for mode in MODES:
		if mode[4] != "earth" or mode[6]:
			if not looks:
				continue
		map.set_resolution(mode[1], false)
		map.set_skip_ahead(mode[2])
		map.set_low_lens(mode[3], 0.9 * mode[3], ASIDE)
		var first := ""
		if looks:
			map.set_palette(mode[4])
			map.set_filaments(mode[5], mode[6])
			map.set_colors(0.03, mode[7])
			if mode.slice(4) != look:
				# A look's first frame: its shader made (if it's new) and drawn
				var began_first := Time.get_ticks_usec()
				await RenderingServer.frame_post_draw
				first = ", its first frame %.1f ms" % ((Time.get_ticks_usec() - began_first) / 1000.0)
				look = mode.slice(4)
		for i in 5:
			await RenderingServer.frame_post_draw
		var began := Time.get_ticks_usec()
		for i in FRAMES:
			await RenderingServer.frame_post_draw
		var ms := (Time.get_ticks_usec() - began) / (1000.0 * FRAMES)
		var image := get_viewport().get_texture().get_image()
		image.save_png("%s/modes_%03d_%s.png" % [out, int(time), mode[0]])
		pictures[mode[0]] = image
		print("MODES at %.0f s, %s: %.2f ms a frame (%.0f fps)%s: %s" % [time, mode[0], ms, 1000.0 / ms, first, map.stats()])
		if mode[7] > 0.0:
			# The palette moves: the same view CYCLE_WAIT later
			var began_wait := Time.get_ticks_usec()
			while Time.get_ticks_usec() - began_wait < CYCLE_WAIT * 1e6:
				await RenderingServer.frame_post_draw
			var later := get_viewport().get_texture().get_image()
			later.save_png("%s/modes_%03d_%s_later.png" % [out, int(time), mode[0]])
			print("MODES at %.0f s: the cycling rainbow differs from itself %.1f s later on %.2f%% of the pixels" % [time, CYCLE_WAIT, differing(image, later)])
	print("MODES at %.0f s: skip-ahead differs from plain on %.3f%% of the pixels, half resolution from full on %.2f%%, from aside from half on %.2f%%" % [time, differing(pictures["plain"], pictures["skip"]), differing(pictures["skip"], pictures["half"]), differing(pictures["half"], pictures["aside"])])
	for pair in COMPARED:
		if pictures.has(pair[0]) and pictures.has(pair[1]):
			print("MODES at %.0f s: %s differs from %s on %.2f%% of the pixels" % [time, pair[0], pair[1], differing(pictures[pair[0]], pictures[pair[1]])])
	if looks:
		map.set_palette("earth")
		map.set_filaments(1.0, false)
		map.set_colors(0.03, 0.0)
		print("MODES at %.0f s, references: %s" % [time, map.reference_state()])
	if at.is_empty():
		get_tree().quit()
		return
	main.show_text(shown[0])
	main.hud.show_fps = shown[1]
	main.hud.readouts_shown = shown[2]
	map.set_low_lens(0.0, 0.0, Vector3.ZERO)
	map.set_resolution(1.0, false)
	map.set_frozen(false)
	busy = false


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
