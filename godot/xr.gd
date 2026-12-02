extends Node
## The headset (OpenXR: the Meta Quest), started by main.gd when OpenXR is: the drone's camera (fly.gd's, flown as on
## the screen) carries an XROrigin3D, so the head looks about from where the drone is, its eyes the drone's size apart
## (the world scale is the drone's: a real meter is a meter of the drone's); the controllers fly it as the user wants
## it: the left stick throttle (up: forward thrust) and roll, the right stick pitch (pulled back: nose up) and yaw, each
## axis with its own deadzone and an expo curve (the panel's Quest Stick Deadzone and Expo: a short stick is touchy, the
## radio's long one isn't), the triggers scale (right up, left down), the grips zoom (right in, left out), A clicks
## (selects what the view points at; let go, as the click lets go), B flies the next map, the left X marks the moment in
## the log (for a test following it to take the headset's picture), the left Y runs the black-speck check there. The head is tracked in
## OpenXR's local space (project.godot): its origin where the head was when the app started, so the eyes start on the
## drone's camera and only leaning moves them (in the room's space they sat a standing height above it, scaled by the
## drone's size: scaling the drone moved the view).
##
## The HUD is a HUD at infinity, all of it 3D: centered on the eyes wherever the head goes, so nothing of it shifts
## against the world as the head moves, and turned as the drone is, so turning the head looks about it. On a sphere
## SKY_DISTANCE drone meters about the eyes: the horizon (its line, the circles 45 degrees either side, the dots on down
## and up) all round, the velocity marker where the drone flies, the ring, crosshairs and gimbals where the screen's HUD
## has them, as bands and fills their sizes the screen HUD's angles; its text (the gimbals' values, the readouts, the
## screen's text) on an equirect composition layer at infinity, its lines curving round the user as the horizon does. The settings panel, in a viewport of its
## own, shown as a composition layer (the headset's compositor draws it, sharp, unblurred by the app's dropped frames)
## in front of the head where the left controller's menu button opened it: the right controller points at it (a beam,
## a dot where it meets it), its trigger clicks, its stick scrolls; while it's open, the right trigger and stick, A and B
## are the panel's. The fog is each material's own in the headset (fog.gdshaderinc, main.gd's show_fog()), and the lit
## materials leave specular out there (the Rust crate's material_code(): its half floats went NaN on far pieces).

