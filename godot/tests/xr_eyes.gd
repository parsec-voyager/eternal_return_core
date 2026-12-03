extends Node
## The horizon from the eyes in the headset (main.gd --test=res://tests/xr_eyes.gd via user://launch_args, on a map
## with something selected): every EVERY s for SPAN s, how far the eyes are off the drone's camera (drone meters) and
## how far the horizon's down from the eyes turns from the camera's (degrees): leaning toward a near pivot, it should.

const SETTLE := 6.0
const SPAN := 10.0
const EVERY := 0.5

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func run() -> void:
	await wait(SETTLE)
	var most := 0.0
	var steps := int(SPAN / EVERY)
	for i in range(steps):
		var eyes: Vector3 = (main.xr.head.global_transform.origin - main.camera.global_transform.origin) / main.render_scale
		var from_eyes: Vector3 = main.map.horizon_down_from(eyes)
		var from_camera: Vector3 = main.map.horizon_down()
		var turned := rad_to_deg(from_eyes.angle_to(from_camera)) if from_eyes != Vector3.ZERO and from_camera != Vector3.ZERO else 0.0
		most = maxf(most, turned)
		print("XR EYES off the camera %.3f drone m, the pivot %.2f drone m away: down turned %.3f deg" % [eyes.length() * main.render_scale, from_camera.length() * main.render_scale, turned])
		await wait(EVERY)
	print("XR EYES DONE: down turned at most %.3f deg" % most)
