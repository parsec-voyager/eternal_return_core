extends Node
## The sphere maps' floor shaders drawn (main.gd --test=res://tests/sphere_shader_check.gd, in a window: headless Godot
## draws nothing; with --rendering-method mobile, the Quest's renderer): each layout's shader for each motif
## (sphere.gdshader, the cube's stars; sphere_ico.gdshader, the icosahedron's; sphere_carpet.gdshader, the cube's binary
## carpet; sphere_gasket.gdshader, the icosahedron's Sierpinski globe) on a quad in a SubViewport of its own, its
## uniforms set to the add-on's own for a few views of a sphere map of that layout and motif
## (tests/sphere_shader_fixture.json, sphere_ico_shader_fixture.json, sphere_carpet_shader_fixture.json and
## sphere_gasket_shader_fixture.json, made by tools/sphere_shader_fixture.py from the add-on's plan: the globe, its
## corner, a dive low over a face, a dive next to a corner of the cube or where five of the icosahedron's faces meet, a
## dive 2^200 units deep), each drawn and saved as a PNG (--out=<folder>; the views' names start with their fixture's
## word, ico_, carpet_ or gasket_, the cube's stars' with none). What's checked:
## - no shader error is logged, each shader's tile pass (sphere_tiles.gdshader, sphere_ico_tiles.gdshader,
##   sphere_carpet_tiles.gdshader, sphere_gasket_tiles.gdshader) drawn on its dive's view too, as ErSphere draws it:
##   its picture whole numbers, its tiles keeping some levels and not others (sphere_tiles_check.gd checks the pass
##   against none)
## - every view shows the floor, in more than a few colors, where its rays meet the sphere and nowhere else (the
##   sphere's edge worked out here, where the sphere has a size a float holds)
## - with --reference=<folder> (the same views drawn by the add-on's own shader, tools/sphere_shader_reference.py):
##   each picture is the add-on's, but for a few edge pixels
## - the depth it writes, each shader's: a box through the globe shows where it's nearer than the sphere and nowhere
##   else
## - the headset's fog on it, each shader's: the dive's picture fogged is its plain picture times the light the fog
##   leaves at each pixel's distance, plus the air's
## Prints each of those, then SPHERE SHADER PASS or FAIL, and quits.

const Args := preload("res://args.gd")

## The views (a missing file is said, and fails), and each layout's shader for each motif by its views' plan's layout
## and motif (kind_of(): the cube's has no layout, the stars' no motif)
const FIXTURES := ["res://tests/sphere_shader_fixture.json", "res://tests/sphere_ico_shader_fixture.json",
		"res://tests/sphere_carpet_shader_fixture.json", "res://tests/sphere_gasket_shader_fixture.json"]
const SHADERS := {"cube stars": "res://sphere.gdshader", "ico stars": "res://sphere_ico.gdshader",
		"cube sierpinski": "res://sphere_carpet.gdshader", "ico sierpinski": "res://sphere_gasket.gdshader"}
const TILE_SHADERS := {"cube stars": "res://sphere_tiles.gdshader", "ico stars": "res://sphere_ico_tiles.gdshader",
		"cube sierpinski": "res://sphere_carpet_tiles.gdshader", "ico sierpinski": "res://sphere_gasket_tiles.gdshader"}
## Each fixture's word, its views' names' start (the cube's stars' none): its depth, fog and tile pass pictures are
## sphere_<word>depth, ...
const WORDS := ["", "ico_", "carpet_", "gasket_"]
## The tile pass's tiles (TILE x TILE pixels) and uTiles's row in the sphere's rows (sphere_head.gdshaderinc)
const TILE := 8.0
const TILES_ROW := 22
const SIZE := Vector2i(960, 540)
const FRAMES := 6
## A view shows the floor if the sphere covers this share of it at least, in this many colors at least (8-bit)
const COVERED := 0.1
const COLORS := 24
## What the sky is here, and the box: no floor color is either
const SKY := Color(1.0, 0.0, 1.0)
const BOX := Color(0.0, 1.0, 1.0)
## Pixels (a share of a picture) that may be something else than worked out here: the sphere's and the box's edges
const EDGE := 0.005
## Against the add-on's picture: a pixel more than LEVELS off (8-bit, any channel) is different, and DIFFERENT of a
## picture may be (lines' edges a rounding apart)
const LEVELS := 8
const DIFFERENT := 0.002
## The fog check's fog: its distance (map units, the dive's view being some 10 to its floor), its color, and how many
## levels a fogged pixel may be off what its plain picture's 8 bits give
const FOG_DISTANCE := 60.0
const FOG_COLOR := Vector3(0.2, 0.5, 0.9)
const FOG_EXTINCTION := Vector3(0.349, 0.256, 0.179)
const FOG_LEVELS := 4


