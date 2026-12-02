extends Control
## The drone's HUD as the add-on draws it (its hud.py, hud_draw.py, horizon.py and velocity.py), over the view: the ring
## round its middle (and crosshairs), the gimbals (a square for each stick with a dot where it is, its value and its
## deadzone), the readouts (the frame rate first), the horizon (a line level with what's down, circles 45 degrees either
## side of it, dots on down and up) and the velocity marker (where the drone flies; an X on it flying backward).
## Everything is in the HUD's space as the add-on's is: x right, y up, z ahead of the camera, in HUD units, 0.1 of
## which ahead is the camera's clip start, so it's as big on screen at any scale, drawn through the camera's own lens.
## Its text shows with the rest of the text (F1).

var map
var camera: Camera3D
var text_shown := true
## The frame rate first among the readouts (the panel's Frame Rate)
var show_fps := true
## The headset's (xr.gd): the gimbals' sticks (the radio's axes 0 to 3: the right gimbal's x, y, the left's y, x) and
## the deadzone on each axis (a share of its throw), in place of the controller's and the scene's
var sticks_override: Array = []
var band_override := NAN
## The horizon and the velocity marker drawn elsewhere (the headset's, xr.gd: all round the head, at infinity): not here
var sky_drawn := false

# The add-on's sizes, in HUD units (hud.py, horizon.py, velocity.py)
const SHAPE_DEPTH := 0.1008
const RING_RADIUS := 0.01
const RING_TUBE := 0.0008
const RING_SEGMENTS := 96
const CROSSHAIR_LENGTH := 0.0065
const CROSSHAIR_TIP_WIDTH := 0.00172
const GIMBAL_CENTER := Vector2(-0.0227, -0.0385)
const GIMBAL_HALF := 0.0108
const GIMBAL_LINE := 0.00019
const GIMBAL_DOT_HALF := 0.00125
const VALUE_SIZE := 0.0065
const VALUE_GAP := 0.0014
const READOUTS_RIGHT := 0.17
const READOUTS_TOP := -0.0709
const READOUTS_LINE := -0.0092
const READOUTS_SIZE := 0.0070854
const TEXT_DEPTH := 0.101
const HORIZON_DEPTH := 0.104
const LATITUDE_STEP := 45
const HORIZON_RADIUS := 0.0006
const LATITUDE_RADIUS := 0.00025
const ARC_POINTS := 49
const MIN_VIEW_Z := 0.15
const DOT_RADIUS := 0.0025
const DOT_DEPTH := 0.1035
const DOT_EDGE := 1.5
const VELOCITY_DEPTH := 0.1032
const VELOCITY_RADIUS := 0.0035
const TICK_LENGTH := 0.0035
const VELOCITY_LINE := 0.00045
const VELOCITY_RESOLUTION := 64
const MIN_SPEED := 0.05
# Solid mode's colors (hud_draw.py's COLORS, LIGHT_MARKS, LIGHT_BANDS): the HUD's, the gimbals' marks', their deadzones'
const COLOR := Color(0.72, 0.72, 0.72)
const MARKS := Color(0.25, 0.25, 0.25)
const BANDS := Color(0.52, 0.52, 0.52)


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _process(_delta: float) -> void:
	queue_redraw()


## Pixels a HUD unit is wide at a HUD unit's depth: the lens's focal length in pixels
func focal() -> float:
	var across := size.x if camera.keep_aspect == Camera3D.KEEP_WIDTH else size.y
	return across / 2.0 / tan(deg_to_rad(camera.fov) / 2.0)


## A point of the HUD's space on the screen
func at(p: Vector3) -> Vector2:
	return size / 2.0 + Vector2(p.x / p.z, -p.y / p.z) * focal()


## A length in the HUD's space at depth z, in pixels
func pixels(length: float, z: float) -> float:
	return length / z * focal()


## A direction of Godot's world in the HUD's space
func in_hud(direction: Vector3) -> Vector3:
	var local := camera.global_transform.basis.inverse() * direction
	return Vector3(local.x, local.y, -local.z)


func polyline(points: PackedVector3Array, radius: float, color: Color) -> void:
	var screen := PackedVector2Array()
	for p in points:
		screen.append(at(p))
	draw_polyline(screen, color, 2.0 * pixels(radius, points[0].z), true)


func fill(points: PackedVector3Array, color: Color) -> void:
	var screen := PackedVector2Array()
	for p in points:
		screen.append(at(p))
	draw_colored_polygon(screen, color)


