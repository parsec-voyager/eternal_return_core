extends Control
## The drone's HUD as the add-on draws it (its hud.py, hud_draw.py, horizon.py and velocity.py), over the view: the ring
## round its middle (and crosshairs), the gimbals (a square for each stick with a dot where it is, its value and its
## deadzone), the readouts (the frame rate first), the horizon (a line level with what's down, circles 45 degrees either
## side of it, dots on down and up) and the velocity marker (where the drone flies; an X on it flying backward).
## Everything is in the HUD's space as the add-on's is: x right, y up, z ahead of the camera, in HUD units, 0.1 of
## which ahead is the camera's clip start, so it's as big on screen at any scale, drawn through the camera's own lens.
## Its text shows with the rest of the text (F1).

const Pads := preload("res://pads.gd")

var map
var camera: Camera3D
## The readouts shown (the panel's Readouts: the bottom right's text, apart from the top left's)
var readouts_shown := true
## The frame rate first among the readouts (the panel's Frame Rate)
var show_fps := true
## The horizon's parts shown (the panel's Horizon Line, Up and Down Dots, 45° Rings: main.gd)
var horizon_parts := {"line": true, "dots": true, "rings": true}
## Whether orbit's pivot is marked while orbit is on (the panel's Orbit Pivot)
var pivot_shown := true
## The HUD's strength with its Translucent switch on (the scene's, the add-on's hud.OPACITY): every part of it, the
## map showing through
const OPACITY := 0.5
## A way with no point in the map is this long or more (drone.rs's FAR: down with nothing selected)
const PLACELESS := 1e14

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
## The horizon's stripes, the same on the screen and in the headset (xr.gd's picture), so turning shows: each circle in
## STRIPE_SEGMENTS pieces of one color, black and white in turn, the horizon's line the other way round from the
## 45-degree circles; each dot (DOT_ANGLE across: half the dot the add-on draws) in DOT_SECTORS, their edges on the
## circles' (every 30 degrees takes in every 90). Counted round the map's up from a direction fixed in the world
## (horizon_side())
const STRIPE_SEGMENTS := 12
const DOT_SECTORS := 4
const STRIPE_LIGHT := Color(0.95, 0.95, 0.95)
const STRIPE_DARK := Color(0.05, 0.05, 0.05)
const DOT_ANGLE := 0.5 * DOT_RADIUS / DOT_DEPTH
## Orbit's pivot's mark: a bullseye, its rings out from the middle light, dark, light (the horizon's dots are
## quartered), each this share of PIVOT_ANGLE across; a little bigger than a dot
const PIVOT_ANGLE := 1.3 * DOT_ANGLE
const PIVOT_RINGS := [[1.0, STRIPE_LIGHT], [0.68, STRIPE_DARK], [0.34, STRIPE_LIGHT]]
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
	if a < camera.shown_sticks.size():
		return clampf(camera.shown_sticks[a], -1.0, 1.0)
	var pads := Pads.connected()
	if pads.is_empty() or not camera.has_method("axis"):
		return 0.0
	# (a gamepad flown by its axes, as a radio is: its sticks by its layout, not its axes' order)
	if a < 4 and Input.is_joy_known(pads[0]):
		return clampf(Pads.gimbals(pads[0])[a], -1.0, 1.0)
	var raw: float = camera.axis(pads[0], a)
	return 0.0 if is_nan(raw) else clampf(raw, -1.0, 1.0)


## The direction the horizon's stripes are counted from: level with up, fixed in the world (the world's x along up's
## square, or its z where up is near x), so the stripes stay with the world as the drone turns
static func horizon_side(up: Vector3) -> Vector3:
	var side := Vector3.RIGHT - up * up.x
	if side.length() < 0.1:
		side = Vector3.BACK - up * up.z
	return side.normalized()


## Which of count pieces round the horizon the angle a falls in (a from horizon_side() toward side x up): the columns
## of the headset's picture, whose middle looks along -(side x up), a quarter turn back from side
static func stripe(a: float, count: int) -> int:
	return int(floor(fposmod(0.75 + a / TAU, 1.0) * count)) % count


