extends Node
## The fog follows the lens clip (main.gd --map=<a map with fog> --test=res://tests/fog_lens_clip.gd --profile=<a
## test's own>, in a window). The fog's distance is the scene's at the drone's scale times lens clip (drone.rs's
## fog_distance()), so it is always the same share of the way to where the view ends: checked as the map starts, with
## the Lens Clip control pulled in and pushed out (the clip end many times nearer and further for the drone's size),
## with the drone scaled by hand, and leaning toward the map with auto scale on (Bounded off: with it lens clip moves
## the clip start alone). At the drone's scale alone, a lens
## clip pulled in ended the view short of the fog: the far side of the map cut off sharp (the user's, 7 December
## 2026). Prints each step and FOG CLIP PASS or FAIL.

var main: Node
var failures := 0
var held := {}


func _ready() -> void:
	main = get_parent()
	# (after the controls are read, before fly.gd uses them: tests/xr_panel.gd's way)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if not held.is_empty():
		main.camera.extra = held.duplicate()


func check(what: String, ok: bool, got = null) -> void:
	print("FOG CLIP %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


## The fog's distance over the clip end's, and the clip end in drone meters
func share() -> Array:
	var map = main.map
	return [map.fog_distance() / map.clip_end(), map.clip_end() / map.drone_scale()]


func hold(controls: Dictionary, n: int) -> void:
	held = controls
	await frames(n)
	held = {}
	main.camera.extra = {}
	await frames(20)


func run() -> void:
	var map = main.map
	main.gamepad.set_process(false)
	main.ui.change("control_settings", "auto_scale", true)
	# (Bounded lets lens clip move the clip start alone, and only out from its rest: off, both planes move, either way)
	main.ui.change("control_settings", "bounded", false)
	main.ui.change("control_settings", "lens_clip_factor", 8.0)
	main.ui.change("drone_physics", "gravity", 0.0)
	main.camera.drone = true
	await frames(120)
	var start := share()
	check("as the map starts: the fog %.3f of the way to the clip end (%.0f drone m)" % start, start[0] > 0.0 and start[0] < 1.0, start)
	# Lens clip one way, then the other past where it started
	var ends := []
	for way in [1.0, -1.0]:
		await hold({"lens_clip": way}, 90 if way > 0.0 else 180)
		var now := share()
		ends.append(now[1])
		check("lens clip %s: the clip end %s drone m, the fog still %.3f of the way" % ["one way" if way > 0.0 else "the other", String.num_scientific(snappedf(now[1], now[1] * 0.001)), now[0]],
			absf(now[0] / start[0] - 1.0) < 1e-9 and absf(log(now[1] / start[1])) > log(3.0), now)
	check("the two ways apart", (ends[0] - start[1]) * (ends[1] - start[1]) < 0.0, ends)
	var before := share()
	await hold({"scale": -1.0}, 60)
	check("the drone shrunk by hand: the same share", absf(share()[0] / start[0] - 1.0) < 1e-9, share())
	await hold({"scale": 1.0}, 90)
	check("and grown: the same share", absf(share()[0] / start[0] - 1.0) < 1e-9, share())
	for i in range(200):
		var lean: Vector3 = -map.up() * 0.2 * map.drone_scale()
		main.camera.extra = {"shift_x": lean.x, "shift_y": lean.y, "shift_z": lean.z}
		await get_tree().process_frame
	main.camera.extra = {}
	await frames(20)
	check("leaning toward the map with auto scale on: the same share, the clip end as many drone m (%.1f)" % share()[1],
		absf(share()[0] / start[0] - 1.0) < 1e-9 and absf(share()[1] / before[1] - 1.0) < 1e-6, share())
	print("FOG CLIP %s: %d wrong" % ["PASS" if failures == 0 else "FAIL", failures])
	get_tree().quit()
