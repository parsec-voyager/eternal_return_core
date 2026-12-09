extends Node
## The panel's number rows have a slider where a number has a top (main.gd --test=res://tests/ui_sliders.gd --profile=<a
## test's own> --out=<folder>, in a window): Detail (a real top, 20 to 100) and Throttle (a soft top, 100, by the
## layout's "slider") have one beside their number, one with no top (Zoom Factor) has none; moving the slider sets the
## setting and the number, the setting changed from elsewhere moves the slider, a number typed past a soft top is kept
## and the slider rests at its end, and a real top can't be typed past. The panel's picture is kept (sliders.png).
## SLIDERS PASS if so.

const Args := preload("res://args.gd")

var main: Node
var failures := 0
var out := ""


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
	run.call_deferred()


func check(what: String, ok: bool) -> void:
	print("SLIDERS %s: %s" % ["ok" if ok else "FAIL", what])
	if not ok:
		failures += 1


func widget(ui, key: String) -> Dictionary:
	for w in ui.widgets:
		if "%s.%s" % [w["item"].get("group", ""), w["item"].get("id", "")] == key:
			return w
	return {}


func find(row: Node, kind) -> Node:
	var stack: Array = [row]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		if is_instance_of(node, kind):
			return node
		stack.append_array(node.get_children())
	return null


func frames(n: int) -> void:
	for i in n:
		await get_tree().process_frame


func run() -> void:
	await get_tree().create_timer(1.5).timeout
	var ui = main.ui
	if not ui.is_open:
		ui.toggle()
	await frames(10)
	var detail := widget(ui, "app.detail")
	var thrust := widget(ui, "control_settings.max_thrust")
	var zoom := widget(ui, "control_settings.zoom_factor")
	check("the settings are in the panel", not detail.is_empty() and not thrust.is_empty() and not zoom.is_empty())
	var detail_slider := find(detail["row"], HSlider) as HSlider
	var thrust_slider := find(thrust["row"], HSlider) as HSlider
	check("Detail has a slider, from 20 to 100", detail_slider != null and detail_slider.min_value == 20.0 and detail_slider.max_value == 100.0)
	check("Throttle has one, from 0 to 100", thrust_slider != null and thrust_slider.min_value == 0.0 and thrust_slider.max_value == 100.0)
	check("a number with no top (Zoom Factor) has none", find(zoom["row"], HSlider) == null)
	if detail_slider == null or thrust_slider == null:
		print("SLIDERS FAIL")
		get_tree().quit()
		return
	# the slider moves the setting and the number
	detail_slider.value = 55.0
	await frames(3)
	check("Detail's slider set the setting (%s)" % ui.app("detail"), is_equal_approx(float(ui.app("detail")), 55.0))
	var detail_spin := find(detail["row"], SpinBox) as SpinBox
	check("and its number", detail_spin.value == 55.0)
	# the setting changed from elsewhere moves the slider
	ui.change("app", "detail", 80.0)
	await frames(3)
	check("the setting changed elsewhere moved the slider (%s)" % detail_slider.value, is_equal_approx(detail_slider.value, 80.0))
	# throttle: soft top
	var thrust_spin := find(thrust["row"], SpinBox) as SpinBox
	thrust_slider.value = 60.0
	await frames(3)
	check("Throttle's slider set it (%s)" % ui.current().get("control_settings", {}).get("max_thrust"), is_equal_approx(float(ui.current()["control_settings"]["max_thrust"]), 60.0))
	thrust_spin.value = 250.0
	await frames(3)
	check("250 typed past the soft top is kept (%s)" % ui.current()["control_settings"]["max_thrust"], is_equal_approx(float(ui.current()["control_settings"]["max_thrust"]), 250.0))
	check("and the slider rests at its end (%s)" % thrust_slider.value, thrust_slider.value == 100.0)
	# a real top can't be typed past
	detail_spin.value = 500.0
	await frames(3)
	check("Detail can't pass 100 (%s)" % ui.app("detail"), float(ui.app("detail")) <= 100.0)
	# The pictures: the tab of Detail and the tab of Throttle
	for pair in [["detail", detail], ["throttle", thrust]]:
		for i in range(ui.pages.size()):
			if ui.pages[i].is_ancestor_of(pair[1]["row"]):
				ui.go_to_tab(i, false, false)
		await frames(6)
		await RenderingServer.frame_post_draw
		if out != "":
			get_viewport().get_texture().get_image().save_png(out.path_join("sliders_%s.png" % pair[0]))
	print("SLIDERS PASS" if failures == 0 else "SLIDERS FAIL")
	get_tree().quit()
