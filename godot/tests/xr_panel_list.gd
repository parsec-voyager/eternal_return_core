extends Node
## The panel's list in the headset, worked by a radio's sticks, and what the HUD tab keeps by map (main.gd
## --map=<a surface map> --test=res://tests/xr_panel_list.gd --profile=<a test's own>, via tools/quest_test.sh): a
## radio flying (gamepad.gd fed a test's sticks: none need be connected), its stick command opens the panel in
## front of the head; a stick left from a setting goes to the panels' list, down it shows each panel and goes
## round from the last by Pause (the top row is the left column's) to the first, right comes back into the panel,
## and up from the panel's first thing goes round to its last; the Quest controllers' sticks and buttons the same way (xr.gd fed a test's controls). Then the HUD's
## displays: the horizon's mesh turned off on this map stays as it was on another and is
## off again back here; Readouts off hides the Engine Stats too (the headset's text). Pictures ("XR SHOT") of the
## panel on the list, and of the view with the readouts off and on. Prints each step, then XR LIST PASS or FAIL.

var main
var failures := 0


class Errors extends Logger:
	var found := 0

	func _log_error(_function: String, _file: String, _line: int, _code: String, _rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type != Logger.ERROR_TYPE_WARNING:
			found += 1

	func _log_message(_message: String, _error: bool) -> void:
		pass


var errors := Errors.new()


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	run.call_deferred()


func check(what: String, ok: bool, got = null) -> void:
	print("XR LIST %s: %s%s" % ["ok" if ok else "WRONG", what, "" if ok or got == null else " (got %s)" % [got]])
	if not ok:
		failures += 1


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## A stick pushed a third of the way and let go: [right x, right y, left y, left x]
func push(sticks: Array) -> void:
	main.gamepad.test_sticks = sticks
	await wait(0.12)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await wait(0.2)


func on() -> Control:
	return main.ui.get_viewport().gui_get_focus_owner()


## The Quest controllers' controls held a moment and let go (xr.gd's test_inputs, by quest_inputs()' names)
func hold(controls: Dictionary) -> void:
	main.xr.test_inputs = controls
	await wait(0.15)
	main.xr.test_inputs = {}
	await wait(0.25)


## The panel worked by the Quest controllers: the menu button opens it, either stick moves through it (left to the
## list, down it and round, right into the panel), A flips the switch it's on and X flips it back, B shuts a
## choice's list and then the panel, and is no press of the flight's after
func quest() -> void:
	var ui = main.ui
	var flew = ui.app("fly_with")
	ui.change("app", "fly_with", "quest")
	await wait(0.4)
	await hold({"menu": true})
	check("Quest controllers: the menu button opens the panel", ui.is_open and main.xr.panel_layer.visible, ui.is_open)
	await hold({"right_y": -0.4})
	var setting: Control = on()
	check("the right stick down: on a setting of the open panel", setting != null and ui.pages[ui.current_tab()].is_ancestor_of(setting), setting)
	check("marked", ui.nav_on and ui.nav_mark.visible, [ui.nav_on, ui.nav_mark.visible])
	var tab: int = ui.current_tab()
	await hold({"left_x": -0.4})
	check("the left stick left: the panels' list, on the panel shown", on() == ui.tab_buttons[tab], on())
	var last: int = ui.tab_buttons.size() - 1
	for _k in range(last - tab + 2):
		await hold({"left_y": -0.4})
	check("down the list, round its end by Pause: the first panel, shown", ui.current_tab() == 0 and on() == ui.tab_buttons[0], [ui.current_tab(), on()])
	var hud_tab := -1
	for k in range(ui.tab_buttons.size()):
		if ui.tab_buttons[k].text == "HUD":
			hud_tab = k
	for _k in range(hud_tab):
		await hold({"right_y": -0.4})
	await hold({"right_x": 0.4})
	var switch: Control = on()
	check("down to HUD and right: on its first switch", ui.current_tab() == hud_tab and switch is CheckButton and ui.pages[hud_tab].is_ancestor_of(switch), [ui.current_tab(), switch])
	if switch is CheckButton:
		var was: bool = (switch as CheckButton).button_pressed
		await hold({"a": true})
		check("A: the switch flipped", (switch as CheckButton).button_pressed != was, (switch as CheckButton).button_pressed)
		await hold({"x": true})
		check("X: flipped back", (switch as CheckButton).button_pressed == was, (switch as CheckButton).button_pressed)
	print("XR SHOT quest_on_switch")
	await wait(2.5)
	var path: String = main.map_path
	var clicked: bool = main.xr.binds.clicked
	main.xr.test_inputs = {"b": true}
	await wait(0.6)
	check("B: the panel shuts", not ui.is_open and not main.xr.panel_layer.visible, ui.is_open)
	check("and held on, it's no press of the flight's (the map and the click as they were)", main.map_path == path and main.xr.binds.clicked == clicked, [main.map_path, main.xr.binds.clicked])
	main.xr.test_inputs = {}
	await wait(0.4)
	ui.change("app", "fly_with", flew)
	await wait(0.3)


func run() -> void:
	# (the headset's log is followed from a few seconds in)
	await wait(9.0)
	OS.add_logger(errors)
	var ui = main.ui
	ui.change("app", "fly_with", "joypad")
	await wait(0.3)
	# The radio's stick command: both sticks down and inward, held
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await wait(1.2)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await wait(0.8)
	check("the radio's stick command opens the panel, in front of the head", ui.is_open and (main.xr == null or main.xr.panel_layer.visible), [ui.is_open])
	await push([0.0, -0.3, 0.0, 0.0])
	var setting: Control = on()
	check("a stick down: on a setting of the open panel", setting != null and ui.pages[ui.current_tab()].is_ancestor_of(setting), setting)
	var tab: int = ui.current_tab()
	await push([0.0, 0.0, 0.0, -0.3])
	check("a stick left: the panels' list, on the panel shown", on() == ui.tab_buttons[tab], on())
	var last: int = ui.tab_buttons.size() - 1
	for _k in range(last - tab):
		await push([0.0, -0.3, 0.0, 0.0])
	check("down the list to its last panel, shown", ui.current_tab() == last and on() == ui.tab_buttons[last], [ui.current_tab(), on()])
	await push([0.0, -0.3, 0.0, 0.0])
	check("down once more: round to Pause, over the list", on() == ui.pause_button and ui.current_tab() == last, [ui.current_tab(), on()])
	await push([0.0, -0.3, 0.0, 0.0])
	check("and down: the first panel, shown", ui.current_tab() == 0 and on() == ui.tab_buttons[0], [ui.current_tab(), on()])
	await push([0.0, 0.3, 0.0, 0.0])
	await push([0.0, 0.3, 0.0, 0.0])
	check("up twice from the first: Pause, then round to the last", ui.current_tab() == last and on() == ui.tab_buttons[last], [ui.current_tab(), on()])
	await push([0.0, 0.0, 0.0, -0.3])
	check("left on the list: nowhere", on() == ui.tab_buttons[last], on())
	# To the HUD's panel on the list, for the picture, and into it
	var hud_tab := -1
	for k in range(ui.tab_buttons.size()):
		if ui.tab_buttons[k].text == "HUD":
			hud_tab = k
	for _k in range(last - hud_tab):
		await push([0.0, 0.3, 0.0, 0.0])
	check("up the list to HUD, shown", ui.current_tab() == hud_tab and on() == ui.tab_buttons[hud_tab], [ui.current_tab(), on()])
	print("XR SHOT list_on_hud")
	await wait(2.5)
	await push([0.0, 0.0, 0.0, 0.3])
	var first: Control = on()
	check("a stick right: into the HUD's panel", first != null and ui.pages[hud_tab].is_ancestor_of(first), first)
	await push([0.0, 0.0, 0.0, 0.3])
	check("right again: nowhere (no round sideways)", on() == first, on())
	var top: Control = first
	for _k in range(6):
		await push([0.0, 0.3, 0.0, 0.0])
		if on() == top or ui.pages[hud_tab].is_ancestor_of(on()) and on().global_position.y > top.global_position.y:
			break
		top = on()
	check("up from the panel's first thing: round to its last, not the top row", ui.pages[hud_tab].is_ancestor_of(on()) and on() != first, on())
	print("XR SHOT panel_bottom")
	await wait(2.5)
	# The panel shut by the command again
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await wait(1.2)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await wait(0.6)
	check("the command again shuts it", not ui.is_open, ui.is_open)
	main.gamepad.test_sticks = []

	# The Quest controllers' sticks and buttons work it too (a headset's: xr.gd, fed a test's controls)
	if main.xr != null:
		await quest()

	# The HUD's displays by map
	var here: String = main.map_path
	var mesh_was = ui.current().get("control_settings", {}).get("horizon_mesh")
	ui.change("control_settings", "horizon_mesh", not mesh_was)
	ui.change("app", "horizon_rings", false)
	var other := "res://maps/plane_2x2_strapwork.json" if not here.ends_with("plane_2x2_strapwork.json") else "res://maps/torus_strapwork.json"
	main.load_map(other)
	await wait(4.0)
	var mesh_there = ui.current().get("control_settings", {}).get("horizon_mesh")
	check("another map: the horizon's rings on there", main.hud.horizon_parts["rings"] == true and ui.app("horizon_rings") == true, main.hud.horizon_parts)
	main.load_map(here)
	await wait(4.0)
	check("back: the mesh as changed here, the rings off (the other map's mesh was its own: %s)" % mesh_there,
		ui.current().get("control_settings", {}).get("horizon_mesh") == (not mesh_was) and main.hud.horizon_parts["rings"] == false, [ui.current().get("control_settings", {}).get("horizon_mesh"), main.hud.horizon_parts])
	# Readouts off: the Engine Stats (the headset's text) hidden too
	ui.change("app", "readouts", false)
	await wait(0.5)
	check("Readouts off: the Engine Stats hidden too", not main.text_shown and not main.hud.readouts_shown, [main.text_shown, main.hud.readouts_shown])
	print("XR SHOT readouts_off")
	await wait(2.5)
	ui.change("app", "readouts", true)
	await wait(0.5)
	check("on again: back", main.text_shown and main.hud.readouts_shown, [main.text_shown, main.hud.readouts_shown])
	print("XR SHOT readouts_on")
	await wait(2.5)
	for k in range(ui.pages.size()):
		ui.map_defaults(ui.pages[k])
	OS.remove_logger(errors)
	print("XR LIST %s: %d wrong, %d errors" % ["PASS" if failures == 0 and errors.found == 0 else "FAIL", failures, errors.found])
