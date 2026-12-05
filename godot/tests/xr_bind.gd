extends Node
## What binds a frames map's frame in the headset (main.gd --map=<map> --test=res://tests/xr_bind.gd via
## user://launch_args; as a file pushed to the app's storage, --test=user://tests/xr_bind.gd, it runs in an installed
## build without a new export): the head held still on the map's start view, SEGMENT s each with one thing about what's
## drawn changed, "XR BIND <segment>: ..." printed at each segment's end with Godot's own counts of its last frame (draw
## calls, triangles) and the frames a second it made; the Quest's VrApi lines in logcat give the GPU's use and the
## app's GPU ms for each second (tools/quest_test.sh keeps them: vrapi.txt). The segments separate the three things a
## frame's GPU time can go on: triangles (half of every chunk's pieces: half the frames' triangles in the same draw
## calls), draw calls (every other chunk hidden: half of both), pixels (the foveation off and at its strongest: more
## and fewer shaded, the same triangles; and the floor's levels drawn front to back or back to front: fewer or more
## shaded twice), and say what the frames and the floor each cost (one hidden, the other).

const SETTLE := 10.0
const SEGMENT := 8.0

var main: Node
var mode := ""
var frames := 0
var kept := {}
var dropped := {}


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


## The map's nodes of a class, floor levels (MeshInstance3D) or the frames' chunks (MultiMeshInstance3D)
func nodes(chunks: bool) -> Array:
	var found := []
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		if (node is MultiMeshInstance3D) if chunks else (node is MeshInstance3D):
			found.append(node)
	return found


## The segment's change, laid on what's there now (chunks built since get it too: called every frame)
func apply() -> void:
	var chunks := nodes(true)
	for k in range(chunks.size()):
		var chunk: MultiMeshInstance3D = chunks[k]
		if chunk.multimesh == null:
			continue
		chunk.multimesh.visible_instance_count = chunk.multimesh.instance_count / 2 if mode == "half the pieces" else dropped.get(chunk.multimesh, -1)
		chunk.layers = 0 if mode.contains("no frames") or (mode == "half the chunks" and k % 2 == 1) else 1
	for level in nodes(false):
		level.layers = 0 if mode.ends_with("no floor") else 1


## The floor's levels given a drawing order (a material's render priority: the lower drawn first), by their push (the
## finer a level the less pushed in depth, the more on top): order 1 the finest first (front to back: what a coarser
## level has under a finer one fails the depth test unshaded), -1 the coarsest first, 0 as the app has it. With
## frames_first the frames' pieces before any of the floor.
func order(by: int, frames_first: bool) -> void:
	var levels := nodes(false)
	levels.sort_custom(func(a, b): return pushed(a) < pushed(b))
	for k in range(levels.size()):
		var material: Material = levels[k].material_override
		if material != null:
			material.render_priority = clampi(by * (k - levels.size() / 2), -100, 100)
	for chunk in nodes(true):
		var material: Material = chunk.material_override
		if material != null:
			material.render_priority = -120 if frames_first else 0


func pushed(level: MeshInstance3D) -> float:
	var material := level.material_override as ShaderMaterial
	var push = material.get_shader_parameter("push") if material != null else null
	return push if push != null else 0.0


## Every chunk's instances written over (their buffers kept for restore()): "half" each piece half its size where it
## stands (the same triangles and draw calls, a quarter of the pixels), "near" and "far" the pieces of each chunk in
## order of their distance from the eye, nearest or farthest first (the same picture: what's drawn behind something
## already there fails the depth test unshaded, what's drawn before it is shaded for nothing)
func rewrite(how: String) -> void:
	var eye: Vector3 = get_viewport().get_camera_3d().global_position
	for chunk in nodes(true):
		var multimesh: MultiMesh = chunk.multimesh
		if multimesh == null or multimesh.instance_count == 0:
			continue
		if not kept.has(multimesh):
			kept[multimesh] = multimesh.buffer
		var buffer: PackedFloat32Array = kept[multimesh]
		var count := buffer.size() / 12
		var out := buffer.duplicate()
		if how == "half":
			for i in range(count):
				for j in [0, 1, 2, 4, 5, 6, 8, 9, 10]:
					out[i * 12 + j] *= 0.5
		else:
			var order := []
			for i in range(count):
				var at: Vector3 = chunk.global_transform * Vector3(buffer[i * 12 + 3], buffer[i * 12 + 7], buffer[i * 12 + 11])
				order.append([at.distance_squared_to(eye), i])
			order.sort_custom(func(a, b): return a[0] < b[0] if how == "near" else a[0] > b[0])
			for k in range(count):
				var from: int = order[k][1] * 12
				for j in range(12):
					out[k * 12 + j] = buffer[from + j]
		multimesh.buffer = out


