extends Node
## The panel's Fly With in the headset (main.gd --test=res://tests/xr_input_mode.gd via user://launch_args, with
## --profile=user://test_profile.json: the user's own settings untouched): the panel opened on its Controller tab with
## the Quest controllers flying (XR SHOT input_quest), then a radio (XR SHOT input_joypad: its sections in place of
## the Quest's), a gamepad (XR SHOT input_gamepad: its table), and back. Each second meanwhile, the joypads the headset sees ("XR INPUT pad"): each one's
## name, Godot's device number and its axes now; and whether fly.gd reads them (joypad_flies). With --watch=<s>, it
## then stays with the radio or gamepad flying that long (the user moves its sticks one at a time) and prints each
## axis's range and the order the axes first moved in (which stick is which axis there). Then XR INPUT DONE.

const Pads := preload("res://pads.gd")

const Args := preload("res://args.gd")
const AXES := 12
## An axis has moved once it's this far from where it was first seen
const MOVED := 0.4

var main
var running := true
## Each joypad's axes: where first seen, lowest, highest; and the axes in the order they first moved
var first := {}
var low := {}
var high := {}
var order := {}


func _ready() -> void:
	main = get_parent()
	run.call_deferred()
	watch_pads.call_deferred()


func _process(_delta: float) -> void:
	for pad in Pads.connected():
		if not first.has(pad):
			first[pad] = []
			low[pad] = []
			high[pad] = []
			order[pad] = []
			for a in range(AXES):
				var x := Input.get_joy_axis(pad, a)
				first[pad].append(x)
				low[pad].append(x)
				high[pad].append(x)
		for a in range(AXES):
			var x := Input.get_joy_axis(pad, a)
			low[pad][a] = minf(low[pad][a], x)
			high[pad][a] = maxf(high[pad][a], x)
			if absf(x - first[pad][a]) > MOVED and not order[pad].has(a):
				order[pad].append(a)
				print("XR INPUT pad %d: axis %d moved (number %d to move), now %.2f" % [pad, a, order[pad].size(), x])


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func watch_pads() -> void:
	while running:
		var pads := Input.get_connected_joypads()
		print("XR INPUT joypads that can fly: %s of Godot's %s" % [Pads.connected(), pads])
		if pads.is_empty():
			print("XR INPUT pad: none (fly.gd reads one: %s)" % main.camera.joypad_flies)
		for pad in pads:
			var axes := []
			for a in range(AXES):
				axes.append("%.2f" % Input.get_joy_axis(pad, a))
			print("XR INPUT pad %d: %s (%s), axes %s, fly.gd reads it: %s" % [pad, Input.get_joy_name(pad), Input.get_joy_guid(pad), " ".join(axes), main.camera.joypad_flies])
		await wait(1.0)


func run() -> void:
	await wait(4.0)
	main.xr.set_panel(true)
	main.ui.change("app", "fly_with", "quest")
	await wait(2.0)
	print("XR SHOT input_quest")
	await wait(3.0)
	main.ui.change("app", "fly_with", "joypad")
	await wait(2.0)
	print("XR SHOT input_joypad")
	await wait(3.0)
	main.ui.change("app", "fly_with", "gamepad")
	await wait(2.0)
	print("XR INPUT the gamepad that flies: %d, its controls now %s" % [main.gamepad.device(), main.ui.pad_state])
	print("XR SHOT input_gamepad")
	await wait(4.0)
	main.ui.change("app", "fly_with", "joypad")
	main.xr.set_panel(false)
	for argument in Args.user():
		if argument.begins_with("--watch="):
			print("XR INPUT watching the sticks for %s s (a radio or gamepad flying)" % argument.trim_prefix("--watch="))
			await wait(float(argument.trim_prefix("--watch=")))
	for pad in order:
		var ranges := []
		for a in range(AXES):
			if high[pad][a] - low[pad][a] > 0.05:
				ranges.append("%d: %.2f..%.2f" % [a, low[pad][a], high[pad][a]])
		print("XR INPUT pad %d (%s): axes in the order they first moved %s; ranges %s" % [pad, Input.get_joy_name(pad), order[pad], ", ".join(ranges)])
	main.ui.change("app", "fly_with", "quest")
	await wait(1.0)
	running = false
	print("XR INPUT DONE")
