extends RefCounted
## The controllers that can fly the drone: Godot's joypads without the headset's own. Android lists each Quest Touch
## controller as a gamepad too (Meta's vendor 0x2833, its name only "Device 0x" and 16 hex digits, its axes never
## moving): the first joypad there, where a radio or gamepad should be. xr.gd reads the Touch controllers by OpenXR.


## The joypads connected, the first the one that flies
static func connected() -> Array[int]:
	var pads: Array[int] = []
	for pad in Input.get_connected_joypads():
		var name := Input.get_joy_name(pad)
		if not (name.length() == 25 and name.begins_with("Device 0x") and name.substr(9).is_valid_hex_number()):
			pads.append(pad)
	return pads
