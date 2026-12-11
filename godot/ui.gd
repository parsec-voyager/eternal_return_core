extends CanvasLayer
## The settings panel (the UI): a translucent "glass" panel that slides in from the right over the flight (Tab, or the
## controller's menu button; Esc closes it), with tabs of settings. Every setting is a property of the scene's, by the
## add-on's own name (settings_schema.json, written from the add-on's definitions by its
## tools/export_settings_schema.py: name, description as the tooltip, default, limits, units, choices), laid out by
## ui_layout.json (tabs, sections, which settings, an option under its feature's switch), and built by kind: a switch,
## a number, a choice, a vector's numbers. A change goes straight to the map (set_setting(): its flight
## is worked out again from the settings), and flying goes on meanwhile (or pauses, with Pause). What's saved, in
## user://profile.json: your own settings, applied on every map (scope user); your changes to a map's own settings, for
## that map (scope map: under "maps", by the map's name; a tab's Map Defaults goes back to the map's own; the HUD's
## displays are kept this way, the app's own among them under the map's "app"); a controller's
## axes and how they're read, for that controller (scope device: under "devices", by its name, applied whenever it's
## the one connected); and Godot's own (the app group: app_changed tells main.gd). The Controller tab's instruments:
## the axes live, Assign (move the stick to give a control its axis), each rate's curve with the stick on it. The tabs
## are a list down the panel's left side, the open one beside it (the user's, 7 December 2026). The Maps
## tab: every map with its picture (taken of its view: user://<profile>_thumbnails/), to fly; back to the start.

const Args := preload("res://args.gd")
const Pads := preload("res://pads.gd")

signal app_changed(id: String, value: Variant)
## Quit pressed twice (main.gd leaves the app)
signal quit_wanted
## The Maps tab: a map to fly (the one flown: back to its start), and a new picture of it wanted (main.gd takes it)
signal map_chosen(path: String)
signal thumbnail_wanted
## The panel's X: the panel shut (main.gd's: in the headset the panel's layer goes with it)
signal shut_wanted

const SCHEMA := "res://settings_schema.json"
const LAYOUT := "res://ui_layout.json"
## Where your settings are saved (a test flight's --profile=<path> keeps its own)
var profile_path := "user://profile.json"
## The panel's width and the space round it, in units of a window UNIT_HEIGHT high (scaled to the window: the panel is
## as much of it at any size or pixel density)
const UNIT_HEIGHT := 1000.0
const WIDTH := 420.0
const MARGIN := 14.0
## The list of the panels down its left side (HUD, Flight, Maps, ...): how wide, the gap to the open panel included.
## The whole panel is WIDTH and this across (FULL): the open panel is as wide as it was with its tabs in a row on top
const LIST := 126.0
## A number's slider is no narrower than this (number_row())
const SLIDER_LEAST := 48.0
const FULL := WIDTH + LIST
const SLIDE_TIME := 0.18
## The glass: its tint, its edge, the text's colors
const GLASS := Color(0.05, 0.06, 0.11, 0.84)
const EDGE := Color(1.0, 1.0, 1.0, 0.09)
const TEXT := Color(0.92, 0.93, 0.97)
const DIM := Color(0.62, 0.64, 0.72)
## The Quest controllers' table (xr.gd's controls): each control, its name, and the actions bound to it (the panel's
## Quest bindings: app settings by action) with what each does; a row this tall
const QUEST_CONTROLS := [
	["right_grip", "Right grip"], ["left_grip", "Left grip"], ["right_trigger", "Right trigger"],
	["left_trigger", "Left trigger"], ["left_y", "Left stick up / down"], ["left_x", "Left stick left / right"],
	["right_y", "Right stick up / down"], ["right_x", "Right stick left / right"], ["a", "A (right)"], ["b", "B (right)"],
	["x", "X (left)"], ["y", "Y (left)"], ["left_stick", "Left stick click"], ["right_stick", "Right stick click"],
	["menu", "Menu (left)"],
]
const QUEST_ACTIONS := {
	"throttle_forward": "Forward throttle: fully, a third",
	"throttle_back": "Back throttle (3D flight mode): fully, a third",
	"scale": "Scale", "roll": "Roll", "pitch": "Pitch", "yaw": "Yaw", "zoom": "Zoom",
	"lens_clip": "Lens clip", "brake": "Brake", "orbit": "Orbit: once on (the turns go round the selection); again off",
	"click": "Click: once on, selecting what's mid-view; again off",
	"next_map": "The next map", "mark": "Test: mark the moment", "specks": "Test: the black-speck check",
}
const QUEST_ROW := 40
## A gamepad's table (gamepad.gd's controls), as the Quest controllers': its throttle a switch, and no test actions
const PAD_CONTROLS := [
	["rb", "Right bumper (RB)"], ["lb", "Left bumper (LB)"], ["right_trigger", "Right trigger (RT)"],
	["left_trigger", "Left trigger (LT)"], ["left_y", "Left stick up / down"], ["left_x", "Left stick left / right"],
	["right_y", "Right stick up / down"], ["right_x", "Right stick left / right"], ["dpad_y", "D-pad up / down"],
	["dpad_x", "D-pad left / right"], ["a", "A"], ["b", "B"], ["x", "X"], ["y", "Y"], ["left_stick", "Left stick click"],
	["right_stick", "Right stick click"], ["back", "View / Back"], ["menu", "Menu / Start"],
]
const PAD_ACTIONS := {
	"throttle_forward": "Forward throttle on (a third); with it on: off",
	"throttle_back": "Back throttle on (3D flight mode: a third); with it on: off",
}

var map
## The map's name (its file's), which its own saved settings go under, and its file
var map_name := ""
var map_path := ""
## Every map there is to fly (main.gd's), and the Maps tab's cards for them (path -> button)
var map_paths: Array[String] = []
var map_cards := {}
var maps_grid: GridContainer
var maps_accent := Color.WHITE
## The schema (group -> id -> entry), the layout, your saved settings (settings: group -> id -> value, for every map;
## maps: map -> group -> id -> value; devices: controller -> group -> id -> value; app: id -> value)
var schema := {}
var layout := {}
var profile := {"settings": {}, "maps": {}, "devices": {}, "app": {}}
## Each setting's widget and what it was made from ({entry, item, row, show: shows a value without sending it back,
## page}); a setting can have more than one (Gravity: the Drone tab's and the Scaling tab's)
var widgets: Array[Dictionary] = []
## The sections shown by what flies: each one's box and its "only" ("joypad", "gamepad" or "quest")
var by_input: Array = []
## The settings groups a kind of map has of its own (its node's; a section "only" for one shows on such a map)
const OWN_GROUPS := ["earth", "mandelbrot"]
## Each tab's line saying where its settings are saved, told again as the map changes (scope_note()): {label, back
## (its Map Defaults, or null), scopes (those of its sections every map shows), own ([group, section name, saved for
## the map] of each section of a map's own)}
var notes: Array[Dictionary] = []
## Each setting's layout item ("group.id"), for where it's saved, and the switch it's under ("group.id" -> "group.id")
var items := {}
var unders := {}
## The values of its switch a setting is shown for, if not just on ("group.id" -> [values]: Angle Limit's flight modes)
var whens := {}
## The settings as they were last shown (for the instruments, drawn every frame)
var shown := {}
## The controller connected (its name: "" for none), and the line saying so
var device_name := ""
var device_label: Label
## Assign: the control being given an axis ("" for none), the axes' positions when it began, its button, its time, and
## whether the flight was paused before it (it pauses while you move the stick)
var learning := ""
## The app setting a radio's panel button is kept in (also what's being learned while its Assign waits), how many
## buttons a controller is looked through for it, each as it was when Assign was pressed, and the row's own label
const RADIO_BUTTON := "radio_panel_button"
const RADIO_BUTTONS := 64
var learn_buttons: Array = []
var radio_button_label: Label
var learn_from: Array[float] = []
var learn_button: Button
var learn_time := 0.0
var paused_before := false
## How far a stick has to move from where it was to be the one Assign takes, and how long Assign waits
const LEARN_TRAVEL := 0.5
const LEARN_WAIT := 10.0
## The instruments redrawn every frame while the panel is open (the axes' bars, the rate curves, the axis rows' bars)
var instruments: Array[Control] = []
## In the headset (OpenXR running): the layout's sections for the Quest controllers ("quest") built (on the screen
## they're left out); those for a radio ("joypad"), a gamepad ("gamepad") and the Quest controllers are shown by what
## flies (app fly_with). The Quest controllers as xr.gd reads them each frame (grips, triggers, sticks, the click's
## switch, the throttle), and a gamepad's as gamepad.gd does
var headset := false
## The number pad: a headset has no keys to type a number with, so a number's value pressed with the pointer opens
## it (on the screen too with a test's --number-pad). What's typed so far, and what takes the number at OK
var pad: PanelContainer
var pad_title: Label
var pad_field: Label
var pad_text := ""
var pad_take := Callable()
var pad_always := false
## The Quit button, and how long its first press still waits for the second (s; 0: not asked)
const QUIT_WAIT := 4.0
var quit_button: Button
var quit_asked := 0.0
## The choice whose list a controller has open (nav_press()), none otherwise
var nav_choice: OptionButton
## The pad's keys by what they say, and what a controller was on when it opened the pad (the focus goes back there)
var pad_keys := {}
var pad_from: Control
var quest_state := {}
var pad_state := {}
## How many of the controller's axes can be mapped (the add-on's NUM_AXES)
const AXES := 8
## A test's controller (tests/ui_controller.gd: Godot can't connect a pretend one), its name and axes in place of a real
## one's while the name is set
var test_device := ""
## A test's "no controller connected", whatever is plugged in
const NO_DEVICE := "-"
var test_axes: Array[float] = []
var is_open := false
## The mouse's mode before the panel opened (given back when it closes)
var mouse_before := Input.MOUSE_MODE_VISIBLE
## A map still loading (its settings not there yet: a big scene's glTF), attached once they are; your settings changed
## and not yet saved (saved SAVE_AFTER s on, not every step of a slider's drag)
var waiting := false
var dirty := false
var since_change := 0.0
const SAVE_AFTER := 0.5
var panel: PanelContainer
var pages: Array[Control] = []
var tab_buttons: Array[Button] = []
## The list the tabs' buttons are in, down the panel's left side, and the setting a controller was last on in each
## panel (page -> the setting: where it comes back to from the list)
var tab_list: VBoxContainer
var tab_left := {}
## Pause, Quit and the X, in a row over the list: the panel's left column with it
var head_buttons: HBoxContainer
var pause_button: Button
var message: Label
var units := 1.0


