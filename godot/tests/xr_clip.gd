extends Node
## The clip planes as the drone scales, in the headset (main.gd --test=res://tests/xr_clip.gd via user://launch_args):
## after SETTLE s, the scale effect held down, let go, held up, let go (as the triggers would, before fly.gd reads them),
## and every EVERY s a line: the drone's scale, the camera's clip planes, the head's, the world scale, the fog distance,
## and the clip planes and the eyes' offset from the camera in the drone's own meters (constant, as the screen's are,
## unless the lens clip itself is changed). "XR SHOT <n>" at each phase's end for the headset's picture.

const SETTLE := 6.0
const EVERY := 0.25
## The phases: the scale effect's value and how long (s)
const PHASES := [[-1.0, 3.0], [0.0, 2.0], [1.0, 5.0], [0.0, 2.0], [-1.0, 2.0], [0.0, 2.0]]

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
	var next := 0.0
	while Time.get_ticks_msec() < until:
		if Time.get_ticks_msec() >= next:
			next = Time.get_ticks_msec() + EVERY * 1000.0
			report()
		await get_tree().process_frame


func report() -> void:
	var e := func(x: float) -> String: return String.num_scientific(snappedf(x, 10.0 ** (floor(log(absf(x) + 1e-300) / log(10.0)) - 3)))
	var size: float = main.map.drone_scale() if main.map.has_method("drone_scale") else 1.0
	var cam: Camera3D = main.camera
	var line := "XR CLIP scale %s | camera %s..%s" % [e.call(size), e.call(cam.near), e.call(cam.far)]
	if main.xr != null:
		var head: XRCamera3D = main.xr.head
		var eyes: Vector3 = head.global_transform.origin - cam.global_transform.origin
		# (The map drawn at render_scale: the head's clip planes and the eyes' offset in drone meters)
		line += " | head %s..%s drone m | world %s | render %s | eyes off %.3f drone m" % [e.call(head.near), e.call(head.far), e.call(XRServer.world_scale), e.call(main.render_scale), eyes.length()]
	line += " | in drone m %.4f..%.1f | fog %.1f drone m" % [cam.near / size, cam.far / size, main.map.fog_distance() / size]
	print(line)


func run() -> void:
	await wait(SETTLE)
	for k in range(PHASES.size()):
		effect = PHASES[k][0]
		print("XR CLIP phase %d: scale effect %+.0f for %.0f s" % [k, effect, PHASES[k][1]])
		await wait(PHASES[k][1])
		print("XR SHOT %d" % k)
	effect = 0.0
	print("XR CLIP DONE")
