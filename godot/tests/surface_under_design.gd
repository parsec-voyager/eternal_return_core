extends Node
## The map's own plain surface lies under its design at every depth (main.gd --map=<a surface map>
## --test=res://tests/surface_under_design.gd --profile=<a test's own> [--inside: from under the surface, gone through
## it let go and selected again, the user's inside test] [--no-cut: with --inside, the frames drawn whole as from outside: what the check is for, FAIL expected] [--levels=<n>, default 16] [--settle=<frames at each depth>, default 45] [--shots=<folder>: the failing depths' two pictures, with --all every depth's] [--glide: see below],
## in a window). The levels draw the design's bars alone; the plain between them is the map's surface, built about
## the camera from the faces' lattice cells. Where that surface is off the face the design lies on (a bent quad's
## two flat triangles, a smooth chart's flat faces) it stands over the design and hides it, or the drone flies
## between the two: the user's Penrose sphere, 5 December 2026, a black plane over the design 3 to 13 levels down.
## The drone, selected, goes down half its height at a time (a level a step), auto scale settling it; at each depth
## the view 25 degrees under the horizon is drawn four ways (the floor alone, out to a dozen heights): the surface
## with the design and without, the design alone, and nothing. The design's pixels are those the design changes: over
## the surface, and over nothing. The surface may hide few of those the bare design shows, and it must be there (the
## map's surface_triangles(): a surface of no triangles hides nothing, and passed).
## A smooth map's surface was its mesh's flat faces: from inside (--inside) they covered all of the design at its
## first depths (the knot: 0 to 3% seen). Another part of the body may stand in front of the view (the smooth monkey's
## brow, at one depth: 55%), which the bare design's picture doesn't have: half is asked for. Prints a line a depth
## and UNDER PASS or FAIL. With --inside the frames are looked at too. They stand on the surface's far side, and from
## inside one sees of them what reaches through it, their sunk feet: each piece drawn up to its own ground (the height
## 0 of its own units) and no further, the same from any distance (the user, 7 December 2026: "the floor never moves
## relative to the frames", "no morphing or stretching as you get closer"; the floor's depth cut them at a line that
## moved with the distance). The view is drawn once more with every frame's fragment in one of two plain colors, by
## which side of its piece's ground it is: none over the ground may be drawn (OVER pixels at most), and on a map
## with frames their feet must be (FEET pixels at least, at most of the depths).
## With --glide[=<share of the height a frame, default 0.03>] the drone then glides along the surface at the depth it
## reached (--glide-frames=<n>, default 600), the frames out of the picture, and every SAMPLE frames the design's
## share of the view's lower part is read as it's drawn, in motion: the pixels bright and saturated (a strapwork's
## bars on a dark plain: the measure means nothing on a map colored otherwise). A sample under DIP of the median of
## the 15 before it is the design gone from the floor for a moment (the user's smooth knot, 8 December 2026: the
## pattern missing or flickering, not reproduced since): counted, its picture saved with --shots, and a FAIL.

const Args := preload("res://args.gd")
## The share of the bare design's pixels still seen with the surface drawn, at least; a depth with fewer than FEW of
## them bare isn't judged
const SEEN := 0.5
const FEW := 3000
## Two pixels differ when their channels are this far apart in all
const DIFFERS := 0.06
## From inside: how many pixels of the frames over their ground may be drawn at a depth (edges' blends), how many of
## their feet must be, and at what share of the depths
## How many times the way in is gone on along, if the part gone into was gone out of again
const HOPS := 10
const OVER := 20
const FEET := 200
const FEET_DEPTHS := 0.75
## How many of the drone's heights out the pictures are drawn
const REACH := 12.0
## A glide: how often the design's share of the view is read (frames), and the share of the last 15 reads' median
## under which a read is a dip
const SAMPLE := 4
const DIP := 0.6