func _ready() -> void:
	layer = 10
	process_mode = Node.PROCESS_MODE_ALWAYS
	schema = load_schema()
	layout = read_json(LAYOUT)
	var openxr := XRServer.find_interface("OpenXR")
	headset = openxr != null and openxr.is_initialized()
	for entry in layout.get("app", []):
		# A setting whose default differs in the headset (each device keeps its own profile)
		if headset and entry.has("headset_default"):
			entry["default"] = entry["headset_default"]
		# A choice only the headset has (Fly With's Quest controllers)
		if not headset and entry.has("headset_items"):
			entry["items"] = entry["items"].filter(func(pair: Array) -> bool: return not entry["headset_items"].has(pair[0]))
		schema.get_or_add("app", {})[entry["id"]] = entry
	# A map's own settings (ErEarth's "earth" group, ErMandelbrot's "mandelbrot"), described in the layout too
	for group in OWN_GROUPS:
		for entry in layout.get(group, []):
			schema.get_or_add(group, {})[entry["id"]] = entry
	for argument in Args.user():
		if argument.begins_with("--profile="):
			profile_path = argument.trim_prefix("--profile=")
		elif argument == "--number-pad":
			pad_always = true
	var saved = read_json(profile_path)
	if saved is Dictionary:
		profile["settings"] = saved.get("settings", {})
		profile["maps"] = saved.get("maps", {})
		profile["devices"] = saved.get("devices", {})
		profile["app"] = saved.get("app", {})
	build()
	build_pad()
	nav_mark = Panel.new()
	var outline := StyleBoxFlat.new()
	outline.bg_color = Color(1.0, 1.0, 1.0, 0.05)
	outline.set_border_width_all(2)
	outline.border_color = Color(1.0, 1.0, 1.0, 0.9)
	outline.set_corner_radius_all(8)
	nav_mark.add_theme_stylebox_override("panel", outline)
	nav_mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
	nav_mark.visible = false
	add_child(nav_mark)
	get_viewport().size_changed.connect(place)
	place()
	panel.visible = false


func read_json(path: String) -> Variant:
	if not FileAccess.file_exists(path):
		return {}
	var parsed = JSON.parse_string(FileAccess.get_file_as_string(path))
	return parsed if parsed != null else {}


func load_schema() -> Dictionary:
	var out := {}
	var raw = read_json(SCHEMA)
	for group in raw.get("groups", {}):
		out[group] = {}
		for entry in raw["groups"][group]:
			out[group][entry["id"]] = entry
	return out


## The map flown now (name: its file's): your saved settings applied to it, those for every map and then those for it,
## then every widget shown as its settings are
func attach(new_map, name := "", path := "") -> void:
	map = new_map
	map_name = name
	if path != "":
		map_path = path
	waiting = map != null and map.has_method("settings_json") and map.settings_json() == ""
	if map == null or not map.has_method("settings_json") or waiting:
		return
	# A map exported before a setting existed gets it at the add-on's default, as an old .blend opened with a newer
	# add-on does (the map's own settings stay)
	map.fill_settings(JSON.stringify(schema_defaults()))
	for saved in [profile["settings"], profile["maps"].get(map_name, {})]:
		for group in saved:
			# (the app's own kept for a map aren't the map's: told below)
			if group == "app":
				continue
			for id in saved[group]:
				map.set_setting(group, id, JSON.stringify(saved[group][id]))
	# The app's settings that are kept by map (the HUD's lines and readouts): as this map has them
	for key in items:
		if items[key].get("group", "") == "app" and items[key].get("scope", "") == "map":
			app_changed.emit(items[key]["id"], app(items[key]["id"]))
	device_name = connected()
	apply_device()
	refresh()


## Every setting's default in the schema (group -> id -> value), the app's left out (they're Godot's own)
func schema_defaults() -> Dictionary:
	var out := {}
	for group in schema:
		if group == "app":
			continue
		for id in schema[group]:
			if schema[group][id].has("default"):
				out.get_or_add(group, {})[id] = schema[group][id]["default"]
	return out


## An app setting's value: the one kept for this map if it has one (a setting the layout saves by map: the HUD's),
## else yours for every map, else its default
func app(id: String) -> Variant:
	var here: Dictionary = profile["maps"].get(map_name, {}).get("app", {})
	return here[id] if here.has(id) else profile["app"].get(id, schema.get("app", {}).get(id, {}).get("default"))


## The map's settings now (group -> id -> value)
func current() -> Dictionary:
	if map == null or not map.has_method("settings_json"):
		return {}
	var text: String = map.settings_json()
	var parsed = JSON.parse_string(text) if text != "" else null
	return parsed if parsed is Dictionary else {}


func value_of(settings: Dictionary, group: String, id: String) -> Variant:
	if group == "app":
		return app(id)
	return settings.get(group, {}).get(id)


## Whether a setting's switches are all on (the one it's under, and that one's, ...): else it's greyed
func switched_on(settings: Dictionary, key: String) -> bool:
	var child := key
	var parent: String = unders.get(child, "")
	while parent != "":
		var at := parent.split(".")
		var value = value_of(settings, at[0], at[1])
		# (A choice's switch is on unless it's none: the Quest bindings' inverts under their stick)
		var on: bool = value != "" if value is String else (value != null and bool(value))
		if not (value in whens[child] if whens.has(child) else on):
			return false
		child = parent
		parent = unders.get(child, "")
	return true


## A setting changed in the panel: an app setting kept and told; the map's set (its flight worked out again) and, if
## it takes it, saved as yours
func change(group: String, id: String, value: Variant) -> void:
	# (A setting the layout has no widget for is set, not saved: where it's saved is the layout's to say)
	var item: Dictionary = items.get("%s.%s" % [group, id], {})
	if group == "app":
		if item.get("scope", "") == "map" and map_name != "":
			profile["maps"].get_or_add(map_name, {}).get_or_add("app", {})[id] = value
		else:
			profile["app"][id] = value
		save()
		app_changed.emit(id, value)
		refresh()
		return
	if map == null:
		return
	var why: String = map.set_setting(group, id, JSON.stringify(value))
	if why != "":
		message.text = why
		refresh()
		return
	message.text = ""
	if item.get("scope", "") == "user":
		profile["settings"].get_or_add(group, {})[id] = value
		save()
	elif item.get("scope", "") == "map" and map_name != "":
		profile["maps"].get_or_add(map_name, {}).get_or_add(group, {})[id] = value
		save()
	elif item.get("scope", "") == "device" and device_name != "":
		profile["devices"].get_or_add(device_name, {}).get_or_add(group, {})[id] = value
		save()
	refresh()


## A tab's line saying where its settings are saved, for the map flown (settings: its groups now): a section of a
## map's own counts only where it's shown, so the View tab says "for every map" over the Air, Performance, Headset and
## Spectators it shows elsewhere, and on the Earth that its Earth section is kept for the map
func scope_note(note: Dictionary, settings: Dictionary) -> void:
	var scopes: Dictionary = note["scopes"].duplicate()
	var mapped: Array[String] = []
	for o in note["own"]:
		if settings.has(o[0]):
			scopes["map" if o[2] else "user"] = true
			if o[2]:
				mapped.append(o[1])
	var where: Label = note["label"]
	# (a tab of the panel's own buttons, no settings, saves nothing)
	where.get_parent().visible = not scopes.is_empty() and scopes.keys() != [""]
	if note["scopes"].has("map") or (not mapped.is_empty() and not note["scopes"].has("user")):
		where.text = "Saved for this map"
		where.tooltip_text = "Your changes here are kept for the map you're flying, over its own settings"
	elif not mapped.is_empty():
		where.text = "%s saved for this map, the rest for every map" % " and ".join(mapped)
		where.tooltip_text = ("Your changes to the %s settings are kept for the map you're flying, over its own; the "
			+ "rest are kept, and used on every map") % " and ".join(mapped)
	elif scopes.has("device"):
		where.text = "Axes saved for this controller, the rest for every map"
		where.tooltip_text = ("A controller's axes, inverts, deadzones and centered switches are kept for it, and used "
			+ "whenever it's connected; the flight mode and rates are yours on every map")
	else:
		where.text = "Saved for every map"
		where.tooltip_text = "Your changes here are kept, and used on every map"
	if note["back"] != null:
		note["back"].visible = scopes.has("map")


## A tab's settings saved for this map put back to the map's own (as it was exported), and forgotten
func map_defaults(page: Control) -> void:
	if map == null:
		return
	var text: String = map.defaults_json()
	var own = JSON.parse_string(text) if text != "" else null
	var saved: Dictionary = profile["maps"].get(map_name, {})
	for w in widgets:
		var item: Dictionary = w["item"]
		if w["page"] != page or item.get("scope", "") != "map" or not saved.get(item["group"], {}).has(item["id"]):
			continue
		saved[item["group"]].erase(item["id"])
		if saved[item["group"]].is_empty():
			saved.erase(item["group"])
		# Back to what it is without this map's own change: an app setting to yours for every map (or its default);
		# a map's setting to the one kept for every map if there is one (the HUD's were, until 7 December 2026: what
		# was set then is still what every map starts from), else to the map's own
		var everywhere: Dictionary = profile["settings"].get(item["group"], {})
		if item["group"] == "app":
			app_changed.emit(item["id"], app(item["id"]))
		elif everywhere.has(item["id"]):
			map.set_setting(item["group"], item["id"], JSON.stringify(everywhere[item["id"]]))
		elif own is Dictionary and own.get(item["group"], {}).has(item["id"]):
			map.set_setting(item["group"], item["id"], JSON.stringify(own[item["group"]][item["id"]]))
	if saved.is_empty():
		profile["maps"].erase(map_name)
	message.text = ""
	save()
	refresh()


