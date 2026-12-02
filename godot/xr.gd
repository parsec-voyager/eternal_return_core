extends Node
## The headset (OpenXR: the Meta Quest), started by main.gd when OpenXR is: the drone's camera (fly.gd's, flown as on
## the screen) carries an XROrigin3D, so the head looks about from where the drone is, its eyes the drone's size apart
## (the world scale is the drone's: a real meter is a meter of the drone's); the controllers fly it as the user wants
## it: the left stick throttle (up: forward thrust) and roll, the right stick pitch (pulled back: nose up) and yaw, each
## axis with its own deadzone (the panel's Quest Stick Deadzone: a short stick is touchy round its middle), the
## triggers scale (right up, left down), the grips zoom (right in, left out), A clicks (selects what the view points at;
## let go, as the click lets go), B flies the next map. The head is tracked in OpenXR's local space (project.godot): its origin
## where the head was when the app started, so the eyes start on the drone's camera and only leaning moves them (in the
## room's space they sat a standing height above it, scaled by the drone's size: scaling the drone moved the view).
##
## The HUD as a HUD at infinity: centered on the eyes wherever the head goes, so nothing of it shifts against the world
## as the head moves, and turned as the drone is, so turning the head looks about it. The horizon (its line, the circles
## 45 degrees either side, the dots on down and up) and the velocity marker are drawn all round, on a sphere
## SKY_DISTANCE drone meters about the eyes, as thin bands their sizes the screen's HUD's angles; the rest (the ring,
## the gimbals, the readouts) and the text drawn as on the screen into a viewport of their own, on a screen on that
## sphere ahead of the drone's camera, as wide as its view.
## The settings panel, in a viewport of its own, on a panel in front of the head where the left controller's menu
## button opened it: the right controller points at it (a beam), its trigger clicks, its stick scrolls; while it's
## open, the right trigger and stick, A and B are the panel's. Not drawn in the headset: the fog (it reads one eye's
## depth).

## The HUD's sphere about the eyes (drone meters: far, so the eyes' parallax on it is nothing), the screen's pixels
const SKY_DISTANCE := 100.0
const HUD_SIZE := Vector2i(1920, 1080)
## The sky HUD's sizes (radians: the screen HUD's sizes over their depths, hud.gd): the horizon line's and the circles'
## half widths, the dots' radius, the velocity marker's radius, half width and ticks; how many points a circle
const HORIZON_HALF := 0.0006 / 0.104
const LATITUDE_HALF := 0.00025 / 0.104
const DOT_ANGLE := 0.0025 / 0.1035
const VELOCITY_ANGLE := 0.0035 / 0.1032
const VELOCITY_HALF := 0.00045 / 0.1032
const TICK_ANGLE := 0.0035 / 0.1032
const CIRCLE_POINTS := 192
const SKY_COLOR := Color(0.72, 0.72, 0.72)
## The settings panel's panel: how far in front of the head (m), how tall (m), its pixels (the panel's own width at a
## window 1000 tall: ui.gd's WIDTH and MARGIN)
const PANEL_DISTANCE := 0.7
const PANEL_HEIGHT := 0.6
const PANEL_SIZE := Vector2i(448, 1000)
## The right trigger clicks past this; the right stick scrolls a notch every SCROLL_EVERY s held past half
const CLICK_AT := 0.6
const SCROLL_EVERY := 0.08

