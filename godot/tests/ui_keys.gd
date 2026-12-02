extends Node
## The settings panel's keys (main.gd --test=res://tests/ui_keys.gd): Tab opens it; a widget in it given the keyboard's
## focus (as a click gives it); Tab closes it all the same; Tab opens it again; Esc closes it and the mouse is as it
## was before it opened (free flight's captured mouse); a gamepad's shoulder buttons change tabs; paused, Tab closes it and the flight goes on. Prints each step and PASS or FAIL, then quits. Run it in a window
## (--window): headless Godot has no mouse to capture, so its two mouse checks fail there.

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func press(key: Key) -> void:
	var event := InputEventKey.new()
	event.keycode = key
	event.pressed = true
	Input.parse_input_event(event)
	var up := event.duplicate()
	up.pressed = false
	Input.parse_input_event(up)
	await get_tree().process_frame
	await get_tree().process_frame


func pad(button: JoyButton) -> void:
	var event := InputEventJoypadButton.new()
	event.button_index = button
	event.pressed = true
	Input.parse_input_event(event)
	var up := event.duplicate()
	up.pressed = false
	Input.parse_input_event(up)
	await get_tree().process_frame
	await get_tree().process_frame


func check(what: String, ok: bool) -> void:
	print("UI KEYS %s: %s" % ["ok" if ok else "WRONG", what])
	if not ok:
		failures += 1


func run() -> void:
	await get_tree().create_timer(0.5).timeout
	var ui = main.ui
	Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	await press(KEY_TAB)
	check("Tab opens it", ui.is_open)
	check("the mouse free while it's open", Input.mouse_mode == Input.MOUSE_MODE_VISIBLE)
	var widget: Control = ui.first_focus(ui.pages[0])
	widget.grab_focus()
	await get_tree().process_frame
	check("a widget has the focus", get_viewport().gui_get_focus_owner() == widget)
	await press(KEY_TAB)
	check("Tab closes it with a widget focused", not ui.is_open)
	check("no widget left focused", get_viewport().gui_get_focus_owner() == null)
	check("the mouse as it was (captured)", Input.mouse_mode == Input.MOUSE_MODE_CAPTURED)
	await get_tree().create_timer(0.3).timeout
	check("hidden once slid out", not ui.panel.visible)
	await press(KEY_TAB)
	check("Tab opens it again", ui.is_open and ui.panel.visible)
	await press(KEY_ESCAPE)
	check("Esc closes it", not ui.is_open)
	check("Esc left the mouse as it was (captured)", Input.mouse_mode == Input.MOUSE_MODE_CAPTURED)
	await press(KEY_TAB)
	check("Tab opens it after Esc", ui.is_open)
	# A gamepad's shoulder buttons: the next tab, the one before (round from the first to the last)
	var first: int = ui.current_tab()
	await pad(JOY_BUTTON_RIGHT_SHOULDER)
	check("the right shoulder button goes to the next tab", ui.current_tab() == (first + 1) % ui.tab_buttons.size())
	await pad(JOY_BUTTON_LEFT_SHOULDER)
	await pad(JOY_BUTTON_LEFT_SHOULDER)
	check("the left one back, round to the last", ui.current_tab() == posmod(first - 1, ui.tab_buttons.size()))
	check("a widget of that tab focused", ui.pages[ui.current_tab()].is_ancestor_of(get_viewport().gui_get_focus_owner()))
	# Paused (Pause, or Assign waiting for a stick): Tab still closes it, and the flight goes on
	ui.pause_button.button_pressed = true
	check("Pause pauses the flight", get_tree().paused)
	await press(KEY_TAB)
	check("Tab closes it while paused", not ui.is_open)
	check("and the flight goes on", not get_tree().paused)
	print("UI KEYS %s" % ("PASS" if failures == 0 else "FAIL (%d)" % failures))
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
	get_tree().quit()
