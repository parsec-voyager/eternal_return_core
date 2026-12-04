extends Node
## A gamepad flying the drone (the panel's Fly With: A gamepad), on the screen and in the headset: its sticks, triggers
## and buttons by Godot's own names for them, each action on the control the panel's Gamepad bindings have for it
## (bindings.gd, app settings pad_<action>). A pad has six axes and the rest buttons, so the radio's way (an axis a
## control) leaves it short; this is the Quest controllers' way.
##
## The throttle is a switch: a tap of the forward button (the right bumper) starts it forward at a third, of the back
## button (the left bumper) backward (reverse thrust: 3D flight mode's); each trigger adds up to a third more; while
## it's on, a tap of either turns it off, and the next tap starts it that button's way.
## Its Panel button (Menu / Start unless bound otherwise) opens and shuts the panel. While the panel's open the pad
## works it and flies nothing (the drone coasts): the d-pad or the left stick up and down between the settings, left
## and right to change one, A to press or switch it, B to shut the panel, the bumpers to the tab before or after
## (ui.gd's nav(); its table still shows each control live).
##
## A radio (Fly With: A radio) works the panel too: its stick command opens and shuts it (the panel's Radio Panel:
## both sticks held down and inward, as the HUD's gimbals show them, for RADIO_HOLD s), and while it's open either
## stick moves through it as a pad's d-pad does (radio_panel()); the sticks fly nothing meanwhile (fly.gd's
## radio_rests).
## A press is taken from its event as well as the button's state each frame: a tap shorter than a frame still counts.
##
## Also says what flies (Fly With) to fly.gd: a radio's axes only while a radio does (joypad_flies).

const Pads := preload("res://pads.gd")
const Bindings := preload("res://bindings.gd")
## The pad's controls by the names the panel's bindings use (inputs()), and the analog ones that add to the throttle
const CONTROLS := ["left_x", "left_y", "right_x", "right_y", "dpad_x", "dpad_y", "left_trigger", "right_trigger", "lb",
	"rb", "a", "b", "x", "y", "left_stick", "right_stick", "back", "menu"]
const ANALOG := ["left_trigger", "right_trigger"]
const BUTTONS := {"lb": JOY_BUTTON_LEFT_SHOULDER, "rb": JOY_BUTTON_RIGHT_SHOULDER, "a": JOY_BUTTON_A, "b": JOY_BUTTON_B,
	"x": JOY_BUTTON_X, "y": JOY_BUTTON_Y, "left_stick": JOY_BUTTON_LEFT_STICK, "right_stick": JOY_BUTTON_RIGHT_STICK,
	"back": JOY_BUTTON_BACK, "menu": JOY_BUTTON_START}
## A radio's stick command: how far each stick is pushed, and for how long (s)
const RADIO_PUSH := 0.85
const RADIO_HOLD := 0.7
## The share of a radio stick's travel round its middle that doesn't move the panel
const RADIO_DEAD := 0.1

var main
var binds: RefCounted
## The throttle's switch: 0 off, 1 forward, -1 back
var direction := 0
## The flight it's for (main.loads)
var flight := -1
## Whether the pad flew last frame (its effects are taken back when it stops)
var flying := false
## A test's controls in place of a pad's (tests/bindings_check.gd)
var test_inputs := {}
## The buttons pressed since the last frame (by their events)
var tapped := {}
## The panel's buttons as they were last frame (A, B, the bumpers), while the pad works the panel
var panel_was := {}
## How long a radio's stick command has been held, and whether it has done its work (until the sticks let go)
var radio_held := 0.0
var radio_done := false
## Each radio stick axis ([right x, right y, left y, left x]) once it has been at its middle since the panel opened
var radio_armed := [false, false, false, false]
## A test's radio sticks in place of a radio's ([right x, right y, left y, left x], as the HUD's gimbals)
var test_sticks := []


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


func _input(event: InputEvent) -> void:
	if event is InputEventJoypadButton and event.pressed and event.device == device():
		tapped[event.button_index] = true


## Whether a button is down, or went down since the last frame
func down(pad: int, button: JoyButton) -> bool:
	return Input.is_joy_button_pressed(pad, button) or tapped.has(button)


## The pad's controls this frame: the sticks (up and right positive), the D-pad as two axes, the triggers (0 to 1), the
## buttons
func inputs(pad: int) -> Dictionary:
	var out := {
		"left_x": Input.get_joy_axis(pad, JOY_AXIS_LEFT_X), "left_y": -Input.get_joy_axis(pad, JOY_AXIS_LEFT_Y),
		"right_x": Input.get_joy_axis(pad, JOY_AXIS_RIGHT_X), "right_y": -Input.get_joy_axis(pad, JOY_AXIS_RIGHT_Y),
		"left_trigger": clampf(Input.get_joy_axis(pad, JOY_AXIS_TRIGGER_LEFT), 0.0, 1.0),
		"right_trigger": clampf(Input.get_joy_axis(pad, JOY_AXIS_TRIGGER_RIGHT), 0.0, 1.0),
		"dpad_x": float(down(pad, JOY_BUTTON_DPAD_RIGHT)) - float(down(pad, JOY_BUTTON_DPAD_LEFT)),
		"dpad_y": float(down(pad, JOY_BUTTON_DPAD_UP)) - float(down(pad, JOY_BUTTON_DPAD_DOWN)),
	}
	for id in BUTTONS:
		out[id] = down(pad, BUTTONS[id])
	tapped.clear()
	return out