## Godot's errors while the shaders compile and draw: a shader's are of their own type, and say "shader" besides
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type == Logger.ERROR_TYPE_SHADER or text.to_lower().contains("shader"):
			lock.lock()
			found.append(text)
			lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		if error and message.to_lower().contains("shader"):
			lock.lock()
			found.append(message.strip_edges())
			lock.unlock()


var out := ""
var reference := ""
var errors := Errors.new()
var viewport: SubViewport
var camera: Camera3D
var failed := false


func _ready() -> void:
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--reference="):
			reference = argument.trim_prefix("--reference=")
	OS.add_logger(errors)
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		await RenderingServer.frame_post_draw


## The SubViewport's picture after a few frames, saved as title if there's a folder to save to
func picture(title: String) -> Image:
	await frames(FRAMES)
	var image := viewport.get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	if out != "":
		image.save_png(out.path_join(title + ".png"))
	return image


func check(passed: bool, text: String) -> void:
	print("%s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


## A quad over a whole view with shader on it, never culled
func quad(shader_path: String) -> MeshInstance3D:
	var mesh := QuadMesh.new()
	mesh.size = Vector2(2.0, 2.0)
	var material := ShaderMaterial.new()
	material.shader = load(shader_path)
	mesh.material = material
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.custom_aabb = AABB(Vector3.ONE * -1e9, Vector3.ONE * 2e9)
	return instance


func vector3(a: Array) -> Vector3:
	return Vector3(a[0], a[1], a[2])


## A view's layout and motif, SHADERS' key: "ico" for the icosahedron's, "cube" for the cube's, then "stars" or
## "sierpinski"
func kind_of(view: Dictionary) -> String:
	return "%s %s" % [view["plan"].get("layout", "cube"), view["plan"].get("motif", "stars")]


## A view's uniforms on material (sphere_head.gdshaderinc lists them), the map's axes being the world's
func set_uniforms(material: ShaderMaterial, view: Dictionary) -> void:
	var rows := PackedVector4Array()
	for row: Array in view["rows"]:
		rows.append(Vector4(row[0], row[1], row[2], row[3]))
	var levels := PackedVector4Array()
	for row: Array in view["levels"]:
		levels.append(Vector4(row[0], row[1], row[2], row[3]))
	var fold: Array = view["fold"]
	# The fixture's fold is by rows, a Basis is made of its columns
	material.set_shader_parameter("uFold", Basis(Vector3(fold[0], fold[3], fold[6]), Vector3(fold[1], fold[4], fold[7]),
			Vector3(fold[2], fold[5], fold[8])))
	material.set_shader_parameter("uMapFromWorld", Basis.IDENTITY)
	material.set_shader_parameter("er_sphere_rows", rows)
	material.set_shader_parameter("er_level_rows", levels)


## The camera where a view's is: the world's origin is the map's, the anchor's point on the sphere
func place_camera(view: Dictionary) -> void:
	camera.global_transform = Transform3D(Basis.looking_at(vector3(view["looks"]), vector3(view["up"])),
			vector3(view["camera"]))
	camera.fov = view["fov"]
	camera.near = 1.0e-7 * (view["far"] as float)
	camera.far = view["far"]


## How far along the camera's ray through a pixel a view's sphere is (the ray's unit direction's lengths), or -1 if it
## misses: the add-on's ray_hit(), which has no cancellation however big the sphere, in the script's 64-bit floats
## (a Vector3's are 32-bit)
func sphere_along(view: Dictionary, pixel: Vector2) -> float:
	var c: Array = view["camera"]
	var n: Array = view["rows"][1]
	var k: float = view["rows"][0][3]
	var d := camera.project_ray_normal(pixel)
	var a := k * (d.x * d.x + d.y * d.y + d.z * d.z)
	var b: float = k * (d.x * c[0] + d.y * c[1] + d.z * c[2]) + d.x * n[0] + d.y * n[1] + d.z * n[2]
	var q: float = k * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]) + 2.0 * (c[0] * n[0] + c[1] * n[1] + c[2] * n[2])
	var disc := b * b - a * q
	if disc < 0.0 or b >= 0.0 or q <= 0.0:
		return -1.0
	return q / (-b + sqrt(disc))