var main: Node
var folder := ""
var levels := 16
## How many frames auto scale and the builds are given at each depth
var settle := 45
var failures := 0
## At how many depths the frames' feet were seen from inside
var feet := 0
var inside := false
## Whether the map has 3D frames (its file's "frames")
var framed := false
## A glide after the depths: the share of the drone's height flown along the surface a frame (0: none), and for how
## many frames
var glide := 0.0
var glide_frames := 600


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--shots="):
			folder = argument.trim_prefix("--shots=")
		elif argument.begins_with("--settle="):
			settle = int(argument.trim_prefix("--settle="))
		elif argument.begins_with("--levels="):
			levels = int(argument.trim_prefix("--levels="))
		elif argument == "--glide":
			glide = 0.03
		elif argument.begins_with("--glide="):
			glide = float(argument.trim_prefix("--glide="))
		elif argument.begins_with("--glide-frames="):
			glide_frames = int(argument.trim_prefix("--glide-frames="))
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		main.map.fly(Vector3.ZERO, 1.0 / 60.0)
		await get_tree().process_frame


## The map's own surface's node: of the meshes the map draws with a depth push, the one pushed deepest
func surface_node() -> MeshInstance3D:
	var found: MeshInstance3D = null
	var deepest := -1.0
	for child in main.map.get_children():
		if child is MeshInstance3D and child.material_override is ShaderMaterial:
			var push = child.material_override.get_shader_parameter("push")
			if push != null and float(push) > deepest:
				deepest = float(push)
				found = child
	return found


## The surface in the camera's layers or out of them
func show_surface(shown: bool) -> void:
	var node := surface_node()
	if node:
		node.layers = 1 if shown else 0


## How many triangles the map's own surface was last built with
func surface_triangles() -> int:
	return main.map.surface_triangles()


## How many of a picture's pixels (every other one each way) differ from the same view drawn without the design, and
## aren't darker than it in every channel (a bar's dark outline shows against the sky and not against the dark floor)
func design(image: Image, without: Image) -> int:
	var found := 0
	var size := image.get_size()
	for y in range(0, size.y, 2):
		for x in range(0, size.x, 2):
			var a := image.get_pixel(x, y)
			var b := without.get_pixel(x, y)
			if absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) > DIFFERS and (a.r > b.r or a.g > b.g or a.b > b.b):
				found += 1
	return found


## The levels (the design) in the camera's layers or out of them
func show_levels(shown: bool) -> void:
	var surface := surface_node()
	for child in main.map.get_children():
		if of_floor(child) and child != surface:
			child.layers = 1 if shown else 0


## The view drawn out to REACH heights only (the body's far side, and what the fog has all but taken, left out)
func picture() -> Image:
	await frames(2)
	var far: float = main.camera.far
	# (in drawn units: the map is drawn at main.gd's render_scale)
	main.camera.far = maxf(main.camera.near * 2.0, REACH * main.map.height() * main.render_scale)
	await RenderingServer.frame_post_draw
	var image: Image = get_viewport().get_texture().get_image()
	main.camera.far = far
	return image


## Whether a node is one of the floor's (the surface or a level: drawn with a depth push)
func of_floor(node: Node) -> bool:
	return node is MeshInstance3D and node.material_override is ShaderMaterial and node.material_override.get_shader_parameter("push") != null


## Everything the map draws but its floor (the 3D frames) out of the camera's layers (without the surface they'd
## show through from the body's far side), or back in them
func hide_frames(node: Node, hidden: bool) -> void:
	for child in node.get_children():
		if child is VisualInstance3D and not of_floor(child):
			child.layers = 0 if hidden else 1
		hide_frames(child, hidden)


## The frames' material (their pieces': every level's instances and the giant levels' meshes share it)
func frames_material(node: Node = main.map) -> ShaderMaterial:
	for child in node.get_children():
		if child is MultiMeshInstance3D and child.material_override is ShaderMaterial:
			return child.material_override
		var found := frames_material(child)
		if found:
			return found
	return null


## The frames drawn in two plain colors by which side of its piece's ground a fragment is (over: magenta, under:
## green; unlit, unfogged), or as they were: their shader's text with a height added (an instanced piece's is its
## solid's own z, a giant level's face says its side in its colors' alpha: frames.rs under_shader()). False if the
## frames have no shader to mark.
var marked_shader: Shader
var marked_code := ""
func mark(on: bool) -> bool:
	if not on:
		if marked_shader:
			marked_shader.code = marked_code
			marked_shader = null
		main.show_fog()
		return true
	var material := frames_material()
	if material == null or not ("    FOG = fog.fog;" in material.shader.code):
		return false
	marked_shader = material.shader
	marked_code = marked_shader.code
	var code := marked_code
	if not ("void vertex() {" in code):
		code = code.replace("void fragment() {", "void vertex() {\n}\nvoid fragment() {")
	code = code.replace("void vertex() {", "varying float height;\nvoid vertex() {\n    height = COLOR.a > 0.75 ? VERTEX.z : COLOR.a - 0.25;")
	code = code.replace("    FOG = fog.fog;",
		"    FOG = vec4(0.0);\n    ALBEDO = vec3(0.0);\n    EMISSION = height > 0.0 ? vec3(1.0, 0.0, 1.0) : vec3(0.0, 1.0, 0.0);")
	marked_shader.code = code
	if main.fog:
		main.fog.visible = false
	return true


