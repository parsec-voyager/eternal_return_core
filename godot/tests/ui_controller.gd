extends Node
## The settings panel's Controller tab (main.gd --test=res://tests/ui_controller.gd, with --profile=<a test's own>,
## which it starts over), with a pretend controller (ui.gd's test_device: Godot can't connect one): Assign pauses the
## flight, takes the axis moved furthest, and gives the flight back; a controller's axis and invert are kept for it, the
## map's own come back for another controller, and its own when it's connected again; Forget goes back to the map's
## own; Assign with nothing moved gives up after its wait, pressed again gives up at once, and with no controller does
## nothing; the rates are kept for every map; Angle Limit is greyed unless the flight mode is Angle. Prints each step
## and PASS or FAIL, then quits. Headless is fine.

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
	# Stuck (a step that errs stops the test before it quits): FAIL, not a run that never ends
	get_tree().create_timer(30.0).timeout.connect(func() -> void:
		print("UI CONTROLLER FAIL (stuck)")
		get_tree().quit(1))
	run.call_deferred()


func check(what: String, ok: bool) -> void:
	print("UI CONTROLLER %s: %s" % ["ok" if ok else "WRONG", what])
	if not ok:
		failures += 1


func setting(ui, group: String, id: String) -> Variant:
	return ui.current().get(group, {}).get(id)


func row_of(ui, group: String, id: String) -> Control:
	for w in ui.widgets:
		if w["item"]["group"] == group and w["item"]["id"] == id:
			return w["row"]
	return null


func frames(n: int) -> void:
	for k in range(n):
		await get_tree().process_frame


func run() -> void:
	await get_tree().create_timer(0.5).timeout
	var ui = main.ui
	ui.profile = {"settings": {}, "maps": {}, "devices": {}, "app": {}}
	# No controller, whatever is plugged into this machine (a pad connected failed the checks below)
	ui.test_device = ui.NO_DEVICE
	await frames(3)
	var own_zoom = setting(ui, "control_axes", "zoom")
	var own_invert = setting(ui, "control_settings", "yaw_invert")
	var button := Button.new()

	# No controller: Assign does nothing
	ui.start_learn("zoom", button)
	check("with no controller, Assign doesn't start", ui.learning == "" and not get_tree().paused)

	# A controller connects: the map's own settings, nothing kept for it yet
	ui.test_device = "Test Radio"
	ui.test_axes.assign([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0])
	await frames(2)
	check("the controller found", ui.device_name == "Test Radio")
	check("its axes are the map's own", setting(ui, "control_axes", "zoom") == own_zoom)

	# Assign: paused while waiting; a small wobble isn't taken, a stick moved all the way is
	ui.start_learn("zoom", button)
	check("Assign pauses the flight", get_tree().paused and ui.learning == "zoom")
	ui.test_axes[2] = 0.3
	await frames(2)
	check("a small wobble isn't taken", ui.learning == "zoom")
	ui.test_axes[6] = 0.9
	await frames(2)
	check("the stick moved all the way is taken (axis 6)", setting(ui, "control_axes", "zoom") == "6")
	check("and the flight goes on", ui.learning == "" and not get_tree().paused)
	check("kept for this controller", ui.profile["devices"].get("Test Radio", {}).get("control_axes", {}).get("zoom") == "6")
	ui.change("control_settings", "yaw_invert", not own_invert)
	check("its invert kept for it too",
		ui.profile["devices"]["Test Radio"].get("control_settings", {}).get("yaw_invert") == (not own_invert))
	check("and not for every map", not ui.profile["settings"].get("control_settings", {}).has("yaw_invert"))

	# Another controller: the map's own; the first again: its own
	ui.test_device = "Other Pad"
	await frames(2)
	check("another controller flies with the map's own axis", setting(ui, "control_axes", "zoom") == own_zoom)
	check("and the map's own invert", setting(ui, "control_settings", "yaw_invert") == own_invert)
	ui.test_device = "Test Radio"
	await frames(2)
	check("the first connected again gets its own back", setting(ui, "control_axes", "zoom") == "6"
		and setting(ui, "control_settings", "yaw_invert") == (not own_invert))

	# Assign given up: nothing moved in its wait, or pressed again
	ui.start_learn("brake", button)
	ui.learn(ui.LEARN_WAIT + 1.0)
	check("nothing moved: Assign gives up", ui.learning == "" and not get_tree().paused)
	ui.start_learn("brake", button)
	ui.start_learn("brake", button)
	check("pressed again: Assign gives up at once", ui.learning == "" and not get_tree().paused)

	# Forget: the map's own again
	ui.forget_device()
	check("Forget: the map's own axis", setting(ui, "control_axes", "zoom") == own_zoom)
	check("and nothing kept for the controller", not ui.profile["devices"].has("Test Radio"))

	# The rates are yours on every map; the flight mode's options greyed unless it uses them
	ui.change("stick_rates", "yaw_expo", 0.3)
	check("a rate kept for every map", ui.profile["settings"].get("stick_rates", {}).get("yaw_expo") == 0.3)
	ui.change("control_settings", "flight_mode", "HORIZON")
	check("Horizon: Auto-Level Strength shown", row_of(ui, "control_settings", "level_strength").modulate.a == 1.0)
	check("Horizon: Angle Limit greyed", row_of(ui, "control_settings", "angle_limit").modulate.a < 1.0)
	ui.change("control_settings", "flight_mode", "ANGLE")
	check("Angle: Angle Limit shown", row_of(ui, "control_settings", "angle_limit").modulate.a == 1.0)

	# Nothing of this test left in its profile
	ui.test_device = ""
	ui.profile = {"settings": {}, "maps": {}, "devices": {}, "app": {}}
	ui.write_profile()
	button.free()
	print("UI CONTROLLER %s" % ("PASS" if failures == 0 else "FAIL (%d)" % failures))
	get_tree().quit()