const HUD := preload("res://hud.gd")
## The HUD's sphere about the eyes (drone meters: far, so the eyes' parallax on it is nothing)
const SKY_DISTANCE := 100.0
## The sky HUD's sizes in radians (the screen HUD's sizes over their depths, hud.gd): the horizon line's and the
## circles' half widths, the dots' radius, the velocity marker's radius, half width and ticks; points a circle
const HORIZON_HALF := 0.0006 / 0.104
const LATITUDE_HALF := 0.00025 / 0.104
const DOT_ANGLE := 0.0025 / 0.1035
const VELOCITY_ANGLE := 0.0035 / 0.1032
const VELOCITY_HALF := 0.00045 / 0.1032
const TICK_ANGLE := 0.0035 / 0.1032
const CIRCLE_POINTS := 128
## The HUD's text: drawn into an equirect composition layer at infinity (the headset's compositor draws it: sharp,
## unblurred by dropped frames; on the sphere about the eyes, so its lines curve round the user as the horizon does),
## TEXT_PPD pixels a degree, TEXT_SIDE degrees either side of ahead, TEXT_UP above and TEXT_DOWN below the drone's
## horizontal (the screen HUD's text all lies in there). Its outline and the room about letters and lines (shares of the
## font size): between letters, and between the top left text's lines; the readouts' lines this much further apart than
## the screen's, the gimbals' values this far from their squares (HUD units). FONT_PX: the font size TEXT_WIDTH_PX is in.
const TEXT_PPD := 20.0
const TEXT_SIDE := 66.0
const TEXT_UP := 30.0
const TEXT_DOWN := 42.0
const FONT_PX := 64
const OUTLINE_PX := 6
const LETTER_SPACING := 0.05
const TEXT_LINE_SPACING := 0.35
const READOUTS_SPREAD := 1.5
const VALUE_GAP := 0.0032
## The screen's text (top left of the view) as the screen has it: its height (HUD units) and where it starts
const TEXT_HEIGHT := 0.0042
const TEXT_AT := Vector3(-0.165, 0.075, 0.101)
const TEXT_WIDTH_PX := 2400
## The settings panel's panel: how far in front of the head (m), how tall (m), its pixels (the panel's own width at a
## window 1500 tall: ui.gd's WIDTH and MARGIN at 1.5 units, about the headset's own pixels at that size and distance)
const PANEL_DISTANCE := 0.7
const PANEL_HEIGHT := 0.6
const PANEL_SIZE := Vector2i(672, 1500)
## The pointer's dot on the panel: its radius (the panel's pixels)
const CURSOR_PX := 7
## The right trigger clicks past this; the right stick scrolls a notch every SCROLL_EVERY s held past half
const CLICK_AT := 0.6
const SCROLL_EVERY := 0.08
## The sky HUD's shader: its vertex colors over everything, unlit, unfogged; a band's edges smoothed over their last
## pixel (its own anti-aliasing: MSAA cost the Quest frames), a fill whole
const SKY_SHADER := """shader_type spatial;
render_mode unshaded, depth_test_disabled, cull_disabled, blend_mix, fog_disabled, shadows_disabled;
void fragment() {
	ALBEDO = COLOR.rgb;
	ALPHA = COLOR.a * clamp((1.0 - abs(UV.y)) / max(fwidth(UV.y), 1e-6), 0.0, 1.0);
}
"""

