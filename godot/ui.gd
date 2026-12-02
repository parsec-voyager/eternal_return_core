extends CanvasLayer
## The settings panel (the UI): a translucent "glass" panel that slides in from the right over the flight (Tab, or the
## controller's menu button; Esc closes it), with tabs of settings. Every setting is a property of the scene's, by the
## add-on's own name (settings_schema.json, written from the add-on's definitions by its
## tools/export_settings_schema.py: name, description as the tooltip, default, limits, units, choices), laid out by
## ui_layout.json (tabs, sections, which settings, an option under its feature's switch), and built by kind: a switch,
## a slider with its number, a choice, a vector's numbers. A change goes straight to the map (set_setting(): its flight
## is worked out again from the settings), and flying goes on meanwhile (or pauses, with Pause). What's saved, in
## user://profile.json: your own settings, applied on every map (scope user); your changes to a map's own settings, for
## that map (scope map: under "maps", by the map's name; a tab's Map Defaults goes back to the map's own); and Godot's
## own (the app group: app_changed tells main.gd).

signal app_changed(id: String, value: Variant)

const SCHEMA := "res://settings_schema.json"
const LAYOUT := "res://ui_layout.json"
## Where your settings are saved (a test flight's --profile=<path> keeps its own)
var profile_path := "user://profile.json"
## The panel's width and the space round it, in units of a window UNIT_HEIGHT high (scaled to the window: the panel is
## as much of it at any size or pixel density)
const UNIT_HEIGHT := 1000.0
const WIDTH := 420.0
const MARGIN := 14.0
const SLIDE_TIME := 0.18
## The glass: its tint, its edge, the text's colors
const GLASS := Color(0.05, 0.06, 0.11, 0.84)
const EDGE := Color(1.0, 1.0, 1.0, 0.09)
const TEXT := Color(0.92, 0.93, 0.97)
const DIM := Color(0.62, 0.64, 0.72)

var map
## The map's name (its file's), which its own saved settings go under
var map_name := ""
## The schema (group -> id -> entry), the layout, your saved settings (settings: group -> id -> value, for every map;
## maps: map -> group -> id -> value; app: id -> value)
var schema := {}
var layout := {}
var profile := {"settings": {}, "maps": {}, "app": {}}
## Each setting's widget and what it was made from ({entry, item, row, show: shows a value without sending it back,
## page}); a setting can have more than one (Gravity: the Drone tab's and the Scaling tab's)
var widgets: Array[Dictionary] = []
## Each setting's layout item ("group.id"), for where it's saved, and the switch it's under ("group.id" -> "group.id")
var items := {}
var unders := {}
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
var pause_button: Button
var message: Label
var units := 1.0


func _ready() -> void:
	layer = 10
	process_mode = Node.PROCESS_MODE_ALWAYS
	schema = load_schema()
	layout = read_json(LAYOUT)
	for entry in layout.get("app", []):
		schema.get_or_add("app", {})[entry["id"]] = entry
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--profile="):
			profile_path = argument.trim_prefix("--profile=")
	var saved = read_json(profile_path)
	if saved is Dictionary:
		profile["settings"] = saved.get("settings", {})
		profile["maps"] = saved.get("maps", {})
		profile["app"] = saved.get("app", {})
	build()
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
func attach(new_map, name := "") -> void:
	map = new_map
	map_name = name
	waiting = map != null and map.has_method("settings_json") and map.settings_json() == ""
	if map == null or not map.has_method("settings_json") or waiting:
		return
	# A map exported before a setting existed gets it at the add-on's default, as an old .blend opened with a newer
	# add-on does (the map's own settings stay)
	map.fill_settings(JSON.stringify(schema_defaults()))
	for saved in [profile["settings"], profile["maps"].get(map_name, {})]:
		for group in saved:
			for id in saved[group]:
				map.set_setting(group, id, JSON.stringify(saved[group][id]))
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


## An app setting's value (yours, else its default)
func app(id: String) -> Variant:
	return profile["app"].get(id, schema.get("app", {}).get(id, {}).get("default"))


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
	var parent: String = unders.get(key, "")
	while parent != "":
		var at := parent.split(".")
		if not value_of(settings, at[0], at[1]):
			return false
		parent = unders.get(parent, "")
	return true