func save() -> void:
	dirty = true
	since_change = 0.0


func _process(delta: float) -> void:
	place_nav_mark()
	if quit_asked > 0.0:
		quit_asked -= delta
		if quit_asked <= 0.0:
			quit_button.text = "Quit"
	if waiting and is_instance_valid(map) and map.settings_json() != "":
		attach(map, map_name)
	# Another controller connected (or the first, found a few frames in): its own settings, else the map's
	var now := connected()
	if now != device_name and map != null and not waiting:
		device_name = now
		apply_device()
		refresh()
	if learning != "":
		learn(delta)
	if is_open:
		# Held at its size: a control grows to fit what it holds and never shrinks back (a wrapped label measured
		# before it has its width is a letter a line, and grew it past the window)
		if panel.size != panel_size():
			panel.size = panel_size()
		for instrument in instruments:
			if instrument.is_visible_in_tree():
				instrument.queue_redraw()
	since_change += delta
	if dirty and since_change >= SAVE_AFTER:
		write_profile()


func write_profile() -> void:
	dirty = false
	var file := FileAccess.open(profile_path, FileAccess.WRITE)
	if file != null:
		file.store_string(JSON.stringify(profile, " "))


## Every widget shown as the settings are now, and options greyed while their feature's switch is off
func refresh() -> void:
	var settings := current()
	shown = settings
	if radio_button_label != null:
		var at := int(app(RADIO_BUTTON))
		radio_button_label.text = "Panel Button: %s" % ("none yet" if at < 0 else "the radio's button %d" % (at + 1))
	# The sections for what flies
	var flying := String(app("fly_with"))
	for pair in by_input:
		# (a section of a map's own, the Earth's or the Mandelbrot's, shows only on such a map)
		# (and one "only" for all but some ways of flying, "!gamepad,quest": hidden while one of those flies)
		var only: String = pair[1]
		pair[0].visible = settings.has(only) if OWN_GROUPS.has(only) else (not flying in only.substr(1).split(",") if only.begins_with("!") else only == flying)
	for note in notes:
		scope_note(note, settings)
	for path in map_cards:
		(map_cards[path] as Button).set_pressed_no_signal(path == map_path)
	if device_label != null:
		device_label.text = (device_name if device_name != "" else "No controller connected") + ("" if device_name == ""
			else ("   (its own settings)" if profile["devices"].has(device_name) else "   (the map's settings)"))
	for w in widgets:
		var item: Dictionary = w["item"]
		var value = value_of(settings, item["group"], item["id"])
		if value != null:
			w["show"].call(value)
		w["row"].modulate.a = 1.0 if switched_on(settings, "%s.%s" % [item["group"], item["id"]]) else 0.45


# ----- opening and closing -----

## The panel's keys: Tab and the controller's menu button open and close it, Esc closes it, a gamepad's shoulder
## buttons go to the tab before or after. Here, not main.gd's: the
## panel goes on while the flight's paused (Pause, Assign); and before its own widgets see them (Tab moves their focus
## otherwise) and fly.gd's (Esc frees the mouse in free flight): a child's _input comes before its parent's
func _input(event: InputEvent) -> void:
	if event is InputEventMouseMotion:
		# (the pointer moved on purpose: a headset's beam on the panel trembles a pixel or two every frame, and the
		# mark went out as soon as a stick had moved it)
		nav_pointer += (event as InputEventMouseMotion).relative.length()
		if nav_pointer > NAV_POINTER:
			nav_on = false
	var key: bool = event is InputEventKey and event.pressed and not event.echo
	if key and event.keycode == KEY_TAB:
		toggle()
	elif key and event.keycode == KEY_ESCAPE and is_open:
		set_open(false)
	elif (event is InputEventJoypadButton or event is InputEventJoypadMotion) and app("fly_with") in ["gamepad", "joypad"]:
		# A gamepad or radio that flies works the panel by its own controls (gamepad.gd: its Panel binding opens it,
		# then nav()), not by Godot's own way with a controller: the event stops here
		pass
	elif event is InputEventJoypadButton and event.pressed and event.button_index == JOY_BUTTON_START:
		toggle(true)
	elif is_open and event is InputEventJoypadButton and event.pressed and event.button_index in [JOY_BUTTON_LEFT_SHOULDER, JOY_BUTTON_RIGHT_SHOULDER]:
		# A gamepad's shoulder buttons: the tab before or after (its d-pad moves between the settings)
		var step := -1 if event.button_index == JOY_BUTTON_LEFT_SHOULDER else 1
		var tab := posmod(current_tab() + step, tab_buttons.size())
		tab_buttons[tab].button_pressed = true
		var first := first_focus(pages[tab])
		if first != null:
			first.grab_focus()
	else:
		return
	get_viewport().set_input_as_handled()


func toggle(by_controller := false) -> void:
	set_open(not is_open, by_controller)


func set_open(open: bool, by_controller := false) -> void:
	if open == is_open:
		return
	is_open = open
	var view := get_viewport().get_visible_rect().size / units
	var tween := create_tween().set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	if open:
		# The mouse free while it's open (free flight captures it), as it was again once it closes
		mouse_before = Input.mouse_mode
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE
		refresh()
		panel.visible = true
		tween.tween_property(panel, "position:x", view.x - FULL - MARGIN, SLIDE_TIME)
		if by_controller:
			var first := first_focus(pages[current_tab()])
			if first != null:
				first.grab_focus()
	else:
		# Hidden once it's slid out, and no widget of it left with the keyboard's focus; an Assign under way given up
		if learning != "":
			stop_learn("")
		pad.visible = false
		nav_on = false
		get_viewport().gui_release_focus()
		tween.tween_property(panel, "position:x", view.x + MARGIN, SLIDE_TIME)
		tween.tween_callback(func() -> void: panel.visible = is_open)
		Input.mouse_mode = mouse_before
		get_tree().paused = false
		pause_button.button_pressed = false


func place() -> void:
	units = clampf(get_viewport().get_visible_rect().size.y / UNIT_HEIGHT, 0.6, 3.0)
	scale = Vector2(units, units)
	var view := get_viewport().get_visible_rect().size / units
	panel.size = panel_size()
	panel.position = Vector2(view.x - FULL - MARGIN if is_open else view.x + MARGIN, MARGIN)


## The panel's size: FULL wide, the window's height less its margins
func panel_size() -> Vector2:
	return Vector2(FULL, get_viewport().get_visible_rect().size.y / units - 2.0 * MARGIN)


func current_tab() -> int:
	for k in range(tab_buttons.size()):
		if tab_buttons[k].button_pressed:
			return k
	return 0


func first_focus(node: Node) -> Control:
	for child in node.get_children(true):
		if not (child is CanvasItem):
			continue
		if child is Control and (child as Control).focus_mode != Control.FOCUS_NONE and (child as Control).visible:
			return child
		var found := first_focus(child)
		if found != null:
			return found
	return null


# ----- worked by a controller -----

## A stick's or d-pad's repeat while it's held: every NAV_SLOW s just past its deadzone, every NAV_FAST pushed all
## the way
const NAV_SLOW := 0.5
const NAV_FAST := 0.08
const NAV_FIRST := 0.35
## The way held and how long till its next step
var nav_held := Vector2i.ZERO
var nav_wait := 0.0
## The mark round the setting a controller is on (an outline over the panel), shown from the first nav() until the
## panel shuts or the mouse moves
var nav_mark: Panel
var nav_on := false
## How far the pointer has moved since a controller's last step (the panel's pixels), and how far hides the mark
var nav_pointer := 0.0
const NAV_POINTER := 40.0
## The pages' scroller: it follows the setting a controller is on (its own follow_focus listens to the viewport it
## was made in, and in the headset the panel is moved to a viewport of its own: there the page never scrolled)
var page_scroll: ScrollContainer


