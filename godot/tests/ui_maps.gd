extends Node
## The settings panel's two saved layers (main.gd --test=res://tests/ui_maps.gd, with --profile=<a test's own>, which
## it starts over): a change to a map's setting (scope map) is kept for that map only, under its name, and comes back
## when the map is flown again; a change to one of your own (scope user) is kept for every map; a tab's Map Defaults
## puts its settings back to the map's own and forgets them; the Scaling tab's options are greyed while their switches
## are off, all the way up (an axis under Split Axes under Auto Scale); a setting a map was exported without is there at
## its default; a map's card in Maps flies it, and Back to Start flies it again. Prints each step and PASS or FAIL, then
## quits. Headless is fine.

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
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
	ui.change("drone_hud", "ring", false)
	check("your own setting kept for every map", ui.profile["settings"].get("drone_hud", {}).get("ring") == false)
	check("and not for the map", not ui.profile["maps"].get(name, {}).has("drone_hud"))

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
	check("your own settings untouched", ui.profile["settings"].get("drone_hud", {}).get("ring") == false)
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

	# Nothing of this test left in its profile
	ui.profile = {"settings": {}, "maps": {}, "devices": {}, "app": {}}
	ui.write_profile()
	print("UI MAPS %s" % ("PASS" if failures == 0 else "FAIL (%d)" % failures))
	get_tree().quit()
