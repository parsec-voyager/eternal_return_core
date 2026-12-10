extends Node
## The Earth's node over a made-up tileset (main.gd --map=res://maps/google_earth.earth.json --tiles=synthetic
## --test=res://tests/earth_synthetic.gd --profile=<a test's own>; no network, no Google): a mountain where the map
## starts, a plain around it (eternal_return_earth::synthetic). The drone put 2 km over the plain: the view settles,
## the ground is 2 km away; a coarser Tile Error set in the panel shows fewer tiles, and the finer one more
## again; then a dive at full throttle into the ground: the floor holds the drone off it (never under, never nearer
## than most of the floor); then the next map flown and the Earth again: a new node, its tiles streamed again (over
## the web they'd be in the run's first session: the earth crate's tests/stream.rs a_session_a_run). Prints each step
## and EARTH PASS or FAIL, then quits. Windowed (a headless run draws no view to select tiles for).

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(what: String, ok: bool, detail := "") -> void:
	print("EARTH %s: %s%s" % ["ok" if ok else "FAILED", what, "" if detail == "" else " (%s)" % detail])
	if not ok:
		failures += 1


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## Waited until the view has settled (at most seconds); whether it did
func settle(seconds: float) -> bool:
	await wait(0.5)
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until and not main.map.settled():
		await get_tree().process_frame
	return main.map.settled()


func shown() -> int:
	var found := RegEx.create_from_string("(\\d+) shown").search(String(main.map.stats()))
	return int(found.get_string(1)) if found != null else -1


func run() -> void:
	await wait(1.0)
	var map = main.map
	check("the map is the Earth", map.has_method("look_from"), main.map_path)
	if failures > 0:
		print("EARTH FAIL")
		get_tree().quit(1)
		return
	# 0.3 degrees north of the mountain (the map's start), 2500 m over the ellipsoid: the plain is at 500 m
	var start := RegEx.create_from_string("at (-?[\\d.]+), (-?[\\d.]+),").search(String(map.stats()))
	var latitude := float(start.get_string(1))
	var longitude := float(start.get_string(2))
	map.look_from(latitude + 0.3, longitude, 2500.0, 180.0, -30.0)
	check("the view settles", await settle(20.0), String(map.stats()))
	var ground: float = map.ground_distance()
	check("the ground is 2 km under the drone", absf(ground - 2000.0) < 40.0, "%.1f m" % ground)
	var fine := shown()
	check("tiles are shown", fine > 4, "%d" % fine)
	check("the Earth's settings are the panel's", main.ui.current().has("earth"), str(main.ui.current().keys()))
	main.ui.change("earth", "tiles_error", 64.0)
	await wait(0.3)
	await settle(10.0)
	var coarse := shown()
	check("a coarser Tile Error shows fewer tiles", coarse < fine, "%d then %d" % [fine, coarse])
	main.ui.change("earth", "tiles_error", 16.0)
	await wait(0.3)
	await settle(10.0)
	# (about as many: the drone has drifted a little meanwhile)
	check("and the finer one more again", shown() > coarse, "%d, %d at first" % [shown(), fine])
	# Into the ground at full throttle (the camera looks along the thrust): held off it by the floor
	map.look_from(latitude + 0.3, longitude, 700.0, 180.0, -60.0)
	await settle(10.0)
	main.camera.sticks = [1.0, 0.0, 0.0, 0.0]
	main.camera.drone = true
	var least := INF
	var until := Time.get_ticks_msec() + 12000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame
		var d: float = map.ground_distance()
		if not is_nan(d):
			least = minf(least, d)
	var final_distance: float = map.ground_distance()
	var clip: float = map.clip_start()
	print("EARTH after the dive: %s" % map.stats())
	check("the drone never went under the ground", least > 0.0, "nearest %.3f m" % least)
	check("it came down to the floor", final_distance < 30.0 * clip, "%.3f m from the ground, clip start %.3f" % [final_distance, clip])
	check("and no nearer than the clip start", least > clip, "nearest %.3f m, clip start %.3f" % [least, clip])
	# Maps cycled on (N) and back onto the Earth (its card in the Maps tab): a new node, which takes the run's
	# --tiles= as the first did (args.gd's, as the headset's file gives them) and streams its tiles again
	main.camera.sticks = []
	main.camera.drone = false
	var earth: String = main.map_path
	var first_node: int = map.get_instance_id()
	var next: String = main.maps[(main.maps.find(earth) + 1) % main.maps.size()]
	main.load_map(next)
	await wait(1.0)
	check("another map flown", main.map_path == next and not main.map.has_method("look_from"), next)
	main.load_map(earth)
	await wait(1.0)
	map = main.map
	check("back on the Earth, a new node", map.has_method("look_from") and map.get_instance_id() != first_node,
		main.map_path)
	map.look_from(latitude + 0.3, longitude, 2500.0, 180.0, -30.0)
	check("its view settles", await settle(20.0), String(map.stats()))
	check("over the made-up tiles again", String(map.attribution()).begins_with("3D Tiles"), String(map.attribution()))
	check("its tiles shown", shown() > 4, "%d" % shown())
	ground = map.ground_distance()
	check("the ground 2 km under the drone again", absf(ground - 2000.0) < 40.0, "%.1f m" % ground)
	print("EARTH PASS" if failures == 0 else "EARTH FAIL (%d)" % failures)
	get_tree().quit(0 if failures == 0 else 1)