## The panel worked by a controller that flies (gamepad.gd: a gamepad's d-pad or left stick and buttons, a radio's
## two sticks and its click; on the screen and in the headset, where the panel's viewport gets no controller events of
## its own). The sticks only move, and change nothing. The left column is Pause, Quit and the X over the panels'
## list, the open panel beside it: "left" from the open panel goes to the list (onto the panel it is), "right" from
## the list back into the panel, to the setting it left; within the panel left and right go to the thing beside it
## in its row where there is one (a map's card, a vector's next number), and along the top row from Pause to the X.
## "up" and "down" go to the nearest thing that way: in the left column the panel above or below, shown as it's come
## to, or the top row; in the open panel a setting, a map's card. Each of the two columns is a round of its own:
## past its last thing is its first, and before its first its last (nav_wrap()). "press" does what the thing is for:
## a switch flipped, a button pressed, a choice's list opened, a number's pad opened (the number pad's keys are moved
## between and pressed the same way while it's open); on the list, into its panel. "tab_prev" and "tab_next" go to
## the panel before or after from anywhere. What it's on is marked (nav_mark) and scrolled into view. repeat: a held
## stick's further steps (a press isn't one).
func nav(action: String, repeat := false) -> void:
	if not is_open:
		return
	nav_on = true
	nav_pointer = 0.0
	# A choice's list open (nav_press()): up and down move through it, a press takes the one it's on; a tab's button
	# shuts it first
	if nav_choice != null:
		var list := nav_choice.get_popup()
		if not list.visible:
			nav_choice = null
		elif action in ["up", "down"]:
			var on := list.get_focused_item()
			list.set_focused_item(clampi((on if on >= 0 else nav_choice.selected) + (-1 if action == "up" else 1), 0, list.item_count - 1))
			return
		elif action == "press":
			if not repeat:
				var to := list.get_focused_item()
				var choice := nav_choice
				nav_back()
				if to >= 0 and to != choice.selected:
					choice.select(to)
					choice.item_selected.emit(to)
			return
		elif action in ["left", "right"]:
			return
		else:
			nav_back()
	if action in ["tab_prev", "tab_next"]:
		if not pad.visible:
			go_to_tab(current_tab() + (-1 if action == "tab_prev" else 1), true, false)
		return
	# What the sticks move within: the number pad while it's open, else the panel
	var within: Control = pad if pad.visible else panel
	var at: Control = get_viewport().gui_get_focus_owner()
	if at == null or not at.is_visible_in_tree() or not within.is_ancestor_of(at):
		nav_to(pad_keys.get("5") if pad.visible else first_setting(pages[current_tab()]))
		return
	# The left column, Pause, Quit and the X over the panels' list: up and down through it, a panel shown as it's come
	# to, and round its ends; along the top row left and right; from the list right, or a press, into the open panel
	# (to the setting it was left from, if it still shows); a press on Pause, Quit or the X does what it's for
	var left_column: Array = [head_buttons, tab_list]
	var on_list: bool = tab_list.is_ancestor_of(at)
	if within == panel and (on_list or head_buttons.is_ancestor_of(at)):
		if action in ["up", "down"]:
			var to := nav_neighbor(at, action, left_column)
			if to == null and not repeat:
				to = nav_wrap(at, action, left_column)
			if to != null:
				nav_to(to)
				if tab_buttons.has(to):
					(to as Button).button_pressed = true
		elif (action == "right" or (action == "press" and not repeat)) and on_list:
			var page := pages[current_tab()]
			var back: Control = tab_left.get(page)
			nav_to(back if is_instance_valid(back) and back.is_visible_in_tree() else first_setting(page))
		elif action in ["left", "right"]:
			nav_to(nav_neighbor(at, action, left_column))
		elif action == "press" and not repeat:
			nav_press(at)
		return
	if action == "press":
		if not repeat:
			nav_press(at)
		return
	# The open panel is a column of its own (its scroller's things): nothing of the left column's is beside or
	# over one of its settings
	if within == panel and page_scroll.is_ancestor_of(at):
		within = page_scroll
	if action in ["left", "right"]:
		# Left and right change nothing: to the thing beside it in its row where there is one (a map's card, a
		# vector's next number, the pad's keys); with none, left from the open panel is the list, on the panel shown
		var beside := nav_neighbor(at, action, within)
		if beside != null:
			nav_to(beside)
		elif within == page_scroll and action == "left":
			tab_left[pages[current_tab()]] = at
			nav_to(tab_buttons[current_tab()])
		return
	var to := nav_neighbor(at, action, within)
	if to == null and within == page_scroll and not repeat:
		to = nav_wrap(at, action, within)
	nav_to(to)


## Round the end of a column: from its last thing, down is its first, and from its first, up is its last (the left
## column, Pause, Quit and the X with the panels' list, and the open panel each by itself, never one into the other:
## the user's, 7 December 2026). One a push: a stick held at the end stays there. The thing furthest the other way
## within (a part of the panel, or several), the one most in line with at where several are as far (the top row).
func nav_wrap(at: Control, action: String, within: Variant) -> Control:
	var from := at.get_global_rect()
	var best: Control = null
	var least := INF
	var stack: Array = (within as Array).duplicate() if within is Array else [within]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		for child in node.get_children(true):
			if child is CanvasItem and (child as CanvasItem).visible:
				stack.append(child)
		var control := node as Control
		if control == null or control == at or control.focus_mode != Control.FOCUS_ALL or not control.is_visible_in_tree():
			continue
		var to := control.get_global_rect()
		var aside: float = maxf(0.0, maxf(to.position.x - from.end.x, from.position.x - to.end.x))
		# (of several in line with it, the leftmost: the top row's Pause, from the list)
		var cost: float = (to.position.y if action == "down" else -to.end.y) + 1e-3 * aside + 1e-6 * to.position.x
		if cost < least:
			least = cost
			best = control
	return best


## The nearest thing a controller can be on (what takes the keyboard's focus, shown) from at, one way, within a part
## of the panel: up or down, the nearest whose top is under at's middle (or bottom over it), one in line with it before
## one aside; left or right, the nearest beside it in its own row, none if the row ends there. By the things' places
## whether scrolled into view or not (Godot's own neighbor search stops at what a scroller shows: three settings
## down a tab, there was no further). within: a part of the panel, or several (the left column's two).
func nav_neighbor(at: Control, action: String, within: Variant) -> Control:
	var from := at.get_global_rect()
	var middle := from.get_center()
	var best: Control = null
	var least := INF
	var stack: Array = (within as Array).duplicate() if within is Array else [within]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		# (a thing's own inner parts too: a number's box is its spin box's, and with only the things put in the panel
		# looked through, no number could be reached once its slider was gone. Not a window's: a choice's list is one
		# of its inner parts, shut, with places of its own that read as left of everything near the panel's top:
		# left went nowhere there)
		for child in node.get_children(true):
			if child is CanvasItem and (child as CanvasItem).visible:
				stack.append(child)
		var control := node as Control
		if control == null or control == at or control.focus_mode != Control.FOCUS_ALL or not control.is_visible_in_tree():
			continue
		var to := control.get_global_rect()
		var cost := INF
		match action:
			"down", "up":
				var far: float = to.position.y - middle.y if action == "down" else middle.y - to.end.y
				if far >= 0.0:
					# (how far aside of at's width it is: in line with it costs nothing)
					var aside: float = maxf(0.0, maxf(to.position.x - from.end.x, from.position.x - to.end.x))
					cost = far + 4.0 * aside + 1e-3 * to.position.x
			"right", "left":
				var far: float = to.position.x - middle.x if action == "right" else middle.x - to.end.x
				var in_row: bool = to.position.y < from.end.y and from.position.y < to.end.y
				if far >= 0.0 and in_row:
					cost = far
		if cost < least:
			least = cost
			best = control
	return best


## What a press does to the thing a controller is on
func nav_press(at: Control) -> void:
	if at is OptionButton:
		# A choice: its list opened, as a click opens it, on the one it has (nav() moves through it and takes one)
		var option := at as OptionButton
		if option.item_count > 0:
			option.show_popup()
			option.get_popup().set_focused_item(option.selected)
			nav_choice = option
	elif at is BaseButton:
		# As a click does it: a button that stays down or up changed (one of a group: down), then its press told (a
		# map's card is one that stays down, and flies its map on the press: changed alone, nothing flew)
		var button := at as BaseButton
		if button.toggle_mode:
			button.button_pressed = true if button.button_group != null else not button.button_pressed
		button.pressed.emit()
	elif at.has_meta("pad"):
		# A number (its own box, or one of a vector's): typed on the number pad, back here when it shuts
		var of: Array = at.get_meta("pad")
		pad_from = at
		open_pad(of[0], (of[1] as LineEdit).text, of[2])
		nav_to(pad_keys.get("5"))


## A step back by a controller (a gamepad's B): a choice's open list shut with nothing taken, or the number pad shut
## with nothing typed; whether there was one (none: the panel itself is what's shut)
func nav_back() -> bool:
	if nav_choice != null:
		var choice := nav_choice
		nav_choice = null
		if choice.get_popup().visible:
			choice.get_popup().hide()
			nav_to(choice)
			return true
	if pad.visible:
		shut_pad()
		return true
	return false


## The focus given to a setting, scrolled into view
func nav_to(to: Control) -> void:
	if to == null:
		return
	to.grab_focus()
	if page_scroll != null and page_scroll.is_ancestor_of(to):
		page_scroll.ensure_control_visible(to)


## The tab so many along shown (none past the ends unless it goes round), the focus on its first setting or its tab
func go_to_tab(tab: int, around: bool, on_row: bool) -> void:
	tab = posmod(tab, tab_buttons.size()) if around else clampi(tab, 0, tab_buttons.size() - 1)
	tab_buttons[tab].button_pressed = true
	nav_to(tab_buttons[tab] if on_row else first_setting(pages[tab]))


## The first setting of a page to start on: not a plain button (a tab's Map Defaults is its first control)
func first_setting(page: Node) -> Control:
	var stack: Array = [page]
	var plain: Control = null
	while not stack.is_empty():
		var node: Node = stack.pop_front()
		var control := node as Control
		if control != null and control.focus_mode == Control.FOCUS_ALL and control.is_visible_in_tree():
			if control is Button and not (control is OptionButton) and not (control as Button).toggle_mode:
				plain = control if plain == null else plain
			else:
				return control
		var children := node.get_children(true).filter(func(child: Node) -> bool: return child is CanvasItem)
		for k in range(children.size()):
			stack.insert(k, children[k])
	return plain


## The mark kept round the setting that has the focus while a controller works the panel
func place_nav_mark() -> void:
	var at: Control = get_viewport().gui_get_focus_owner() if is_open and nav_on else null
	if at == null or not at.is_visible_in_tree() or not panel.is_ancestor_of(at):
		nav_mark.visible = false
		return
	# (the widget's rectangle in the viewport, in this layer's units)
	var rect := at.get_global_rect()
	nav_mark.position = rect.position - Vector2(6.0, 4.0)
	nav_mark.size = rect.size + Vector2(12.0, 8.0)
	nav_mark.visible = true