var main
var origin: XROrigin3D
var head: XRCamera3D
var left: XRController3D
var right: XRController3D
var clicked := false
var next_pressed := false
var menu_pressed := false
var mark_pressed := false
var check_pressed := false
var marks := 0
## The sky HUD's mesh (at the eyes); its text's layer, the viewport it's drawn in and its font (the default's, its
## letters spaced), and the text this frame (each [words, HUD point, letters' height, alignment, vertical alignment,
## wrap width])
var sky: MeshInstance3D
var sky_mesh: ImmediateMesh
var text_layer: OpenXRCompositionLayerEquirect
var text_view: SubViewport
var text_canvas: Control
var font: FontVariation
var texts := []
## The sky HUD's triangles this frame: their corners, colors (linear) and where across its band each corner is (-1 one
## side, 1 the other; 0 for a fill)
var tris := PackedVector3Array()
var colors := PackedColorArray()
var across := PackedFloat32Array()
var panel_view: SubViewport
## The panel as a composition layer (the headset's compositor draws it, at the display's own resolution and pace: the
## app's dropped frames don't blur it), and the dot where the beam meets it (drawn into the panel: the layer is over the
## scene, the beam's end under it)
var panel_layer: OpenXRCompositionLayerQuad
var cursor: Panel
## The panel's place in the origin's space in meters (scaled by the drone's size each frame)
var panel_place := Transform3D()
var beam: MeshInstance3D
var beam_mesh: ImmediateMesh
## Where the beam meets the panel (its pixels; negative: off it), whether the trigger's held there, the scroll's wait
var pointed := Vector2(-1.0, -1.0)
var pressing := false
var scroll_wait := 0.0
## The sticks as the HUD shows them (the radio's axes 0 to 3) and their deadzone, this frame
var sticks := [0.0, 0.0, 0.0, 0.0]
var dead := 0.2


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
	# The screen's HUD and text aren't drawn in the headset: the sky HUD is (their layer hidden)
	main.hud.get_parent().visible = false
	sky_mesh = ImmediateMesh.new()
	sky = MeshInstance3D.new()
	sky.mesh = sky_mesh
	sky.top_level = true
	sky.extra_cull_margin = 16384.0
	var colored := ShaderMaterial.new()
	colored.shader = Shader.new()
	colored.shader.code = SKY_SHADER
	colored.render_priority = 9
	sky.material_override = colored
	font = FontVariation.new()
	font.base_font = ThemeDB.fallback_font
	font.spacing_glyph = int(round(LETTER_SPACING * FONT_PX))
	text_view = SubViewport.new()
	text_view.size = Vector2i(roundi(2.0 * TEXT_SIDE * TEXT_PPD), roundi((TEXT_UP + TEXT_DOWN) * TEXT_PPD))
	text_view.transparent_bg = true
	text_view.disable_3d = true
	text_view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(text_view)
	text_canvas = Control.new()
	text_canvas.size = Vector2(text_view.size)
	text_canvas.mouse_filter = Control.MOUSE_FILTER_IGNORE
	text_canvas.draw.connect(draw_texts)
	text_view.add_child(text_canvas)
	# Under the origin, turned as it is (the drone's camera: the HUD's own frame), its sphere infinite (no parallax)
	text_layer = OpenXRCompositionLayerEquirect.new()
	text_layer.layer_viewport = text_view
	text_layer.radius = INF
	text_layer.central_horizontal_angle = deg_to_rad(2.0 * TEXT_SIDE)
	text_layer.upper_vertical_angle = deg_to_rad(TEXT_UP)
	text_layer.lower_vertical_angle = deg_to_rad(TEXT_DOWN)
	text_layer.alpha_blend = true
	text_layer.sort_order = 1
	origin.add_child(text_layer)
	main.add_child(sky)
	# The settings panel: moved into a viewport of its own, its panel hidden till the menu button opens it
	panel_view = SubViewport.new()
	panel_view.size = PANEL_SIZE
	panel_view.transparent_bg = true
	panel_view.disable_3d = true
	panel_view.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(panel_view)
	main.ui.get_parent().remove_child(main.ui)
	panel_view.add_child(main.ui)
	main.ui.place()
	cursor = Panel.new()
	var dot := StyleBoxFlat.new()
	dot.bg_color = Color(0.95, 0.85, 0.5)
	dot.set_corner_radius_all(CURSOR_PX)
	cursor.add_theme_stylebox_override("panel", dot)
	cursor.size = Vector2.ONE * CURSOR_PX * 2
	cursor.mouse_filter = Control.MOUSE_FILTER_IGNORE
	cursor.visible = false
	panel_view.add_child(cursor)
	# The layer under the origin: its transform passes to OpenXR as it is, in the room's own meters (no world scale)
	panel_layer = OpenXRCompositionLayerQuad.new()
	panel_layer.layer_viewport = panel_view
	panel_layer.quad_size = Vector2(PANEL_HEIGHT * PANEL_SIZE.x / PANEL_SIZE.y, PANEL_HEIGHT)
	panel_layer.alpha_blend = true
	panel_layer.sort_order = 2
	panel_layer.visible = false
	origin.add_child(panel_layer)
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
	XRServer.world_scale = 1.0
	RenderingServer.frame_pre_draw.connect(place)
	print("xr: started (%s, %d Hz)" % [XRServer.primary_interface.get_name(), int(XRServer.primary_interface.display_refresh_rate)])


## A stick's axis with its deadzone taken off (0 inside it, full at the end of its throw), then softened round the
## middle by expo (Betaflight's RC expo: (1 - e) x + e x^3, the same full deflection)
func axis(x: float, expo: float) -> float:
	var a := absf(x)
	if a <= dead:
		return 0.0
	var y := signf(x) * minf((a - dead) / (1.0 - dead), 1.0)
	return (1.0 - expo) * y + expo * y * y * y