## How many of a picture's pixels (every other one each way) are the mark's color for a fragment over its piece's
## ground, and for one under it
func marks(image: Image) -> Vector2i:
	var found := Vector2i.ZERO
	var size := image.get_size()
	for y in range(0, size.y, 2):
		for x in range(0, size.x, 2):
			var p := image.get_pixel(x, y)
			if p.r > 0.85 and p.b > 0.85 and p.g < 0.15:
				found.x += 1
			elif p.g > 0.85 and p.r < 0.15 and p.b < 0.15:
				found.y += 1
	return found


## How many pixels a picture's count is out of (every other one each way)
func looked() -> float:
	var size := get_viewport().get_texture().get_size()
	return ceilf(size.x / 2.0) * ceilf(size.y / 2.0)


## How many of two pictures' pixels (every other one each way) differ
func differ(a: Image, b: Image) -> int:
	var found := 0
	var size := a.get_size()
	for y in range(0, size.y, 2):
		for x in range(0, size.x, 2):
			var p := a.get_pixel(x, y)
			var q := b.get_pixel(x, y)
			if absf(p.r - q.r) + absf(p.g - q.g) + absf(p.b - q.b) > DIFFERS:
				found += 1
	return found


## The share of a picture's lower 60% that is bright and saturated: a strapwork's bars, not its dark plain
func colorful(image: Image) -> float:
	image.resize(160, 90, Image.INTERPOLATE_NEAREST)
	var count := 0
	for y in range(36, 90):
		for x in range(160):
			var c := image.get_pixel(x, y)
			if c.s > 0.45 and c.v > 0.55:
				count += 1
	return float(count) / float(54 * 160)


