extends Node
## The settings panel in the headset (main.gd --test=res://tests/xr_panel.gd via user://launch_args): opened in front of
## the head (a composition layer, in the room's meters), then the drone scaled down a hundredfold and back up while it's
## open, "XR SHOT panel_<n>" at each for the headset's picture: the panel the same in all three, where it opened. First,
## the beam and its dot: a stand-in right controller (no tracker: it stays where it's put) under the head, aimed at the
## panel's middle (panel_beam: the beam from it to the dot, over the panel, the panel over the HUD) and off to the left
## of it (panel_beam_away: the whole beam, none of it hidden by the panel).

var main
var effect := 0.0


func _ready() -> void:
	main = get_parent()
	# (Its waits go on through the pause it tests)
	process_mode = Node.PROCESS_MODE_ALWAYS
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
	await wait(3.0)
	var xr = main.xr
	var real: XRController3D = xr.right
	var hand := XRController3D.new()
	hand.tracker = &"none"
	xr.origin.add_child(hand)
	var at: Vector3 = xr.head.transform.origin + xr.head.transform.basis * Vector3(0.15, -0.35, -0.15)
	hand.transform = Transform3D(Basis.looking_at(xr.panel_place.origin - at, Vector3.UP), at)
	xr.right = hand
	xr.test_tracked = true
	await wait(1.5)
	print("XR SHOT panel_beam (dot shown: %s, beam shown: %s)" % [xr.cursor.visible, xr.beam.visible])
	await wait(6.0)
	var aside: Vector3 = xr.panel_place.origin - xr.panel_place.basis.x * 1.2
	hand.transform = Transform3D(Basis.looking_at(aside - at, Vector3.UP), at)
	await wait(1.5)
	print("XR SHOT panel_beam_away (dot shown: %s, beam shown: %s, %s m long at %s)" % [xr.cursor.visible, xr.beam.visible, xr.beam.quad_size.y, xr.beam.transform.origin])
	await wait(6.0)
	# Paused (the panel's Pause): the pointer goes on (the dot follows the stand-in controller to the panel's middle)
	get_tree().paused = true
	await wait(0.5)
	var was: Vector2 = xr.cursor.position
	hand.transform = Transform3D(Basis.looking_at(xr.panel_place.origin - at, Vector3.UP), at)
	await wait(1.0)
	print("XR PANEL paused: the dot %s (shown: %s, moved %d px)" % ["follows the controller" if xr.cursor.visible and xr.cursor.position != was else "is STUCK", xr.cursor.visible, int(xr.cursor.position.distance_to(was))])
	get_tree().paused = false
	xr.right = real
	xr.test_tracked = false
	hand.queue_free()
	await wait(1.0)
	# The real controllers, lying still (tracked or not): no beam and no dot once they've been still IN_USE s (it
	# stood frozen where they lay)
	await wait(xr.IN_USE + 1.0)
	print("XR PANEL at rest: the beam %s (tracked: left %s, right %s)" % ["hidden" if not xr.beam.visible and not xr.cursor.visible else "is SHOWN",
		xr.left.get_has_tracking_data(), xr.right.get_has_tracking_data()])
	print("XR SHOT panel_no_beam")
	await wait(3.0)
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