func _process(delta: float) -> void:
	dead = clampf(float(main.ui.app("quest_deadzone")) / 100.0, 0.0, 0.9)
	var expo: float = clampf(float(main.ui.app("quest_expo")) / 100.0, 0.0, 1.0)
	var lv: Vector2 = left.get_vector2("primary")
	var rv: Vector2 = right.get_vector2("primary")
	var open: bool = main.ui.is_open
	var effects := {
		"throttle": axis(lv.y, expo), "roll": axis(lv.x, expo), "pitch": -axis(rv.y, expo), "yaw": axis(rv.x, expo),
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
	# The HUD's gimbals: the sticks as they are (the radio's axes: the right gimbal's x, y, the left's y, x)
	sticks = [rv.x, rv.y, lv.y, lv.x]
	# The left X marks the moment in the log ("XR SHOT mark <n>": a test following the log takes the headset's picture
	# then, so what the user sees can be looked at)
	var mark: bool = left.is_button_pressed("ax_button")
	if mark and not mark_pressed:
		marks += 1
		print("XR SHOT mark%d %s | %s" % [marks, main.map.stats() if main.map.has_method("stats") else "", main.map.readouts().replace("\n", ", ") if main.map.has_method("readouts") else ""])
	mark_pressed = mark
	# The left Y runs the black-speck check where the user is (tests/xr_specks.gd: pictures as it is, NaNs marked,
	# unlit), in a debug build
	var check: bool = left.is_button_pressed("by_button")
	if check and not check_pressed and OS.is_debug_build() and not main.has_node("Specks"):
		var specks := Node.new()
		specks.name = "Specks"
		specks.set_script(load("res://tests/xr_specks.gd"))
		main.add_child(specks)
	check_pressed = check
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
	panel_layer.visible = open
	panel_view.render_target_update_mode = SubViewport.UPDATE_ALWAYS if open else SubViewport.UPDATE_DISABLED
	cursor.visible = false
	if not open:
		return
	var size: float = maxf(XRServer.world_scale, 1e-300)
	var eye := head.transform.origin / size
	var ahead := -head.transform.basis.z
	ahead.y = 0.0
	ahead = ahead.normalized() if ahead.length() > 1e-6 else Vector3.FORWARD
	# (Its face, a quad's +z, toward the eye)
	panel_place = Transform3D(Basis.looking_at(ahead, Vector3.UP), eye + ahead * PANEL_DISTANCE)
	panel_layer.transform = panel_place


## The right controller's beam on the panel: where it meets it, as the mouse there (moved, the trigger its button), the
## stick scrolling it
func point(stick_y: float, delta: float) -> void:
	# In the origin's space in the room's meters, as the panel's place is (the controller's there scaled by the world's)
	var size: float = maxf(XRServer.world_scale, 1e-300)
	var from := right.transform.origin / size
	var direction := -right.transform.basis.z.normalized()
	var normal := panel_place.basis.z.normalized()
	var facing := direction.dot(normal)
	var hit := Vector2(-1.0, -1.0)
	var to := from + direction * 2.0
	if absf(facing) > 1e-12:
		var along := (panel_place.origin - from).dot(normal) / facing
		if along > 0.0:
			var p := from + direction * along
			var local := panel_place.affine_inverse() * p
			var half := panel_layer.quad_size / 2.0
			if absf(local.x) <= half.x and absf(local.y) <= half.y:
				hit = Vector2(local.x / panel_layer.quad_size.x + 0.5, 0.5 - local.y / panel_layer.quad_size.y) * Vector2(PANEL_SIZE)
				to = p
	beam.visible = true
	beam_mesh.clear_surfaces()
	beam_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	beam_mesh.surface_add_vertex(origin.global_transform * (from * size))
	beam_mesh.surface_add_vertex(origin.global_transform * (to * size))
	beam_mesh.surface_end()
	cursor.visible = hit.x >= 0.0
	cursor.position = hit - cursor.size / 2.0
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


## The head placed where the drone's camera is, just before the frame is drawn (RenderingServer's frame_pre_draw: after
## the frame's flight and the map's tick, so all of it is this frame's): the origin turned as the drone is; the map drawn
## at 1 / the drone's scale about the camera (main.gd's render_scale), so a drone meter is a drawn unit, the room's
## meter: OpenXR's world scale stays 1 (Godot clamps it to 0.01..1000, and past those the eyes and the head's moves were
## the clamped size's, the HUD and the world the drone's: the HUD swelled and shrank on the zoom map); the clip planes
## and the fog's distance at the same scale; the sky HUD about the eyes (the panel's layer stays where it opened)
func place() -> void:
	origin.global_transform = main.camera.global_transform
	var drone: float = main.map.drone_scale() if main.map.has_method("drone_scale") else 1.0
	main.render_scale = 1.0 / drone if drone > 0.0 else 1.0
	main.map.scale = Vector3.ONE * main.render_scale
	head.near = main.map.clip_start() * main.render_scale
	head.far = main.map.clip_end() * main.render_scale
	if main.map_fog:
		RenderingServer.global_shader_parameter_set("er_fog_distance", main.map.fog_distance() * main.fog_scale * main.render_scale)
	draw_sky(head.global_transform.origin, 1.0)


# ----- the sky HUD -----

## A direction of the world from a point of the HUD's space (hud.gd's: x right, y up, z ahead of the drone's camera)
func toward(p: Vector3) -> Vector3:
	return (main.camera.global_transform.basis * Vector3(p.x, p.y, -p.z)).normalized()


## The HUD all round the eyes (on the sphere SKY_DISTANCE drone meters about them): the horizon's line square to down
## and its circles 45 degrees either side, dots on down and up; the velocity marker (a ring, ticks right, left and up of
## the drone's camera) where the drone flies; the ring and crosshairs on the camera's middle; the gimbals (their
## squares, deadzones, marks and dots) and the text where the screen's HUD has them
func draw_sky(eyes: Vector3, size: float) -> void:
	sky.global_transform = Transform3D(Basis(), eyes)
	sky_mesh.clear_surfaces()
	var settings: Dictionary = main.map.hud() if main.map.has_method("hud") else {}
	var r := SKY_DISTANCE * size
	texts.clear()
	text_canvas.queue_redraw()
	if settings.is_empty():
		return
	tris.clear()
	colors.clear()
	across.clear()
	var z: float = HUD.SHAPE_DEPTH
	# Fills: the crosshairs' spikes, the gimbals' squares, their deadzones
	if settings.get("crosshairs", false):
		var half: float = HUD.CROSSHAIR_TIP_WIDTH / 2.0
		for turn in range(4):
			var c := cos(turn * PI / 2.0)
			var s := sin(turn * PI / 2.0)
			var spike := []
			for p in [Vector2(0.0, 0.0), Vector2(-half, HUD.CROSSHAIR_LENGTH), Vector2(half, HUD.CROSSHAIR_LENGTH)]:
				spike.append(toward(Vector3(c * p.x - s * p.y, s * p.x + c * p.y, z)))
			fill(spike, r, HUD.COLOR)
	var travel: float = HUD.GIMBAL_HALF - HUD.GIMBAL_DOT_HALF
	var gimbals := [[-1.0, 3, 2], [1.0, 0, 1]] if settings.get("gimbals", false) else []
	for g in gimbals:
		var middle := Vector2(g[0] * -HUD.GIMBAL_CENTER.x, HUD.GIMBAL_CENTER.y)
		fill(flat_square(middle, HUD.GIMBAL_HALF, HUD.GIMBAL_HALF, z), r, HUD.COLOR)
		if settings.get("deadzones", false) and dead > 0.0:
			fill(flat_square(middle, travel * dead, HUD.GIMBAL_HALF, z), r, HUD.BANDS)
			fill(flat_square(middle, HUD.GIMBAL_HALF, travel * dead, z), r, HUD.BANDS)
	# Lines: the horizon, the velocity marker, the ring, then the gimbals' marks and dots
	var down: Vector3 = main.map.horizon_down()
	if down != Vector3.ZERO:
		down = down.normalized()
		var east := down.cross(Vector3.RIGHT if absf(down.x) < 0.9 else Vector3.UP).normalized()
		var north := down.cross(east)
		for step in [1, 2, 3]:
			var latitude := deg_to_rad(45.0 * step)
			var circle := PackedVector3Array()
			for i in range(CIRCLE_POINTS):
				var angle := TAU * i / CIRCLE_POINTS
				circle.append(cos(latitude) * down + sin(latitude) * (cos(angle) * east + sin(angle) * north))
			band(circle, HORIZON_HALF if step == 2 else LATITUDE_HALF, r, true, HUD.COLOR)
		for direction in [down, -down]:
			disk(direction, DOT_ANGLE, r, HUD.COLOR)
	var velocity: Vector3 = main.map.velocity()
	if settings.get("velocity", false) and velocity.length() > HUD.MIN_SPEED:
		var ahead := velocity.normalized()
		var basis: Basis = main.camera.global_transform.basis
		var right_way := basis.x - ahead * ahead.dot(basis.x)
		if right_way.length() < 1e-6:
			right_way = basis.y - ahead * ahead.dot(basis.y)
		right_way = right_way.normalized()
		var up := ahead.cross(right_way)
		var ring := PackedVector3Array()
		for i in range(64):
			var angle := TAU * i / 64.0
			ring.append((ahead + tan(VELOCITY_ANGLE) * (cos(angle) * right_way + sin(angle) * up)).normalized())
		band(ring, VELOCITY_HALF, r, true, HUD.COLOR)
		for side in [right_way, -right_way, up]:
			var tick := PackedVector3Array()
			for k in [0.0, 1.0]:
				tick.append((ahead + tan(VELOCITY_ANGLE + k * TICK_ANGLE) * side).normalized())
			band(tick, VELOCITY_HALF, r, false, HUD.COLOR)
	if settings.get("ring", false):
		var ring := PackedVector3Array()
		for i in range(HUD.RING_SEGMENTS):
			var angle := TAU * i / HUD.RING_SEGMENTS
			ring.append(toward(Vector3(HUD.RING_RADIUS * cos(angle), HUD.RING_RADIUS * sin(angle), z)))
		band(ring, HUD.RING_TUBE / z, r, true, HUD.COLOR)
	for g in gimbals:
		var middle := Vector2(g[0] * -HUD.GIMBAL_CENTER.x, HUD.GIMBAL_CENTER.y)
		var line: float = HUD.GIMBAL_LINE / z
		band(PackedVector3Array([toward(Vector3(middle.x, middle.y - HUD.GIMBAL_HALF, z)),
			toward(Vector3(middle.x, middle.y + HUD.GIMBAL_HALF, z))]), line, r, false, HUD.MARKS)
		band(PackedVector3Array([toward(Vector3(middle.x - HUD.GIMBAL_HALF, middle.y, z)),
			toward(Vector3(middle.x + HUD.GIMBAL_HALF, middle.y, z))]), line, r, false, HUD.MARKS)
		var dot := middle + Vector2(travel * sticks[g[1]], travel * sticks[g[2]])
		var rim := PackedVector3Array()
		for corner in [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)]:
			rim.append(toward(Vector3(dot.x + corner.x * HUD.GIMBAL_DOT_HALF, dot.y + corner.y * HUD.GIMBAL_DOT_HALF, z)))
		band(rim, line, r, true, HUD.MARKS)
	if not tris.is_empty():
		sky_mesh.surface_begin(Mesh.PRIMITIVE_TRIANGLES)
		for i in range(tris.size()):
			sky_mesh.surface_set_color(colors[i])
			sky_mesh.surface_set_uv(Vector2(0.0, across[i]))
			sky_mesh.surface_add_vertex(tris[i])
		sky_mesh.surface_end()
	# The text: the gimbals' values, the readouts (the frame rate first), the screen's text
	for g in gimbals:
		if not settings.get("gimbal_values", false):
			break
		var middle := Vector2(g[0] * -HUD.GIMBAL_CENTER.x, HUD.GIMBAL_CENTER.y)
		texts.append([str(int(round(100.0 * sticks[g[2]]))),
			Vector3(middle.x, middle.y + HUD.GIMBAL_HALF + VALUE_GAP, HUD.TEXT_DEPTH), HUD.VALUE_SIZE,
			HORIZONTAL_ALIGNMENT_CENTER, VERTICAL_ALIGNMENT_BOTTOM, 0])
		texts.append([str(int(round(100.0 * sticks[g[1]]))),
			Vector3(middle.x + g[0] * (HUD.GIMBAL_HALF + VALUE_GAP), middle.y, HUD.TEXT_DEPTH), HUD.VALUE_SIZE,
			HORIZONTAL_ALIGNMENT_LEFT if g[0] > 0.0 else HORIZONTAL_ALIGNMENT_RIGHT, VERTICAL_ALIGNMENT_CENTER, 0])
	if main.hud.readouts_shown:
		var lines := ["FPS: %d" % Engine.get_frames_per_second()] if main.hud.show_fps else []
		var readouts: String = main.map.readouts() if main.map.has_method("readouts") else ""
		if readouts != "":
			lines.append_array(readouts.split("\n"))
		for row in range(lines.size()):
			texts.append([lines[row],
				Vector3(HUD.READOUTS_RIGHT, HUD.READOUTS_TOP + row * HUD.READOUTS_LINE * READOUTS_SPREAD, HUD.TEXT_DEPTH),
				HUD.READOUTS_SIZE, HORIZONTAL_ALIGNMENT_RIGHT, VERTICAL_ALIGNMENT_BOTTOM, 0])
	if main.text_shown:
		texts.append([main.readout.text, TEXT_AT, TEXT_HEIGHT, HORIZONTAL_ALIGNMENT_LEFT, VERTICAL_ALIGNMENT_TOP,
			TEXT_WIDTH_PX])