## A stick or d-pad's push (x right, y up, each -1 to 1) as steps of nav(): one as it leaves its deadzone (dead: a
## share of its travel), more while it's held, the faster the further it's pushed; the second not before first s (a
## d-pad's: NAV_FIRST)
func nav_sticks(x: float, y: float, delta: float, dead := 0.5, first := 0.0) -> void:
	var way := Vector2i.ZERO
	var push := 0.0
	if absf(y) > dead and absf(y) >= absf(x):
		way = Vector2i(0, 1 if y > 0.0 else -1)
		push = absf(y)
	elif absf(x) > dead:
		way = Vector2i(1 if x > 0.0 else -1, 0)
		push = absf(x)
	if way == Vector2i.ZERO:
		nav_held = way
		return
	var every := lerpf(NAV_SLOW, NAV_FAST, clampf((push - dead) / maxf(1.0 - dead, 1e-6), 0.0, 1.0))
	var again := way == nav_held
	if again:
		nav_wait -= delta
		if nav_wait > 0.0:
			return
	nav_held = way
	# (a d-pad's first repeat waits: it's all the way over at once, and a press as long as a finger's went two steps)
	nav_wait = every if again else maxf(every, first)
	nav("up" if way.y > 0 else ("down" if way.y < 0 else ("right" if way.x > 0 else "left")), again)


# ----- building -----

func build() -> void:
	panel = PanelContainer.new()
	panel.add_theme_stylebox_override("panel", glass(GLASS, 18.0, EDGE))
	add_child(panel)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 10)
	panel.add_child(column)
	# Pause, Quit and the X on the left, over the panels' list (a controller goes round them with it: the user's, 7
	# December 2026), the title on the right
	var head := HBoxContainer.new()
	column.add_child(head)
	head_buttons = HBoxContainer.new()
	head.add_child(head_buttons)
	pause_button = pill("Pause", Color(0.55, 0.6, 0.75))
	pause_button.toggle_mode = true
	pause_button.tooltip_text = "Stop the flight while you change things (it goes on when the panel closes)"
	pause_button.toggled.connect(func(on: bool) -> void: get_tree().paused = on)
	head_buttons.add_child(pause_button)
	# Quit: the app left, at its second press (the first asks: a press meant for Pause or the cross beside it
	# shouldn't end a flight)
	quit_button = pill("Quit", Color(0.8, 0.45, 0.4))
	quit_button.tooltip_text = "Leave the app (press it twice)"
	quit_button.pressed.connect(func() -> void:
		if quit_asked > 0.0:
			quit_wanted.emit()
		else:
			quit_asked = QUIT_WAIT
			quit_button.text = "Quit?")
	head_buttons.add_child(quit_button)
	var shut := pill("✕", Color(0.9, 0.5, 0.5))
	shut.tooltip_text = "Close the panel"
	shut.pressed.connect(func() -> void: shut_wanted.emit())
	head_buttons.add_child(shut)
	var title := Label.new()
	title.text = "Eternal Tide Drone Sim"
	title.add_theme_font_size_override("font_size", 20)
	title.add_theme_color_override("font_color", TEXT)
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	head.add_child(title)
	# The panels' list down the left, each in its own accent color, and the open one beside it
	var body := HBoxContainer.new()
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_theme_constant_override("separation", 12)
	column.add_child(body)
	var bar := VBoxContainer.new()
	bar.custom_minimum_size.x = LIST - 12.0
	bar.add_theme_constant_override("separation", 6)
	body.add_child(bar)
	tab_list = bar
	var group := ButtonGroup.new()
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	page_scroll = scroll
	body.add_child(scroll)
	var stack := VBoxContainer.new()
	stack.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(stack)
	for tab in layout.get("tabs", []):
		var accent := rgb(tab.get("accent", [200, 200, 200]))
		var button := pill(tab["name"], accent)
		button.toggle_mode = true
		button.button_group = group
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		bar.add_child(button)
		tab_buttons.append(button)
		var page := build_page(tab, accent)
		stack.add_child(page)
		pages.append(page)
		button.toggled.connect(func(on: bool) -> void: page.visible = on)
		page.visible = false
	if not tab_buttons.is_empty():
		tab_buttons[0].button_pressed = true
	message = Label.new()
	message.add_theme_color_override("font_color", Color(1.0, 0.55, 0.5))
	message.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	column.add_child(message)
	var hint := Label.new()
	hint.text = "Tab or the menu button: open and close    Left and right: between the list and the open panel    Hover a setting for what it does"
	hint.add_theme_color_override("font_color", DIM)
	hint.add_theme_font_size_override("font_size", 12)
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	column.add_child(hint)


func build_page(tab: Dictionary, accent: Color) -> Control:
	var page := VBoxContainer.new()
	page.add_theme_constant_override("separation", 14)
	# Where its settings are saved: for this map (with the way back to the map's own), or for every map. A section of
	# a map's own (the Earth's, the Mandelbrot's) counts only on such a map (scope_note(), as refresh() shows it)
	var scopes := {}
	var own: Array = []
	for section in tab.get("sections", []):
		var only := String(section.get("only", ""))
		var mapped := false
		for item in section.get("items", []):
			if OWN_GROUPS.has(only):
				mapped = mapped or item.get("scope", "") == "map"
			else:
				scopes[item.get("scope", "")] = true
		if OWN_GROUPS.has(only):
			own.append([only, String(section["name"]), mapped])
	var note := HBoxContainer.new()
	page.add_child(note)
	var where := Label.new()
	where.mouse_filter = Control.MOUSE_FILTER_PASS
	where.add_theme_color_override("font_color", DIM)
	where.add_theme_font_size_override("font_size", 12)
	where.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	note.add_child(where)
	var back: Button = null
	if scopes.has("map") or own.any(func(o: Array) -> bool: return o[2]):
		back = pill("Map Defaults", accent)
		back.tooltip_text = "Put this tab's settings back to the map's own, as it was made, and forget your changes to them here"
		back.pressed.connect(func() -> void: map_defaults(page))
		note.add_child(back)
	notes.append({"label": where, "back": back, "scopes": scopes, "own": own})
	scope_note(notes[-1], {})
	for section in tab.get("sections", []):
		# A section for the headset only (the Quest controllers'): not on the screen
		var only := String(section.get("only", ""))
		if not headset and only == "quest":
			continue
		if headset and only == "screen":
			continue
		var box := PanelContainer.new()
		box.add_theme_stylebox_override("panel", glass(Color(1.0, 1.0, 1.0, 0.04), 12.0, Color(accent, 0.35)))
		page.add_child(box)
		if only != "":
			by_input.append([box, only])
		var rows := VBoxContainer.new()
		rows.add_theme_constant_override("separation", 6)
		box.add_child(rows)
		var header := Label.new()
		header.text = String(section["name"]).to_upper()
		header.add_theme_color_override("font_color", accent)
		header.add_theme_font_size_override("font_size", 12)
		rows.add_child(header)
		for item in section.get("items", []):
			# (a setting of the headset's alone, or of the screen's)
			if item.get("only", "") == ("screen" if headset else "quest"):
				continue
			if item.has("custom"):
				rows.add_child(build_custom(item, accent))
				continue
			var entry: Dictionary = schema.get(item["group"], {}).get(item["id"], {})
			if entry.is_empty():
				continue
			var row := build_row(item, entry, accent, page)
			rows.add_child(row)
	return page


## A setting's row: indented under its feature's switch (and that one's) if it's an option of one, its widget by kind
func build_row(item: Dictionary, entry: Dictionary, accent: Color, page: Control) -> Control:
	var row := HBoxContainer.new()
	row.tooltip_text = entry.get("description", "")
	var key := "%s.%s" % [item["group"], item["id"]]
	items[key] = item
	var under: String = item.get("under", "")
	if under != "":
		unders[key] = under if "." in under else "%s.%s" % [item["group"], under]
		if item.has("when"):
			whens[key] = item["when"]
	var depth := 0
	var parent: String = unders.get(key, "")
	while parent != "":
		depth += 1
		parent = unders.get(parent, "")
	if depth > 0:
		var indent := Control.new()
		indent.custom_minimum_size.x = 22 * depth
		row.add_child(indent)
	var title: String = item.get("text", entry.get("name", item["id"]))
	var show: Callable
	match entry.get("kind", ""):
		"bool":
			var check := CheckButton.new()
			check.text = title
			check.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			check.add_theme_color_override("font_color", TEXT)
			check.add_theme_color_override("font_pressed_color", TEXT)
			check.add_theme_color_override("font_hover_color", accent.lightened(0.3))
			check.toggled.connect(func(on: bool) -> void: change(item["group"], item["id"], on))
			show = func(v: Variant) -> void: check.set_pressed_no_signal(bool(v))
			row.add_child(check)
		"float", "int":
			show = number_row(row, item, entry, accent, title)
		"enum" when item.get("widget", "") == "axis":
			show = axis_row(row, item, entry, accent, title)
		"enum":
			row.add_child(name_label(title))
			var choice := OptionButton.new()
			for option in entry.get("items", []):
				choice.add_item(option[1] if option[1] != "" else "None")
				choice.set_item_metadata(choice.item_count - 1, option[0])
			choice.item_selected.connect(func(k: int) -> void: change(item["group"], item["id"], choice.get_item_metadata(k)))
			show = func(v: Variant) -> void:
				for k in range(choice.item_count):
					if choice.get_item_metadata(k) == v:
						choice.select(k)
			row.add_child(choice)
		"vector":
			# Its name, then its numbers on a line of their own, sharing the panel's width
			var column := VBoxContainer.new()
			column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			row.add_child(column)
			column.add_child(name_label(title))
			var boxes := HBoxContainer.new()
			column.add_child(boxes)
			var factor := shown_factor(entry)
			for k in range(int(entry.get("size", entry.get("default", [0, 0, 0]).size()))):
				var spin := SpinBox.new()
				spin.step = 1.0 if factor != 1.0 else 0.01
				spin.allow_greater = true
				spin.allow_lesser = true
				spin.suffix = "°" if factor != 1.0 else ""
				spin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				spin.custom_minimum_size.x = 0
				spin.value_changed.connect(func(_v: float) -> void: change(item["group"], item["id"], vector_value(boxes, factor)))
				pad_on(spin.get_line_edit(), "%s %d" % [title, k + 1], func(typed: float) -> void: spin.value = typed)
				boxes.add_child(spin)
			show = func(v: Variant) -> void:
				if v is Array:
					for k in range(mini(boxes.get_child_count(), v.size())):
						(boxes.get_child(k) as SpinBox).set_value_no_signal(float(v[k]) * factor)
		_:
			row.add_child(name_label(title))
			show = func(_v: Variant) -> void: pass
	widgets.append({"entry": entry, "item": item, "row": row, "show": show, "page": page})
	return row