var main
var origin: XROrigin3D
var head: XRCamera3D
var left: XRController3D
var right: XRController3D
var clicked := false
var next_pressed := false
var menu_pressed := false
var hud_view: SubViewport
var hud_screen: MeshInstance3D
## The HUD's frame: at the eyes, turned as the drone is (the screen on it); the sky HUD's mesh, at the eyes
var hud_frame: Node3D
var sky: MeshInstance3D
var sky_mesh: ImmediateMesh
var panel_view: SubViewport
var panel_screen: MeshInstance3D
## The panel's place in the origin's space in meters (scaled by the drone's size each frame)
var panel_place := Transform3D()
var beam: MeshInstance3D
var beam_mesh: ImmediateMesh
## Where the beam meets the panel (its pixels; negative: off it), whether the trigger's held there, the scroll's wait
var pointed := Vector2(-1.0, -1.0)
var pressing := false
var scroll_wait := 0.0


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
	# The HUD and the text: their layer moved into a viewport of their own, its screen ahead of the drone's camera
	hud_view = view(HUD_SIZE)
	var layer: Node = main.hud.get_parent()
	layer.get_parent().remove_child(layer)
	hud_view.add_child(layer)
	hud_screen = screen(hud_view, 10)
	hud_frame = Node3D.new()
	hud_frame.top_level = true
	main.add_child(hud_frame)
	hud_frame.add_child(hud_screen)
	main.hud.sky_drawn = true
	sky_mesh = ImmediateMesh.new()
	sky = MeshInstance3D.new()
	sky.mesh = sky_mesh
	sky.top_level = true
	sky.extra_cull_margin = 16384.0
	var grey := StandardMaterial3D.new()
	grey.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	grey.albedo_color = SKY_COLOR
	grey.no_depth_test = true
	grey.render_priority = 9
	grey.cull_mode = BaseMaterial3D.CULL_DISABLED
	sky.material_override = grey
	main.add_child(sky)
	# The settings panel: moved into a viewport of its own, its panel hidden till the menu button opens it
	panel_view = view(PANEL_SIZE)
	panel_view.render_target_update_mode = SubViewport.UPDATE_WHEN_VISIBLE
	main.ui.get_parent().remove_child(main.ui)
	panel_view.add_child(main.ui)
	main.ui.place()
	panel_screen = screen(panel_view, 11)
	panel_screen.visible = false
	origin.add_child(panel_screen)
	beam_mesh = ImmediateMesh.new()
	beam = MeshInstance3D.new()
	beam.mesh = beam_mesh
	beam.top_level = true
	beam.extra_cull_margin = 16384.0
	var lit := StandardMaterial3D.new()
	lit.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	lit.albedo_color = Color(0.95, 0.85, 0.5)
	lit.no_depth_test = true
	lit.render_priority = 12
	beam.material_override = lit
	main.add_child(beam)
	print("xr: started (%s, %d Hz)" % [XRServer.primary_interface.get_name(), int(XRServer.primary_interface.display_refresh_rate)])


## A viewport of its own for 2D (transparent, no 3D), drawn every frame
func view(pixels: Vector2i) -> SubViewport:
	var v := SubViewport.new()
	v.size = pixels
	v.transparent_bg = true
	v.disable_3d = true
	v.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(v)
	return v


## A screen showing a viewport: a quad 1 unit square (sized by its transform), drawn over everything (priority among
## the screens)
func screen(v: SubViewport, priority: int) -> MeshInstance3D:
	var quad := QuadMesh.new()
	quad.size = Vector2.ONE
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	material.albedo_texture = v.get_texture()
	material.no_depth_test = true
	material.render_priority = priority
	material.cull_mode = BaseMaterial3D.CULL_DISABLED
	var node := MeshInstance3D.new()
	node.mesh = quad
	node.material_override = material
	# (Never culled where the head looks: its box is tiny at a tiny drone's size)
	node.extra_cull_margin = 16384.0
	return node


## A stick's axis with its deadzone taken off (0 inside it, full at the end of its throw)
func axis(x: float, dead: float) -> float:
	var a := absf(x)
	if a <= dead:
		return 0.0
	return signf(x) * minf((a - dead) / (1.0 - dead), 1.0)


func _process(delta: float) -> void:
	var dead: float = clampf(float(main.ui.app("quest_deadzone")) / 100.0, 0.0, 0.9)
	var lv: Vector2 = left.get_vector2("primary")
	var rv: Vector2 = right.get_vector2("primary")
	var open: bool = main.ui.is_open
	var effects := {
		"throttle": axis(lv.y, dead), "roll": axis(lv.x, dead), "pitch": -axis(rv.y, dead), "yaw": axis(rv.x, dead),
		"scale": (0.0 if open else right.get_float("trigger")) - left.get_float("trigger"),
		"zoom": right.get_float("grip") - left.get_float("grip"),
	}
	if open:
		# The right stick scrolls the panel then: it doesn't fly
		effects.erase("pitch")
		effects.erase("yaw")
	for key in effects.keys():
		if absf(effects[key]) < 0.01:
			effects.erase(key)
	main.camera.extra = effects
	# The HUD's gimbals: the sticks as they are, the deadzone on every axis (the left gimbal's x, y, the right's: the
	# radio's axes 3, 2 and 0, 1)
	main.hud.sticks_override = [rv.x, rv.y, lv.y, lv.x]
	main.hud.band_override = dead
	# The left menu button opens and closes the panel, in front of the head
	var menu: bool = left.is_button_pressed("menu_button")
	if menu and not menu_pressed:
		set_panel(not open)
	menu_pressed = menu
	if main.ui.is_open:
		point(rv.y, delta)
		return
	beam.visible = false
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