## Every chunk's pieces smaller on screen than pixels (a piece's longest side where it stands, at 20 pixels a degree)
## left undrawn: the most a level of detail for pieces that small could save (it would keep some of their triangles)
func drop(pixels: float) -> void:
	var eye: Vector3 = get_viewport().get_camera_3d().global_position
	for chunk in nodes(true):
		var multimesh: MultiMesh = chunk.multimesh
		if multimesh == null or multimesh.instance_count == 0 or multimesh.mesh == null:
			continue
		if not kept.has(multimesh):
			kept[multimesh] = multimesh.buffer
		var buffer: PackedFloat32Array = kept[multimesh]
		var count := buffer.size() / 12
		var out := buffer.duplicate()
		var long: float = multimesh.mesh.get_aabb().get_longest_axis_size() * chunk.global_transform.basis.get_scale().x
		var stay := 0
		for i in range(count):
			var at: Vector3 = chunk.global_transform * Vector3(buffer[i * 12 + 3], buffer[i * 12 + 7], buffer[i * 12 + 11])
			var side := long * Vector3(buffer[i * 12], buffer[i * 12 + 4], buffer[i * 12 + 8]).length()
			if rad_to_deg(2.0 * atan2(0.5 * side, maxf(at.distance_to(eye), 1e-30))) * 20.0 >= pixels:
				for j in range(12):
					out[stay * 12 + j] = buffer[i * 12 + j]
				stay += 1
		multimesh.buffer = out
		multimesh.visible_instance_count = stay
		dropped[multimesh] = stay


## A mesh with its faces' corners at one place made one vertex (its normal the faces' mean, its color the first's)
func weld(mesh: Mesh) -> ArrayMesh:
	var arrays := mesh.surface_get_arrays(0)
	var places: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var normals: PackedVector3Array = arrays[Mesh.ARRAY_NORMAL]
	var colors: PackedColorArray = arrays[Mesh.ARRAY_COLOR]
	var indices: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
	var at := {}
	var to := PackedInt32Array()
	var new_places := PackedVector3Array()
	var new_normals := PackedVector3Array()
	var new_colors := PackedColorArray()
	for i in range(places.size()):
		var key := places[i].snappedf(1e-5)
		if not at.has(key):
			at[key] = new_places.size()
			new_places.append(places[i])
			new_normals.append(Vector3.ZERO)
			new_colors.append(colors[i])
		to.append(at[key])
		new_normals[at[key]] += normals[i]
	for i in range(new_normals.size()):
		new_normals[i] = new_normals[i].normalized()
	var new_indices := PackedInt32Array()
	for i in indices:
		new_indices.append(to[i])
	var out := []
	out.resize(Mesh.ARRAY_MAX)
	out[Mesh.ARRAY_VERTEX] = new_places
	out[Mesh.ARRAY_NORMAL] = new_normals
	out[Mesh.ARRAY_COLOR] = new_colors
	out[Mesh.ARRAY_INDEX] = new_indices
	var made := ArrayMesh.new()
	made.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, out)
	print("XR BIND welded: %d corners to %d vertices, %d triangles" % [places.size(), new_places.size(), new_indices.size() / 3])
	return made


func restore() -> void:
	for multimesh in kept:
		multimesh.buffer = kept[multimesh]
	kept.clear()
	dropped.clear()


