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
	if not real:
		# No gamepad first among the controllers (none, or a radio): the panel's part alone, by a made-up pad's events
		# (gamepad.gd's test_pad); the HUD's gimbals go by the controllers connected, and need a real gamepad
		pad = MADE_UP
		main.gamepad.test_pad = MADE_UP
		print("PAD BY AXES: no gamepad connected first (joypads: %s): the gimbals not tried, the panel by a made-up pad's events" % [Pads.connected().map(func(p): return Input.get_joy_name(p))])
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
	# A choice: A opens its list, the d-pad moves through it, A takes one; B leaves a list as it was
	var choice: OptionButton = null
	var slider: Control = null
	var stack: Array = [ui.pages[ui.current_tab()]]
	while not stack.is_empty():
		var node: Node = stack.pop_front()
		stack.append_array(node.get_children())
		if choice == null and node is OptionButton and node.is_visible_in_tree() and node.item_count > 1:
			choice = node
		if slider == null and node is LineEdit and node.is_visible_in_tree() and node.has_meta("pad"):
			slider = node
	if choice != null:
		var was := choice.selected
		ui.nav_to(choice)
		await tap(JOY_BUTTON_A)
		check("A on a choice: its list opens, on the one it has", choice.get_popup().visible and choice.get_popup().get_focused_item() == was and choice.selected == was,
			[choice.get_popup().visible, choice.get_popup().get_focused_item(), was])
		var to := was + 1 if was + 1 < choice.item_count else was - 1
		await tap(JOY_BUTTON_DPAD_DOWN if to > was else JOY_BUTTON_DPAD_UP)
		check("the d-pad: the next one in the list, nothing chosen yet", choice.get_popup().get_focused_item() == to and choice.selected == was,
			[choice.get_popup().get_focused_item(), choice.selected])
		await tap(JOY_BUTTON_A)
		check("A: that one chosen, the list shut", choice.selected == to and not choice.get_popup().visible and ui.is_open, [choice.selected, to, choice.get_popup().visible])
		await tap(JOY_BUTTON_A)
		await tap(JOY_BUTTON_DPAD_UP if to > was else JOY_BUTTON_DPAD_DOWN)
		await tap(JOY_BUTTON_B)
		check("opened again and B: the list shut, the choice as it was, the panel still open", choice.selected == to and not choice.get_popup().visible and ui.is_open,
			[choice.selected, choice.get_popup().visible, ui.is_open])
		# (back as it was)
		choice.select(was)
		choice.item_selected.emit(was)
	else:
		check("a choice on this tab to try", false)
	# A number: the d-pad's left leaves it as it is and goes to the panels' list, right comes back to it; A on it
	# opens the pad to type it; B leaves it
	if slider != null:
		ui.nav_to(slider)
		var number: String = slider.text
		var tab: int = ui.current_tab()
		await tap(JOY_BUTTON_DPAD_LEFT)
		check("the d-pad left on a number: the panels' list, the number as it was", view.gui_get_focus_owner() == ui.tab_buttons[tab] and ui.current_tab() == tab and slider.text == number,
			[tab, ui.current_tab(), number, slider.text, view.gui_get_focus_owner()])
		await tap(JOY_BUTTON_DPAD_RIGHT)
		check("right: back on the number", view.gui_get_focus_owner() == slider and ui.current_tab() == tab, [tab, ui.current_tab(), view.gui_get_focus_owner()])
		press(JOY_BUTTON_DPAD_RIGHT, true)
		await wait(1.2)
		press(JOY_BUTTON_DPAD_RIGHT, false)
		await wait(0.2)
		check("right held on it: no further, the same panel", ui.current_tab() == tab, [tab, ui.current_tab()])
		ui.go_to_tab(tab, false, false)
		ui.nav_to(slider)
		await wait(0.2)
		await tap(JOY_BUTTON_A)
		check("A on a number: the number pad opens", ui.pad.visible, ui.pad.visible)
		await tap(JOY_BUTTON_B)
		check("B: the pad shut, the panel still open", not ui.pad.visible and ui.is_open, [ui.pad.visible, ui.is_open])
	# A tab of numbers alone (the Drone tab): the d-pad reaches a number by itself (a number's box is a part of its
	# spin box: looked past, no number could be reached), A on it opens the pad
	for k in range(ui.tab_buttons.size()):
		if ui.tab_buttons[k].text == "Drone":
			ui.go_to_tab(k, false, false)
	await wait(0.3)
	var reached: Control = null
	for _k in range(6):
		var on: Control = view.gui_get_focus_owner()
		if on is LineEdit and on.has_meta("pad") and on.get_parent() is SpinBox:
			reached = on
			break
		await tap(JOY_BUTTON_DPAD_DOWN)
	check("the d-pad reaches a number on a tab of numbers", reached != null, view.gui_get_focus_owner())
	if reached != null:
		await tap(JOY_BUTTON_A)
		check("A on it: the number pad opens", ui.pad.visible, ui.pad.visible)
		await tap(JOY_BUTTON_B)
		await tap(JOY_BUTTON_DPAD_DOWN)
		var next: Control = view.gui_get_focus_owner()
		check("down from it: the next number", next != reached and next is LineEdit, next)
	ui.go_to_tab(0, false, false)
	await wait(0.3)
	# From every panel's first setting, and a few down: left goes to the panels' list (or to the thing beside it in
	# its row), on the panel shown, and right from there comes back; down the list from the top shows every panel
	var stuck := []
	for tab_at in range(ui.tab_buttons.size()):
		for steps in [0, 2, 5]:
			ui.go_to_tab(tab_at, false, false)
			await get_tree().process_frame
			for _k in range(steps):
				ui.nav("down")
			var from: Control = view.gui_get_focus_owner()
			var lefts := 0
			while view.gui_get_focus_owner() != ui.tab_buttons[tab_at] and lefts < 6:
				ui.nav("left")
				lefts += 1
				await get_tree().process_frame
			if view.gui_get_focus_owner() != ui.tab_buttons[tab_at] or ui.current_tab() != tab_at:
				stuck.append("%s, %d down: left didn't reach the list" % [ui.tab_buttons[tab_at].text, steps])
				continue
			ui.nav("right")
			await get_tree().process_frame
			var to: Control = view.gui_get_focus_owner()
			if to == null or not ui.pages[tab_at].is_ancestor_of(to) or (lefts == 1 and to != from):
				stuck.append("%s, %d down: right didn't come back" % [ui.tab_buttons[tab_at].text, steps])
	check("left from the settings of every panel: the list; right: back", stuck.is_empty(), stuck)
	ui.go_to_tab(0, false, false)
	await get_tree().process_frame
	ui.nav("left")
	var shown := []
	for k in range(1, ui.tab_buttons.size()):
		ui.nav("down")
		await get_tree().process_frame
		if ui.current_tab() != k or view.gui_get_focus_owner() != ui.tab_buttons[k]:
			shown.append(k)
	check("down the list: every panel in turn, shown as it's come to", shown.is_empty() and ui.current_tab() == ui.tab_buttons.size() - 1, shown)
	# Each column is a round of its own. The left one is Pause, Quit and the X over the panels' list: down from the
	# list's last panel is Pause, down again the first panel, up from Pause the last panel; held at the end, it
	# stays; along the top row right and left; a press on Pause pauses. In the open panel, down from its last thing
	# is its first, up from there the last
	ui.nav("down", true)
	check("a stick held down at the list's end: it stays", ui.current_tab() == ui.tab_buttons.size() - 1 and view.gui_get_focus_owner() == ui.tab_buttons[-1], ui.current_tab())
	ui.nav("down")
	await get_tree().process_frame
	check("down from the list's last panel: round to Pause, over the list", view.gui_get_focus_owner() == ui.pause_button and ui.current_tab() == ui.tab_buttons.size() - 1, [ui.current_tab(), view.gui_get_focus_owner()])
	ui.nav("right")
	check("right along the top row: Quit", view.gui_get_focus_owner() == ui.quit_button, view.gui_get_focus_owner())
	ui.nav("left")
	check("and left: Pause", view.gui_get_focus_owner() == ui.pause_button, view.gui_get_focus_owner())
	ui.nav("press")
	check("a press on Pause: paused", get_tree().paused and ui.pause_button.button_pressed, get_tree().paused)
	ui.nav("press")
	check("again: flying", not get_tree().paused, get_tree().paused)
	ui.nav("down")
	await get_tree().process_frame
	check("down from Pause: the first panel, shown", ui.current_tab() == 0 and view.gui_get_focus_owner() == ui.tab_buttons[0], [ui.current_tab(), view.gui_get_focus_owner()])
	ui.nav("up")
	ui.nav("up")
	await get_tree().process_frame
	check("up twice from the first: Pause, then round to the last panel", ui.current_tab() == ui.tab_buttons.size() - 1 and view.gui_get_focus_owner() == ui.tab_buttons[-1], [ui.current_tab(), view.gui_get_focus_owner()])
	for tab_at in [0, ui.tab_buttons.size() - 1]:
		ui.go_to_tab(tab_at, false, false)
		await get_tree().process_frame
		var top: Control = view.gui_get_focus_owner()
		for _k in range(12):
			ui.nav("up", true)
			await get_tree().process_frame
			await get_tree().process_frame
			if view.gui_get_focus_owner() == top:
				break
			top = view.gui_get_focus_owner()
		ui.nav("up")
		await get_tree().process_frame
		await get_tree().process_frame
		var bottom: Control = view.gui_get_focus_owner()
		check("%s: up from the open panel's first thing is its last, not the top row or the list" % ui.tab_buttons[tab_at].text,
			bottom != top and not ui.tab_list.is_ancestor_of(bottom) and ui.pages[tab_at].is_ancestor_of(bottom), [top, bottom])
		ui.nav("down", true)
		check("held down there: it stays", view.gui_get_focus_owner() == bottom, view.gui_get_focus_owner())
		ui.nav("down")
		await get_tree().process_frame
		await get_tree().process_frame
		var again: Control = view.gui_get_focus_owner()
		check("down from the last: the panel's first thing again, not the top row", again == top and ui.page_scroll.is_ancestor_of(again), [top, again])
	# The shoulder buttons: the panel before and after, from anywhere, round from the last to the first
	await tap(JOY_BUTTON_RIGHT_SHOULDER)
	check("the right shoulder button from the last panel: round to the first, on a setting of it", ui.current_tab() == 0 and ui.pages[0].is_ancestor_of(view.gui_get_focus_owner()), [ui.current_tab(), view.gui_get_focus_owner()])
	await tap(JOY_BUTTON_RIGHT_SHOULDER)
	await tap(JOY_BUTTON_LEFT_SHOULDER)
	await tap(JOY_BUTTON_LEFT_SHOULDER)
	check("right once and left twice: the last panel again", ui.current_tab() == ui.tab_buttons.size() - 1, ui.current_tab())
	ui.go_to_tab(0, false, false)
	await wait(0.3)
	# Paused (the panel's Pause): the pad still moves through the panel
	third = ui.first_setting(ui.pages[ui.current_tab()])
	ui.nav_to(third)
	ui.nav("down")
	await wait(0.1)
	one = view.gui_get_focus_owner()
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
	# Quit: its first press asks, and nothing is left; its second would leave (the test takes the leaving's place)
	var left := [0]
	for wired in ui.quit_wanted.get_connections():
		ui.quit_wanted.disconnect(wired["callable"])
	ui.quit_wanted.connect(func() -> void: left[0] += 1)
	ui.nav_to(ui.quit_button)
	await tap(JOY_BUTTON_A)
	check("A on Quit: it asks, nothing left yet", ui.quit_button.text == "Quit?" and left[0] == 0, [ui.quit_button.text, left[0]])
	await tap(JOY_BUTTON_A)
	check("A again: the app is left", left[0] == 1, left[0])
	check("the panel has the pad (the flight goes on as its controls were)", main.camera.radio_rests, main.camera.radio_rests)
	await tap(JOY_BUTTON_B)
	await wait(0.4)
	check("B: the panel shuts", not ui.is_open, ui.is_open)
	check("and the pad flies by its sticks again", not main.camera.radio_rests, main.camera.radio_rests)
	print("PAD BY AXES PASS" if failures == 0 else "PAD BY AXES FAIL (%d)" % failures)
	get_tree().quit()