## The panel opened in front of the head (level, facing it), or closed
func set_panel(open: bool) -> void:
	main.ui.set_open(open)
	panel_screen.visible = open
	if not open:
		return
	var size: float = maxf(XRServer.world_scale, 1e-300)
	var eye := head.transform.origin / size
	var ahead := -head.transform.basis.z
	ahead.y = 0.0
	ahead = ahead.normalized() if ahead.length() > 1e-6 else Vector3.FORWARD
	# (Its face, a quad's +z, toward the eye)
	panel_place = Transform3D(Basis.looking_at(ahead, Vector3.UP), eye + ahead * PANEL_DISTANCE)


## The right controller's beam on the panel: where it meets it, as the mouse there (moved, the trigger its button), the
## stick scrolling it
func point(stick_y: float, delta: float) -> void:
	var from := right.global_transform.origin
	var direction := -right.global_transform.basis.z.normalized()
	var t := panel_screen.global_transform
	var normal := t.basis.z.normalized()
	var facing := direction.dot(normal)
	var hit := Vector2(-1.0, -1.0)
	var to := from + direction * 2.0 * maxf(XRServer.world_scale, 1e-300)
	if absf(facing) > 1e-12:
		var along := (t.origin - from).dot(normal) / facing
		if along > 0.0:
			var p := from + direction * along
			var local := t.affine_inverse() * p
			if absf(local.x) <= 0.5 and absf(local.y) <= 0.5:
				hit = Vector2(local.x + 0.5, 0.5 - local.y) * Vector2(PANEL_SIZE)
				to = p
	beam.visible = true
	beam_mesh.clear_surfaces()
	beam_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	beam_mesh.surface_add_vertex(from)
	beam_mesh.surface_add_vertex(to)
	beam_mesh.surface_end()
	if hit.x < 0.0:
		if pressing:
			button(MOUSE_BUTTON_LEFT, false, pointed)
			pressing = false
		pointed = hit
		return
	if hit != pointed:
		var move := InputEventMouseMotion.new()
		move.position = hit
		move.global_position = hit
		move.relative = hit - pointed if pointed.x >= 0.0 else Vector2.ZERO
		if pressing:
			move.button_mask = MOUSE_BUTTON_MASK_LEFT
		panel_view.push_input(move)
		pointed = hit
	var trigger: bool = right.get_float("trigger") > CLICK_AT
	if trigger != pressing:
		button(MOUSE_BUTTON_LEFT, trigger, hit)
		pressing = trigger
	scroll_wait -= delta
	if absf(stick_y) > 0.5 and scroll_wait <= 0.0:
		var wheel := MOUSE_BUTTON_WHEEL_UP if stick_y > 0.0 else MOUSE_BUTTON_WHEEL_DOWN
		button(wheel, true, hit)
		button(wheel, false, hit)
		scroll_wait = SCROLL_EVERY


func button(index: MouseButton, down: bool, at: Vector2) -> void:
	var event := InputEventMouseButton.new()
	event.button_index = index
	event.pressed = down
	event.position = at
	event.global_position = at
	if down and index == MOUSE_BUTTON_LEFT:
		event.button_mask = MOUSE_BUTTON_MASK_LEFT
	panel_view.push_input(event)


## The head placed where the drone's camera is, after the frame's flight and the map's tick (main.gd, once it's set the
## camera's clip planes): the origin turned as the drone is, the world scaled to the drone's size, the clip planes its;
## the HUD's screen ahead of the drone's camera as wide as its view, the panel where it opened, both at the drone's size
func place() -> void:
	origin.global_transform = main.camera.global_transform
	head.near = main.camera.near
	head.far = main.camera.far
	var size := XRServer.world_scale
	if main.map.has_method("drone_scale"):
		var drone: float = main.map.drone_scale()
		if drone > 0.0:
			size = drone
			XRServer.world_scale = drone
	var camera: Camera3D = main.camera
	var eyes := head.global_transform.origin
	hud_frame.global_transform = Transform3D(camera.global_transform.basis, eyes)
	draw_sky(eyes, size)
	var d := SKY_DISTANCE * size
	var half := tan(deg_to_rad(camera.fov) / 2.0) * d
	var aspect := float(HUD_SIZE.x) / HUD_SIZE.y
	var w := 2.0 * half if camera.keep_aspect == Camera3D.KEEP_WIDTH else 2.0 * half * aspect
	var h := w / aspect
	hud_screen.transform = Transform3D(Basis.from_scale(Vector3(w, h, 1.0)), Vector3(0.0, 0.0, -d))
	if panel_screen.visible:
		var tall := PANEL_HEIGHT * size
		var wide := tall * PANEL_SIZE.x / PANEL_SIZE.y
		panel_screen.transform = Transform3D(panel_place.basis * Basis.from_scale(Vector3(wide, tall, 1.0)), panel_place.origin * size)