func _process(_delta: float) -> void:
	if main.map == null:
		return
	frames += 1
	apply()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func segment(name: String) -> void:
	mode = name
	print("XR BIND START %s" % name)
	await wait(1.0)
	frames = 0
	var from := Time.get_ticks_msec()
	await wait(SEGMENT - 1.0)
	var calls := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME)
	var triangles := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME)
	# (the view's own share and its shadow passes', which the totals add up with the 2D drawing's)
	var view := get_viewport()
	var seen := [view.get_render_info(Viewport.RENDER_INFO_TYPE_VISIBLE, Viewport.RENDER_INFO_DRAW_CALLS_IN_FRAME),
		view.get_render_info(Viewport.RENDER_INFO_TYPE_VISIBLE, Viewport.RENDER_INFO_PRIMITIVES_IN_FRAME),
		view.get_render_info(Viewport.RENDER_INFO_TYPE_SHADOW, Viewport.RENDER_INFO_DRAW_CALLS_IN_FRAME),
		view.get_render_info(Viewport.RENDER_INFO_TYPE_SHADOW, Viewport.RENDER_INFO_PRIMITIVES_IN_FRAME)]
	var openxr = XRServer.find_interface("OpenXR")
	print("XR BIND %s: %.1f fps, %d draw calls, %d triangles (seen %d and %d, shadows %d and %d), %d chunks, eye %s" % [
		name, frames * 1000.0 / (Time.get_ticks_msec() - from), calls, triangles, seen[0], seen[1], seen[2], seen[3],
		nodes(true).size(), str(openxr.get_render_target_size()) if openxr != null else "none"])
	mode = ""
	apply()


