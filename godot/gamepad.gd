extends Node
## A gamepad flying the drone (the panel's Fly With: A gamepad), on the screen and in the headset: its sticks, triggers
## and buttons by Godot's own names for them, each action on the control the panel's Gamepad bindings have for it
## (bindings.gd, app settings pad_<action>). A pad has six axes and the rest buttons, so the radio's way (an axis a
## control) leaves it short; this is the Quest controllers' way.
##
## The throttle is a switch: a tap of the forward button (the right bumper) starts it forward at a third, of the back
## button (the left bumper) backward (reverse thrust: 3D flight mode's); each trigger adds up to a third more; while
## it's on, a tap of either turns it off, and the next tap starts it that button's way. Thirds of the full thrust
## (THRUST_FULL, 100 newtons: 33, 67 and 100), whatever the map's Maximum Thrust, which the panel hides while a
## gamepad flies.
## Its Panel button (Menu / Start unless bound otherwise) opens and shuts the panel. While the panel's open the pad
## works it, and the flight goes on with the pad's controls as they were when it opened (a throttle left on stays
## on): the d-pad or the left stick to the nearest thing up, down, left or
## right (left and right change nothing: to the thing beside it, a map's card, else to the tab before or after), A to
## press or switch it (a choice: its list opens, up and
## down move through it, A takes one; a number: its pad opens to type it), B back out of a list or the pad, else to
## shut the panel, the bumpers to the tab before or after (ui.gd's nav(); its table still shows each control live).
##
## A radio (Fly With: A radio) works the panel too: a switch or button of its own opens and shuts it (the panel's
## Radio Panel and its Assign: a radio sends its first eight channels as axes and the rest as buttons), or its stick
## command (both sticks held down and inward, as the HUD's gimbals show them, for RADIO_HOLD s), and while it's open either
## stick moves through it and its click presses (radio_panel()); the flight goes on meanwhile with the radio's
## controls as they were when the panel opened (fly.gd's radio_rests, kept_axes).
## A press is taken from its event as well as the button's state each frame: a tap shorter than a frame still counts.
##
## Also says what flies (Fly With) to fly.gd: a radio's axes only while a radio does (joypad_flies).

const Pads := preload("res://pads.gd")
const Bindings := preload("res://bindings.gd")
## The pad's controls by the names the panel's bindings use (inputs()), and the analog ones that add to the throttle
const CONTROLS := ["left_x", "left_y", "right_x", "right_y", "dpad_x", "dpad_y", "left_trigger", "right_trigger", "lb",
	"rb", "a", "b", "x", "y", "left_stick", "right_stick", "back", "menu"]
const ANALOG := ["left_trigger", "right_trigger"]
## The thrust a gamepad's throttle is thirds of (newtons): the most a map's Maximum Thrust can be set to
const THRUST_FULL := 100.0
const BUTTONS := {"lb": JOY_BUTTON_LEFT_SHOULDER, "rb": JOY_BUTTON_RIGHT_SHOULDER, "a": JOY_BUTTON_A, "b": JOY_BUTTON_B,
	"x": JOY_BUTTON_X, "y": JOY_BUTTON_Y, "left_stick": JOY_BUTTON_LEFT_STICK, "right_stick": JOY_BUTTON_RIGHT_STICK,
	"back": JOY_BUTTON_BACK, "menu": JOY_BUTTON_START}
