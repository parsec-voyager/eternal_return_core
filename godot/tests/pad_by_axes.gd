extends Node
## A gamepad flown by its axes, as a radio is (Fly With: the screen's own choice; main.gd
## --test=res://tests/pad_by_axes.gd --profile=<a test's own>, in a window, with a gamepad Godot has a layout for
## connected): the test moves the pad's sticks and presses its buttons as Godot's input itself reports them
## (Input.parse_input_event), and checks the HUD's gimbals show each stick on its own side the right way up (they went
## by the axes' order, a radio's: the left stick on the right gimbal, the right one on the left turned on its side),
## and that the panel is worked the gamepad's way (its Panel button opens it, the left stick moves through it, A
## presses, B shuts it). With no controller connected the panel's part alone is tried, by a made-up pad's events (a
## real one may fall asleep mid-test). Prints each step and "PAD BY AXES PASS" or FAIL.

const Pads := preload("res://pads.gd")
const MADE_UP := 9

var main: Node
var failures := 0
var pad := -1
## Where the test holds the sticks (Godot's axes: left x, left y, right x, right y, down and right positive)
var held := [0.0, 0.0, 0.0, 0.0]


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("PAD BY AXES %s: %s%s" % ["ok" if ok else "FAIL", what, "" if ok else " (got %s)" % [got]])
	if not ok:
		failures += 1


func move(axis: int, value: float) -> void:
	var event := InputEventJoypadMotion.new()
	event.device = pad
	event.axis = axis
	event.axis_value = value
	Input.parse_input_event(event)


func press(button: int, down: bool) -> void:
	var event := InputEventJoypadButton.new()
	event.device = pad
	event.button_index = button
	event.pressed = down
	Input.parse_input_event(event)


## So many seconds passed, the sticks kept where the test last put them (a real pad's sticks flicker, and each
## flicker is an event that puts its axis back where the stick is)
func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + int(1000.0 * seconds)
	while Time.get_ticks_msec() < until:
		for a in range(4):
			move(a, held[a])
		await get_tree().process_frame


func tap(button: int) -> void:
	press(button, true)
	await wait(0.15)
	press(button, false)
	await wait(0.15)


func gimbals() -> Array:
	return [0, 1, 2, 3].map(func(a): return snappedf(main.hud.stick(a), 0.01))


func run() -> void:
	while main.map == null:
		await get_tree().process_frame
	for known in Pads.connected():
		if Input.is_joy_known(known):
			pad = known
			break
	var real := pad >= 0 and pad == Pads.connected()[0]
	if not real and not Pads.connected().is_empty():
		print("PAD BY AXES: a plain joystick is connected first: nothing tried (joypads: %s)" % [Pads.connected().map(func(p): return Input.get_joy_name(p))])
		get_tree().quit()
		return
	if not real:
		# No controller at all: the panel's part alone, by a made-up pad's events (gamepad.gd's test_pad); the HUD's
		# gimbals go by the controllers connected, and need a real one
		pad = MADE_UP
		main.gamepad.test_pad = MADE_UP
		print("PAD BY AXES: no gamepad connected: the gimbals not tried, the panel by a made-up pad's events")
	print("PAD BY AXES: the gamepad is %s; Fly With %s" % [Input.get_joy_name(pad) if real else "made up", main.ui.app("fly_with")])
	var ui = main.ui
	var view: Viewport = ui.get_viewport()
	await wait(0.3)
	if real:
		# The HUD's gimbals: [right x, right y, left y, left x], right and up positive
		held = [0.0, -1.0, 0.0, 0.0]
		await wait(0.2)
		check("the left stick up: the left gimbal's dot up", gimbals() == [0.0, 0.0, 1.0, 0.0], gimbals())
		held = [1.0, 0.0, 0.0, 0.0]
		await wait(0.2)
		check("the left stick right: the left gimbal's dot right", gimbals() == [0.0, 0.0, 0.0, 1.0], gimbals())
		held = [0.0, 0.0, 0.0, 1.0]
		await wait(0.2)
		check("the right stick down: the right gimbal's dot down", gimbals() == [0.0, -1.0, 0.0, 0.0], gimbals())
		held = [0.0, 0.0, -1.0, 0.0]
		await wait(0.2)
		check("the right stick left: the right gimbal's dot left", gimbals() == [-1.0, 0.0, 0.0, 0.0], gimbals())
		held = [0.0, 0.0, 0.0, 0.0]
		await wait(0.3)
	# The panel, the gamepad's way
	check("at rest the panel is shut", not ui.is_open, ui.is_open)
	await tap(JOY_BUTTON_START)
	await wait(0.5)
	check("its Panel button (Start): the panel opens", ui.is_open, ui.is_open)
	var first: Control = view.gui_get_focus_owner()
	held = [0.0, 1.0, 0.0, 0.0]
	await wait(0.15)
	held = [0.0, 0.0, 0.0, 0.0]
	await wait(0.2)
	var second: Control = view.gui_get_focus_owner()
	check("the left stick down: the next thing down", second != null and second != first and (first == null or second.global_position.y >= first.global_position.y), [first, second])
	held = [0.0, -1.0, 0.0, 0.0]
	await wait(0.15)
	held = [0.0, 0.0, 0.0, 0.0]
	await wait(0.2)
	var third: Control = view.gui_get_focus_owner()
	check("the left stick up: back up", third != null and third != second and third.global_position.y <= second.global_position.y, [second, third])
	# The d-pad: a press as long as a finger's is one step (it went two: all the way over at once, it repeated at the
	# fastest), held longer it goes on
	ui.nav_to(third)
	ui.nav("down")
	await wait(0.1)
	var one: Control = view.gui_get_focus_owner()
	ui.nav_to(third)
	await wait(0.2)
	press(JOY_BUTTON_DPAD_DOWN, true)
	await wait(0.2)
	press(JOY_BUTTON_DPAD_DOWN, false)
	await wait(0.2)
	var pressed: Control = view.gui_get_focus_owner()
	check("the d-pad down for a fifth of a second: one step down, no more", one != third and pressed == one, [third, one, pressed])
	press(JOY_BUTTON_DPAD_DOWN, true)
	await wait(0.9)
	press(JOY_BUTTON_DPAD_DOWN, false)
	await wait(0.2)
	var later: Control = view.gui_get_focus_owner()
	check("held for most of a second: further", later != null and later != pressed and later.global_position.y >= pressed.global_position.y, [pressed, later])
	# Paused (the panel's Pause): the pad still moves through the panel
	ui.nav_to(third)
	get_tree().paused = true
	await wait(0.2)
	press(JOY_BUTTON_DPAD_DOWN, true)
	await wait(0.2)
	press(JOY_BUTTON_DPAD_DOWN, false)
	await wait(0.2)
	var while_paused: Control = view.gui_get_focus_owner()
	check("with the flight paused, the d-pad still moves through the panel", while_paused == one, [third, one, while_paused])
	get_tree().paused = false
	await wait(0.2)
	check("the pad flies nothing while the panel has it", main.camera.radio_rests, main.camera.radio_rests)
	await tap(JOY_BUTTON_B)
	await wait(0.4)
	check("B: the panel shuts", not ui.is_open, ui.is_open)
	check("and the pad flies again", not main.camera.radio_rests, main.camera.radio_rests)
	print("PAD BY AXES PASS" if failures == 0 else "PAD BY AXES FAIL (%d)" % failures)
	get_tree().quit()