## A setting changed in the panel: an app setting kept and told; the map's set (its flight worked out again) and, if
## it takes it, saved as yours
func change(group: String, id: String, value: Variant) -> void:
	# (A setting the layout has no widget for is set, not saved: where it's saved is the layout's to say)
	var item: Dictionary = items.get("%s.%s" % [group, id], {})
	if group == "app":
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
	refresh()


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
		if own is Dictionary and own.get(item["group"], {}).has(item["id"]):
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
	if waiting and is_instance_valid(map) and map.settings_json() != "":
		attach(map)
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
	for w in widgets:
		var item: Dictionary = w["item"]
		var value = value_of(settings, item["group"], item["id"])
		if value != null:
			w["show"].call(value)
		w["row"].modulate.a = 1.0 if switched_on(settings, "%s.%s" % [item["group"], item["id"]]) else 0.45


# ----- opening and closing -----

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
		tween.tween_property(panel, "position:x", view.x - WIDTH - MARGIN, SLIDE_TIME)
		if by_controller:
			var first := first_focus(pages[current_tab()])
			if first != null:
				first.grab_focus()
	else:
		# Hidden once it's slid out, and no widget of it left with the keyboard's focus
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
	panel.size = Vector2(WIDTH, view.y - 2.0 * MARGIN)
	panel.position = Vector2(view.x - WIDTH - MARGIN if is_open else view.x + MARGIN, MARGIN)


func current_tab() -> int:
	for k in range(tab_buttons.size()):
		if tab_buttons[k].button_pressed:
			return k
	return 0


func first_focus(node: Node) -> Control:
	for child in node.get_children():
		if child is Control and (child as Control).focus_mode != Control.FOCUS_NONE and (child as Control).visible:
			return child
		var found := first_focus(child)
		if found != null:
			return found
	return null


# ----- building -----

func build() -> void:
	panel = PanelContainer.new()
	panel.add_theme_stylebox_override("panel", glass(GLASS, 18.0, EDGE))
	add_child(panel)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 10)
	panel.add_child(column)
	# The title, and Pause
	var head := HBoxContainer.new()
	column.add_child(head)
	var title := Label.new()
	title.text = "Eternal Return"
	title.add_theme_font_size_override("font_size", 20)
	title.add_theme_color_override("font_color", TEXT)
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	pause_button = pill("Pause", Color(0.55, 0.6, 0.75))
	pause_button.toggle_mode = true
	pause_button.tooltip_text = "Stop the flight while you change things (it goes on when the panel closes)"
	pause_button.toggled.connect(func(on: bool) -> void: get_tree().paused = on)
	head.add_child(pause_button)
	# The tabs, each in its own accent color
	var bar := HFlowContainer.new()
	bar.add_theme_constant_override("h_separation", 6)
	bar.add_theme_constant_override("v_separation", 6)
	column.add_child(bar)
	var group := ButtonGroup.new()
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	column.add_child(scroll)
	var stack := VBoxContainer.new()
	stack.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(stack)
	for tab in layout.get("tabs", []):
		var accent := rgb(tab.get("accent", [200, 200, 200]))
		var button := pill(tab["name"], accent)
		button.toggle_mode = true
		button.button_group = group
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
	hint.text = "Tab or the menu button: open and close    Hover a setting for what it does"
	hint.add_theme_color_override("font_color", DIM)
	hint.add_theme_font_size_override("font_size", 12)
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	column.add_child(hint)


func build_page(tab: Dictionary, accent: Color) -> Control:
	var page := VBoxContainer.new()
	page.add_theme_constant_override("separation", 14)
	# Where its settings are saved: for this map (with the way back to the map's own), or for every map
	var scopes := {}
	for section in tab.get("sections", []):
		for item in section.get("items", []):
			scopes[item.get("scope", "")] = true
	var note := HBoxContainer.new()
	page.add_child(note)
	var where := Label.new()
	where.text = "Saved for this map" if scopes.has("map") else "Saved for every map"
	where.tooltip_text = ("Your changes here are kept for the map you're flying, over its own settings" if scopes.has("map")
		else "Your changes here are kept, and used on every map")
	where.mouse_filter = Control.MOUSE_FILTER_PASS
	where.add_theme_color_override("font_color", DIM)
	where.add_theme_font_size_override("font_size", 12)
	where.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	note.add_child(where)
	if scopes.has("map"):
		var back := pill("Map Defaults", accent)
		back.tooltip_text = "Put this tab's settings back to the map's own, as it was made, and forget your changes to them here"
		back.pressed.connect(func() -> void: map_defaults(page))
		note.add_child(back)
	for section in tab.get("sections", []):
		var box := PanelContainer.new()
		box.add_theme_stylebox_override("panel", glass(Color(1.0, 1.0, 1.0, 0.04), 12.0, Color(accent, 0.35)))
		page.add_child(box)
		var rows := VBoxContainer.new()
		rows.add_theme_constant_override("separation", 6)
		box.add_child(rows)
		var header := Label.new()
		header.text = String(section["name"]).to_upper()
		header.add_theme_color_override("font_color", accent)
		header.add_theme_font_size_override("font_size", 12)
		rows.add_child(header)
		for item in section.get("items", []):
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


