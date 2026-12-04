extends Node
## The panel's number pad (main.gd --test=res://tests/ui_number_pad.gd --number-pad --profile=<a test's own> --out=<folder>:
## --number-pad opens it on the screen as a headset does, which has no keys): the Gravity number's text pressed opens
## the pad, -9.81 pressed on its keys with a mistake taken back sets the map's gravity, Cancel leaves a number as it
## was, 2.5e-3 typed with its exponent's sign sets a number shown as text (the Scaling tab's Minimum Scale). The pad's
## picture is kept (number_pad.png). Prints each step and "NUMBER PAD PASS" or FAIL, then quits. In a window.

const Args := preload("res://args.gd")

var main: Node
var frames := 0
var failures := 0
var out := ""


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")


func check(what: String, ok: bool) -> void:
	print("NUMBER PAD %s: %s" % ["ok" if ok else "FAIL", what])
	if not ok:
		failures += 1


## The widget of a setting that's a number with its own text (a spin box's, or a text field)
func text_of(ui, key: String) -> LineEdit:
	for widget in ui.widgets:
		if "%s.%s" % [widget["item"].get("group", ""), widget["item"].get("id", "")] != key:
			continue
		var stack: Array = [widget["row"]]
		while not stack.is_empty():
			var node: Node = stack.pop_back()
			if node is SpinBox:
				return (node as SpinBox).get_line_edit()
			if node is LineEdit:
				return node
			stack.append_array(node.get_children())
	return null


func press(edit: LineEdit) -> void:
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	edit.gui_input.emit(click)


func keys(ui, typed: Array) -> void:
	for key in typed:
		ui.pad_key(key)


func _process(_delta: float) -> void:
	var map = main.map
	if map == null:
		return
	frames += 1
	var ui = main.ui
	if frames == 20:
		ui.set_open(true)
	elif frames == 60:
		var gravity := text_of(ui, "drone_physics.gravity")
		check("the Gravity number has its text", gravity != null)
		if gravity == null:
			get_tree().quit()
			return
		press(gravity)
		check("pressing it opens the pad", ui.pad.visible)
		keys(ui, ["±", "9", ".", "8", "2", "⌫", "1"])
		check("the pad shows what's typed (-9.81)", ui.pad_field.text == "-9.81")
	elif frames == 70:
		if out != "":
			DirAccess.make_dir_recursive_absolute(out)
			get_viewport().get_texture().get_image().save_png(out.path_join("number_pad.png"))
		ui.pad_key("OK")
		check("OK closes the pad", not ui.pad.visible)
		var now: float = ui.current().get("drone_physics", {}).get("gravity", 0.0)
		check("and sets the map's gravity (-9.81: %s)" % now, absf(now + 9.81) < 1e-9)
		press(text_of(ui, "drone_physics.gravity"))
		keys(ui, ["5", "Cancel"])
		check("Cancel leaves it", absf(float(ui.current().get("drone_physics", {}).get("gravity", 0.0)) + 9.81) < 1e-9 and not ui.pad.visible)
		var scale := text_of(ui, "control_settings.min_scale")
		if scale != null:
			press(scale)
			keys(ui, ["2", ".", "5", "e", "3", "±", "OK"])
			var small: float = ui.current().get("control_settings", {}).get("min_scale", 0.0)
			check("a power of ten typed (2.5e-3: %s)" % small, absf(small - 2.5e-3) < 1e-12)
		else:
			print("NUMBER PAD: no Minimum Scale text to try a power of ten on")
	elif frames == 80:
		print("NUMBER PAD %s" % ("PASS" if failures == 0 else "FAIL"))
		get_tree().quit()