## The HUD's rectangle half_x by half_y about middle at depth z, as directions (counterclockwise from bottom left)
func flat_square(middle: Vector2, half_x: float, half_y: float, z: float) -> Array:
	var out := []
	for corner in [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)]:
		out.append(toward(Vector3(middle.x + corner.x * half_x, middle.y + corner.y * half_y, z)))
	return out


## A convex polygon of directions filled (a fan) on the sphere of radius r
func fill(corners: Array, r: float, color: Color) -> void:
	var linear := color.srgb_to_linear()
	for i in range(1, corners.size() - 1):
		tris.append_array(PackedVector3Array([corners[0] * r, corners[i] * r, corners[i + 1] * r]))
		for k in range(3):
			colors.append(linear)
			across.append(0.0)


## A band along directions (unit vectors; closed: back to the first) on the sphere of radius r, half wide radians either
## side of its line, lying on the sphere: two triangles a step
func band(line: PackedVector3Array, half: float, r: float, closed: bool, color: Color) -> void:
	var linear := color.srgb_to_linear()
	var n := line.size()
	var steps := n if closed else n - 1
	var sides := PackedVector3Array()
	for i in range(n):
		var before: Vector3 = line[(i - 1 + n) % n] if closed or i > 0 else line[i]
		var after: Vector3 = line[(i + 1) % n] if closed or i < n - 1 else line[i]
		var side := line[i].cross(after - before).normalized()
		sides.append((line[i] + side * half) * r)
		sides.append((line[i] - side * half) * r)
	for i in range(steps):
		var j := (i + 1) % n
		tris.append_array(PackedVector3Array([sides[2 * i], sides[2 * i + 1], sides[2 * j],
			sides[2 * i + 1], sides[2 * j + 1], sides[2 * j]]))
		across.append_array(PackedFloat32Array([1.0, -1.0, 1.0, -1.0, -1.0, 1.0]))
		for k in range(6):
			colors.append(linear)