## The horizon's circles (each piece a polyline with its thickness and color), then the down dot's sectors and the up
## dot's (each a filled wedge with its color), level with down (the world's; horizon.lines(), striped)
func horizon(down_world: Vector3) -> Array:
	var up_world := -down_world.normalized()
	var side_world := horizon_side(up_world)
	var down := in_hud(-up_world)
	var across := in_hud(side_world)
	var across_too := in_hud(side_world.cross(up_world))
	var curves := []
	for step in range(1, 180 / LATITUDE_STEP):
		var line := 2 * step * LATITUDE_STEP == 180
		if not horizon_parts["line" if line else "rings"]:
			continue
		var latitude := deg_to_rad(step * LATITUDE_STEP)
		var middle := cos(latitude) * down.z
		var swing := sin(latitude) * Vector2(across.z, across_too.z).length()
		var widest := atan2(across_too.z, across.z)
		var sweep := acos(clampf((MIN_VIEW_Z - middle) / maxf(swing, 1e-6), -1.0, 1.0))
		if sweep < 1e-5:
			continue
		# The arc in view, a piece of one color at a time
		var a := widest - sweep
		var to := widest + sweep
		while a < to - 1e-9:
			var along := fposmod(0.75 + a / TAU, 1.0) * STRIPE_SEGMENTS
			var end := minf(a + (floor(along + 1e-7) + 1.0 - along) * TAU / STRIPE_SEGMENTS, to)
			var count := maxi(2, ceili((end - a) / (2.0 * sweep) * (2 * ARC_POINTS - 2)) + 1)
			var points := PackedVector3Array()
			for i in range(count):
				var angle := lerpf(a, end, float(i) / (count - 1))
				var direction := cos(latitude) * down + sin(latitude) * (cos(angle) * across + sin(angle) * across_too)
				points.append(direction * (HORIZON_DEPTH / direction.z))
			var dark := (stripe((a + end) / 2.0, STRIPE_SEGMENTS) % 2 == 0) == line
			curves.append([points, HORIZON_RADIUS if line else LATITUDE_RADIUS, STRIPE_DARK if dark else STRIPE_LIGHT])
			a = end
	var dots := [[], []]
	for k in range(2):
		var pole: Vector3 = down if k == 0 else -down
		if not horizon_parts["dots"] or pole.z <= MIN_VIEW_Z:
			continue
		for sector in range(DOT_SECTORS):
			# The sector's angles: stripe() counts from three quarters of a turn back
			var from := TAU * (float(sector) / DOT_SECTORS - 0.75)
			var wedge := PackedVector3Array([pole * (DOT_DEPTH / pole.z)])
			for i in range(9):
				var angle := from + TAU / DOT_SECTORS * i / 8.0
				var direction: Vector3 = cos(DOT_ANGLE) * pole + sin(DOT_ANGLE) * (cos(angle) * across + sin(angle) * across_too)
				wedge.append(direction * (DOT_DEPTH / direction.z))
			dots[k].append([wedge, STRIPE_LIGHT if sector % 2 == 0 else STRIPE_DARK])
	return [curves, dots[0], dots[1]]


## Whether a mark of a place in the map is drawn: to, the way to it from the camera (world units), no nearer than the
## view starts (the map's clip start). What's nearer than that is cut away, and so is its mark (the user's, 7
## December 2026: "nothing should be visible when its closer than that length")
func placed(to: Vector3) -> bool:
	return to.length() >= map.clip_start()


## Orbit's pivot's mark toward pole (the HUD's space, a unit vector): its disks, the widest first, each its points
## and its color; none with the pivot behind the view
func pivot_marker(pole: Vector3) -> Array:
	if pole.z <= MIN_VIEW_Z:
		return []
	var across := pole.cross(Vector3.RIGHT if absf(pole.x) < 0.9 else Vector3.UP).normalized()
	var across_too := pole.cross(across)
	var disks := []
	for ring in PIVOT_RINGS:
		var angle: float = PIVOT_ANGLE * float(ring[0])
		var disk := PackedVector3Array()
		for i in range(32):
			var turn := TAU * i / 32.0
			var direction: Vector3 = cos(angle) * pole + sin(angle) * (cos(turn) * across + sin(turn) * across_too)
			disk.append(direction * (DOT_DEPTH / direction.z))
		disks.append([disk, ring[1]])
	return disks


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
	modulate.a = OPACITY if settings.get("translucent", false) else 1.0
	var z := SHAPE_DEPTH
	var travel := GIMBAL_HALF - GIMBAL_DOT_HALF
	var axes := [stick(0), stick(1), stick(2), stick(3)]
	# The marks of a place in the map first, under the rest of the HUD where they meet it: the horizon's down dot on
	# the selected object, and orbit's pivot, while orbit is on with something selected. Neither with its place
	# nearer than the view starts: nothing nearer than that is seen (placed())
	var down: Vector3 = map.horizon_down()
	var drawn := horizon(down) if down != Vector3.ZERO else [[], [], []]
	var down_placed: bool = down.length() < PLACELESS
	if down_placed and placed(down):
		for wedge in drawn[1]:
			fill(wedge[0], wedge[1])
	var pivot: Vector3 = settings.get("pivot", Vector3.ZERO)
	if pivot_shown and pivot != Vector3.ZERO and placed(pivot):
		for disk in pivot_marker(in_hud(pivot.normalized())):
			fill(disk[0], disk[1])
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
				var band: Vector2 = settings["bands"][pair[0]]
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
	for curve in drawn[0]:
		polyline(curve[0], curve[1], curve[2])
	# (the dots with no place: up, and down with nothing selected)
	var dots: Array = drawn[2] if down_placed else drawn[1] + drawn[2]
	var velocity: Vector3 = map.velocity()
	if settings["velocity"] and velocity.length() > MIN_SPEED:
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
	# The horizon's dots: their sectors, black and white in turn
	for wedge in dots:
		fill(wedge[0], wedge[1])
	for g in gimbals:
		if not settings["gimbal_values"]:
			break
		var middle := Vector2(g[0] * -GIMBAL_CENTER.x, GIMBAL_CENTER.y)
		text(str(int(round(100.0 * axes[g[2]]))), Vector3(middle.x, middle.y + GIMBAL_HALF + VALUE_GAP, TEXT_DEPTH), VALUE_SIZE, "CENTER", false)
		text(str(int(round(100.0 * axes[g[1]]))), Vector3(middle.x + g[0] * (GIMBAL_HALF + VALUE_GAP), middle.y, TEXT_DEPTH), VALUE_SIZE,
			"LEFT" if g[0] > 0.0 else "RIGHT", true)
	if not readouts_shown:
		return
	var lines := ["FPS: %d" % Engine.get_frames_per_second()] if show_fps else []
	var readouts: String = map.readouts() if map.has_method("readouts") else ""
	if readouts != "":
		lines.append_array(readouts.split("\n"))
	for row in range(lines.size()):
		text(lines[row], Vector3(READOUTS_RIGHT, READOUTS_TOP + row * READOUTS_LINE, TEXT_DEPTH), READOUTS_SIZE, "RIGHT", false)
