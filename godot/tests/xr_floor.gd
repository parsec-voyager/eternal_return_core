extends Node
## What the headset's GPU spends on everything but the map (main.gd --test=res://tests/xr_floor.gd via
## user://launch_args): with the map hidden, SEGMENT s each with one more thing taken away (each holds: the picture's
## redraw, then the layer itself, for the horizon's and the screen's layers; then the sky), then everything back with the
## map shown and foveation tried (the viewport's scaling_3d_scale isn't: in the headset it breaks the drawing, Godot
## 4.7: "a custom region must be contained within the framebuffer"). "XR GPU <segment>" printed at each
## start: the Quest's VrApi lines in logcat give the frame rate and GPU use for each second. Shots ("XR SHOT") of the
## horizon (drawn once into its layer, xr.gd's redraw_horizon) at the start and with its rings turned off and on again.

const SETTLE := 8.0
const SEGMENT := 11.0

var main
var hidden: Array = []


func _ready() -> void:
	main = get_parent()
	# After the headset's place() (1000), which shows the layers again each frame
	process_priority = 1001
	run.call_deferred()


func _process(_delta: float) -> void:
	for layer in hidden:
		layer.visible = false


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func segment(name: String) -> void:
	print("XR GPU %s" % name)
	await wait(SEGMENT)


func run() -> void:
	var xr = main.xr
	var openxr = XRServer.find_interface("OpenXR")
	# The GPU's clock held at its sustained top, so its use compares from segment to segment
	openxr.set_gpu_level(OpenXRInterface.PERF_SETTINGS_LEVEL_SUSTAINED_HIGH)
	await wait(SETTLE)
	print("XR SHOT floor_horizon_start")
	await wait(2.0)
	main.hud.horizon_parts["rings"] = false
	await wait(1.0)
	print("XR SHOT floor_rings_off")
	await wait(2.0)
	main.hud.horizon_parts["rings"] = true
	await wait(1.0)
	print("XR SHOT floor_rings_on")
	await wait(2.0)
	var foveation: int = openxr.foveation_level
	await segment("map shown (foveation %d)" % foveation)
	main.map.visible = false
	await segment("map hidden")
	var horizon_view: SubViewport = xr.horizon_layer.layer_viewport
	horizon_view.render_target_update_mode = SubViewport.UPDATE_DISABLED
	await segment("horizon's picture not redrawn")
	print("XR SHOT floor_horizon_not_redrawn")
	await wait(2.0)
	hidden.append(xr.horizon_layer)
	await segment("horizon's layer hidden")
	var screen_view: SubViewport = xr.screen_layer.layer_viewport
	screen_view.render_target_update_mode = SubViewport.UPDATE_DISABLED
	await segment("screen's picture not redrawn")
	hidden.append(xr.screen_layer)
	hidden.append(xr.velocity_layer)
	await segment("screen's and velocity's layers hidden")
	var background: int = main.environment.background_mode
	main.environment.background_mode = Environment.BG_COLOR
	await segment("sky a plain color: nothing left but the headset's own")
	main.environment.background_mode = background
	hidden.clear()
	xr.redraw_horizon()
	screen_view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	main.map.visible = true
	await segment("all back, map shown")
	openxr.foveation_level = 3
	await segment("foveation 3 (high)")
	openxr.foveation_level = foveation
	print("XR GPU DONE")