func name_label(title: String) -> Label:
	var label := Label.new()
	label.text = title
	label.add_theme_color_override("font_color", TEXT)
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return label


## The units a number is shown in, by its unit (as Blender shows them, in meters and kilograms)
const UNITS := {"LENGTH": " m", "AREA": " m²", "MASS": " kg", "ACCELERATION": " m/s²", "VELOCITY": " m/s"}


## A number's row: its name, and the number itself, which is what's changed: clicked and typed over on the screen (or
## its arrows; a headset's click opens the number pad, which has no keys), a controller's press on it opens the pad,
## (its left and right go to the tab before or after, as on any setting). A number with a real top (Detail's 100) has a
## slider beside it too, and one the layout asks for (item "slider": true, a soft top like Throttle's 100) the same:
## a drag sets it, and what's typed is the exact value, which may pass a soft top (the slider then rests at its end).
## Not a number with no top: one's ends were only its usual range (four times its default: a Zoom Factor's slider
## ended at 8, which is no limit), and read as its limits. A number with real limits can't be typed past them. An angle
## is shown in degrees and a percentage with its sign, as Blender shows them. Returns what shows a value.
func number_row(row: HBoxContainer, item: Dictionary, entry: Dictionary, _accent: Color, title: String) -> Callable:
	row.add_child(name_label(title))
	var factor := shown_factor(entry)
	var logarithmic: bool = item.get("log", false)
	var low = entry.get("soft_min", entry.get("min", 0.0))
	var high = entry.get("soft_max", entry.get("max", maxf(1.0, 4.0 * absf(float(entry.get("default", 1.0))))))
	var send := func(value: float) -> void:
		change(item["group"], item["id"], int(round(value)) if entry.get("kind") == "int" else value)
	var edit: LineEdit
	var spin: SpinBox
	var slider: HSlider
	if logarithmic:
		# Its exact value as text (1e-06 to 3.3e+07 is no range for a spin box's steps)
		edit = LineEdit.new()
		edit.custom_minimum_size.x = 110
		edit.alignment = HORIZONTAL_ALIGNMENT_RIGHT
		edit.text_submitted.connect(func(text: String) -> void:
			if text.is_valid_float():
				send.call(text.to_float())
			else:
				refresh())
		edit.focus_exited.connect(func() -> void:
			if edit.text.is_valid_float():
				send.call(edit.text.to_float()))
		pad_on(edit, title, func(typed: float) -> void: send.call(typed))
		row.add_child(edit)
	else:
		spin = SpinBox.new()
		spin.custom_minimum_size.x = 110
		# (A number with no limit keeps its usual range's ends, and may pass them: a spin box counts its steps from its
		# least value, and counted from -1e12, a step of 0.01 landed 6e-5 off: -9.81 typed was kept as -9.81006)
		spin.min_value = float(entry.get("min", low)) * factor
		spin.max_value = float(entry.get("max", high)) * factor
		spin.allow_lesser = not entry.has("min")
		spin.allow_greater = not entry.has("max")
		spin.step = 1.0 if entry.get("kind") == "int" else pow(10.0, -float(entry.get("precision", 2)))
		spin.suffix = item.get("suffix", "°" if entry.get("subtype", "") == "ANGLE" else ("%" if entry.get("subtype", "") == "PERCENTAGE"
			else UNITS.get(entry.get("unit", ""), " m" if entry.get("subtype", "") == "DISTANCE" else ""))).strip_edges()
		if (entry.has("max") and (entry.has("min") or entry.has("soft_min"))) or item.get("slider", false):
			slider = HSlider.new()
			# (as wide as the row has room for, no less than SLIDER_LEAST: at 150 the rows with one were up to 448 px
			# for the page's 392, the page grew past the panel's edge, and everything at a row's right end was cut off:
			# the title, a controller's Forget and Assign; the user's headset screenshot of 11 December 2026)
			slider.custom_minimum_size = Vector2(SLIDER_LEAST, 24)
			slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			slider.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			slider.min_value = float(low) * factor
			slider.max_value = float(high) * factor
			slider.step = spin.step
			# (the panel is worked by its own presses and the pointer: no focus for the arrow keys and a controller's
			# stick to land on and move a value by accident)
			slider.focus_mode = Control.FOCUS_NONE
			slider.value_changed.connect(func(v: float) -> void: spin.value = v)
			row.add_child(slider)
		spin.value_changed.connect(func(v: float) -> void:
			if slider != null:
				slider.set_value_no_signal(v)
			send.call(v / factor))
		edit = spin.get_line_edit()
		pad_on(edit, title, func(typed: float) -> void: spin.value = typed)
		row.add_child(spin)
	return func(value: Variant) -> void:
		if logarithmic:
			if not edit.has_focus():
				edit.text = String.num_scientific(float(value)) if float(value) < 1e-3 or float(value) >= 1e5 else String.num(float(value), 6)
		else:
			spin.set_value_no_signal(float(value) * factor)
			if slider != null:
				slider.set_value_no_signal(float(value) * factor)


# ----- the number pad -----

## The pad's keys, four a row: the digits, the point, the sign (the exponent's once there's an e), e for a power of ten
## (the scale's 1e-6), back a character, give up, and take the number
const PAD_KEYS := ["7", "8", "9", "⌫", "4", "5", "6", "±", "1", "2", "3", "e", "0", ".", "Cancel", "OK"]


func build_pad() -> void:
	pad = PanelContainer.new()
	pad.add_theme_stylebox_override("panel", glass(Color(0.05, 0.06, 0.11, 0.97), 18.0, Color(1.0, 1.0, 1.0, 0.25)))
	pad.visible = false
	add_child(pad)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 10)
	pad.add_child(column)
	pad_title = name_label("")
	pad_title.add_theme_color_override("font_color", DIM)
	column.add_child(pad_title)
	pad_field = Label.new()
	pad_field.add_theme_font_size_override("font_size", 28)
	pad_field.add_theme_color_override("font_color", TEXT)
	pad_field.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	pad_field.custom_minimum_size.y = 40
	column.add_child(pad_field)
	var grid := GridContainer.new()
	grid.columns = 4
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 8)
	column.add_child(grid)
	for key in PAD_KEYS:
		var button := pill(key, Color(0.45, 0.85, 0.6) if key == "OK" else (Color(0.9, 0.5, 0.5) if key == "Cancel" else Color(0.7, 0.75, 0.9)))
		button.custom_minimum_size = Vector2(76, 56)
		button.add_theme_font_size_override("font_size", 16 if key == "Cancel" else 20)
		button.pressed.connect(func() -> void: pad_key(key))
		grid.add_child(button)
		pad_keys[key] = button


## A number's text opens the pad when it's pressed where there are no keys (a headset; a test's --number-pad): title
## the setting's name, take what's given the number typed (as the text shows it: an angle in degrees)
func pad_on(edit: LineEdit, title: String, take: Callable) -> void:
	# (a controller's press on it opens the pad too: nav_press())
	edit.set_meta("pad", [title, edit, take])
	# (no system keyboard asked for where the pad is: a headset's would cover the view)
	edit.virtual_keyboard_enabled = not (headset or pad_always)
	edit.gui_input.connect(func(event: InputEvent) -> void:
		if (headset or pad_always) and event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
			open_pad(title, edit.text, take)
			edit.accept_event())


func open_pad(title: String, now: String, take: Callable) -> void:
	pad_title.text = "%s (now %s)" % [title, now]
	pad_text = ""
	pad_take = take
	pad_field.text = "_"
	pad.visible = true
	pad.reset_size()
	# Over the panel's middle
	pad.position = panel.position + 0.5 * (panel.size - pad.size)


func pad_key(key: String) -> void:
	match key:
		"OK":
			if pad_text.is_valid_float():
				pad_take.call(pad_text.to_float())
			shut_pad()
			return
		"Cancel":
			shut_pad()
			return
		"⌫":
			pad_text = pad_text.left(-1)
		"±":
			# The exponent's sign once there's one, else the number's
			var at := pad_text.find("e") + 1
			pad_text = pad_text.left(at) + (pad_text.substr(at + 1) if pad_text.substr(at, 1) == "-" else "-" + pad_text.substr(at))
		".":
			if not "." in pad_text and not "e" in pad_text:
				pad_text += "0." if pad_text in ["", "-"] else "."
		"e":
			if not "e" in pad_text and pad_text.trim_prefix("-") != "":
				pad_text += "e"
		_:
			pad_text += key
	pad_field.text = pad_text if pad_text != "" else "_"


## The pad shut: the focus back on what a controller opened it from
func shut_pad() -> void:
	pad.visible = false
	if is_instance_valid(pad_from) and pad_from.is_visible_in_tree() and nav_on:
		pad_from.grab_focus()
	else:
		get_viewport().gui_release_focus()
	pad_from = null


## What a number is shown times: degrees for an angle or a rotation (kept in radians)
func shown_factor(entry: Dictionary) -> float:
	return rad_to_deg(1.0) if entry.get("subtype", "") in ["ANGLE", "EULER"] else 1.0


func vector_value(boxes: HBoxContainer, factor: float) -> Array:
	var out := []
	for spin in boxes.get_children():
		out.append((spin as SpinBox).value / factor)
	return out


# ----- the controller -----

## The controller connected's name, as Godot knows it ("" for none): the first one, the one fly.gd flies with
func connected() -> String:
	if test_device != "":
		return "" if test_device == NO_DEVICE else test_device
	var pads := Pads.connected()
	return Input.get_joy_name(pads[0]) if not pads.is_empty() else ""


