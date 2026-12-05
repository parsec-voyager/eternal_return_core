extends Node
## A spectator's end of the link, watched (main.gd --spectator --test=res://tests/link_check.gd --out=<folder>, in a
## window, a pilot started beside it with --send-state: tools/link_check.sh runs both): every second the packets taken
## in, those too late and those never seen, the newest one's delay, the map followed and whether the map takes its
## states. Once the pilot has gone quiet for QUIET s: the last state followed written to <out>/last_state.txt (the
## script holds it against the pilot's own record), the map's own state after following it beside it (it must read back
## as the pilot's), and LINK PASS if states came, the map took the last one and gives it back; LIMIT s at most.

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


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")


func _process(delta: float) -> void:
	var link: Node = main.link
	if link == null or main.map == null:
		return
	clock += delta
	if link.latest_count != last_count:
		last_count = link.latest_count
		quiet = 0.0
		delays.append(link.delay)
	elif link.received > 0:
		quiet += delta
	var file: String = main.map_path.get_file()
	if maps.is_empty() or maps[maps.size() - 1] != file:
		maps.append(file)
	if int(clock) != said:
		said = int(clock)
		print("LINK t %d: %d packets, %d late, %d missed, delay %.1f ms, on %s, following: %s" % [
			said, link.received, link.late, link.missed, 1000.0 * link.delay, file,
			"yes" if main.camera.follow_problem == "" else main.camera.follow_problem])
	if quiet >= QUIET or clock >= LIMIT:
		finish(link)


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
	var passed: bool = link.received > 0 and main.camera.follow_problem == "" and own == link.state
	if own != link.state:
		print("LINK the map's own state isn't the last one followed")
	print("LINK PASS" if passed else "LINK FAIL")
	get_tree().quit()
