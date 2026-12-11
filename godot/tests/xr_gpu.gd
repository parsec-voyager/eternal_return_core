extends Node
## What the headset's GPU spends its frame on (main.gd --test=res://tests/xr_gpu.gd via user://launch_args): the head
## held still on the map's view, SEGMENT s each with one thing changed, "XR GPU <segment>" printed at each start (the
## Quest's own VrApi lines in logcat give the frame rate, stale frames and GPU use for each second).

const Args := preload("res://args.gd")
const SETTLE := 8.0
const SEGMENT := 9.0

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func segment(name: String) -> void:
	print("XR GPU %s" % name)
	await wait(SEGMENT)


## Every shader under the map with render_mode extended by more (each shader once): what the lighting costs
func shade(more: String) -> void:
	var done := {}
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		if node is GeometryInstance3D and node.material_override is ShaderMaterial:
			var shader: Shader = node.material_override.shader
			# (a shader with it already, as the headset's specular_disabled, is left: a render mode twice won't compile)
			if shader != null and not done.has(shader) and not shader.code.contains(more):
				done[shader] = shader.code
				shader.code = shader.code.replace("render_mode ", "render_mode " + more + ", ")
	print("XR GPU shaders changed: %d" % done.size())


## The map's drawn nodes of one part shown or hidden: the floor's (the materials with a floor_color) or the rest (the
## frames)
func show_part(node: Node, floor_part: bool, shown: bool) -> void:
	for child in node.get_children():
		if child is GeometryInstance3D:
			var material = child.material_override
			var is_floor: bool = material is ShaderMaterial and material.get_shader_parameter("floor_color") != null
			if is_floor == floor_part:
				child.layers = 1 if shown else 0
		show_part(child, floor_part, shown)


func run() -> void:
	var openxr = XRServer.find_interface("OpenXR")
	# The GPU's clock held at its sustained top, so its use compares from segment to segment
	openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
	# --dive=<s>: the autopilot's dive first, that long, then held there: a view from among the frames, where the GPU's
	# time is (a map's start is the whole body far off); the segments then are --parts' (what each part of the picture
	# costs, and what the settings a host could change save)
	var dive := 0.0
	for argument in Args.user():
		if argument.begins_with("--dive="):
			dive = float(argument.trim_prefix("--dive="))
	# (or a moment of a flight followed: --spectator --replay-state=<flight> --replay-from=<s> --replay-hold=<s>, held
	# once the replay is there and its builds have had SETTLE s twice)
	var held: float = main.camera.replay_hold
	if dive > 0.0 or held > 0.0:
		var until := Time.get_ticks_msec() + dive * 1000.0
		while held <= 0.0 and Time.get_ticks_msec() < until:
			main.camera.drone = false
			main.camera.autopilot = 1.0e9
			main.camera.dive = 0.3
			await get_tree().process_frame
		while held > 0.0 and main.camera.replayed < held:
			await get_tree().process_frame
		main.camera.autopilot = 0.0
		await wait(SETTLE * (2.0 if held > 0.0 else 1.0))
		print("XR GPU at: %s" % main.map.stats())
		var level: int = openxr.foveation_level
		await segment("as flown (foveation %d)" % level)
		openxr.foveation_level = 0
		await segment("foveation off")
		openxr.foveation_level = 3
		await segment("foveation high")
		openxr.foveation_level = level
		show_part(main.map, true, false)
		await segment("floor hidden")
		show_part(main.map, true, true)
		show_part(main.map, false, false)
		await segment("frames hidden")
		show_part(main.map, false, true)
		RenderingServer.global_shader_parameter_set("er_fog_in_materials", false)
		await segment("fog off")
		RenderingServer.global_shader_parameter_set("er_fog_in_materials", true)
		get_viewport().scaling_3d_scale = 0.8
		await segment("3D scale 0.8")
		get_viewport().scaling_3d_scale = 1.0
		shade("unshaded")
		await segment("unshaded")
		main.map.visible = false
		await segment("map hidden")
		main.map.visible = true
		print("XR GPU DONE")
		return
	await wait(SETTLE)
	openxr.foveation_level = 0
	await segment("baseline, foveation off")
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", false)
	await segment("fog off")
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", true)
	var sky: Sky = main.environment.sky
	if sky != null:
		sky.process_mode = Sky.PROCESS_MODE_QUALITY
	await segment("sky radiance once")
	main.environment.background_mode = Environment.BG_COLOR
	main.environment.background_color = Color(0.37, 0.63, 0.96)
	await segment("sky a plain color")
	main.environment.background_mode = Environment.BG_SKY
	shade("specular_disabled")
	await segment("specular off")
	shade("vertex_lighting")
	await segment("vertex lighting")
	main.map.visible = false
	await segment("map hidden")
	main.map.visible = true
	print("XR GPU DONE")
