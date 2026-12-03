extends Node
## A gamepad flying the drone (the panel's Fly With: A gamepad), on the screen and in the headset: its sticks, triggers
## and buttons by Godot's own names for them, each action on the control the panel's Gamepad bindings have for it
## (bindings.gd, app settings pad_<action>). A pad has six axes and the rest buttons, so the radio's way (an axis a
## control) leaves it short; this is the Quest controllers' way.
##
## The throttle is a switch: a tap of the forward button (the right bumper) starts it forward at a third, of the back
## button (the left bumper) backward (reverse thrust: 3D flight mode's); each trigger adds up to a third more; while
## it's on, a tap of either turns it off, and the next tap starts it that button's way.
## While the panel's open the pad is the panel's (Godot's own focus keys: the D-pad, A; the bumpers its tabs) and
## flies nothing, the throttle off.
##
## Also says what flies (Fly With) to fly.gd: a radio's axes only while a radio does (joypad_flies).

const Pads := preload("res://pads.gd")
const Bindings := preload("res://bindings.gd")
## The pad's controls by the names the panel's bindings use (inputs()), and the analog ones that add to the throttle
const CONTROLS := ["left_x", "left_y", "right_x", "right_y", "dpad_x", "dpad_y", "left_trigger", "right_trigger", "lb",
	"rb", "a", "b", "x", "y", "left_stick", "right_stick", "back"]
const ANALOG := ["left_trigger", "right_trigger"]
const BUTTONS := {"lb": JOY_BUTTON_LEFT_SHOULDER, "rb": JOY_BUTTON_RIGHT_SHOULDER, "a": JOY_BUTTON_A, "b": JOY_BUTTON_B,
	"x": JOY_BUTTON_X, "y": JOY_BUTTON_Y, "left_stick": JOY_BUTTON_LEFT_STICK, "right_stick": JOY_BUTTON_RIGHT_STICK,
	"back": JOY_BUTTON_BACK}

var main
var binds: RefCounted
## The throttle's switch: 0 off, 1 forward, -1 back
var direction := 0
## Whether the pad flew last frame (its effects are taken back when it stops)
var flying := false
## A test's controls in place of a pad's (tests/bindings_check.gd)
var test_inputs := {}


func start(owner_main) -> void:
	main = owner_main
	# After xr.gd's controls (-10: it clears the effects while the Quest controllers don't fly), before fly.gd reads them
	process_priority = -9
	binds = Bindings.new(main, "pad_", CONTROLS)


## The pad that flies: the first Godot knows as a gamepad (a radio connected too is a joystick it doesn't), else the
## first there is; -1 with none
func device() -> int:
	var pads := Pads.connected()
	for pad in pads:
		if Input.is_joy_known(pad):
			return pad
	return pads[0] if not pads.is_empty() else -1


## The pad's controls this frame: the sticks (up and right positive), the D-pad as two axes, the triggers (0 to 1), the
## buttons
func inputs(pad: int) -> Dictionary:
	var out := {
		"left_x": Input.get_joy_axis(pad, JOY_AXIS_LEFT_X), "left_y": -Input.get_joy_axis(pad, JOY_AXIS_LEFT_Y),
		"right_x": Input.get_joy_axis(pad, JOY_AXIS_RIGHT_X), "right_y": -Input.get_joy_axis(pad, JOY_AXIS_RIGHT_Y),
		"left_trigger": clampf(Input.get_joy_axis(pad, JOY_AXIS_TRIGGER_LEFT), 0.0, 1.0),
		"right_trigger": clampf(Input.get_joy_axis(pad, JOY_AXIS_TRIGGER_RIGHT), 0.0, 1.0),
		"dpad_x": float(Input.is_joy_button_pressed(pad, JOY_BUTTON_DPAD_RIGHT)) - float(Input.is_joy_button_pressed(pad, JOY_BUTTON_DPAD_LEFT)),
		"dpad_y": float(Input.is_joy_button_pressed(pad, JOY_BUTTON_DPAD_UP)) - float(Input.is_joy_button_pressed(pad, JOY_BUTTON_DPAD_DOWN)),
	}
	for id in BUTTONS:
		out[id] = Input.is_joy_button_pressed(pad, BUTTONS[id])
	return out


func _process(_delta: float) -> void:
	var mode := String(main.ui.app("fly_with"))
	main.camera.joypad_flies = mode == "joypad"
	var pad := device() if test_inputs.is_empty() else 0
	if mode != "gamepad" or pad < 0:
		if flying:
			flying = false
			direction = 0
			main.camera.extra = {}
			main.camera.shown_sticks = []
			main.ui.pad_state = {}
		return
	flying = true
	var now: Dictionary = inputs(pad) if test_inputs.is_empty() else test_inputs.duplicate()
	# The HUD's gimbals: the sticks as they are (the radio's axes: the right gimbal's x, y, the left's y, x)
	main.camera.shown_sticks = [now["right_x"], now["right_y"], now["left_y"], now["left_x"]]
	if main.ui.is_open:
		direction = 0
		main.camera.extra = {}
		now["throttle"] = 0.0
		main.ui.pad_state = now
		return
	# The throttle's switch, by its two buttons
	var forward: bool = binds.just_pressed("throttle_forward", now)
	var back: bool = binds.just_pressed("throttle_back", now)
	if forward or back:
		direction = 0 if direction != 0 else (1 if forward else -1)
	var more := 0.0
	for id in ANALOG:
		if id != binds.bound("brake"):
			more += float(now[id])
	var throttle: float = direction * (1.0 + more) / 3.0
	main.camera.extra = binds.effects(now, throttle, func(_id: String) -> bool: return false)
	binds.switches(now)
	# The panel's Gamepad table, live
	now["click"] = binds.clicked
	now["orbit"] = binds.orbiting
	now["throttle"] = throttle
	main.ui.pad_state = now
