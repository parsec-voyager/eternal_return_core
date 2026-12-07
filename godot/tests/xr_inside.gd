extends Node
## A dive from inside a surface map, for the headset's frame rate there (main.gd --map=<a surface map>
## --test=res://tests/xr_inside.gd [--span=<s>, default 40] [--no-cut: the frames drawn whole, as from outside: what
## their cut costs] --profile=<a test's own>; tools/quest_test.sh reads the frame rate from the headset's own log
## beside it). From under the surface each frame's piece is drawn up to its own ground and no further (frames.rs
## under_shader(); as a discard on each pixel it cost 2.3 ms of GPU a frame here), and the view is another one:
## the floor's far side, the frames' feet. The drone, let go, goes through the surface the way down (on through a
## thin part, a monkey's ear, to the next: HOPS times at most), then fly.gd's autopilot dives from there as it does
## from outside (tests/xr_loops.gd --dive). Prints whether it's under every 5 s, then XR INSIDE DONE (or FAIL if it
## never got in, or came out).

const Args := preload("res://args.gd")
const HOPS := 10

var main
var span := 40.0
var started := 0
var said := 0.0
var inside := false
var out := 0


func _ready() -> void:
	main = get_parent()
	process_priority = 1001
	for argument in Args.user():
		if argument.begins_with("--span="):
			span = float(argument.trim_prefix("--span="))
	enter.call_deferred()


func enter() -> void:
	for i in range(120):
		await get_tree().process_frame
	var map = main.map
	main.camera.drone = false
	var down: Vector3 = -map.up()
	# (let go to go through, selected again inside: the user's inside test, tests/surface_under_design.gd's way in)
	main.ui.change("control_settings", "auto_deselect", true)
	main.ui.change("control_settings", "select_nearest", false)
	# (down to the surface first: from a start many times a thin body's width over it, a hop of the height goes
	# through it and out the far side)
	for k in range(20):
		map.fly(-map.up() * 0.1 * map.height(), 1.0 / 72.0)
		await get_tree().process_frame
	down = -map.up()
	for hop in range(HOPS):
		main.ui.change("control_settings", "select_nearest", false)
		map.click_released()
		for i in range(2):
			await get_tree().process_frame
		map.fly(down * (1.3 if hop == 0 else 1.0) * map.height(), 1.0 / 72.0)
		for i in range(2):
			await get_tree().process_frame
		main.ui.change("control_settings", "select_nearest", true)
		for i in range(90):
			await get_tree().process_frame
		print("XR INSIDE hop %d: under %s, %s" % [hop, map.under(), String(map.stats()).substr(0, 40)])
		if map.under():
			break
	if not map.under():
		print("XR INSIDE FAIL: the drone isn't under the surface")
		return
	if Args.user().has("--no-cut"):
		map.set_frames_cut(false)
	print("XR INSIDE in: %s" % ("the frames whole (--no-cut)" if Args.user().has("--no-cut") else "the frames cut at their ground"))
	started = Time.get_ticks_msec()
	inside = true


func _process(_delta: float) -> void:
	if not inside:
		return
	# (fly.gd's autopilot dive instead of the controllers, kept so each frame: tests/xr_loops.gd's way)
	main.camera.drone = false
	main.camera.autopilot = span + 60.0
	main.camera.dive = 0.3
	var t := (Time.get_ticks_msec() - started) / 1000.0
	out += 0 if main.map.under() else 1
	if t - said >= 5.0:
		said = t
		print("XR INSIDE %.0f s: under %s, %s" % [t, main.map.under(), String(main.map.stats()).substr(0, 60)])
	if t > span:
		print("XR INSIDE %s: %d frames out of the surface" % ["DONE" if out < 20 else "FAIL", out])
		set_process(false)