## The horizon and the velocity marker all round the eyes (on the sphere SKY_DISTANCE drone meters about them, in the
## world's directions): the horizon's line square to down and its circles 45 degrees either side, dots on down and up;
## the velocity marker (a ring, ticks right, left and up of the drone's camera) where the drone flies
func draw_sky(eyes: Vector3, size: float) -> void:
	sky.global_transform = Transform3D(Basis(), eyes)
	sky_mesh.clear_surfaces()
	var settings: Dictionary = main.map.hud() if main.map.has_method("hud") else {}
	if settings.is_empty():
		return
	var r := SKY_DISTANCE * size
	var triangles := PackedVector3Array()
	var down: Vector3 = main.map.horizon_down()
	if down != Vector3.ZERO:
		down = down.normalized()
		var across := down.cross(Vector3.RIGHT if absf(down.x) < 0.9 else Vector3.UP).normalized()
		var across_too := down.cross(across)
		for step in [1, 2, 3]:
			var latitude := deg_to_rad(45.0 * step)
			var ring := PackedVector3Array()
			for i in range(CIRCLE_POINTS):
				var angle := TAU * i / CIRCLE_POINTS
				ring.append(cos(latitude) * down + sin(latitude) * (cos(angle) * across + sin(angle) * across_too))
			band(triangles, ring, HORIZON_HALF if step == 2 else LATITUDE_HALF, r, true)
		for direction in [down, -down]:
			disk(triangles, direction, DOT_ANGLE, r)
	var velocity: Vector3 = main.map.velocity()
	if settings.get("velocity", false) and velocity.length() > 0.05:
		var ahead := velocity.normalized()
		var basis: Basis = main.camera.global_transform.basis
		var right := (basis.x - ahead * ahead.dot(basis.x))
		if right.length() < 1e-6:
			right = basis.y - ahead * ahead.dot(basis.y)
		right = right.normalized()
		var up := ahead.cross(right)
		var ring := PackedVector3Array()
		for i in range(64):
			var angle := TAU * i / 64.0
			ring.append((ahead + tan(VELOCITY_ANGLE) * (cos(angle) * right + sin(angle) * up)).normalized())
		band(triangles, ring, VELOCITY_HALF, r, true)
		for side in [right, -right, up]:
			var tick := PackedVector3Array()
			for k in [0.0, 1.0]:
				tick.append((ahead + tan(VELOCITY_ANGLE + k * TICK_ANGLE) * side).normalized())
			band(triangles, tick, VELOCITY_HALF, r, false)
	if triangles.is_empty():
		return
	sky_mesh.surface_begin(Mesh.PRIMITIVE_TRIANGLES)
	for p in triangles:
		sky_mesh.surface_add_vertex(p)
	sky_mesh.surface_end()


## A band along directions (unit vectors; closed: back to the first) on the sphere of radius r, half wide radians either
## side of its line, lying on the sphere: two triangles a step
func band(out: PackedVector3Array, line: PackedVector3Array, half: float, r: float, closed: bool) -> void:
	var n := line.size()
	var steps := n if closed else n - 1
	var sides := PackedVector3Array()
	for i in range(n):
		var before: Vector3 = line[(i - 1 + n) % n] if closed or i > 0 else line[i]
		var after: Vector3 = line[(i + 1) % n] if closed or i < n - 1 else line[i]
		var across := line[i].cross(after - before).normalized()
		sides.append((line[i] + across * half) * r)
		sides.append((line[i] - across * half) * r)
	for i in range(steps):
		var j := (i + 1) % n
		var a := sides[2 * i]
		var b := sides[2 * i + 1]
		var c := sides[2 * j]
		var d := sides[2 * j + 1]
		out.append_array(PackedVector3Array([a, b, c, b, d, c]))


## A filled disk about a direction (unit) on the sphere of radius r, radius radians
func disk(out: PackedVector3Array, direction: Vector3, radius: float, r: float) -> void:
	var u := direction.cross(Vector3.RIGHT if absf(direction.x) < 0.9 else Vector3.UP).normalized()
	var v := direction.cross(u)
	var center := direction * r
	var rim := tan(radius) * r
	for i in range(32):
		var a0 := TAU * i / 32.0
		var a1 := TAU * (i + 1) / 32.0
		out.append_array(PackedVector3Array([center, center + rim * (cos(a0) * u + sin(a0) * v),
			center + rim * (cos(a1) * u + sin(a1) * v)]))
