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


func sticks(right_x: float, right_y: float, left_y: float, left_x: float) -> void:
	move(0, right_x)
	move(1, right_y)
	move(2, left_y)
	move(3, left_x)


func wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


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
	move(7, -1.0)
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
	check("the left stick up: back", view.gui_get_focus_owner() == second, [second, view.gui_get_focus_owner()])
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
	move(7, 1.0)
	await wait(0.2)
	move(7, -1.0)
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
	print("RADIO PANEL %s" % ("PASS" if failures == 0 else "FAIL"))
	get_tree().quit()
