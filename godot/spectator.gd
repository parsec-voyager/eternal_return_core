extends Node
## The spectator view (main.gd's, while it follows a pilot: --spectator or the panel's Follow a Pilot): the flight
## someone else is flying, as a picture for a big screen or a VJ's mixer. The picture is 1920 x 1080 whatever the
## window (the window's content scaled to it), at 60 frames a second (50: the panel's), full screen on the display
## chosen, with no text (the HUD is this machine's own, as its settings have it, and spectator mode leaves it alone); the map follows the pilot's states (fly.gd's follow_frame(), link.gd's shown()), and
## this node places the camera about the drone:
## - drone: the drone's own camera, as the pilot's screen would show it;
## - head: that turned as the pilot's head is in the headset: what the pilot sees;
## - chase: from behind and a little above the drone, turning after it smoothly, so its rolls and flips show;
## - head orbit: round the drone by the pilot's head: looking left swings the camera round to the drone's right side.
## The drone is at the world's origin (every map is placed about it), so the camera only moves off it, in drone
## lengths; in the two outside views a body stands in for the drone (a dart, till it has one of its own).
## Chosen by the panel's Spectator View, the keys 1 to 4 (C: the next), or the pilot (its packets' "view", when it
## changes). The picture goes out to other apps over Syphon too (ErSyphon: Resolume, VDMX, OBS), only while one reads.

const VIEWS := ["drone", "head", "chase", "head_orbit"]
const SIZE := Vector2i(1920, 1080)
## The outside views: how far behind the drone and above it the camera sits (drone lengths), how fast it turns after
## the drone (the share of the way left that it goes in a second), and the body's length
const BEHIND := 1.4
const ABOVE := 0.35
const TURN_RATE := 6.0
const BODY := 0.35
const SYPHON_NAME := "Eternal Return"

var main: Node
var view := "drone"
## The chase camera's turn now (it lags the drone's), and whether it has one yet
var chase := Basis.IDENTITY
var chasing := false
var body: MeshInstance3D
var syphon: Node
## The pilot's last asked view (its packets'): followed only when it changes, so the keys here hold till then
var asked := -1
## The window as it was, put back at stop()
var before := {}


func start(owner_main: Node) -> void:
	main = owner_main
	var window := get_window()
	before = {"mode": window.content_scale_mode, "aspect": window.content_scale_aspect, "size": window.content_scale_size,
		"fps": Engine.max_fps, "window": window.mode, "text": main.readout.visible}
	window.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	window.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_KEEP
	window.content_scale_size = SIZE
	main.show_text(false)
	body = MeshInstance3D.new()
	body.mesh = dart()
	body.visible = false
	main.add_child(body)
	if ClassDB.class_exists("ErSyphon"):
		syphon = ClassDB.instantiate("ErSyphon")
		add_child(syphon)
		if not syphon.start(SYPHON_NAME, get_viewport()):
			syphon.queue_free()
			syphon = null
	settings()


## The panel's choices taken (at the start, and when one changes)
func settings() -> void:
	Engine.max_fps = int(main.ui.app("spectator_fps"))
	view = String(main.ui.app("spectator_view"))
	var window := get_window()
	# (a test's window stays as it is: hidden)
	if main.testing:
		return
	var screen := clampi(int(main.ui.app("spectator_screen")) - 1, 0, DisplayServer.get_screen_count() - 1)
	if bool(main.ui.app("spectator_fullscreen")):
		window.current_screen = screen
		window.mode = Window.MODE_FULLSCREEN
	elif window.mode == Window.MODE_FULLSCREEN:
		window.mode = Window.MODE_MAXIMIZED


func stop() -> void:
	var window := get_window()
	window.content_scale_mode = before["mode"]
	window.content_scale_aspect = before["aspect"]
	window.content_scale_size = before["size"]
	Engine.max_fps = before["fps"]
	if window.mode == Window.MODE_FULLSCREEN and before["window"] != Window.MODE_FULLSCREEN:
		window.mode = before["window"]
	main.show_text(before["text"])
	main.camera.position = Vector3.ZERO
	# (the Earth's tiles chosen from the drone's own camera again: left as the chase view had them, they were chosen
	# from a point behind the drone for as long as the map stayed loaded)
	if main.map != null and main.map.has_method("set_eyes"):
		main.map.set_eyes(Vector3.ZERO)
	body.queue_free()
	if syphon != null:
		syphon.stop()
	queue_free()