## A radio's four sticks as the HUD's gimbals show them ([right x, right y, left y, left x]: each -1 to 1, right and
## up positive), by the axes the flight has for roll, pitch, throttle and yaw; empty with no radio or no flight
func radio_sticks() -> Array:
	if not test_sticks.is_empty():
		return test_sticks
	var pads := Pads.connected()
	if pads.is_empty() or main.map == null or not main.map.has_method("stick_axis"):
		return []
	var out := []
	for stick in ["roll", "pitch", "throttle", "yaw"]:
		var a: int = main.map.stick_axis(stick)
		var raw: float = main.camera.axis(pads[0], a) if a >= 0 else NAN
		out.append(0.0 if is_nan(raw) else clampf(raw, -1.0, 1.0))
	return out


## A radio and the panel: its stick command opens and shuts it, and while it's open either stick works it (up and
## down between the settings, left and right to change one), from RADIO_DEAD of its travel. A stick's way counts only
## once it has been at its middle since the panel opened or the command was held: the sticks let go of the command
## don't work the panel, and a throttle that rests at the bottom of its travel doesn't run through it. With both
## sticks pushed at once nothing moves (the command's way in)
func radio_panel(delta: float) -> void:
	var sticks := radio_sticks()
	var by_sticks: bool = main.ui.app("radio_panel") == "sticks"
	main.camera.radio_rests = main.ui.is_open and by_sticks and not sticks.is_empty()
	if sticks.is_empty() or not by_sticks:
		radio_held = 0.0
		return
	# Both sticks down and inward: the left one down and right, the right one down and left
	var command: bool = sticks[2] <= -RADIO_PUSH and sticks[3] >= RADIO_PUSH and sticks[1] <= -RADIO_PUSH and sticks[0] <= -RADIO_PUSH
	if command:
		radio_held += delta
		if radio_held >= RADIO_HOLD and not radio_done:
			radio_done = true
			main.toggle_panel()
	else:
		radio_held = 0.0
		radio_done = false
	if command or radio_done or not main.ui.is_open:
		radio_armed = [false, false, false, false]
		return
	for k in range(4):
		if absf(sticks[k]) <= RADIO_DEAD:
			radio_armed[k] = true
	var of := func(k: int) -> float: return sticks[k] if radio_armed[k] else 0.0
	var right := Vector2(of.call(0), of.call(1))
	var left := Vector2(of.call(3), of.call(2))
	var right_out: bool = maxf(absf(right.x), absf(right.y)) > RADIO_DEAD
	var left_out: bool = maxf(absf(left.x), absf(left.y)) > RADIO_DEAD
	var push := Vector2.ZERO if right_out and left_out else (right if right_out else left)
	main.ui.nav_sticks(push.x, push.y, delta, RADIO_DEAD)


func _process(delta: float) -> void:
	var mode := String(main.ui.app("fly_with"))
	main.camera.joypad_flies = mode == "joypad"
	if mode == "joypad":
		radio_panel(delta)
	else:
		main.camera.radio_rests = false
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
	# Its Panel button opens and shuts the panel; while it's open the pad works it and flies nothing
	if binds.just_pressed("panel", now):
		main.toggle_panel()
	if main.ui.is_open:
		var x: float = now["dpad_x"] if absf(now["dpad_x"]) > 0.5 else now["left_x"]
		var y: float = now["dpad_y"] if absf(now["dpad_y"]) > 0.5 else now["left_y"]
		main.ui.nav_sticks(x, y, delta, maxf(0.25, float(main.ui.app("pad_deadzone")) / 100.0) if absf(now["dpad_x"]) + absf(now["dpad_y"]) < 0.5 else 0.5)
		for pair in [["a", "press"], ["lb", "tab_prev"], ["rb", "tab_next"], ["b", "shut"]]:
			var held: bool = now[pair[0]]
			if held and not panel_was.get(pair[0], false):
				if pair[1] == "shut":
					main.toggle_panel()
				else:
					main.ui.nav(pair[1])
			panel_was[pair[0]] = held
		binds.rest(now)
		main.camera.extra = {}
		now["click"] = binds.clicked
		now["orbit"] = binds.orbiting
		now["throttle"] = 0.0
		main.ui.pad_state = now
		return
	for id in ["a", "b", "lb", "rb"]:
		panel_was[id] = now[id]
	# The throttle's switch, by its two buttons (off in a new flight)
	if flight != main.loads:
		flight = main.loads
		direction = 0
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
