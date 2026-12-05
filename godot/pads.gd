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


## A gamepad's two sticks as the HUD's gimbals show them ([right x, right y, left y, left x], each -1 to 1, right and up
## positive), by Godot's layout of it (which stick is which, whatever order the pad sends its axes in), as the add-on's
## HUD reads a gamepad by SDL's layout. A radio has no such layout: its gimbals are its first four axes (hud.gd,
## gamepad.gd's radio_sticks()). Taken so, a gamepad's sticks came out on the wrong gimbals, the right one's on its
## side: its axes go left x, left y, right x, right y, down positive, where a radio's go right x, right y, left y,
## left x.
static func gimbals(pad: int) -> Array:
	return [Input.get_joy_axis(pad, JOY_AXIS_RIGHT_X), -Input.get_joy_axis(pad, JOY_AXIS_RIGHT_Y),
		-Input.get_joy_axis(pad, JOY_AXIS_LEFT_Y), Input.get_joy_axis(pad, JOY_AXIS_LEFT_X)]


## Each joypad's axes' least and most as Android lists them, by Godot's axis index (pad -> [name, [[least, most],
## ...]]); empty off Android
static var ranges := {}


## A joypad's axis as a radio's channel: -1 to 1 over its whole travel. The desktop gives every axis of a plain
## joystick so; Android gives its throttle, gas and brake axes as 0 to 1 (a radio's seventh channel is one: a control
## on it never read below its rest, so Lens Clip only went one way), and those are stretched here. Only a joystick
## Godot has no gamepad layout for: a gamepad's triggers are 0 to 1 on both, at rest at 0.
static func position(pad: int, a: int) -> float:
	var value := Input.get_joy_axis(pad, a)
	if OS.get_name() != "Android" or Input.is_joy_known(pad):
		return value
	var name := Input.get_joy_name(pad)
	if not ranges.has(pad) or ranges[pad][0] != name:
		ranges[pad] = [name, android_ranges(name)]
		# (what the device said of it kept in the app's data, user://controllers.txt: a radio takes the headset's
		# only socket, so nothing can be read from it over the cable while it flies)
		var report := FileAccess.open("user://controllers.txt", FileAccess.READ_WRITE if FileAccess.file_exists("user://controllers.txt") else FileAccess.WRITE)
		if report != null:
			report.seek_end()
			report.store_line("%s: %s: axes' least and most %s" % [Time.get_datetime_string_from_system(), name, ranges[pad][1]])
	var of: Array = ranges[pad][1]
	if a < of.size() and of[a][0] >= 0.0 and of[a][1] > of[a][0]:
		return 2.0 * (value - of[a][0]) / (of[a][1] - of[a][0]) - 1.0
	return value


## The least and most of each axis of the Android input device of that name, in Godot's order of its axes (Godot's
## Android input: a joystick's or gamepad's axes but the hat's, each once, sorted by Android's axis code)
static func android_ranges(name: String) -> Array:
	const JOYSTICK := 0x01000010
	const GAMEPAD := 0x00000401
	const HAT_X := 15
	const HAT_Y := 16
	var devices = JavaClassWrapper.wrap("android.view.InputDevice")
	if devices == null:
		return []
	for id in devices.getDeviceIds():
		var device = devices.getDevice(id)
		if device == null or device.getName() != name:
			continue
		var by_code := {}
		var listed = device.getMotionRanges()
		for k in range(listed.size()):
			var r = listed.get(k)
			var code: int = r.getAxis()
			if (r.isFromSource(JOYSTICK) or r.isFromSource(GAMEPAD)) and code != HAT_X and code != HAT_Y and not by_code.has(code):
				by_code[code] = [float(r.getMin()), float(r.getMax())]
		var codes := by_code.keys()
		codes.sort()
		return codes.map(func(code: int) -> Array: return by_code[code])
	return []