func _unhandled_key_input(event: InputEvent) -> void:
	if not event.pressed or event.echo or main.ui.is_open:
		return
	var at := -1
	match event.keycode:
		KEY_1, KEY_2, KEY_3, KEY_4:
			at = event.keycode - KEY_1
		KEY_C:
			at = (VIEWS.find(view) + 1) % VIEWS.size()
	if at >= 0:
		show_view(VIEWS[at])


func show_view(name: String) -> void:
	view = name
	chasing = false
	if String(main.ui.app("spectator_view")) != name:
		main.ui.change("app", "spectator_view", name)


## The camera and the body placed for this frame (fly.gd's frame calls it once the drone's camera has followed the
## frame's state, before the map's own frame, which reads the camera, and main.gd's, which reads its planes)
func place(delta: float) -> void:
	var camera: Camera3D = main.camera
	if main.map == null or camera.following == "":
		return
	var link: Node = main.link
	var own: Dictionary = link.extras if link != null else {}
	# The pilot's asked view, when it asks for another
	var wanted := int(own.get("view", -1))
	if wanted != asked:
		if asked >= 0 and wanted >= 0:
			show_view(VIEWS[wanted % VIEWS.size()])
		asked = wanted
	# (the drone's camera as the frame's state turned it: fly.gd's follow_frame())
	var drone: Basis = camera.global_transform.basis
	var head := Basis.IDENTITY
	var turn = own.get("head")
	if turn is Array and turn.size() == 4:
		head = Basis(Quaternion(turn[0], turn[1], turn[2], turn[3]).normalized())
	var length: float = main.map.drone_scale() if main.map.has_method("drone_scale") else 1.0
	var outside := view == "chase" or view == "head_orbit"
	body.visible = outside
	# Where the camera stands off the drone, in the map's units (the Earth chooses its tiles from there)
	var eyes := Vector3.ZERO
	match view:
		"head":
			camera.global_transform = Transform3D(drone * head, Vector3.ZERO)
		"chase", "head_orbit":
			if not chasing:
				chase = drone
				chasing = true
			chase = chase.orthonormalized().slerp(drone, 1.0 - exp(-TURN_RATE * delta))
			var about: Basis = chase * head if view == "head_orbit" else chase
			# (turned by the offset in drone lengths: Godot's own looking_at() takes a drone a millionth of a unit
			# long as standing on its target)
			var offset: Vector3 = about * Vector3(0.0, ABOVE, BEHIND)
			# (in drawn units: main.gd's render_scale is 1 / the drone's length, so these stay a drone length's)
			var drawn: float = length * main.render_scale
			camera.global_transform = Transform3D(Basis.looking_at(-offset, about.y), offset * drawn)
			eyes = offset * length
			body.global_transform = Transform3D(drone.scaled(Vector3.ONE * BODY * drawn), Vector3.ZERO)
		_:
			camera.global_transform = Transform3D(drone, Vector3.ZERO)
	if main.map.has_method("set_eyes"):
		main.map.set_eyes(eyes)


## The stand-in body: a dart along the drone's forward (-z), flat, white above and orange below, lit by nothing
func dart() -> ArrayMesh:
	var nose := Vector3(0.0, 0.0, -0.5)
	var left := Vector3(-0.4, 0.0, 0.5)
	var right := Vector3(0.4, 0.0, 0.5)
	var tail := Vector3(0.0, 0.0, 0.25)
	var top := Vector3(0.0, 0.12, 0.3)
	var keel := Vector3(0.0, -0.06, 0.3)
	var white := Color(1.0, 1.0, 1.0)
	var grey := Color(0.75, 0.75, 0.78)
	var orange := Color(1.0, 0.45, 0.05)
	var faces := [[nose, left, top, white], [nose, top, right, grey], [left, tail, top, grey], [tail, right, top, white],
		[nose, keel, left, orange], [nose, right, keel, orange], [left, keel, tail, orange], [tail, keel, right, orange]]
	var places := PackedVector3Array()
	var colors := PackedColorArray()
	for face in faces:
		for corner in range(3):
			places.append(face[corner])
			colors.append(face[3])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = places
	arrays[Mesh.ARRAY_COLOR] = colors
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.vertex_color_use_as_albedo = true
	material.cull_mode = BaseMaterial3D.CULL_DISABLED
	mesh.surface_set_material(0, material)
	return mesh