## An axis's raw position on the controller connected (0 with none)
func raw_axis(a: int) -> float:
	if test_device != "":
		return test_axes[a] if a >= 0 and a < test_axes.size() else 0.0
	var pads := Pads.connected()
	return Pads.position(pads[0], a) if not pads.is_empty() and a >= 0 else 0.0


## The controller's own settings applied (scope device): those kept for it, the map's own for the rest (a controller
## with nothing kept flies as the map was made)
func apply_device() -> void:
	if map == null:
		return
	var text: String = map.defaults_json()
	var own = JSON.parse_string(text) if text != "" else null
	var kept: Dictionary = profile["devices"].get(device_name, {})
	for key in items:
		var item: Dictionary = items[key]
		if item.get("scope", "") != "device":
			continue
		var group: String = item["group"]
		var id: String = item["id"]
		if kept.get(group, {}).has(id):
			map.set_setting(group, id, JSON.stringify(kept[group][id]))
		elif own is Dictionary and own.get(group, {}).has(id):
			map.set_setting(group, id, JSON.stringify(own[group][id]))


## This controller's settings forgotten: it flies with the map's own again
func forget_device() -> void:
	profile["devices"].erase(device_name)
	apply_device()
	message.text = ""
	save()
	refresh()


## Assign pressed on a control's axis row: the flight paused, and the next stick moved far enough is its axis (pressed
## again: not)
func start_learn(control: String, button: Button) -> void:
	if learning != "":
		stop_learn("")
		return
	if device_name == "":
		message.text = "No controller connected: plug one in to give its axes"
		return
	learning = control
	learn_button = button
	learn_time = 0.0
	learn_from = []
	for a in range(AXES):
		learn_from.append(raw_axis(a))
	paused_before = get_tree().paused
	get_tree().paused = true
	button.text = "Move it"
	message.text = "Move the stick or switch for %s all the way (Assign again: leave it as it is)" % control.capitalize()


func learn(delta: float) -> void:
	learn_time += delta
	if learning == RADIO_BUTTON:
		# The radio's button that changes (a switch flipped either way, a button pressed) is the panel's
		var pads := Pads.connected()
		for b in range(learn_buttons.size()):
			if not pads.is_empty() and Input.is_joy_button_pressed(pads[0], b) != learn_buttons[b]:
				stop_learn("Panel: the radio's button %d" % (b + 1))
				change("app", RADIO_BUTTON, b)
				change("app", "radio_panel", "button")
				return
		if learn_time > LEARN_WAIT:
			stop_learn("No switch or button moved: the panel's left as it was (a radio sends its channels 9 and up as buttons: put the switch on one of those in its mixes)")
		return
	var best := -1
	var most := LEARN_TRAVEL
	for a in range(AXES):
		var moved := absf(raw_axis(a) - learn_from[a])
		if moved > most:
			best = a
			most = moved
	if best >= 0:
		var control := learning
		stop_learn("%s: axis %d" % [control.capitalize(), best])
		change("control_axes", control, str(best))
	elif learn_time > LEARN_WAIT:
		stop_learn("Nothing moved: %s left as it was" % learning.capitalize())


func stop_learn(said: String) -> void:
	learning = ""
	if learn_button != null:
		learn_button.text = "Assign"
	get_tree().paused = paused_before
	message.text = said


## Assign pressed on the radio's Panel Button: the flight paused, and the next of the radio's buttons to change (a
## switch flipped, a button pressed) opens and shuts the panel from then on (pressed again: not)
func start_learn_button(button: Button) -> void:
	if learning != "":
		stop_learn("")
		return
	var pads := Pads.connected()
	if pads.is_empty():
		message.text = "No controller connected: plug the radio in to give its button"
		return
	learning = RADIO_BUTTON
	learn_button = button
	learn_time = 0.0
	learn_buttons = []
	for b in range(RADIO_BUTTONS):
		learn_buttons.append(Input.is_joy_button_pressed(pads[0], b))
	paused_before = get_tree().paused
	get_tree().paused = true
	button.text = "Flip it"
	message.text = "Flip the switch or press the button on the radio that should open the panel (Assign again: leave it as it is)"


## A control's axis row: which axis (none, 0-7), Assign, and a bar showing that axis live
func axis_row(row: HBoxContainer, item: Dictionary, entry: Dictionary, accent: Color, title: String) -> Callable:
	row.add_child(name_label(title))
	var choice := OptionButton.new()
	for option in entry.get("items", []):
		choice.add_item(option[1] if option[1] != "" else "None")
		choice.set_item_metadata(choice.item_count - 1, option[0])
	choice.item_selected.connect(func(k: int) -> void: change(item["group"], item["id"], choice.get_item_metadata(k)))
	row.add_child(choice)
	var assign := pill("Assign", accent)
	assign.tooltip_text = "Press, then move this control's stick or switch on the controller: that axis is taken (the flight waits meanwhile)"
	assign.pressed.connect(func() -> void: start_learn(item["id"], assign))
	row.add_child(assign)
	var bar := Control.new()
	bar.custom_minimum_size = Vector2(54, 22)
	bar.draw.connect(func() -> void:
		var axis_id = shown.get("control_axes", {}).get(item["id"], "none")
		draw_bar(bar, Rect2(Vector2(4, 8), Vector2(bar.size.x - 4, 6)), raw_axis(int(axis_id)) if axis_id != "none" else 0.0,
			accent, axis_id != "none"))
	row.add_child(bar)
	instruments.append(bar)
	return func(v: Variant) -> void:
		for k in range(choice.item_count):
			if choice.get_item_metadata(k) == v:
				choice.select(k)


## A bar for a position from -1 to 1: a track, its center, and the position filled from the center
func draw_bar(on: Control, at: Rect2, x: float, accent: Color, live := true) -> void:
	on.draw_rect(at, Color(1.0, 1.0, 1.0, 0.08))
	var middle := at.position.x + at.size.x * 0.5
	on.draw_line(Vector2(middle, at.position.y - 2), Vector2(middle, at.end.y + 2), Color(1.0, 1.0, 1.0, 0.25))
	if live:
		var end := middle + clampf(x, -1.0, 1.0) * at.size.x * 0.5
		on.draw_rect(Rect2(Vector2(minf(middle, end), at.position.y), Vector2(absf(end - middle), at.size.y)), accent)


## The panel's own instruments (layout "custom"): the controller connected, its axes live, a rate's curve
func build_custom(item: Dictionary, accent: Color) -> Control:
	match item["custom"]:
		"device":
			var line := HBoxContainer.new()
			device_label = name_label("")
			device_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			line.add_child(device_label)
			var forget := pill("Forget", accent)
			forget.tooltip_text = "Forget this controller's own axes and settings: it flies as the map was made"
			forget.pressed.connect(forget_device)
			line.add_child(forget)
			return line
		"radio_button":
			var line := HBoxContainer.new()
			radio_button_label = name_label("")
			line.add_child(radio_button_label)
			var assign := pill("Assign", accent)
			assign.tooltip_text = ("Press, then flip the switch or press the button on the radio that should open and shut the panel. "
				+ "A radio sends its first eight channels as axes and channels 9 and up as buttons: put a spare switch on channel 9 in the radio's mixes first")
			assign.pressed.connect(func() -> void: start_learn_button(assign))
			line.add_child(assign)
			return line
		"axes":
			var bars := Control.new()
			bars.custom_minimum_size = Vector2(0, AXES * 20)
			bars.tooltip_text = "Every axis the controller reports, live, and the controls each one flies"
			bars.draw.connect(func() -> void: draw_axes(bars, accent))
			instruments.append(bars)
			return bars
		"maps":
			maps_accent = accent
			maps_grid = GridContainer.new()
			maps_grid.columns = 2
			maps_grid.add_theme_constant_override("h_separation", 8)
			maps_grid.add_theme_constant_override("v_separation", 8)
			build_maps()
			return maps_grid
		"flight":
			var line := HBoxContainer.new()
			var start := pill("Back to Start", accent)
			start.tooltip_text = "Fly this map again from its start, as it was loaded (your settings for it stay)"
			start.pressed.connect(func() -> void: map_chosen.emit(map_path))
			line.add_child(start)
			var picture := pill("New Thumbnail", accent)
			picture.tooltip_text = "Take the view now as this map's picture in Maps (the panel, HUD and text left out)"
			picture.pressed.connect(func() -> void: thumbnail_wanted.emit())
			line.add_child(picture)
			return line
		"quest", "pad":
			var quest: bool = item["custom"] == "quest"
			var table := Control.new()
			table.custom_minimum_size = Vector2(0, (QUEST_CONTROLS if quest else PAD_CONTROLS).size() * QUEST_ROW + 24)
			table.tooltip_text = "What each %s control does, and each one now" % ("Quest controller" if quest else "gamepad")
			table.draw.connect(func() -> void: draw_bound(table, accent, quest))
			instruments.append(table)
			return table
		"curve":
			var curve := Control.new()
			curve.custom_minimum_size = Vector2(0, 110)
			curve.tooltip_text = "The turn rate (degrees a second) across the stick, as the drone flies it; the dot is the stick now"
			curve.draw.connect(func() -> void: draw_curve(curve, item["axis"], accent))
			instruments.append(curve)
			return curve
	return Control.new()


