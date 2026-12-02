extends Node
## The headset (OpenXR: the Meta Quest), started by main.gd when OpenXR is: the drone's camera (fly.gd's, flown as on
## the screen) carries an XROrigin3D, so the head looks about from where the drone is, its eyes the drone's size apart
## (the world scale is the drone's: a real meter is a meter of the drone's); the controllers fly it as the user wants
## it: the left stick throttle (up: forward thrust) and roll, the right stick pitch (pulled back: nose up) and yaw, the
## triggers scale (right up, left down), the grips zoom (right in, left out), A clicks (selects what the view points at;
## let go, as the click lets go), B flies the next map. The screen's text, HUD and settings panel aren't drawn in the headset (2D isn't), nor
## the fog (it reads the screen's depth, one eye's).

## Sticks inside this are at rest (a Quest stick reads a little off center)
const DEADZONE := 0.12

var main
var origin: XROrigin3D
var head: XRCamera3D
var left: XRController3D
var right: XRController3D
var clicked := false
var next_pressed := false


func start(owner_main) -> void:
	main = owner_main
	# Before fly.gd reads the controls each frame
	process_priority = -10
	get_viewport().use_xr = true
	# The headset sets the pace (vsync off: the compositor waits for its own frame)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	origin = XROrigin3D.new()
	main.add_child(origin)
	head = XRCamera3D.new()
	origin.add_child(head)
	head.make_current()
	left = XRController3D.new()
	left.tracker = &"left_hand"
	origin.add_child(left)
	right = XRController3D.new()
	right.tracker = &"right_hand"
	origin.add_child(right)
	# The drone flown by the controllers, as with a controller connected
	main.camera.drone = true
	for layer in [main.readout, main.hud, main.ui.panel]:
		if layer != null:
			layer.visible = false
	print("xr: started (%s, %d Hz)" % [XRServer.primary_interface.get_name(), int(XRServer.primary_interface.display_refresh_rate)])


## A stick's position with its deadzone taken off (0 inside it, full at the edge)
func stick(v: Vector2) -> Vector2:
	var length := v.length()
	if length <= DEADZONE:
		return Vector2.ZERO
	return v * ((length - DEADZONE) / (1.0 - DEADZONE) / length)


func _process(_delta: float) -> void:
	var l := stick(left.get_vector2("primary"))
	var r := stick(right.get_vector2("primary"))
	var effects := {
		"throttle": l.y, "roll": l.x, "pitch": -r.y, "yaw": r.x,
		"scale": right.get_float("trigger") - left.get_float("trigger"),
		"zoom": right.get_float("grip") - left.get_float("grip"),
	}
	for key in effects.keys():
		if absf(effects[key]) < 0.01:
			effects.erase(key)
	main.camera.extra = effects
	# A: the click (pressed selects, let go lets go as the scene's Auto Deselect has it); B: the next map
	var click: bool = right.is_button_pressed("ax_button")
	if click and not clicked and main.map.has_method("select_center"):
		main.map.select_center()
	elif clicked and not click and main.map.has_method("click_released"):
		main.map.click_released()
	clicked = click
	var next: bool = right.is_button_pressed("by_button")
	if next and not next_pressed and not main.maps.is_empty():
		main.load_map(main.maps[(main.maps.find(main.map_path) + 1) % main.maps.size()])
	next_pressed = next


## The head placed where the drone's camera is, after the frame's flight and the map's tick (main.gd, once it's set the
## camera's clip planes): the origin turned as the drone is, the world scaled to the drone's size, the clip planes its
func place() -> void:
	origin.global_transform = main.camera.global_transform
	head.near = main.camera.near
	head.far = main.camera.far
	if main.map.has_method("drone_scale"):
		var size: float = main.map.drone_scale()
		if size > 0.0:
			XRServer.world_scale = size