## The glide (--glide): along the surface at the height auto scale holds, the view 25 degrees under the horizon, the
## design's share of it read every SAMPLE frames. How many reads dipped.
func glided() -> int:
	var map = main.map
	hide_frames(map, true)
	var shares: Array = []
	var dips: Array = []
	for f in range(1, glide_frames + 1):
		var up: Vector3 = map.up()
		var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
		map.fly(ahead * glide * map.height(), 1.0 / 60.0)
		main.camera.global_transform.basis = Basis.looking_at(ahead.rotated(ahead.cross(up).normalized(), deg_to_rad(-25.0)), up)
		await get_tree().process_frame
		if f % SAMPLE != 0:
			continue
		await RenderingServer.frame_post_draw
		var image: Image = get_viewport().get_texture().get_image()
		var share := colorful(image.duplicate())
		# (against the reads just before: what's in view changes along the way)
		if shares.size() >= 15:
			var recent: Array = shares.slice(shares.size() - 15)
			recent.sort()
			if share < DIP * recent[7]:
				dips.append(f)
				print("UNDER glide frame %d: the design in %.1f%% of the view's lower part, %.1f%% the median before: %s" % [
					f, 100.0 * share, 100.0 * recent[7], String(map.stats()).substr(0, 120)])
				if folder != "":
					image.save_png(folder.path_join("glide_%04d.png" % f))
		shares.append(share)
	hide_frames(map, false)
	var sorted := shares.duplicate()
	sorted.sort()
	print("UNDER glide: %d reads over %d frames, the design in %.1f%% of the view's lower part (median; %.1f%% to %.1f%%), %d dips%s" % [
		shares.size(), glide_frames, 100.0 * sorted[sorted.size() / 2], 100.0 * sorted[0], 100.0 * sorted[sorted.size() - 1],
		dips.size(), "" if dips.is_empty() else " at frames %s" % [dips]])
	return dips.size()


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	main.hud.visible = false
	var map = main.map
	await frames(60)
	inside = "--inside" in Args.user()
	var data = JSON.parse_string(FileAccess.get_file_as_string(main.map_path))
	framed = data is Dictionary and data.get("frames") != null
	if inside:
		# The user's inside test: let go, through the surface, selected again from inside (auto scale then keeps the
		# drone off the surface's inner side, and the steps below go down toward it from there)
		main.ui.change("control_settings", "auto_deselect", true)
		main.ui.change("control_settings", "select_nearest", false)
		for k in range(20):
			map.fly(-map.up() * 0.1 * map.height(), 1.0 / 60.0)
			await get_tree().process_frame
		# (a thin part, a monkey's ear, is gone through and out the other side: on the same way, a height at a time,
		# to the next part)
		var down: Vector3 = -map.up()
		for hop in range(HOPS):
			main.ui.change("control_settings", "select_nearest", false)
			map.click_released()
			await frames(2)
			map.fly(down * (1.3 if hop == 0 else 1.0) * map.height(), 1.0 / 60.0)
			await frames(2)
			main.ui.change("control_settings", "select_nearest", true)
			await frames(120)
			if map.under():
				break
		if not map.under():
			print("UNDER FAIL: the drone isn't under the surface (a thin part gone through and out)")
			get_tree().quit()
			return
		if "--no-cut" in Args.user():
			map.set_frames_cut(false)
	for depth in range(levels):
		map.fly(-map.up() * 0.5 * map.height(), 1.0 / 60.0)
		await frames(settle)
		var up: Vector3 = map.up()
		var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
		main.camera.global_transform.basis = Basis.looking_at(ahead.rotated(ahead.cross(up).normalized(), deg_to_rad(-25.0)), up)
		# From inside, what stands on the surface's far side (the 3D frames) is behind it: the view with them and
		# without must be the same picture
		var whole: Image = await picture() if inside else null
		var marked: Image = null
		var found := Vector2i.ZERO
		if inside and framed:
			if not mark(true):
				print("UNDER FAIL: the frames have no shader to mark")
				get_tree().quit()
				return
			marked = await picture()
			mark(false)
			found = marks(marked)
			feet += 1 if found.y >= FEET else 0
		hide_frames(map, true)
		var with: Image = await picture()
		show_levels(false)
		var plain: Image = await picture()
		show_surface(false)
		var nothing: Image = await picture()
		show_levels(true)
		var bare: Image = await picture()
		show_surface(true)
		hide_frames(map, false)
		var seen := design(with, plain)
		var there := design(bare, nothing)
		var through := differ(whole, with) if inside else 0
		# (and the surface must be there at all: with none, nothing hides the design, and the count above is content.
		# A smooth map's wasn't from some 23 levels down, 7 December 2026: every cell left out by its corners)
		var ok := (there < FEW or seen >= SEEN * there) and found.x <= OVER and surface_triangles() > 0
		failures += 0 if ok else 1
		print("UNDER depth %d %s: %d of the design's %d pixels seen with the surface drawn (%.0f%%)%s; %.1f drone m up, the surface %d triangles: %s" % [
			depth, "ok" if ok else "FAIL", seen, there, 100.0 * seen / maxf(there, 1.0),
			"" if not inside else ", the frames in %.2f%% of the picture" % (100.0 * through / looked()) if not framed else
				", the frames in %.2f%% of the picture: %d pixels over their ground, %d of their feet" % [100.0 * through / looked(), found.x, found.y],
			map.height() / map.drone_scale(), surface_triangles(), String(map.stats()).substr(0, 40)])
		if folder != "" and (not ok or "--all" in Args.user()):
			if whole != null:
				whole.save_png(folder.path_join("depth%d_whole.png" % depth))
			if marked != null:
				marked.save_png(folder.path_join("depth%d_marked.png" % depth))
			with.save_png(folder.path_join("depth%d_with.png" % depth))
			bare.save_png(folder.path_join("depth%d_bare.png" % depth))
	if inside and framed and feet < FEET_DEPTHS * levels:
		failures += 1
		print("UNDER: the frames' feet were seen at %d of %d depths only" % [feet, levels])
	if glide > 0.0 and await glided() > 0:
		failures += 1
	print("UNDER %s" % ("PASS" if failures == 0 else "FAIL (%d depths or the glide)" % failures))
	get_tree().quit()
