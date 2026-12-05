extends Node
## A radio working the panel through the whole of its way in (main.gd --test=res://tests/radio_panel.gd
## --profile=<a test's own>, in a window, with a radio or any plain joystick connected): the test moves that
## joystick's axes as Godot's input itself reports them (Input.parse_input_event of its motion events: what the device
## sends when its sticks move), so everything a real stick goes through is in it: the panel's own taking of a flying
## controller's events, fly.gd's axis(), which axes the sticks are, the stick command, the sticks in the panel, the
## click. (tests/bindings_check.gd gives gamepad.gd its sticks ready made, and passed while a real radio did nothing.)
## Prints each step and "RADIO PANEL PASS" or FAIL, then quits; "RADIO PANEL: no joystick" and quits without one.

const Pads := preload("res://pads.gd")

var main: Node
var failures := 0
var pad := -1
## Where the test holds the sticks (axes 0 to 3) and the click (axis 7)
var held := [0.0, 0.0, 0.0, 0.0]
var held_click := -1.0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("RADIO PANEL %s: %s%s" % ["ok" if ok else "FAIL", what, "" if ok else " (got %s)" % [got]])
	if not ok:
		failures += 1


## The joystick's axis moved to a position, as its own event
func move(axis: int, value: float) -> void:
	var event := InputEventJoypadMotion.new()
	event.device = pad
	event.axis = axis
	event.axis_value = value
	Input.parse_input_event(event)


## The joystick's button pressed or let go, as its own event
func press(button: int, down: bool) -> void:
	var event := InputEventJoypadButton.new()
	event.device = pad
	event.button_index = button
	event.pressed = down
	Input.parse_input_event(event)


func sticks(right_x: float, right_y: float, left_y: float, left_x: float) -> void:
	held = [right_x, right_y, left_y, left_x]
	for a in range(4):
		move(a, held[a])


func click(down: bool) -> void:
	held_click = 1.0 if down else -1.0
	move(7, held_click)


## So many seconds passed, the sticks kept where the test last put them: a real radio's sticks are never quite still,
## and each flicker of one is an event of its own that puts its axis back where the stick really is
func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + int(1000.0 * seconds)
	while Time.get_ticks_msec() < until:
		for a in range(4):
			move(a, held[a])
		move(7, held_click)
		await get_tree().process_frame