## A radio's stick command: how far each stick is pushed, and for how long (s)
const RADIO_PUSH := 0.75
const RADIO_HOLD := 0.7
## A radio's panel button held this long (s) is a switch: let go, it shuts the panel
const RADIO_SWITCH := 0.8
## The share of a radio stick's travel round its middle that doesn't move the panel (and that a stick without a
## spring is moved for a step), how far off its middle a stick may rest and still be one that springs back, and how
## long after the panel opens the sticks' rests are taken (s)
const RADIO_DEAD := 0.1
const RADIO_SPRUNG := 0.15
const RADIO_SETTLE := 0.3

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
## Where each radio stick axis rests ([right x, right y, left y, left x]; empty until taken), where a stick without a
## spring last moved the panel from, how long the panel has been open, and the click as it was last frame
var radio_rest := []
var radio_at := []
var radio_since := 0.0
var radio_clicked := false
## A test's radio click in place of a radio's (null: the radio's own)
var test_click = null
## The radio's panel button as it was last frame (null: not seen yet), how long it has been down, and a test's in its
## place
var radio_button_was = null
var radio_button_since := 0.0
var test_button = null
## radio_note()'s lines so far this run, and the wait till its next
const RADIO_NOTES := 120
## Whether this run is a test's (main.gd --test=)
var testing := false
var radio_notes := 0
var radio_note_wait := 0.0
## A test's radio sticks in place of a radio's ([right x, right y, left y, left x], as the HUD's gimbals)
## The pad's effects as they last were while it flew: what the flight goes on with while the panel has the pad
var kept_effects := {}
var test_sticks := []
## A test's gamepad flown by its axes when none is connected (tests/pad_by_axes.gd: the joypad whose events it makes)
var test_pad := -1


func start(owner_main) -> void:
	main = owner_main
	# While the flight's paused too (the panel's Pause): the controller still works the panel, as the headset's
	# pointer does (paused with the rest, it could move through nothing, nor press Pause again). The flight itself
	# stays paused: fly.gd's.
	process_mode = Node.PROCESS_MODE_ALWAYS
	# After xr.gd's controls (-10: it clears the effects while the Quest controllers don't fly), before fly.gd reads them
	process_priority = -9
	binds = Bindings.new(main, "pad_", CONTROLS)
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--test="):
			testing = true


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


## A radio's two sticks as the HUD's gimbals show them ([right x, right y, left y, left x]: each -1 to 1, right and
## up positive): its first four axes, the right stick's 0 and 1, the left stick's 3 and 2 (hud.gd's gimbals), whatever
## each flies (a layout with scale on the left stick and the throttle on a switch has neither on a "throttle" axis:
## taken by what they fly, the command asked for a switch, and the left stick's up and down did nothing); empty with
## no radio
func radio_sticks() -> Array:
	if not test_sticks.is_empty():
		return test_sticks
	var pads := Pads.connected()
	if pads.is_empty() or main.map == null:
		return []
	if Input.is_joy_known(pads[0]):
		return Pads.gimbals(pads[0])
	var out := []
	for a in [0, 1, 2, 3]:
		var raw: float = main.camera.axis(pads[0], a)
		out.append(0.0 if is_nan(raw) else clampf(raw, -1.0, 1.0))
	return out


