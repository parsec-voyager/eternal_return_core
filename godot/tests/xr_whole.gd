extends Node
## The frames' coarsest levels kept whole, for the headset's frame rate (main.gd --map=<a cells map with frames>
## --test=res://tests/xr_whole.gd --whole=<n> --profile=<a test's own>, via tools/quest_test.sh): only the coarsest
## level stands all over the body, the next ones round the point under the drone, so from a map's start most of it
## has none of them (the user's, 7 December 2026: "many frames that are immediately visably missing"). The map's
## set_frames_whole(n) keeps the first n whole. HOLD s at the start, where all of the body is in view ("XR WHOLE
## start", its pieces counted, "XR SHOT whole_<n>" for the picture), then fly.gd's autopilot dives DIVE s ("XR WHOLE
## dive"), then XR WHOLE DONE: the headset's own log gives the frame rate of each part.

const Args := preload("res://args.gd")
const HOLD := 14.0
const DIVE := 30.0

var main
var whole := 1
var diving := false


func _ready() -> void:
	main = get_parent()
	process_priority = 1001
	for argument in Args.user():
		if argument.begins_with("--whole="):
			whole = int(argument.trim_prefix("--whole="))
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func pieces() -> String:
	var drawn = JSON.parse_string(main.map.frames_drawn())
	if not (drawn is Dictionary):
		return "no frames"
	var lines := []
	for level in drawn["shown"]:
		lines.append("L%d %d%s" % [level["level"], level["posts"] + level["beams"], " whole" if level["radius"] == null else ""])
	return "%d pieces (%s)" % [drawn["pieces"], ", ".join(lines)]


func run() -> void:
	# (the headset's log is followed from a few seconds in)
	await wait(9.0)
	main.ui.change("app", "whole_levels", whole)
	await wait(4.0)
	print("XR WHOLE start: %d whole, %s" % [whole, pieces()])
	await wait(HOLD / 2.0)
	print("XR SHOT whole_%d" % whole)
	await wait(HOLD / 2.0)
	print("XR WHOLE dive: %s" % pieces())
	diving = true
	await wait(DIVE)
	diving = false
	print("XR WHOLE DONE: %s" % pieces())


func _process(_delta: float) -> void:
	if diving:
		main.camera.drone = false
		main.camera.autopilot = 1e6
		main.camera.dive = 0.3
