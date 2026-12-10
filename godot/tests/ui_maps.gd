extends Node
## The settings panel's two saved layers (main.gd --test=res://tests/ui_maps.gd, with --profile=<a test's own>, which
## it starts over): a change to a map's setting (scope map) is kept for that map only, under its name, and comes back
## when the map is flown again; a change to one of your own (scope user) is kept for every map; the HUD's displays
## are kept by map, the app's own among them; a tab's Map Defaults
## puts its settings back to the map's own and forgets them; the Scaling tab's options are greyed while their switches
## are off, all the way up (an axis under Split Axes under Auto Scale); a setting a map was exported without is there at
## its default; a map's card in Maps flies it, and Back to Start flies it again; each tab says where its settings are
## saved as the map flown has them (the View tab's for every map, its Mandelbrot section's for the map). Prints each
## step and PASS or FAIL, then quits. Headless is fine.

var main
var failures := 0


## Script errors while it runs count against it (a step that erred used to leave the checks after it to pass)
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
	OS.add_logger(errors)
	# Stuck (a step that errs stops the test before it quits): FAIL, not a run that never ends
	get_tree().create_timer(30.0).timeout.connect(func() -> void:
		print("UI MAPS FAIL (stuck)")
		get_tree().quit(1))
	run.call_deferred()


func check(what: String, ok: bool) -> void:
	print("UI MAPS %s: %s" % ["ok" if ok else "WRONG", what])
	if not ok:
		failures += 1


func setting(ui, group: String, id: String) -> Variant:
	return ui.current().get(group, {}).get(id)


func page_named(ui, name: String) -> Control:
	for k in range(ui.tab_buttons.size()):
		if ui.tab_buttons[k].text == name:
			return ui.pages[k]
	return null


## A tab's line saying where its settings are saved, and whether its Map Defaults is shown (the line is the page's
## first child: ui.gd build_page())
func note_text(ui, tab: String) -> String:
	return (page_named(ui, tab).get_child(0).get_child(0) as Label).text


func note_back_shown(ui, tab: String) -> bool:
	var line: Control = page_named(ui, tab).get_child(0)
	return line.get_child_count() > 1 and (line.get_child(1) as Control).visible


func row_of(ui, group: String, id: String) -> Control:
	for w in ui.widgets:
		if w["item"]["group"] == group and w["item"]["id"] == id:
			return w["row"]
	return null