## The Quest controllers' table (in the headset) or a gamepad's: each control, what it's bound to (the panel's bindings
## for it; the analog controls bound to no throttle add to it), and where it is now (a bar; the click's and orbit's
## controls: their switches)
func draw_bound(on: Control, accent: Color, quest: bool) -> void:
	var font := ThemeDB.fallback_font
	var width := on.size.x
	var prefix := "quest_" if quest else "pad_"
	var controls: Array = QUEST_CONTROLS if quest else PAD_CONTROLS
	var state: Dictionary = quest_state if quest else pad_state
	var actions := {}
	for action in QUEST_ACTIONS:
		if schema["app"].has(prefix + action):
			actions.get_or_add(String(app(prefix + action)), []).append(QUEST_ACTIONS[action] if quest else PAD_ACTIONS.get(action, QUEST_ACTIONS[action]))
	var taken := [String(app(prefix + "throttle_forward")), String(app(prefix + "throttle_back")), String(app(prefix + "brake"))]
	for i in range(controls.size()):
		var id: String = controls[i][0]
		var doing: Array = actions.get(id, []).duplicate()
		if id in ["left_grip", "right_grip", "left_trigger", "right_trigger"] and not taken.has(id):
			doing.append("With a throttle: another third" if quest else "With the throttle on: another third")
		if id == "menu":
			doing.append("This panel, open and shut")
		if quest and id == "right_trigger":
			doing.append("the panel's click")
		elif quest and id == "right_grip":
			doing.append("grabs the panel")
		elif quest and id == "right_y":
			doing.append("scrolls the panel")
		var y := i * QUEST_ROW
		on.draw_string(font, Vector2(0, y + 15), controls[i][1], HORIZONTAL_ALIGNMENT_LEFT, -1, 14, accent)
		on.draw_string(font, Vector2(0, y + 32), "; ".join(doing) if not doing.is_empty() else "(nothing)",
			HORIZONTAL_ALIGNMENT_LEFT, width, 12, DIM)
		var value = state.get(id, null)
		var at := Rect2(width - 90, y + 6, 90, 10)
		var switch := "click" if id == String(app(prefix + "click")) else "orbit" if id == String(app(prefix + "orbit")) else ""
		if switch != "":
			var on_now: bool = state.get(switch, false)
			on.draw_string(font, Vector2(at.position.x, y + 15), "ON" if on_now else "off", HORIZONTAL_ALIGNMENT_RIGHT, 90, 13, accent if on_now else DIM)
		elif value is float:
			on.draw_rect(at, Color(1.0, 1.0, 1.0, 0.08))
			var two_way := id.ends_with("_x") or id.ends_with("_y")
			var middle := at.position.x + (at.size.x / 2.0 if two_way else 0.0)
			var end := middle + clampf(value, -1.0, 1.0) * at.size.x * (0.5 if two_way else 1.0)
			on.draw_rect(Rect2(Vector2(minf(middle, end), at.position.y), Vector2(absf(end - middle), at.size.y)), accent)
		elif value is bool and value:
			on.draw_string(font, Vector2(at.position.x, y + 15), "pressed", HORIZONTAL_ALIGNMENT_RIGHT, 90, 13, accent)
	var throttle: float = state.get("throttle", 0.0)
	on.draw_string(font, Vector2(0, controls.size() * QUEST_ROW + 16),
		"Throttle now: %d%% %s" % [roundi(absf(throttle) * 100.0), "back" if throttle < 0.0 else "forward" if throttle > 0.0 else ""],
		HORIZONTAL_ALIGNMENT_LEFT, -1, 13, TEXT)


## Each axis: its number, the controls it flies, and its position live
func draw_axes(on: Control, accent: Color) -> void:
	var font := ThemeDB.fallback_font
	var names := {}
	for control in shown.get("control_axes", {}):
		var a = shown["control_axes"][control]
		if a != "none":
			names.get_or_add(int(a), []).append(String(control).capitalize())
	for a in range(AXES):
		var y := a * 20.0
		var label := "%d  %s" % [a, ", ".join(names.get(a, []))]
		on.draw_string(font, Vector2(0, y + 14), label, HORIZONTAL_ALIGNMENT_LEFT, 170, 13, TEXT if names.has(a) else DIM)
		draw_bar(on, Rect2(Vector2(180, y + 7), Vector2(on.size.x - 184, 6)), raw_axis(a), accent, device_name != "")


## A rotation axis's rate curve (spec/rates.md: rate = C x + (M - C) |x|^E (E x^5 + (1 - E) x)) over the stick from -1
## to 1, in degrees a second, and the stick now on it (inverted and past the deadzone, as the drone takes it)
func draw_curve(on: Control, axis: String, accent: Color) -> void:
	var rates: Dictionary = shown.get("stick_rates", {})
	var c := float(rates.get(axis + "_center_sensitivity", 0.0))
	var m := float(rates.get(axis + "_max_rate", 0.0))
	var e := float(rates.get(axis + "_expo", 0.0))
	var rate := func(x: float) -> float:
		return c * x + (m - c) * pow(absf(x), e) * (e * pow(x, 5) + (1.0 - e) * x)
	var size := on.size
	var top := maxf(absf(m), 1e-6) * 1.08
	var at := func(x: float, r: float) -> Vector2:
		return Vector2((x + 1.0) * 0.5 * size.x, size.y * 0.5 - r / top * size.y * 0.5)
	on.draw_rect(Rect2(Vector2.ZERO, size), Color(1.0, 1.0, 1.0, 0.03))
	on.draw_line(Vector2(0, size.y * 0.5), Vector2(size.x, size.y * 0.5), Color(1.0, 1.0, 1.0, 0.15))
	on.draw_line(Vector2(size.x * 0.5, 0), Vector2(size.x * 0.5, size.y), Color(1.0, 1.0, 1.0, 0.15))
	var points := PackedVector2Array()
	for k in range(101):
		var x := -1.0 + k * 0.02
		points.append(at.call(x, rate.call(x)))
	on.draw_polyline(points, accent, 2.0, true)
	var font := ThemeDB.fallback_font
	on.draw_string(font, Vector2(6, 14), "%d°/s" % roundi(rad_to_deg(m)), HORIZONTAL_ALIGNMENT_LEFT, -1, 12, DIM)
	on.draw_string(font, Vector2(6, size.y - 6), "center %d°/s, expo %.2f" % [roundi(rad_to_deg(c)), e],
		HORIZONTAL_ALIGNMENT_LEFT, -1, 12, DIM)
	var axis_id = shown.get("control_axes", {}).get(axis, "none")
	if axis_id != "none" and device_name != "":
		var cs: Dictionary = shown.get("control_settings", {})
		var x := raw_axis(int(axis_id)) * (-1.0 if cs.get(axis + "_invert", false) else 1.0)
		var z := float(cs.get(axis + "_deadzone", 10.0)) / 100.0
		if z > 0.0:
			x = signf(x) * clampf((absf(x) - z) / (1.0 - z), 0.0, 1.0)
		on.draw_circle(at.call(x, rate.call(x)), 5.0, Color.WHITE)


# ----- the maps -----

## Where the maps' pictures are kept: beside your profile (a test's profile keeps its own)
func thumbnails_dir() -> String:
	return profile_path.get_basename() + "_thumbnails"


func thumbnail_path(name: String) -> String:
	return "%s/%s.png" % [thumbnails_dir(), name]


func name_of(path: String) -> String:
	return path.get_file().trim_suffix(".json").trim_suffix(".scene").trim_suffix(".earth").trim_suffix(".mandelbrot")


## A card for every map: its picture (once one's taken) and its name; the one flown lit
func build_maps() -> void:
	if maps_grid == null:
		return
	for child in maps_grid.get_children():
		child.queue_free()
	map_cards.clear()
	for path in map_paths:
		var card := pill(name_of(path).replace("_", " "), maps_accent)
		card.toggle_mode = true
		card.custom_minimum_size = Vector2(160, 118)
		card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		card.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		card.vertical_icon_alignment = VERTICAL_ALIGNMENT_TOP
		card.icon_alignment = HORIZONTAL_ALIGNMENT_CENTER
		card.expand_icon = true
		card.tooltip_text = "Fly %s" % name_of(path)
		var picture := thumbnail_path(name_of(path))
		if FileAccess.file_exists(picture):
			var image := Image.load_from_file(picture)
			if image != null:
				card.icon = ImageTexture.create_from_image(image)
		card.set_pressed_no_signal(path == map_path)
		card.pressed.connect(func() -> void:
			card.set_pressed_no_signal(true)
			map_chosen.emit(path))
		maps_grid.add_child(card)
		map_cards[path] = card


## Whether the map flown has a picture yet
func has_thumbnail() -> bool:
	return FileAccess.file_exists(thumbnail_path(map_name))


## A picture of the view (main.gd's, without the panel, HUD or text) kept as the map flown's
func keep_thumbnail(image: Image) -> void:
	DirAccess.make_dir_recursive_absolute(thumbnails_dir())
	image.resize(320, maxi(1, roundi(320.0 * image.get_height() / image.get_width())), Image.INTERPOLATE_LANCZOS)
	image.save_png(thumbnail_path(map_name))
	build_maps()


# ----- the look -----

func rgb(c: Array) -> Color:
	return Color(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0)


func glass(fill: Color, radius: float, edge: Color) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = fill
	box.set_corner_radius_all(int(radius))
	box.set_border_width_all(1)
	box.border_color = edge
	box.set_content_margin_all(14)
	box.shadow_color = Color(0.0, 0.0, 0.0, 0.35)
	box.shadow_size = 10
	return box


## A rounded button in an accent color: outlined, filled while pressed
func pill(text: String, accent: Color) -> Button:
	var button := Button.new()
	button.text = text
	var normal := glass(Color(accent, 0.10), 14.0, Color(accent, 0.6))
	normal.shadow_size = 0
	normal.set_content_margin_all(8)
	normal.content_margin_left = 14
	normal.content_margin_right = 14
	var hover := normal.duplicate()
	hover.bg_color = Color(accent, 0.25)
	var pressed := normal.duplicate()
	pressed.bg_color = Color(accent, 0.85)
	button.add_theme_stylebox_override("normal", normal)
	button.add_theme_stylebox_override("hover", hover)
	button.add_theme_stylebox_override("pressed", pressed)
	button.add_theme_stylebox_override("hover_pressed", pressed)
	button.add_theme_stylebox_override("focus", hover)
	button.add_theme_color_override("font_color", TEXT)
	button.add_theme_color_override("font_pressed_color", Color(0.05, 0.06, 0.1))
	button.add_theme_color_override("font_hover_pressed_color", Color(0.05, 0.06, 0.1))
	return button
