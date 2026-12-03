extends Node
## The panel's Fly With in the headset (main.gd --test=res://tests/xr_input_mode.gd via user://launch_args, with
## --profile=user://test_profile.json: the user's own settings untouched): the panel opened on its Controller tab with
## the Quest controllers flying (XR SHOT input_quest), then a radio or gamepad (XR SHOT input_joypad: its sections in
## place of the Quest's), and back. Each second meanwhile, the joypads the headset sees ("XR INPUT pad"): each one's
## name, Godot's device number and its axes now; and whether fly.gd reads them (joypad_flies). Then XR INPUT DONE.

var main
var running := true


func _ready() -> void:
	main = get_parent()
	run.call_deferred()
	watch_pads.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func watch_pads() -> void:
	while running:
		var pads := Input.get_connected_joypads()
		if pads.is_empty():
			print("XR INPUT pad: none (fly.gd reads one: %s)" % main.camera.joypad_flies)
		for pad in pads:
			var axes := []
			for a in range(10):
				axes.append("%.2f" % Input.get_joy_axis(pad, a))
			print("XR INPUT pad %d: %s (%s), axes %s, fly.gd reads it: %s" % [pad, Input.get_joy_name(pad), Input.get_joy_guid(pad), " ".join(axes), main.camera.joypad_flies])
		await wait(1.0)


func run() -> void:
	await wait(4.0)
	main.xr.set_panel(true)
	main.ui.change("app", "quest_input", "quest")
	await wait(2.0)
	print("XR SHOT input_quest")
	await wait(3.0)
	main.ui.change("app", "quest_input", "joypad")
	await wait(2.0)
	print("XR SHOT input_joypad")
	await wait(3.0)
	main.ui.change("app", "quest_input", "quest")
	main.xr.set_panel(false)
	await wait(1.0)
	running = false
	print("XR INPUT DONE")
