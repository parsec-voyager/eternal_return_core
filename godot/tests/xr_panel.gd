extends Node
## The settings panel in the headset (main.gd --test=res://tests/xr_panel.gd via user://launch_args): opened in front of
## the head (a composition layer, in the room's meters), then the drone scaled down a hundredfold and back up while it's
## open, "XR SHOT panel_<n>" at each for the headset's picture: the panel the same in all three, where it opened.

var main
var effect := 0.0


func _ready() -> void:
	main = get_parent()
	# After xr.gd's controls (-10), before fly.gd reads them (0)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if effect != 0.0:
		main.camera.extra["scale"] = effect


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func run() -> void:
	await wait(6.0)
	main.xr.set_panel(true)
	await wait(2.0)
	print("XR SHOT panel_open scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	var from: float = main.map.drone_scale()
	effect = -1.0
	while main.map.drone_scale() > from / 100.0:
		await get_tree().process_frame
	effect = 0.0
	await wait(1.5)
	print("XR SHOT panel_small scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	effect = 1.0
	while main.map.drone_scale() < from:
		await get_tree().process_frame
	effect = 0.0
	await wait(1.5)
	print("XR SHOT panel_back scale %s" % String.num_scientific(main.map.drone_scale()))
	await wait(1.0)
	main.xr.set_panel(false)
	print("XR PANEL DONE")
