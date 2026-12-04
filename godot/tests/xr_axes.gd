extends Node
## A controller's axes as the device gives them (main.gd --test=res://tests/xr_axes.gd, in the headset through
## tools/quest_test.sh; on the screen too): each connected joypad's name and what Godot knows of it, on Android each
## of its axes as Android lists it (its code, its least and most: a joystick's throttle, gas and brake run 0 to 1 over
## their whole travel there, where every other axis runs -1 to 1), then its eight axes' positions every second for
## SPAN s (--span=<s>), as a channel (pads.gd's position(): a 0 to 1 axis stretched) and as given. Prints "XR AXES DONE".

const Args := preload("res://args.gd")
const Pads := preload("res://pads.gd")

var span := 6.0
var flown := 0.0
var said := -1


func _ready() -> void:
	for argument in Args.user():
		if argument.begins_with("--span="):
			span = float(argument.trim_prefix("--span="))
	for pad in Input.get_connected_joypads():
		print("XR AXES pad %d: %s | %s | known %s | ranges %s" % [pad, Input.get_joy_name(pad), Input.get_joy_info(pad), Input.is_joy_known(pad),
			Pads.android_ranges(Input.get_joy_name(pad)) if OS.get_name() == "Android" else []])
	if OS.get_name() == "Android":
		var devices = JavaClassWrapper.wrap("android.view.InputDevice")
		for id in devices.getDeviceIds():
			var device = devices.getDevice(id)
			if device == null:
				continue
			var ranges = device.getMotionRanges()
			var lines := []
			for k in range(ranges.size()):
				var r = ranges.get(k)
				lines.append("axis %d source 0x%x %s..%s" % [r.getAxis(), r.getSource(), r.getMin(), r.getMax()])
			print("XR AXES android %d: %s (sources 0x%x): %s" % [id, device.getName(), device.getSources(), ", ".join(lines)])


func _process(delta: float) -> void:
	flown += delta
	if int(flown) != said:
		said = int(flown)
		for pad in Pads.connected():
			var values := []
			for a in range(8):
				values.append("%.2f (%.2f)" % [Pads.position(pad, a), Input.get_joy_axis(pad, a)])
			print("XR AXES t %d pad %d (%s), each axis as a channel (as given): %s" % [said, pad, Input.get_joy_name(pad), " ".join(values)])
	if flown >= span:
		print("XR AXES DONE")
		set_process(false)
