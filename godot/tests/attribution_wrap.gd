extends Node
## The attribution line on the screen (main.gd's), long: an Earth map over tiles that aren't there (main.gd
## --map=res://maps/google_earth.earth.json --tiles=<a long path to nothing> --test=res://tests/attribution_wrap.gd
## --profile=<a test's own>; no network, no Google), whose line says what's wrong with them after whose they are, the
## path and all, wider than the window (a path of 700 characters is, on a 2752 pixel wide one). It's wrapped at the
## window's width: every line inside the window, the last at its bottom. Prints each step and ATTRIBUTION PASS or
## FAIL, then quits. Windowed (through tools/godot_test.sh).

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
	get_tree().create_timer(30.0).timeout.connect(func() -> void:
		print("ATTRIBUTION FAIL (stuck)")
		get_tree().quit(1))
	run.call_deferred()


func check(what: String, ok: bool, detail := "") -> void:
	print("ATTRIBUTION %s: %s%s" % ["ok" if ok else "WRONG", what, "" if detail == "" else " (%s)" % detail])
	if not ok:
		failures += 1


func run() -> void:
	var label: Label = main.attribution
	# (the tiles' trouble is told once the loader has tried their root)
	var until := Time.get_ticks_msec() + 10000.0
	while Time.get_ticks_msec() < until and not label.text.contains("tileset.json"):
		await get_tree().process_frame
	# (a frame for its layout)
	await get_tree().process_frame
	await get_tree().process_frame
	var text := label.text
	var window := label.get_viewport_rect().size
	var rect := label.get_global_rect()
	var font := label.get_theme_font("font")
	var one_line := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, label.get_theme_font_size("font_size")).x
	check("the line says what's wrong with the tiles", text.contains("tileset.json"), text.left(80))
	check("longer than the window is wide", one_line > window.x, "%.0f px, the window %.0f" % [one_line, window.x])
	check("wrapped", label.get_line_count() > 1, "%d lines" % label.get_line_count())
	check("inside the window across", rect.position.x >= 0.0 and rect.end.x <= window.x,
		"%.0f to %.0f of %.0f" % [rect.position.x, rect.end.x, window.x])
	check("all of its lines inside the window, down to its bottom",
		rect.position.y >= 0.0 and rect.end.y <= window.y and rect.end.y > window.y - 40.0
			and rect.size.y >= label.get_line_count() * label.get_line_height() - 1.0,
		"%.0f to %.0f of %.0f, %d lines of %d px" % [rect.position.y, rect.end.y, window.y, label.get_line_count(),
			label.get_line_height()])
	print("ATTRIBUTION PASS" if failures == 0 else "ATTRIBUTION FAIL (%d)" % failures)
	get_tree().quit(0 if failures == 0 else 1)
