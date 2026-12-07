extends Node
## The map's own plain surface lies under its design at every depth (main.gd --map=<a surface map>
## --test=res://tests/surface_under_design.gd --profile=<a test's own> [--inside: from under the surface, gone through
## it let go and selected again, the user's inside test] [--levels=<n>, default 16] [--settle=<frames at each depth>, default 45] [--shots=<folder>: the failing depths' two pictures, with --all every depth's],
## in a window). The levels draw the design's bars alone; the plain between them is the map's surface, built about
## the camera from the faces' lattice cells. Where that surface is off the face the design lies on (a bent quad's
## two flat triangles, a smooth chart's flat faces) it stands over the design and hides it, or the drone flies
## between the two: the user's Penrose sphere, 5 December 2026, a black plane over the design 3 to 13 levels down.
## The drone, selected, goes down half its height at a time (a level a step), auto scale settling it; at each depth
## the view 25 degrees under the horizon is drawn four ways (the floor alone, out to a dozen heights): the surface
## with the design and without, the design alone, and nothing. The design's pixels are those the design changes: over
## the surface, and over nothing. The surface may hide few of those the bare design shows.
## A smooth map's surface was its mesh's flat faces: from inside (--inside) they covered all of the design at its
## first depths (the knot: 0 to 3% seen). Another part of the body may stand in front of the view (the smooth monkey's
## brow, at one depth: 55%), which the bare design's picture doesn't have: half is asked for. Prints a line a depth
## and UNDER PASS or FAIL. With --inside the frames are looked for too: they stand on the surface's far side, and
## from inside the user wants them seen whole through the floor, as they stand outside (the floor is drawn behind
## them there). On a map with frames they must change a share of the picture (FRAMES of it): at its true depth the
## floor hid all but what reaches through it ("growing out of the floor", 6 December 2026).

const Args := preload("res://args.gd")
## The share of the bare design's pixels still seen with the surface drawn, at least; a depth with fewer than FEW of
## them bare isn't judged
const SEEN := 0.5
const FEW := 3000
## Two pixels differ when their channels are this far apart in all
const DIFFERS := 0.06
## The share of the picture the frames must change from inside, on a map that has them
const FRAMES := 0.03
## How many of the drone's heights out the pictures are drawn
const REACH := 12.0

var main: Node
var folder := ""
var levels := 16
## How many frames auto scale and the builds are given at each depth
var settle := 45
var failures := 0
var inside := false
## Whether the map has 3D frames (its file's "frames")
var framed := false


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--shots="):
			folder = argument.trim_prefix("--shots=")
		elif argument.begins_with("--settle="):
			settle = int(argument.trim_prefix("--settle="))
		elif argument.begins_with("--levels="):
			levels = int(argument.trim_prefix("--levels="))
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


## How many triangles the map's own surface is drawn with now
func surface_triangles() -> int:
	var node := surface_node()
	if node == null or node.mesh == null or node.mesh.get_surface_count() == 0:
		return 0
	var arrays: Array = node.mesh.surface_get_arrays(0)
	var index = arrays[Mesh.ARRAY_INDEX]
	return (index.size() if index != null and index.size() > 0 else arrays[Mesh.ARRAY_VERTEX].size()) / 3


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
	main.camera.far = maxf(main.camera.near * 2.0, REACH * main.map.height())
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
		main.ui.change("control_settings", "select_nearest", false)
		main.ui.change("control_settings", "auto_deselect", true)
		for k in range(20):
			map.fly(-map.up() * 0.1 * map.height(), 1.0 / 60.0)
			await get_tree().process_frame
		map.click_released()
		await frames(2)
		map.fly(-map.up() * 1.3 * map.height(), 1.0 / 60.0)
		await frames(2)
		main.ui.change("control_settings", "select_nearest", true)
		await frames(120)
		if not map.under():
			print("UNDER FAIL: the drone isn't under the surface (a thin part gone through and out)")
			get_tree().quit()
			return
	for depth in range(levels):
		map.fly(-map.up() * 0.5 * map.height(), 1.0 / 60.0)
		await frames(settle)
		var up: Vector3 = map.up()
		var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
		main.camera.global_transform.basis = Basis.looking_at(ahead.rotated(ahead.cross(up).normalized(), deg_to_rad(-25.0)), up)
		# From inside, what stands on the surface's far side (the 3D frames) is behind it: the view with them and
		# without must be the same picture
		var whole: Image = await picture() if inside else null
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
		var ok := (there < FEW or seen >= SEEN * there) and (not inside or not framed or through >= FRAMES * looked())
		failures += 0 if ok else 1
		print("UNDER depth %d %s: %d of the design's %d pixels seen with the surface drawn (%.0f%%)%s; %.1f drone m up, the surface %d triangles: %s" % [
			depth, "ok" if ok else "FAIL", seen, there, 100.0 * seen / maxf(there, 1.0),
			", the frames seen in %.0f%% of the picture" % (100.0 * through / looked()) if inside else "",
			map.height() / map.drone_scale(), surface_triangles(), String(map.stats()).substr(0, 40)])
		if folder != "" and (not ok or "--all" in Args.user()):
			if whole != null:
				whole.save_png(folder.path_join("depth%d_whole.png" % depth))
			with.save_png(folder.path_join("depth%d_with.png" % depth))
			bare.save_png(folder.path_join("depth%d_bare.png" % depth))
	print("UNDER %s" % ("PASS" if failures == 0 else "FAIL (%d depths)" % failures))
	get_tree().quit()