## A text at anchor (the HUD's space), size its height in HUD units, aligned LEFT, CENTER or RIGHT on it, its baseline
## or its digits' middle there (hud_draw.draw_texts())
func text(words: String, anchor: Vector3, height: float, align: String, middle: bool) -> void:
	var font := ThemeDB.fallback_font
	var font_size := maxi(1, int(round(pixels(height, anchor.z))))
	var place := at(anchor)
	var width := font.get_string_size(words, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	if align == "RIGHT":
		place.x -= width
	elif align == "CENTER":
		place.x -= width / 2.0
	if middle:
		place.y += font.get_ascent(font_size) * 0.36
	draw_string(font, place, words, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, COLOR)


## The square of side 2 half about center at depth z, counterclockwise from bottom left
func square(center: Vector2, half: float, z: float) -> PackedVector3Array:
	return PackedVector3Array([Vector3(center.x - half, center.y - half, z), Vector3(center.x + half, center.y - half, z),
		Vector3(center.x + half, center.y + half, z), Vector3(center.x - half, center.y + half, z)])


## The controller's axis as the fly script reads it (0 until it has reported a position)
func stick(a: int) -> float:
	var pads := Input.get_connected_joypads()
	if pads.is_empty() or not camera.has_method("axis"):
		return 0.0
	var raw: float = camera.axis(pads[0], a)
	return 0.0 if is_nan(raw) else clampf(raw, -1.0, 1.0)


## The horizon's circles (each a polyline with its thickness) and dots, level with down (horizon.lines())
func horizon(down: Vector3) -> Array:
	down = down.normalized()
	var helper := Vector3.RIGHT if absf(down.x) < 0.9 else Vector3.UP
	var across := down.cross(helper).normalized()
	var across_too := down.cross(across)
	var curves := []
	for step in range(1, 180 / LATITUDE_STEP):
		var latitude := deg_to_rad(step * LATITUDE_STEP)
		var middle := cos(latitude) * down.z
		var swing := sin(latitude) * Vector2(across.z, across_too.z).length()
		var widest := atan2(across_too.z, across.z)
		var sweep := acos(clampf((MIN_VIEW_Z - middle) / maxf(swing, 1e-6), -1.0, 1.0))
		if sweep < 1e-5:
			continue
		var points := PackedVector3Array()
		for i in range(2 * ARC_POINTS - 1):
			var angle := widest + (-1.0 + 2.0 * i / (2.0 * ARC_POINTS - 2.0)) * sweep
			var direction := cos(latitude) * down + sin(latitude) * (cos(angle) * across + sin(angle) * across_too)
			points.append(direction * (HORIZON_DEPTH / direction.z))
		curves.append([points, HORIZON_RADIUS if 2 * step * LATITUDE_STEP == 180 else LATITUDE_RADIUS])
	var dots := []
	for direction in [down, -down]:
		if direction.z > MIN_VIEW_Z:
			dots.append(direction * (DOT_DEPTH / direction.z))
	return [curves, dots]


## The velocity marker's lines for velocity (the HUD's space) at speed (velocity.lines())
func velocity_marker(direction: Vector3) -> Array:
	direction = direction.normalized()
	var behind := direction.z < 0.0
	var marked := -direction if behind else direction
	if marked.z <= MIN_VIEW_Z:
		return []
	var center := marked * (VELOCITY_DEPTH / marked.z)
	var shapes := []
	var ring := PackedVector3Array()
	for i in range(VELOCITY_RESOLUTION + 1):
		var angle := TAU * i / VELOCITY_RESOLUTION
		ring.append(center + Vector3(VELOCITY_RADIUS * cos(angle), VELOCITY_RADIUS * sin(angle), 0.0))
	shapes.append(ring)
	for side in [-1.0, 1.0]:
		shapes.append(PackedVector3Array([center + Vector3(side * VELOCITY_RADIUS, 0.0, 0.0),
			center + Vector3(side * (VELOCITY_RADIUS + TICK_LENGTH), 0.0, 0.0)]))
	shapes.append(PackedVector3Array([center + Vector3(0.0, VELOCITY_RADIUS, 0.0),
		center + Vector3(0.0, VELOCITY_RADIUS + TICK_LENGTH, 0.0)]))
	if behind:
		var corner := VELOCITY_RADIUS / sqrt(2.0)
		shapes.append(PackedVector3Array([center + Vector3(-corner, -corner, 0.0), center + Vector3(corner, corner, 0.0)]))
		shapes.append(PackedVector3Array([center + Vector3(-corner, corner, 0.0), center + Vector3(corner, -corner, 0.0)]))
	return shapes


func _draw() -> void:
	if map == null or camera == null or not map.has_method("hud"):
		return
	var settings: Dictionary = map.hud()
	if settings.is_empty():
		return
	var z := SHAPE_DEPTH
	var travel := GIMBAL_HALF - GIMBAL_DOT_HALF
	var axes: Array = sticks_override if sticks_override.size() == 4 else [stick(0), stick(1), stick(2), stick(3)]
	# Fills: the crosshairs' spikes and the gimbals' squares; then the deadzones on them
	if settings["crosshairs"]:
		var half := CROSSHAIR_TIP_WIDTH / 2.0
		for turn in range(4):
			var c := cos(turn * PI / 2.0)
			var s := sin(turn * PI / 2.0)
			var spike := PackedVector3Array()
			for p in [Vector2(0.0, 0.0), Vector2(-half, CROSSHAIR_LENGTH), Vector2(half, CROSSHAIR_LENGTH)]:
				spike.append(Vector3(c * p.x - s * p.y, s * p.x + c * p.y, z))
			fill(spike, COLOR)
	var gimbals := [[-1.0, 3, 2], [1.0, 0, 1]] if settings["gimbals"] else []
	for g in gimbals:
		var middle := Vector2(g[0] * -GIMBAL_CENTER.x, GIMBAL_CENTER.y)
		fill(square(middle, GIMBAL_HALF, z), COLOR)
		if settings["deadzones"]:
			for pair in [[g[1], true], [g[2], false]]:
				var band: Vector2 = Vector2(-band_override, band_override) if not is_nan(band_override) else settings["bands"][pair[0]]
				if is_nan(band.x):
					continue
				var low := signf(band.x) * GIMBAL_HALF if absf(band.x) >= 1.0 else travel * band.x
				var high := signf(band.y) * GIMBAL_HALF if absf(band.y) >= 1.0 else travel * band.y
				var corners := PackedVector3Array()
				if pair[1]:
					corners = PackedVector3Array([Vector3(middle.x + low, middle.y - GIMBAL_HALF, z), Vector3(middle.x + high, middle.y - GIMBAL_HALF, z),
						Vector3(middle.x + high, middle.y + GIMBAL_HALF, z), Vector3(middle.x + low, middle.y + GIMBAL_HALF, z)])
				else:
					corners = PackedVector3Array([Vector3(middle.x - GIMBAL_HALF, middle.y + low, z), Vector3(middle.x + GIMBAL_HALF, middle.y + low, z),
						Vector3(middle.x + GIMBAL_HALF, middle.y + high, z), Vector3(middle.x - GIMBAL_HALF, middle.y + high, z)])
				fill(corners, BANDS)
	# The horizon and velocity marker, the ring, then the gimbals' marks
	var dots := []
	var down: Vector3 = Vector3.ZERO if sky_drawn else map.horizon_down()
	if down != Vector3.ZERO:
		var drawn := horizon(in_hud(down))
		for curve in drawn[0]:
			polyline(curve[0], curve[1], COLOR)
		dots = drawn[1]
	var velocity: Vector3 = map.velocity()
	if settings["velocity"] and velocity.length() > MIN_SPEED and not sky_drawn:
		for shape in velocity_marker(in_hud(velocity)):
			polyline(shape, VELOCITY_LINE, COLOR)
	if settings["ring"]:
		var ring := PackedVector3Array()
		for i in range(RING_SEGMENTS + 1):
			var angle := TAU * i / RING_SEGMENTS
			ring.append(Vector3(RING_RADIUS * cos(angle), RING_RADIUS * sin(angle), z))
		polyline(ring, RING_TUBE, COLOR)
	for g in gimbals:
		var middle := Vector2(g[0] * -GIMBAL_CENTER.x, GIMBAL_CENTER.y)
		polyline(PackedVector3Array([Vector3(middle.x, middle.y - GIMBAL_HALF, z), Vector3(middle.x, middle.y + GIMBAL_HALF, z)]), GIMBAL_LINE, MARKS)
		polyline(PackedVector3Array([Vector3(middle.x - GIMBAL_HALF, middle.y, z), Vector3(middle.x + GIMBAL_HALF, middle.y, z)]), GIMBAL_LINE, MARKS)
		var dot := middle + Vector2(travel * axes[g[1]], travel * axes[g[2]])
		var outline := square(dot, GIMBAL_DOT_HALF, z)
		outline.append(outline[0])
		polyline(outline, GIMBAL_LINE, MARKS)
	# The horizon's dots: filled, a thin line round their edge
	for center in dots:
		var rim := PackedVector2Array()
		for i in range(33):
			var angle := TAU * i / 32.0
			rim.append(at(center + Vector3(DOT_RADIUS * cos(angle), DOT_RADIUS * sin(angle), 0.0)))
		draw_colored_polygon(rim, COLOR)
		draw_polyline(rim, COLOR, DOT_EDGE, true)
	if not text_shown:
		return
	for g in gimbals:
		if not settings["gimbal_values"]:
			break
		var middle := Vector2(g[0] * -GIMBAL_CENTER.x, GIMBAL_CENTER.y)
		text(str(int(round(100.0 * axes[g[2]]))), Vector3(middle.x, middle.y + GIMBAL_HALF + VALUE_GAP, TEXT_DEPTH), VALUE_SIZE, "CENTER", false)
		text(str(int(round(100.0 * axes[g[1]]))), Vector3(middle.x + g[0] * (GIMBAL_HALF + VALUE_GAP), middle.y, TEXT_DEPTH), VALUE_SIZE,
			"LEFT" if g[0] > 0.0 else "RIGHT", true)
	var lines := ["FPS: %d" % Engine.get_frames_per_second()] if show_fps else []
	var readouts: String = map.readouts() if map.has_method("readouts") else ""
	if readouts != "":
		lines.append_array(readouts.split("\n"))
	for row in range(lines.size()):
		text(lines[row], Vector3(READOUTS_RIGHT, READOUTS_TOP + row * READOUTS_LINE, TEXT_DEPTH), READOUTS_SIZE, "RIGHT", false)