func run() -> void:
	var openxr = XRServer.find_interface("OpenXR")
	if openxr != null:
		# The GPU's clock held at its sustained top, so its use compares from segment to segment
		openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
	# (--fov=<0 to 3>: the foveation, by the view's variable rate shading, for the whole run)
	for argument in main.Args.user():
		if argument.begins_with("--fov=") and openxr != null:
			get_viewport().vrs_mode = Viewport.VRS_XR
			openxr.foveation_level = int(argument.trim_prefix("--fov="))
	await wait(SETTLE)
	await segment("baseline")
	# (--hud: what the headset's HUD costs: its pictures no longer redrawn each frame (the last one stays up), then
	# its layers hidden too)
	if "--hud" in main.Args.user():
		var views := []
		var layers := []
		var stack: Array = [main]
		while not stack.is_empty():
			var node: Node = stack.pop_back()
			stack.append_array(node.get_children())
			if node is SubViewport and node.render_target_update_mode == SubViewport.UPDATE_ALWAYS:
				views.append(node)
			elif node is OpenXRCompositionLayer and node.visible:
				layers.append(node)
		print("XR BIND hud: %d pictures redrawn each frame (%s), %d layers shown" % [
			views.size(), ", ".join(views.map(func(v): return str(v.size))), layers.size()])
		for view in views:
			view.render_target_update_mode = SubViewport.UPDATE_DISABLED
			await segment("not redrawn: %s" % str(view.size))
			view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
		for layer in layers:
			layer.visible = false
			await segment("hidden: %s %s" % [layer.get_class().trim_prefix("OpenXRCompositionLayer"), str(layer.layer_viewport.size) if layer.layer_viewport != null else ""])
			layer.visible = true
		for view in views:
			view.render_target_update_mode = SubViewport.UPDATE_DISABLED
		for layer in layers:
			layer.visible = false
		await segment("hud all off")
		for layer in layers:
			layer.visible = true
		for view in views:
			view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--weld: what the pieces' vertices cost: each solid's faces made to share their corners (a vertex a place, not a
	# corner of a face: a third to a quarter as many, the same triangles; lit smooth for it, which a shader's own
	# flat normals would undo))
	if "--weld" in main.Args.user():
		var welded := {}
		var were := {}
		for chunk in nodes(true):
			var multimesh: MultiMesh = chunk.multimesh
			if multimesh == null or multimesh.mesh == null:
				continue
			if not welded.has(multimesh.mesh):
				welded[multimesh.mesh] = weld(multimesh.mesh)
			were[multimesh] = multimesh.mesh
			multimesh.mesh = welded[multimesh.mesh]
		await wait(2.0)
		print("XR SHOT welded")
		await wait(2.0)
		await segment("corners shared")
		for multimesh in were:
			multimesh.mesh = were[multimesh]
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--frag: what shading the pieces' pixels costs: the frames' material unlit and without fog; then the view's
	# variable rate shading by the headset's foveation, strongest: the edges of each eye shaded coarser)
	if "--frag" in main.Args.user():
		var shaders := {}
		for chunk in nodes(true):
			var material := chunk.material_override as ShaderMaterial
			if material != null and material.shader != null and not shaders.has(material.shader):
				shaders[material.shader] = material.shader.code
				material.shader.code = "shader_type spatial;\nrender_mode cull_disabled, unshaded;\nvoid fragment() { ALBEDO = COLOR.rgb; }\n"
		await segment("pieces unlit, no fog")
		for shader in shaders:
			shader.code = shaders[shader]
		if openxr != null:
			var before := [get_viewport().vrs_mode, openxr.foveation_level]
			get_viewport().vrs_mode = Viewport.VRS_XR
			openxr.foveation_level = 3
			await wait(2.0)
			print("XR SHOT vrs")
			await wait(2.0)
			await segment("variable rate shading")
			get_viewport().vrs_mode = before[0]
			openxr.foveation_level = before[1]
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--cull: the pieces' faces turned away from the eye left undrawn, or those turned to it: the frames' material
	# draws both, for a solid's open ends and a piece flown into; a picture of each)
	if "--cull" in main.Args.user():
		for way in ["cull_back", "cull_front"]:
			var shaders := {}
			for chunk in nodes(true):
				var material := chunk.material_override as ShaderMaterial
				if material != null and material.shader != null and not shaders.has(material.shader):
					shaders[material.shader] = material.shader.code
					material.shader.code = material.shader.code.replace("cull_disabled", way)
			mode = way
			await wait(2.0)
			print("XR SHOT %s" % way)
			await wait(2.0)
			await segment(way)
			for shader in shaders:
				shader.code = shaders[shader]
		await wait(2.0)
		print("XR SHOT both_sides")
		await wait(2.0)
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--small: the pieces small on screen left out, by size)
	if "--small" in main.Args.user():
		for pixels in [64.0, 128.0, 256.0, 512.0]:
			drop(pixels)
			await segment("no pieces under %d px" % pixels)
			restore()
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--pixels: the pieces' pixels and their order alone)
	if "--pixels" in main.Args.user():
		rewrite("half")
		await segment("pieces half size")
		restore()
		rewrite("near")
		await segment("pieces nearest first")
		restore()
		rewrite("far")
		await segment("pieces farthest first")
		restore()
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	# (--short: the baseline alone, twice: one build's or setting's frame against another's)
	if "--short" in main.Args.user():
		print("XR SHOT short")
		await wait(2.0)
		await segment("baseline again")
		print("XR BIND DONE")
		get_tree().quit()
		return
	await segment("half the pieces")
	await segment("half the chunks")
	await segment("no frames")
	await segment("no floor")
	await segment("no frames, no floor")
	if openxr != null:
		var foveation: int = openxr.foveation_level
		openxr.foveation_level = 0
		await segment("foveation off")
		openxr.foveation_level = 3
		await segment("foveation high")
		openxr.foveation_level = foveation
	order(1, false)
	await segment("floor finest first")
	order(-1, false)
	await segment("floor coarsest first")
	order(1, true)
	await segment("frames first, floor finest first")
	order(1, false)
	await segment("floor finest first, no frames")
	order(-1, false)
	await segment("floor coarsest first, no frames")
	order(0, false)
	await segment("baseline again")
	print("XR BIND DONE")
	get_tree().quit()
