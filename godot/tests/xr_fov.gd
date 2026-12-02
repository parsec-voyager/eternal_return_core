extends Node
## Foveation's look in the headset (main.gd --test=res://tests/xr_fov.gd via user://launch_args): the same view with
## foveation off, at its strongest, off again, "XR SHOT fov<level>" at each for the headset's picture.

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func run() -> void:
	var openxr = XRServer.find_interface("OpenXR")
	openxr.foveation_dynamic = false
	await wait(8.0)
	for level in [0, 3, 0]:
		openxr.foveation_level = level
		await wait(2.0)
		print("XR SHOT fov%d_%d" % [level, Time.get_ticks_msec()])
		await wait(2.0)
	print("XR FOV DONE")
