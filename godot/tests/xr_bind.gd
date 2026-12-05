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
		chunk.multimesh.visible_instance_count = chunk.multimesh.instance_count / 2 if mode == "half the pieces" else -1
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
	print("XR BIND %s: %.1f fps, %d draw calls, %d triangles (seen %d and %d, shadows %d and %d), %d chunks" % [
		name, frames * 1000.0 / (Time.get_ticks_msec() - from), calls, triangles, seen[0], seen[1], seen[2], seen[3],
		nodes(true).size()])
	mode = ""
	apply()


func run() -> void:
	var openxr = XRServer.find_interface("OpenXR")
	if openxr != null:
		# The GPU's clock held at its sustained top, so its use compares from segment to segment
		openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
	await wait(SETTLE)
	await segment("baseline")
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