## A radio and the panel: its stick command opens and shuts it, and while it's open its sticks move through it and
## its click presses (ui.gd's nav(): either stick up, down, left and right to the nearest thing that way; the click
## flips a switch, presses a button, opens a number's pad).
## A stick that springs back to its middle moves the panel while it's held off it, past RADIO_DEAD of its travel, the
## faster the further (both sticks off at once move nothing: the command's way in). One that stays where it's put
## (a throttle without a spring: taken as such when it rests more than RADIO_SPRUNG off its middle once the panel has
## been open RADIO_SETTLE s) moves it a step for every RADIO_DEAD of its travel it's moved, either way.
func radio_panel(delta: float) -> void:
	var sticks := radio_sticks()
	var way := String(main.ui.app("radio_panel"))
	main.camera.radio_rests = main.ui.is_open and way != "" and not sticks.is_empty()
	if sticks.is_empty() or way == "":
		radio_held = 0.0
		return
	# The radio's panel button (the panel's Radio Panel: a switch or button, learned by its Assign): its press opens
	# the panel and the next shuts it; let go after RADIO_SWITCH s or more, it was a switch flipped back, and the panel
	# shuts with it (a switch: on is open, off is shut; a button: each press the other)
	var down := radio_button() if way == "button" else false
	if radio_button_was == null:
		radio_button_was = down
	if down and not radio_button_was:
		radio_button_since = 0.0
		main.toggle_panel()
	elif down:
		radio_button_since += delta
	elif radio_button_was and radio_button_since >= RADIO_SWITCH and main.ui.is_open:
		main.toggle_panel()
	radio_button_was = down
	# Both sticks down and inward: the left one down and right, the right one down and left. Taken whichever way the
	# radio's axes count (one whose sticks read up or left as the greater asks nothing different of the hands): both
	# sticks all the way to a corner, the same way up or down, opposite ways across
	var command: bool = way == "sticks" and (absf(sticks[0]) >= RADIO_PUSH and absf(sticks[1]) >= RADIO_PUSH and absf(sticks[2]) >= RADIO_PUSH
		and absf(sticks[3]) >= RADIO_PUSH and sticks[1] * sticks[2] > 0.0 and sticks[0] * sticks[3] < 0.0)
	radio_note(sticks, command)
	main.camera.commanding = command
	if command:
		radio_held += delta
		if radio_held >= RADIO_HOLD and not radio_done:
			radio_done = true
			main.toggle_panel()
	else:
		radio_held = 0.0
		radio_done = false
	var pressed := radio_click()
	if command or radio_done or not main.ui.is_open:
		radio_rest = []
		radio_since = 0.0
		radio_clicked = pressed
		return
	# Where each stick rests, taken once the command's sticks have had time to spring back
	radio_since += delta
	if radio_rest.is_empty():
		radio_clicked = pressed
		if radio_since < RADIO_SETTLE:
			return
		radio_rest = sticks.duplicate()
		radio_at = sticks.duplicate()
	# The click: a press
	if pressed and not radio_clicked:
		main.ui.nav("press")
	radio_clicked = pressed
	var off := [0.0, 0.0, 0.0, 0.0]
	for k in range(4):
		if absf(radio_rest[k]) <= RADIO_SPRUNG:
			off[k] = sticks[k]
		elif absf(sticks[k] - radio_at[k]) >= RADIO_DEAD:
			# A stick that stays put: a step for this much of its travel
			var up_or_right: bool = sticks[k] > radio_at[k]
			radio_at[k] = sticks[k]
			main.ui.nav((("right" if up_or_right else "left") if k in [0, 3] else ("up" if up_or_right else "down")))
	var right := Vector2(off[0], off[1])
	var left := Vector2(off[3], off[2])
	var right_out: bool = maxf(absf(right.x), absf(right.y)) > RADIO_DEAD
	var left_out: bool = maxf(absf(left.x), absf(left.y)) > RADIO_DEAD
	var push := Vector2.ZERO if right_out and left_out else (right if right_out else left)
	main.ui.nav_sticks(push.x, push.y, delta, RADIO_DEAD)


## What the radio's sticks read while both are well off their middles, kept in the app's data (user://radio_panel.txt,
## a few lines a second, RADIO_NOTES at most a run): what a stick command that doesn't come was made of (a test can
## move a joystick's axes, not say which way a radio's own count)
func radio_note(sticks: Array, command: bool) -> void:
	radio_note_wait -= get_process_delta_time()
	# (not in a test's run: its made-up sticks aren't the radio's)
	if radio_notes >= RADIO_NOTES or radio_note_wait > 0.0 or not test_sticks.is_empty() or testing:
		return
	if minf(maxf(absf(sticks[0]), absf(sticks[1])), maxf(absf(sticks[2]), absf(sticks[3]))) < 0.5:
		return
	radio_note_wait = 0.25
	radio_notes += 1
	var path := "user://radio_panel.txt"
	var file := FileAccess.open(path, FileAccess.READ_WRITE if FileAccess.file_exists(path) else FileAccess.WRITE)
	if file != null:
		file.seek_end()
		file.store_line("%s: right stick (%.2f, %.2f), left stick (%.2f, %.2f): the command %s, held %.2f s, the panel %s" % [
			Time.get_datetime_string_from_system(), sticks[0], sticks[1], sticks[3], sticks[2], "met" if command else "not met",
			radio_held, "open" if main.ui.is_open else "shut"])


## Whether the radio's panel button is down (the app's radio_panel_button: one of the buttons a radio sends its
## channels 9 and up as)
func radio_button() -> bool:
	if test_button != null:
		return bool(test_button)
	var pads := Pads.connected()
	var button := int(main.ui.app("radio_panel_button"))
	return button >= 0 and not pads.is_empty() and Input.is_joy_button_pressed(pads[0], button)


