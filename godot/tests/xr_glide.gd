extends Node
## A whole level's frames near the drone in full detail, in the headset (main.gd --map=<a cells map with frames>
## --test=res://tests/xr_glide.gd --profile=<a test's own>, via tools/quest_test.sh): the drone goes down LEVELS
## levels at the start, flies level along the surface GLIDE s at SPEED heights a second (some cells of the levels
## kept whole, which are never built again), and stops: "XR SHOT glide" is the headset's picture there, the
## crosshairs on (their own layer: sharp), and each whole level's pieces' levels of detail must have been chosen
## again about the drone (the map's frames_drawn(): within LAID cells). The user's screenshot, 7 December 2026: the
## coarsest levels' arches in their plainest solids right beside the drone. Then XR GLIDE PASS or FAIL.

const LEVELS := 3
const GLIDE := 8.0
const SPEED := 2.0
const LAID := 3.5

var main


func _ready() -> void:
	main = get_parent()
	process_priority = 1001
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func run() -> void:
	# (the headset's log is followed from a few seconds in)
	await wait(9.0)
	var map = main.map
	main.camera.drone = false
	main.ui.change("drone_hud", "crosshairs", true)
	for depth in range(LEVELS):
		map.fly(-map.up() * 0.5 * map.height(), 1.0 / 72.0)
		await wait(0.4)
	await wait(1.5)
	print("XR GLIDE begins: %s" % String(map.stats()).substr(0, 60))
	var up: Vector3 = map.up()
	var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var began := Time.get_ticks_msec()
	while Time.get_ticks_msec() - began < GLIDE * 1000.0:
		up = map.up()
		ahead = (ahead - up * ahead.dot(up)).normalized()
		map.fly(ahead * SPEED * map.height() / 72.0, 1.0 / 72.0)
		await get_tree().process_frame
	print("XR GLIDE stops")
	await wait(1.5)
	print("XR SHOT glide")
	await wait(3.0)
	var laid := 0.0
	var lines := []
	for level in JSON.parse_string(map.frames_drawn())["shown"]:
		if level["radius"] == null:
			laid = maxf(laid, float(level.get("laid_off", 0.0)))
			lines.append("L%d: %s" % [level["level"], level["details"]])
	print("XR GLIDE %s: the whole levels' detail chosen about a point %.1f cells from the drone at most; pieces by level of detail (posts, beams): %s" % [
		"PASS" if laid <= LAID else "FAIL", laid, "; ".join(lines)])
