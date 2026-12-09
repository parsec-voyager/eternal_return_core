extends Node
## The HUD's Date and Time readout (main.gd --test=res://tests/hud_clock.gd --profile=<a test's own>, in a window): off
## by default, the last of the readouts once the panel's Date and Time is on, as this machine's local date and time,
## YYYY-MM-DD Www HH:MM:SS (the day of the week between the date and the time), and gone when it's off again. CLOCK PASS if so.

var main: Node
var failed := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	failed += 0 if passed else 1
	print("CLOCK %s: %s" % ["ok" if passed else "NOT", text])


func frames(count: int) -> void:
	for i in count:
		await get_tree().process_frame


func run() -> void:
	await get_tree().create_timer(2.0).timeout
	var map: Node = main.map
	var pattern := RegEx.create_from_string("^\\d{4}-\\d\\d-\\d\\d (Sun|Mon|Tue|Wed|Thu|Fri|Sat) \\d\\d:\\d\\d:\\d\\d$")
	main.ui.change("drone_hud", "date_time", false)
	await frames(10)
	var lines: PackedStringArray = String(map.readouts()).split("\n")
	check(not lines.is_empty() and pattern.search(lines[lines.size() - 1]) == null, "off: no clock among the readouts (%s)" % String(map.readouts()).replace("\n", " | "))
	main.ui.change("drone_hud", "date_time", true)
	await frames(10)
	lines = String(map.readouts()).split("\n")
	var last := lines[lines.size() - 1]
	check(pattern.search(last) != null, "on: the last readout is YYYY-MM-DD Www HH:MM:SS (%s)" % last)
	var now := Time.get_datetime_dict_from_system(false)
	var parts := last.split(" ")
	var shown := Time.get_unix_time_from_datetime_string(parts[0] + "T" + parts[2])
	var weekday: String = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][int(now["weekday"])]
	check(parts[1] == weekday, "the day of the week is this machine's (%s)" % parts[1])
	var local := Time.get_unix_time_from_datetime_dict(now)
	check(absf(shown - local) <= 2.0, "it's this machine's local time (%s against %s)" % [last, Time.get_datetime_string_from_system(false, true)])
	await get_tree().create_timer(1.2).timeout
	var later := String(map.readouts()).split("\n")
	check(later[later.size() - 1] != last, "and it keeps time")
	main.ui.change("drone_hud", "date_time", false)
	await frames(10)
	lines = String(map.readouts()).split("\n")
	check(pattern.search(lines[lines.size() - 1]) == null, "off again: gone")
	check(String(map.stats()).contains("placed "), "the stats line has the floor levels placed (%s)" % String(map.stats()).substr(0, 110))
	print("CLOCK PASS" if failed == 0 else "CLOCK FAIL")
	get_tree().quit()