## A filled disk about a direction (unit) on the sphere of radius r, radius radians
func disk(direction: Vector3, radius: float, r: float, color: Color) -> void:
	var linear := color.srgb_to_linear()
	var u := direction.cross(Vector3.RIGHT if absf(direction.x) < 0.9 else Vector3.UP).normalized()
	var v := direction.cross(u)
	var center := direction * r
	var rim := tan(radius) * r
	for i in range(32):
		var a0 := TAU * i / 32.0
		var a1 := TAU * (i + 1) / 32.0
		tris.append_array(PackedVector3Array([center, center + rim * (cos(a0) * u + sin(a0) * v),
			center + rim * (cos(a1) * u + sin(a1) * v)]))
		for k in range(3):
			colors.append(linear)
			across.append(0.0)


## The frame's text drawn into the text layer's viewport (text_canvas's draw): each line at its place on the equirect
## image (x by azimuth, y by elevation, both TEXT_PPD a degree), its letters TEXT_PPD a degree tall and widened by
## 1 / cos(its elevation) (the image's degrees of azimuth narrow toward the poles), so on the sphere they keep their
## shape and run along the line's latitude, round the user as the horizon's circles do
func draw_texts() -> void:
	var outline := Color(0.0, 0.0, 0.0, 0.6)
	for item in texts:
		var words: String = item[0]
		var at: Vector3 = item[1]
		var align: HorizontalAlignment = item[3]
		var valign: VerticalAlignment = item[4]
		var px := roundi(rad_to_deg(float(item[2]) / at.z) * TEXT_PPD)
		if px < 2 or words == "":
			continue
		var outline_px := maxi(1, roundi(float(OUTLINE_PX) / FONT_PX * px))
		var lines := wrapped(words, float(item[5]) / FONT_PX * px, px)
		var line_px := font.get_height(px) + (TEXT_LINE_SPACING * px if lines.size() > 1 else 0.0)
		# The anchor: the point's azimuth and elevation (the HUD's space: x right, y up, z ahead) on the image
		var direction := Vector3(at.x, at.y, at.z).normalized()
		var anchor := Vector2(rad_to_deg(atan2(direction.x, direction.z)) + TEXT_SIDE, TEXT_UP - rad_to_deg(asin(direction.y))) * TEXT_PPD
		var ascent := font.get_ascent(px)
		var descent := font.get_descent(px)
		var first := anchor.y + ascent
		if valign == VERTICAL_ALIGNMENT_BOTTOM:
			first = anchor.y - descent - line_px * (lines.size() - 1)
		elif valign == VERTICAL_ALIGNMENT_CENTER:
			first = anchor.y + (ascent - descent) / 2.0 - line_px * (lines.size() - 1) / 2.0
		for k in range(lines.size()):
			var baseline := first + k * line_px
			var elevation := deg_to_rad(TEXT_UP - (baseline - (ascent - descent) / 2.0) / TEXT_PPD)
			var widen := 1.0 / maxf(cos(elevation), 0.2)
			var width := font.get_string_size(lines[k], HORIZONTAL_ALIGNMENT_LEFT, -1, px).x * widen
			var x := anchor.x
			if align == HORIZONTAL_ALIGNMENT_RIGHT:
				x -= width
			elif align == HORIZONTAL_ALIGNMENT_CENTER:
				x -= width / 2.0
			text_canvas.draw_set_transform(Vector2(x, baseline), 0.0, Vector2(widen, 1.0))
			text_canvas.draw_string_outline(font, Vector2.ZERO, lines[k], HORIZONTAL_ALIGNMENT_LEFT, -1, px, outline_px, outline)
			text_canvas.draw_string(font, Vector2.ZERO, lines[k], HORIZONTAL_ALIGNMENT_LEFT, -1, px, HUD.COLOR)
	text_canvas.draw_set_transform(Vector2.ZERO)


## words' lines, each broken at spaces to fit width pixels at font size px (no width: as they are)
func wrapped(words: String, width: float, px: int) -> PackedStringArray:
	var out := PackedStringArray()
	for line in words.split("\n"):
		if width <= 0.0 or font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, px).x <= width:
			out.append(line)
			continue
		var current := ""
		for word in line.split(" "):
			var tried := word if current == "" else current + " " + word
			if current != "" and font.get_string_size(tried, HORIZONTAL_ALIGNMENT_LEFT, -1, px).x > width:
				out.append(current)
				current = word
			else:
				current = tried
		out.append(current)
	return out