func run() -> void:
	await get_tree().create_timer(0.5).timeout
	var ui = main.ui
	# Start over: nothing saved yet
	ui.profile = {"settings": {}, "maps": {}, "devices": {}, "app": {}}
	var name: String = ui.map_name
	check("the map's name is known (%s)" % name, name != "")
	var own_factor = setting(ui, "control_settings", "loop_factor")
	check("a setting the map was exported without is there at its default (Select Nearest off)",
		setting(ui, "control_settings", "select_nearest") == false)

	# A map's setting: kept for this map only
	ui.change("control_settings", "loop_factor", 16.0)
	check("a map setting changed", setting(ui, "control_settings", "loop_factor") == 16.0)
	check("kept for this map", ui.profile["maps"].get(name, {}).get("control_settings", {}).get("loop_factor") == 16.0)
	check("not for every map", not ui.profile["settings"].get("control_settings", {}).has("loop_factor"))
	# One of your own: kept for every map
	ui.change("control_settings", "flight_mode", "ANGLE")
	check("your own setting kept for every map", ui.profile["settings"].get("control_settings", {}).get("flight_mode") == "ANGLE")
	check("and not for the map", not ui.profile["maps"].get(name, {}).get("control_settings", {}).has("flight_mode"))

	# The HUD's displays: kept for this map only (the user's, 7 December 2026: the horizon's mesh on some maps, off
	# on others), the map's own settings and the app's own alike
	var own_mesh = setting(ui, "control_settings", "horizon_mesh")
	ui.change("control_settings", "horizon_mesh", not own_mesh)
	check("a HUD display changed: kept for this map", ui.profile["maps"].get(name, {}).get("control_settings", {}).get("horizon_mesh") == (not own_mesh)
		and not ui.profile["settings"].get("control_settings", {}).has("horizon_mesh"))
	ui.change("app", "horizon_line", false)
	check("one of the app's (the horizon's line): kept for this map, not for every map",
		ui.profile["maps"].get(name, {}).get("app", {}).get("horizon_line") == false and not ui.profile["app"].has("horizon_line"))
	check("and off on the HUD", main.hud.horizon_parts["line"] == false)
	main.map.set_setting("control_settings", "horizon_mesh", JSON.stringify(own_mesh))
	ui.attach(main.map, "another_map")
	check("another map: the line on, as everywhere else", ui.app("horizon_line") == true and main.hud.horizon_parts["line"] == true)
	check("and the mesh its own", setting(ui, "control_settings", "horizon_mesh") == own_mesh)
	ui.attach(main.map, name)
	check("this map again: the line off, the mesh as changed", ui.app("horizon_line") == false and main.hud.horizon_parts["line"] == false
		and setting(ui, "control_settings", "horizon_mesh") == (not own_mesh))
	# What was kept for every map before the HUD's were by map is still what every map starts from
	ui.profile["settings"]["drone_hud"] = {"ring": false}
	ui.attach(main.map, name)
	check("a HUD display kept for every map before: still where every map starts", setting(ui, "drone_hud", "ring") == false)
	ui.change("drone_hud", "ring", true)
	check("changed here: for this map", ui.profile["maps"].get(name, {}).get("drone_hud", {}).get("ring") == true and ui.profile["settings"]["drone_hud"]["ring"] == false)
	ui.map_defaults(page_named(ui, "HUD"))
	check("the HUD's Map Defaults: the ring as it was for every map, the line on, the mesh the map's own, all forgotten",
		setting(ui, "drone_hud", "ring") == false and ui.app("horizon_line") == true and main.hud.horizon_parts["line"] == true
		and setting(ui, "control_settings", "horizon_mesh") == own_mesh
		and not ui.profile["maps"].get(name, {}).has("app") and not ui.profile["maps"].get(name, {}).has("drone_hud"))
	ui.profile["settings"].erase("drone_hud")
	# Readouts off hides the Engine Stats too (the top left's lines), and its switch is greyed; on again, they're back
	check("the Engine Stats shown", main.readout.visible and main.text_shown)
	ui.change("app", "readouts", false)
	check("Readouts off: the Engine Stats hidden too, their switch greyed", not main.readout.visible and not main.text_shown
		and row_of(ui, "app", "text").modulate.a < 1.0)
	ui.change("app", "readouts", true)
	check("Readouts on again: back", main.readout.visible and row_of(ui, "app", "text").modulate.a == 1.0)
	ui.change("app", "text", false)
	check("the Engine Stats off by their own switch, the readouts on", not main.readout.visible and main.hud.readouts_shown)
	ui.map_defaults(page_named(ui, "HUD"))
	check("Map Defaults: shown again", main.readout.visible)

	# Flown again: the map's own changed back behind the panel's back, then attached as a map is
	main.map.set_setting("control_settings", "loop_factor", JSON.stringify(own_factor))
	ui.attach(main.map, name)
	check("the map's saved setting comes back when it's flown again",
		setting(ui, "control_settings", "loop_factor") == 16.0)
	ui.attach(main.map, "another_map")
	check("another map's settings don't carry it", ui.profile["maps"].get("another_map", {}).is_empty())
	ui.attach(main.map, name)

	# Greyed all the way up: an axis under Split Axes under Auto Scale
	ui.change("control_settings", "auto_scale_split_axes", true)
	ui.change("control_settings", "auto_scale", false)
	check("an axis greyed while Auto Scale is off", row_of(ui, "control_settings", "auto_scale_x").modulate.a < 1.0)
	ui.change("control_settings", "auto_scale", true)
	check("and shown once it's on", row_of(ui, "control_settings", "auto_scale_x").modulate.a == 1.0)
	check("Gravity's To Mesh greyed with no gravity (a switch in another group)",
		setting(ui, "drone_physics", "gravity") != 0.0 or row_of(ui, "control_settings", "gravity_mesh").modulate.a < 1.0)

	# Map Defaults on the Scaling tab: its settings back to the map's own, and forgotten; the Flight tab's kept
	ui.change("control_settings", "auto_brake", true)
	ui.map_defaults(page_named(ui, "Scaling"))
	check("Map Defaults puts the loop factor back to the map's own (%s)" % own_factor,
		setting(ui, "control_settings", "loop_factor") == own_factor)
	check("and forgets it", not ui.profile["maps"].get(name, {}).get("control_settings", {}).has("loop_factor"))
	check("another tab's change for the map kept",
		ui.profile["maps"].get(name, {}).get("control_settings", {}).get("auto_brake") == true)
	check("your own settings untouched", ui.profile["settings"].get("control_settings", {}).get("flight_mode") == "ANGLE")
	ui.map_defaults(page_named(ui, "Flight"))
	check("nothing left saved for the map", not ui.profile["maps"].has(name))

	# A number with the log slider: its exact value as text, the slider in powers of ten
	ui.change("control_settings", "min_scale", 0.001)
	check("Min Scale set to 0.001", is_equal_approx(setting(ui, "control_settings", "min_scale"), 0.001))
	ui.map_defaults(page_named(ui, "Scaling"))

	# The Maps tab: a card flies its map; Back to Start flies the one flown again from its start
	var other := "res://maps/plane_2x2_strapwork.json"
	ui.map_cards[other].emit_signal("pressed")
	await get_tree().create_timer(0.3).timeout
	check("a map's card flies it", main.map_path == other and ui.map_name == "plane_2x2_strapwork")
	check("its card lit, the last one's not", ui.map_cards[other].button_pressed
		and not ui.map_cards["res://maps/%s.json" % name].button_pressed)
	var flown = main.map
	ui.map_chosen.emit(ui.map_path)
	await get_tree().create_timer(0.3).timeout
	check("Back to Start loads the map again", main.map != flown and main.map_path == other)

	# Where each tab's settings are saved, as the map flown has them: the View tab's are yours for every map, but on a
	# map with a section of its own (the Mandelbrot's: kept for the map), which is told apart
	check("the View tab on a surface map: saved for every map, no Map Defaults",
		note_text(ui, "View") == "Saved for every map" and not note_back_shown(ui, "View"))
	check("the Scaling tab: saved for this map",
		note_text(ui, "Scaling") == "Saved for this map" and note_back_shown(ui, "Scaling"))
	var mandelbrot := "res://maps/mandelbrot.mandelbrot.json"
	if FileAccess.file_exists(mandelbrot):
		main.load_map(mandelbrot)
		await get_tree().create_timer(0.5).timeout
		check("the View tab on the Mandelbrot: its own section for this map (%s)" % note_text(ui, "View"),
			note_text(ui, "View") == "Mandelbrot saved for this map, the rest for every map" and note_back_shown(ui, "View"))
		main.load_map(other)
		await get_tree().create_timer(0.3).timeout
		check("and back on a surface map: for every map again", note_text(ui, "View") == "Saved for every map")
	else:
		check("the Mandelbrot map is there to fly (%s)" % mandelbrot, false)

	# Nothing of this test left in its profile
	ui.profile = {"settings": {}, "maps": {}, "devices": {}, "app": {}}
	ui.write_profile()
	OS.remove_logger(errors)
	print("UI MAPS %s" % ("PASS" if failures == 0 and errors.found == 0 else "FAIL (%d wrong, %d errors)" % [failures, errors.found]))
	get_tree().quit()