## How far along the camera's ray through a pixel a box about center is (half its side: half), or -1 if it misses
func box_along(center: Vector3, half: float, pixel: Vector2) -> float:
	var o := camera.global_position - center
	var d := camera.project_ray_normal(pixel)
	var enter := -INF
	var leave := INF
	for i in range(3):
		if absf(d[i]) < 1e-12:
			if absf(o[i]) > half:
				return -1.0
			continue
		var t0 := (-half - o[i]) / d[i]
		var t1 := (half - o[i]) / d[i]
		enter = maxf(enter, minf(t0, t1))
		leave = minf(leave, maxf(t0, t1))
	return enter if enter <= leave and enter > 0.0 else -1.0


func near_color(data: PackedByteArray, i: int, color: Color) -> bool:
	return absi(data[i] - color.r8) <= 2 and absi(data[i + 1] - color.g8) <= 2 and absi(data[i + 2] - color.b8) <= 2


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("SPHERE SHADER FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var all_views := []
	for path: String in FIXTURES:
		var fixture = JSON.parse_string(FileAccess.get_file_as_string(path))
		check(fixture is Dictionary, "%s: %s" % [path, "read" if fixture is Dictionary else "no views"])
		if fixture is Dictionary:
			all_views.append_array(fixture["views"])
	var views := {}
	for view: Dictionary in all_views:
		views[view["name"]] = view
	var shaders := {}
	for kind: String in SHADERS:
		shaders[kind] = load(SHADERS[kind])
	# The fog's uniforms are this check's from here on (main.gd sets its map's every frame)
	get_parent().set_process(false)
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", false)
	# A world of its own, so nothing of the map is in the picture: only the quad over a plain sky
	viewport = SubViewport.new()
	viewport.size = SIZE
	viewport.own_world_3d = true
	viewport.world_3d = World3D.new()
	viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = SKY
	camera = Camera3D.new()
	camera.environment = environment
	camera.keep_aspect = Camera3D.KEEP_HEIGHT
	viewport.add_child(camera)
	var floor_quad := quad("res://sphere.gdshader")
	viewport.add_child(floor_quad)
	add_child(viewport)
	camera.make_current()
	var material: ShaderMaterial = floor_quad.mesh.material
	var plain := {}
	for view: Dictionary in all_views:
		var title: String = view["name"]
		material.shader = shaders[kind_of(view)]
		set_uniforms(material, view)
		place_camera(view)
		var image := await picture("sphere_" + title)
		plain[title] = image
		var data := image.get_data()
		var colors := {}
		var covered := 0
		# Where the floor is against where its rays meet the sphere (every other pixel)
		var wrong := 0
		var asked := 0
		for y in range(SIZE.y):
			for x in range(SIZE.x):
				var i := 3 * (y * SIZE.x + x)
				var is_floor := not near_color(data, i, SKY)
				if is_floor:
					covered += 1
					colors[(data[i] << 16) | (data[i + 1] << 8) | data[i + 2]] = true
				if x % 2 == 0 and y % 2 == 0:
					asked += 1
					if is_floor != (sphere_along(view, Vector2(x + 0.5, y + 0.5)) > 0.0):
						wrong += 1
		var share := float(covered) / float(SIZE.x * SIZE.y)
		check(share >= COVERED and colors.size() >= COLORS,
				"%s: the sphere covers %.1f%% of the view in %d colors" % [title, 100.0 * share, colors.size()])
		check(wrong <= EDGE * asked, "%s: %d of %d pixels aren't the floor where the ray meets the sphere, or are where it doesn't" % [title, wrong, asked])
		if reference != "":
			var theirs := Image.load_from_file(reference.path_join("sphere_%s.png" % title))
			if theirs == null or theirs.get_size() != SIZE:
				check(false, "%s: no picture of the add-on's of this size in %s" % [title, reference])
				continue
			theirs.convert(Image.FORMAT_RGB8)
			var other := theirs.get_data()
			var different := 0
			var worst := 0
			var total := 0
			for i in range(0, data.size(), 3):
				var off := maxi(absi(data[i] - other[i]), maxi(absi(data[i + 1] - other[i + 1]), absi(data[i + 2] - other[i + 2])))
				worst = maxi(worst, off)
				total += off
				if off > LEVELS:
					different += 1
			check(different <= DIFFERENT * SIZE.x * SIZE.y, "%s: against the add-on's picture %d pixels (%.3f%%) are more than %d levels off, the worst %d, %.3f on average" % [
					title, different, 100.0 * different / float(SIZE.x * SIZE.y), LEVELS, worst, total / float(SIZE.x * SIZE.y)])

	# Each shader's depth and fog, the cube's stars' pictures under their names from before the others were here
	for prefix in WORDS:
		if views.has(prefix + "globe") and views.has(prefix + "dive"):
			material.shader = shaders[kind_of(views[prefix + "globe"])]
			await check_depth(material, views[prefix + "globe"], "sphere_%sdepth" % prefix)
			await check_fog(material, views[prefix + "dive"], plain[prefix + "dive"], "sphere_%sfog" % prefix)

	# Each shader's tile pass on its dive's view, drawn as ErSphere draws it (sphere_tile_pass.gdshaderinc): that it
	# compiles and its picture holds whole numbers (sphere_tiles_check.gd checks what they say, against the main pass)
	floor_quad.visible = false
	var tiles := SubViewport.new()
	tiles.disable_3d = true
	tiles.use_hdr_2d = true
	tiles.transparent_bg = true
	tiles.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	tiles.size = Vector2i(ceili(SIZE.x / TILE), ceili(SIZE.y / TILE))
	var cover := ColorRect.new()
	cover.size = Vector2(tiles.size)
	var tile_material := ShaderMaterial.new()
	cover.material = tile_material
	tiles.add_child(cover)
	add_child(tiles)
	for prefix in WORDS:
		if views.has(prefix + "dive"):
			var dive: Dictionary = views[prefix + "dive"]
			place_camera(dive)
			tile_material.shader = load(TILE_SHADERS[kind_of(dive)])
			set_uniforms(tile_material, dive)
			var rows: PackedVector4Array = tile_material.get_shader_parameter("er_sphere_rows")
			rows[TILES_ROW] = Vector4(SIZE.x, SIZE.y, tiles.size.x, tiles.size.y)
			tile_material.set_shader_parameter("er_sphere_rows", rows)
			tile_material.set_shader_parameter("er_tile_rows", tile_rows())
			await frames(FRAMES)
			check_tiles(tiles.get_texture().get_image(), "sphere_%stiles" % prefix)
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("shader error: %s" % text)
	check(logged.is_empty(), "%d shader errors logged" % logged.size())
	print("SPHERE SHADER %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)


## The tile pass's view rows for the camera (er_tile_rows: its rays by columns, then their inverse; the world's axes
## are the map's here), as ErSphere's tile_rows() makes them
func tile_rows() -> PackedVector4Array:
	var p := camera.get_camera_projection()
	var b := camera.global_transform.basis
	var rays := Basis(b * Vector3(1.0 / p.x.x, 0.0, 0.0), b * Vector3(0.0, 1.0 / p.y.y, 0.0),
			b * Vector3(p.z.x / p.x.x, p.z.y / p.y.y, -1.0))
	var back := rays.inverse()
	var rows := PackedVector4Array()
	rows.resize(12)
	for j in 3:
		rows[j] = Vector4(rays[j].x, rays[j].y, rays[j].z, 0.0)
		rows[3 + j] = Vector4(back[j].x, back[j].y, back[j].z, 0.0)
	return rows


## A tile pass's picture: every channel a whole number from -2048 to 2047, and some tiles keeping some levels and
## leaving out others
func check_tiles(image: Image, title: String) -> void:
	var wrong := 0
	var kept := 0
	var some := 0
	for y in image.get_height():
		for x in image.get_width():
			var c := image.get_pixel(x, y)
			var count := 0
			for v: float in [c.r, c.g, c.b, c.a]:
				if v != roundf(v) or v < -2048.0 or v > 2047.0:
					wrong += 1
				else:
					var word := int(v) + 2048
					while word != 0:
						count += word & 1
						word >>= 1
			kept += count
			if count > 0 and count < 48:
				some += 1
	var texels := image.get_width() * image.get_height()
	check(wrong == 0 and some > 0, "%s: %d channels of the tile pass's picture aren't whole numbers from -2048 to 2047; %d of %d tiles keep some levels, not all, %.1f on average" % [
			title, wrong, some, texels, kept / float(maxi(texels, 1))])


## The depth: a box about the globe's center, its faces' middles inside the sphere and its corners out of it
func check_depth(material: ShaderMaterial, globe: Dictionary, title: String) -> void:
	set_uniforms(material, globe)
	place_camera(globe)
	var radius: float = globe["radius"]
	var center := -radius * Vector3(globe["rows"][1][0], globe["rows"][1][1], globe["rows"][1][2])
	var box := MeshInstance3D.new()
	box.mesh = BoxMesh.new()
	box.mesh.size = Vector3.ONE * 1.9 * radius
	var box_material := StandardMaterial3D.new()
	box_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	box_material.albedo_color = BOX
	box.mesh.material = box_material
	box.position = center
	viewport.add_child(box)
	var data := (await picture(title)).get_data()
	var wrong := 0
	var asked := 0
	var counts := [0, 0, 0]
	for y in range(0, SIZE.y, 2):
		for x in range(0, SIZE.x, 2):
			var pixel := Vector2(x + 0.5, y + 0.5)
			var to_sphere := sphere_along(globe, pixel)
			var to_box := box_along(center, 0.95 * radius, pixel)
			# 0 the sky, 1 the floor, 2 the box
			var expected := 2 if to_box > 0.0 and (to_sphere < 0.0 or to_box < to_sphere) else 1 if to_sphere > 0.0 else 0
			var i := 3 * (y * SIZE.x + x)
			var drawn := 2 if near_color(data, i, BOX) else 0 if near_color(data, i, SKY) else 1
			counts[expected] += 1
			asked += 1
			if drawn != expected:
				wrong += 1
	check(wrong <= EDGE * asked and counts[1] > 0.02 * asked and counts[2] > 0.02 * asked,
			"%s: %d of %d pixels aren't the nearer of the globe and a box through it (the box nearer at %d, the globe at %d)" % [
			title, wrong, asked, counts[2], counts[1]])
	box.queue_free()


## The headset's fog, no sun in it: over the dive's floor, against its plain picture
func check_fog(material: ShaderMaterial, dive: Dictionary, plain: Image, title: String) -> void:
	set_uniforms(material, dive)
	place_camera(dive)
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", true)
	RenderingServer.global_shader_parameter_set("er_fog_distance", FOG_DISTANCE)
	RenderingServer.global_shader_parameter_set("er_fog_color", FOG_COLOR)
	RenderingServer.global_shader_parameter_set("er_fog_extinction", FOG_EXTINCTION)
	RenderingServer.global_shader_parameter_set("er_fog_airlight", FOG_EXTINCTION)
	RenderingServer.global_shader_parameter_set("er_sun_direction", Vector3.ZERO)
	var data := (await picture(title)).get_data()
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", false)
	var before: PackedByteArray = plain.get_data()
	var wrong := 0
	var asked := 0
	var worst := 0
	for y in range(0, SIZE.y, 4):
		for x in range(0, SIZE.x, 4):
			var distance := sphere_along(dive, Vector2(x + 0.5, y + 0.5))
			var i := 3 * (y * SIZE.x + x)
			if distance <= 0.0 or near_color(before, i, SKY):
				continue
			asked += 1
			var off := 0
			for channel in range(3):
				var kept: float = exp(-distance / (FOG_EXTINCTION[channel] * FOG_DISTANCE))
				var light: float = Color(before[i + channel] / 255.0, 0.0, 0.0).srgb_to_linear().r * kept + FOG_COLOR[channel] * (1.0 - kept)
				off = maxi(off, absi(Color(light, 0.0, 0.0).linear_to_srgb().r8 - data[i + channel]))
			worst = maxi(worst, off)
			if off > FOG_LEVELS:
				wrong += 1
	check(asked > 1000 and wrong <= EDGE * asked, "%s: %d of %d of the dive's pixels are more than %d levels off its plain picture fogged, the worst %d" % [
			title, wrong, asked, FOG_LEVELS, worst])