## Whether a radio's click is pressed (the flight's click control, by its own axis, invert and deadzone)
func radio_click() -> bool:
	if test_click != null:
		return bool(test_click)
	var pads := Pads.connected()
	if pads.is_empty() or main.map == null or not main.map.has_method("click_pressed") or main.map.click_axis() < 0:
		return false
	var raw: float = main.camera.axis(pads[0], main.map.click_axis())
	return not is_nan(raw) and main.map.click_pressed(raw)


## A gamepad and the panel (its controls this frame: inputs()): its Panel button opens and shuts it; while it's open
## the left stick or the D-pad moves through it, A presses, the bumpers change tabs, B shuts it. Whether the panel has
## the pad this frame (open: the pad flies nothing).
func pad_panel(now: Dictionary, delta: float) -> bool:
	if binds.just_pressed("panel", now):
		main.toggle_panel()
	if not main.ui.is_open:
		for id in ["a", "b", "lb", "rb"]:
			panel_was[id] = now[id]
		return false
	var x: float = now["dpad_x"] if absf(now["dpad_x"]) > 0.5 else now["left_x"]
	var y: float = now["dpad_y"] if absf(now["dpad_y"]) > 0.5 else now["left_y"]
	if absf(now["dpad_x"]) + absf(now["dpad_y"]) < 0.5:
		main.ui.nav_sticks(x, y, delta, maxf(0.25, float(main.ui.app("pad_deadzone")) / 100.0))
	else:
		main.ui.nav_sticks(x, y, delta, 0.5, main.ui.NAV_FIRST)
	for pair in [["a", "press"], ["lb", "tab_prev"], ["rb", "tab_next"], ["b", "shut"]]:
		var held: bool = now[pair[0]]
		if held and not panel_was.get(pair[0], false):
			if pair[1] == "shut":
				# (a choice's list or the number pad first, then the panel)
				if not main.ui.nav_back():
					main.toggle_panel()
			else:
				main.ui.nav(pair[1])
		panel_was[pair[0]] = held
	return true


func _process(delta: float) -> void:
	var mode := String(main.ui.app("fly_with"))
	main.camera.joypad_flies = mode == "joypad"
	if mode == "joypad":
		# A gamepad flown by its axes works the panel as a gamepad does (its Panel button, its left stick or D-pad,
		# A and B): a radio's way in is by its click's axis and a switch of its own, which a gamepad hasn't
		var first: Array = [test_pad] if test_pad >= 0 else Pads.connected()
		if test_sticks.is_empty() and not first.is_empty() and (test_pad >= 0 or Input.is_joy_known(first[0])):
			var read := inputs(first[0])
			main.camera.radio_rests = pad_panel(read, delta)
			if main.camera.radio_rests:
				binds.rest(read)
		else:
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
	if pad_panel(now, delta):
		binds.rest(now)
		# (the flight goes on as the pad's controls were when the panel took it: its throttle, if it was on)
		main.camera.extra = kept_effects
		now["click"] = binds.clicked
		now["orbit"] = binds.orbiting
		now["throttle"] = float(kept_effects.get("thrust", 0.0)) / THRUST_FULL
		main.ui.pad_state = now
		return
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
	# As a thrust outright: thirds of THRUST_FULL, not of the map's Maximum Thrust (33 newtons by the button, 67 with a
	# trigger squeezed, 100 with both), and evenly (a stick's throttle is squared: a third of it is a ninth of the thrust)
	var effects: Dictionary = binds.effects(now, throttle, func(_id: String) -> bool: return false)
	effects.erase("throttle")
	if throttle != 0.0:
		effects["thrust"] = throttle * THRUST_FULL
	main.camera.extra = effects
	kept_effects = effects
	binds.switches(now)
	# The panel's Gamepad table, live
	now["click"] = binds.clicked
	now["orbit"] = binds.orbiting
	now["throttle"] = throttle
	main.ui.pad_state = now
