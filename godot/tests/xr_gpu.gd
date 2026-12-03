extends Node
## What the headset's GPU spends its frame on (main.gd --test=res://tests/xr_gpu.gd via user://launch_args): the head
## held still on the map's view, SEGMENT s each with one thing changed, "XR GPU <segment>" printed at each start (the
## Quest's own VrApi lines in logcat give the frame rate, stale frames and GPU use for each second).

const SETTLE := 8.0
const SEGMENT := 11.0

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


func run() -> void:
	var openxr = XRServer.find_interface("OpenXR")
	# The GPU's clock held at its sustained top, so its use compares from segment to segment
	openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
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
