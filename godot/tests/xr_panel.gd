extends Node
## The settings panel in the headset (main.gd --test=res://tests/xr_panel.gd via user://launch_args): opened in front of
## the head (a composition layer, in the room's meters), then the drone scaled down a hundredfold and back up while it's
## open, "XR SHOT panel_<n>" at each for the headset's picture: the panel the same in all three, where it opened.

var main
var effect := 0.0


func _ready() -> void:
	main = get_parent()
	# After xr.gd's controls (-10), before fly.gd reads them (0)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if effect != 0.0:
		main.camera.extra["scale"] = effect


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## The panel's first dropdown (an OptionButton: the Quest bindings' first, in the headset)
func find_choice(node: Node) -> OptionButton:
	for child in node.get_children():
		if child is OptionButton and child.is_visible_in_tree():
			return child
		var found := find_choice(child)
		if found != null:
			return found
	return null


func run() -> void:
	await wait(6.0)
	main.xr.set_panel(true)
	await wait(1.0)
	print("XR SHOT panel_open scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	# A dropdown's list drawn inside the panel (the first binding's), then shut
	var choice := find_choice(main.ui)
	if choice != null:
		# (Placed again where the head looks now, so the picture has it)
		main.xr.set_panel(true)
		var scroll := choice.get_parent()
		while scroll != null and not scroll is ScrollContainer:
			scroll = scroll.get_parent()
		if scroll != null:
			scroll.ensure_control_visible(choice)
		await wait(0.5)
		choice.show_popup()
		await wait(1.0)
		print("XR SHOT panel_dropdown (list shown: %s)" % choice.get_popup().visible)
		# (Held: the runner reads the log once a second, then takes the picture)
		await wait(3.0)
		choice.get_popup().hide()
	# A thumbnail drawn offscreen from the drone's camera: not black
	var picture: Image = await main.xr.picture(Vector2i(320, 180))
	var light := 0.0
	for y in range(0, 180, 10):
		for x in range(0, 320, 10):
			light += picture.get_pixel(x, y).get_luminance()
	print("XR PANEL thumbnail's mean light %.3f (black: 0)" % (light / (18 * 32)))
	var from: float = main.map.drone_scale()
	effect = -1.0
	while main.map.drone_scale() > from / 100.0:
		await get_tree().process_frame
	effect = 0.0
	await wait(1.5)
	print("XR SHOT panel_small scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	effect = 1.0
	while main.map.drone_scale() < from:
		await get_tree().process_frame
	effect = 0.0
	await wait(1.5)
	print("XR SHOT panel_back scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	main.xr.set_panel(false)
	print("XR PANEL DONE")