func run() -> void:
	while main.map == null:
		await get_tree().process_frame
	await wait(0.5)
	var pads := Pads.connected()
	if pads.is_empty():
		print("RADIO PANEL: no joystick connected: nothing tried")
		get_tree().quit()
		return
	pad = pads[0]
	print("RADIO PANEL: the joystick is %s; Fly With %s; Radio Panel %s; the flight's axes: throttle %d yaw %d pitch %d roll %d click %d" % [
		Input.get_joy_name(pad), main.ui.app("fly_with"), main.ui.app("radio_panel"), main.map.stick_axis("throttle"),
		main.map.stick_axis("yaw"), main.map.stick_axis("pitch"), main.map.stick_axis("roll"), main.map.click_axis()])
	var ui = main.ui
	var view: Viewport = ui.get_viewport()
	# The sticks wiggled a little, then at rest: a radio's axes have all reported
	sticks(0.1, 0.1, 0.1, 0.1)
	click(false)
	await wait(0.2)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.3)
	check("at rest the panel is shut", not ui.is_open, ui.is_open)
	# The stick command: both sticks down and inward, held
	sticks(-1.0, -1.0, -1.0, 1.0)
	await wait(0.3)
	check("the command held a moment: nothing yet", not ui.is_open, [ui.is_open, main.gamepad.radio_sticks(), main.gamepad.radio_held])
	await wait(0.8)
	check("held: the panel opens", ui.is_open, [ui.is_open, main.gamepad.radio_sticks(), main.gamepad.radio_held])
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.6)
	check("the sticks let go: the panel stays open", ui.is_open, ui.is_open)
	if not ui.is_open:
		ui.set_open(true, true)
		await wait(0.6)
	var first: Control = view.gui_get_focus_owner()
	# Either stick moves the selection
	sticks(0.0, -0.4, 0.0, 0.0)
	await wait(0.15)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.15)
	var second: Control = view.gui_get_focus_owner()
	check("the right stick down: the next thing down", second != null and second != first, [first, second])
	sticks(0.0, 0.0, -0.4, 0.0)
	await wait(0.15)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.15)
	var third: Control = view.gui_get_focus_owner()
	check("the left stick down: the one after", third != null and third != second, [second, third])
	sticks(0.0, 0.0, 0.4, 0.0)
	await wait(0.15)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.15)
	var fourth: Control = view.gui_get_focus_owner()
	check("the left stick up: something higher", fourth != null and fourth != third and fourth.global_position.y < third.global_position.y, [third, fourth])
	# The Maps tab: a card, the click flies its map
	for k in range(ui.tab_buttons.size()):
		if ui.tab_buttons[k].text == "Maps":
			ui.go_to_tab(k, false, false)
	await wait(0.2)
	for _k in range(8):
		if ui.map_cards.values().has(view.gui_get_focus_owner()):
			break
		sticks(0.0, -0.4, 0.0, 0.0)
		await wait(0.1)
		sticks(0.0, 0.0, 0.0, 0.0)
		await wait(0.1)
	var card: Control = view.gui_get_focus_owner()
	check("the sticks reach a map's card", ui.map_cards.values().has(card), card)
	sticks(0.0, 0.0, 0.0, 0.4)
	await wait(0.15)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.15)
	var beside: Control = view.gui_get_focus_owner()
	check("the left stick right: the card beside it", ui.map_cards.values().has(beside) and beside != card, [card, beside])
	var wanted: String = ui.map_cards.find_key(beside) if ui.map_cards.values().has(beside) else ""
	var loads: int = main.loads
	click(true)
	await wait(0.2)
	click(false)
	await wait(1.5)
	check("the click on a card: its map flown (%s)" % wanted, main.map_path == wanted and main.loads > loads, [main.map_path, main.loads, loads])
	# The command again shuts the panel
	if not ui.is_open:
		print("RADIO PANEL: the panel shut with the new map: opened again for the last step")
		sticks(-1.0, -1.0, -1.0, 1.0)
		await wait(1.1)
		sticks(0.0, 0.0, 0.0, 0.0)
		await wait(0.5)
	sticks(-1.0, -1.0, -1.0, 1.0)
	await wait(1.1)
	check("the command again: the panel shuts", not ui.is_open, ui.is_open)
	sticks(0.0, 0.0, 0.0, 0.0)
	await wait(0.2)
	# The radio's own button: Assign takes the one that changes, then it opens and shuts the panel
	ui.set_open(true)
	await wait(0.3)
	ui.start_learn_button(Button.new())
	await wait(0.2)
	press(11, true)
	await wait(0.3)
	check("Assign, then the radio's button 12 pressed: it's the panel's", int(ui.app("radio_panel_button")) == 11 and ui.app("radio_panel") == "button" and ui.learning == "", [ui.app("radio_panel_button"), ui.app("radio_panel"), ui.learning])
	press(11, false)
	ui.set_open(false)
	await wait(0.4)
	press(11, true)
	await wait(0.2)
	press(11, false)
	await wait(0.6)
	check("a button: a press opens the panel, and it stays open let go", ui.is_open, ui.is_open)
	press(11, true)
	await wait(0.2)
	press(11, false)
	await wait(0.4)
	check("the next press shuts it", not ui.is_open, ui.is_open)
	press(11, true)
	await wait(1.2)
	check("a switch flipped on: the panel opens", ui.is_open, ui.is_open)
	press(11, false)
	await wait(0.4)
	check("flipped back: it shuts", not ui.is_open, ui.is_open)
	sticks(-1.0, -1.0, -1.0, 1.0)
	await wait(1.1)
	check("with a button taken, the stick command does nothing", not ui.is_open, ui.is_open)
	sticks(0.0, 0.0, 0.0, 0.0)
	# The flight goes on as the radio's controls were when the panel opened: an axis the sticks don't move (the
	# user's throttle is one: axis 5) held at a value, the panel opened, the sticks moved in it
	if ui.is_open:
		ui.set_open(false)
		await wait(0.4)
	move(5, 0.37)
	await wait(0.3)
	ui.set_open(true, true)
	await wait(0.5)
	sticks(0.0, -0.4, 0.0, 0.0)
	await wait(0.15)
	sticks(0.0, 0.0, 0.0, 0.0)
	move(5, -0.8)
	await wait(0.3)
	var kept: PackedFloat64Array = main.camera.kept_axes
	check("the panel open: the flight keeps the controls as they were (axis 5 at 0.37, whatever it does since)",
		main.camera.radio_rests and kept.size() > 5 and absf(kept[5] - 0.37) < 0.02 and absf(kept[1]) < 0.05, [main.camera.radio_rests, kept])
	move(5, 0.0)
	# A choice: the click opens its list, a stick moves through it, the click takes one
	if not ui.is_open:
		ui.set_open(true, true)
		await wait(0.6)
	ui.go_to_tab(0, false, false)
	await wait(0.3)
	var choice: OptionButton = null
	var stack: Array = [ui.pages[ui.current_tab()]]
	while not stack.is_empty():
		var node: Node = stack.pop_front()
		stack.append_array(node.get_children())
		if choice == null and node is OptionButton and node.is_visible_in_tree() and node.item_count > 2:
			choice = node
	if choice != null:
		var was := choice.selected
		ui.nav_to(choice)
		await wait(0.2)
		click(true)
		await wait(0.2)
		click(false)
		await wait(0.2)
		check("the click on a choice: its list opens, on the one it has", choice.get_popup().visible and choice.get_popup().get_focused_item() == was and choice.selected == was,
			[choice.get_popup().visible, choice.get_popup().get_focused_item(), was])
		var down := was + 1 < choice.item_count
		sticks(0.0, -0.4 if down else 0.4, 0.0, 0.0)
		await wait(0.15)
		sticks(0.0, 0.0, 0.0, 0.0)
		await wait(0.2)
		var to := was + (1 if down else -1)
		check("a stick: the next one in the list, nothing chosen yet", choice.get_popup().get_focused_item() == to and choice.selected == was,
			[choice.get_popup().get_focused_item(), choice.selected])
		click(true)
		await wait(0.2)
		click(false)
		await wait(0.2)
		check("the click: that one chosen, the list shut, the panel open", choice.selected == to and not choice.get_popup().visible and ui.is_open,
			[choice.selected, to, choice.get_popup().visible, ui.is_open])
		choice.select(was)
		choice.item_selected.emit(was)
		await wait(0.2)
	else:
		check("a choice on the first tab to try", false)
	print("RADIO PANEL %s" % ("PASS" if failures == 0 else "FAIL"))
	get_tree().quit()
