extends Node
## A spectator's end of the link, watched (main.gd --spectator --test=res://tests/link_check.gd --out=<folder>, in a
## window, a pilot started beside it with --send-state: tools/link_check.sh runs both): every second the packets taken
## in, those too late and those never seen, the newest one's delay, the map followed and whether the map takes its
## states. Once the pilot has gone quiet for QUIET s: the last state followed written to <out>/last_state.txt (the
## script holds it against the pilot's own record), the map's own state after following it beside it (its world and
## its drone's pose must read back as the pilot's), and LINK PASS if states came, the map took the last one and gives it back; LIMIT s at most
## (--limit=<s>: a long run's).

const Args := preload("res://args.gd")
const QUIET := 3.0
const LIMIT := 120.0

var main: Node
var out := ""
var clock := 0.0
var said := 0
var last_count := -1
var quiet := 0.0
var delays := PackedFloat64Array()
var maps := PackedStringArray()
var longest := 0.0
var limit := LIMIT
var before := Basis.IDENTITY
var rates := PackedFloat64Array()
const VIEWS_FROM := 5.0
var since := 0.0
var pictured := {}


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--limit="):
			limit = float(argument.trim_prefix("--limit="))
		elif argument == "--hud":
			# (the spectators' HUD on: the views' pictures with it)
			main.ui.change.call_deferred("app", "spectator_hud", true)


func _process(delta: float) -> void:
	var link: Node = main.link
	if link == null or main.map == null:
		return
	clock += delta
	longest = maxf(longest, delta)
	if link.latest_count != last_count:
		last_count = link.latest_count
		quiet = 0.0
		delays.append(link.delay)
	elif link.received > 0:
		quiet += delta
	# How evenly the picture turns: the camera's turn each frame over the frame's time (degrees a second). A pilot
	# turning at a steady rate (--sticks) should show as one here; states shown as they come stutter instead, the
	# pilot's frames and these beating against each other.
	var basis: Basis = main.camera.global_transform.basis.orthonormalized()
	if link.received > 0 and quiet == 0.0 and delta > 0.0:
		var turned := rad_to_deg((before.inverse() * basis).get_rotation_quaternion().get_angle())
		if turned > 0.0 and turned < 90.0:
			rates.append(turned / delta)
	before = basis
	var file: String = main.map_path.get_file()
	if maps.is_empty() or maps[maps.size() - 1] != file:
		maps.append(file)
	# (--views: each of the spectator's views shown in turn from VIEWS_FROM s after the first state, a picture of each)
	if "--views" in Args.user() and link.received > 0 and main.spectating != null:
		since += delta
		var at := int((since - VIEWS_FROM) / 2.0)
		if since >= VIEWS_FROM and at < main.spectating.VIEWS.size():
			var name: String = main.spectating.VIEWS[at]
			if main.spectating.view != name:
				main.spectating.show_view(name)
			elif fmod(since - VIEWS_FROM, 2.0) > 1.5 and not pictured.has(name):
				pictured[name] = true
				get_viewport().get_texture().get_image().save_png(out.path_join("view_%s.png" % name))
				print("LINK view %s pictured, %s, %d fps" % [name, str(get_viewport().get_visible_rect().size), Engine.get_frames_per_second()])
	if int(clock) != said:
		said = int(clock)
		print("LINK t %d: %d packets, %d late, %d missed, delay %.1f ms, on %s, following: %s, %d fps, longest frame %.1f ms" % [
			said, link.received, link.late, link.missed, 1000.0 * link.delay, file,
			"yes" if main.camera.follow_problem == "" else main.camera.follow_problem, Engine.get_frames_per_second(),
			1000.0 * longest])
		longest = 0.0
	if quiet >= QUIET or clock >= limit:
		finish(link)


## A state's world and its drone's pose, as text
func pose(state: String) -> String:
	var read = JSON.parse_string(state)
	if not read is Dictionary:
		return ""
	var drone: Dictionary = read.get("drone", {})
	return JSON.stringify([read.get("world"), drone.get("position"), drone.get("orientation"), drone.get("frame"), drone.get("scale")])


func finish(link: Node) -> void:
	set_process(false)
	var own: String = main.map.flight_state() if main.map.has_method("flight_state") else ""
	if out != "":
		var file := FileAccess.open(out.path_join("last_state.txt"), FileAccess.WRITE)
		file.store_string(link.state + "\n" + own + "\n")
		file.close()
	delays.sort()
	# (of the packets the pilot made: those that came in time, and those never seen)
	var share: float = float(link.missed) / maxf(link.received - link.late + link.missed, 1.0)
	print("LINK %d packets, %d late, %d missed (%.0f%%), delay median %.1f ms, most %.1f ms; maps %s" % [
		link.received, link.late, link.missed, 100.0 * share,
		1000.0 * (delays[delays.size() / 2] if not delays.is_empty() else 0.0),
		1000.0 * (delays[delays.size() - 1] if not delays.is_empty() else 0.0), " then ".join(maps)])
	print("LINK over the air %d packets (%d first, last delay %.1f ms), down the cable %d (%d first, %.1f ms); delay least %.1f ms" % [
		link.by_air[0], link.by_air[1], 1000.0 * link.by_air[2], link.by_cable[0], link.by_cable[1],
		1000.0 * link.by_cable[2], 1000.0 * (delays[0] if not delays.is_empty() else 0.0)])
	if rates.size() > 120:
		# (the first second left out: the map loading)
		var use := rates.slice(60)
		var mean := 0.0
		for rate in use:
			mean += rate / use.size()
		var spread := 0.0
		for rate in use:
			spread += (rate - mean) * (rate - mean) / use.size()
		use.sort()
		print("LINK turning %.1f degrees a second over %d frames: spread %.1f%% of it (a tenth of the frames under %.1f, a tenth over %.1f)" % [
			mean, use.size(), 100.0 * sqrt(spread) / maxf(mean, 1e-9), use[use.size() / 10], use[use.size() * 9 / 10]])
	print("LINK the pilot's own line last: %s" % JSON.stringify(link.extras))
	# (the drone's pose and the world: its clip planes go by each host's own clip start, a headset's and a screen's)
	var same := pose(own) == pose(link.state)
	var passed: bool = link.received > 0 and main.camera.follow_problem == "" and same
	if not same:
		print("LINK the map's own state isn't the last one followed")
	print("LINK PASS" if passed else "LINK FAIL")
	get_tree().quit()