## A number's row: its name, a slider over its soft range (else its limits; with log, over its powers of ten), and its
## exact value; an angle shown in degrees and a percentage with its sign, as Blender shows them. Returns what shows a
## value.
func number_row(row: HBoxContainer, item: Dictionary, entry: Dictionary, accent: Color, title: String) -> Callable:
	var column := VBoxContainer.new()
	column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(column)
	var top := HBoxContainer.new()
	column.add_child(top)
	top.add_child(name_label(title))
	var factor := shown_factor(entry)
	var logarithmic: bool = item.get("log", false)
	var low = entry.get("soft_min", entry.get("min", 0.0))
	var high = entry.get("soft_max", entry.get("max", maxf(1.0, 4.0 * absf(float(entry.get("default", 1.0))))))
	var send := func(value: float) -> void:
		change(item["group"], item["id"], int(round(value)) if entry.get("kind") == "int" else value)
	var slider := HSlider.new()
	slider.modulate = accent.lightened(0.2)
	var exact: Control
	if logarithmic:
		# Its exact value as text (1e-06 to 3.3e+07 is no range for a spin box's steps), the slider in powers of ten
		var field := LineEdit.new()
		field.custom_minimum_size.x = 96
		field.alignment = HORIZONTAL_ALIGNMENT_RIGHT
		field.text_submitted.connect(func(text: String) -> void:
			if text.is_valid_float():
				send.call(text.to_float())
			else:
				refresh())
		field.focus_exited.connect(func() -> void:
			if field.text.is_valid_float():
				send.call(field.text.to_float()))
		exact = field
		slider.min_value = log(maxf(float(low), 1e-30)) / log(10.0)
		slider.max_value = log(maxf(float(high), 1e-30)) / log(10.0)
		slider.step = 0.01
		slider.value_changed.connect(func(v: float) -> void: send.call(pow(10.0, v)))
	else:
		var spin := SpinBox.new()
		spin.custom_minimum_size.x = 96
		spin.min_value = float(entry.get("min", -1e12)) * factor
		spin.max_value = float(entry.get("max", 1e12)) * factor
		spin.step = 1.0 if entry.get("kind") == "int" else pow(10.0, -float(entry.get("precision", 2)))
		spin.suffix = ("°" if entry.get("subtype", "") == "ANGLE" else ("%" if entry.get("subtype", "") == "PERCENTAGE"
			else UNITS.get(entry.get("unit", ""), " m" if entry.get("subtype", "") == "DISTANCE" else ""))).strip_edges()
		spin.value_changed.connect(func(v: float) -> void: send.call(v / factor))
		exact = spin
		slider.min_value = float(low) * factor
		slider.max_value = float(high) * factor
		slider.step = spin.step
		slider.value_changed.connect(func(v: float) -> void: send.call(v / factor))
	top.add_child(exact)
	column.add_child(slider)
	return func(value: Variant) -> void:
		if logarithmic:
			if not exact.has_focus():
				(exact as LineEdit).text = String.num_scientific(float(value)) if float(value) < 1e-3 or float(value) >= 1e5 else String.num(float(value), 6)
			slider.set_value_no_signal(log(maxf(float(value), 1e-30)) / log(10.0))
		else:
			(exact as Range).set_value_no_signal(float(value) * factor)
			slider.set_value_no_signal(float(value) * factor)


## What a number is shown times: degrees for an angle or a rotation (kept in radians)
func shown_factor(entry: Dictionary) -> float:
	return rad_to_deg(1.0) if entry.get("subtype", "") in ["ANGLE", "EULER"] else 1.0


func vector_value(boxes: HBoxContainer, factor: float) -> Array:
	var out := []
	for spin in boxes.get_children():
		out.append((spin as SpinBox).value / factor)
	return out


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
