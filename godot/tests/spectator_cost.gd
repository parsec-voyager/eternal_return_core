extends Node
## What the spectator view costs a frame (main.gd --spectator --replay-state=<a pilot's recorded flight> --map=<its
## map> --test=res://tests/spectator_cost.gd, in a window): a recorded flight followed in the spectator's own picture
## (1920 x 1080, no HUD, link.gd's link up with no pilot on it), the frames' times and Godot's own measure of the
## picture's drawing (the viewport's CPU and GPU ms: what the 60 frames a second leave room for), from WARM s in to the
## replay's end: the mean, the 99th percentile and the worst of each, and the share of frames longer than a 60th of a
## second and a half.

const WARM := 3.0

var main: Node
var clock := 0.0
var frames := PackedFloat64Array()
var draws := PackedFloat64Array()


var limit := 0.0
var minutes := 0
var minute_frames := 0
var minute_longest := 0.0


func _ready() -> void:
	main = get_parent()
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--limit="):
			limit = float(argument.trim_prefix("--limit="))
	RenderingServer.viewport_set_measure_render_time(get_viewport().get_viewport_rid(), true)


func _process(delta: float) -> void:
	if main.map == null:
		return
	clock += delta
	var camera: Node = main.camera
	if clock >= WARM:
		frames.append(1000.0 * delta)
		var view := get_viewport().get_viewport_rid()
		draws.append(RenderingServer.viewport_get_measured_render_time_cpu(view) + RenderingServer.viewport_get_measured_render_time_gpu(view))
	# (--limit=<s> with fly.gd's --replay-loop: a long run, a line a minute)
	if limit > 0.0:
		minute_frames += 1
		minute_longest = maxf(minute_longest, delta)
		if int(clock / 60.0) != minutes:
			minutes = int(clock / 60.0)
			print("SPECTATOR minute %d: %.1f frames a second, the longest frame %.0f ms" % [minutes, minute_frames / 60.0, 1000.0 * minute_longest])
			minute_frames = 0
			minute_longest = 0.0
		if clock >= limit:
			finish()
	elif camera.replay_states.is_empty() or camera.replayed >= camera.replay_end() + 0.5:
		finish()


func line(name: String, values: PackedFloat64Array) -> String:
	var sorted := values.duplicate()
	sorted.sort()
	var mean := 0.0
	for value in sorted:
		mean += value / sorted.size()
	return "%s mean %.1f ms, 99th percentile %.1f, worst %.1f" % [name, mean, sorted[sorted.size() * 99 / 100], sorted[sorted.size() - 1]]


func finish() -> void:
	set_process(false)
	if frames.size() > 10:
		var long := 0
		for frame in frames:
			long += 1 if frame > 25.0 else 0
		print("SPECTATOR %s at %s: %d frames, %s; drawing %s; %.2f%% of the frames over 25 ms" % [
			main.map_path.get_file(), str(get_viewport().get_visible_rect().size), frames.size(), line("frame", frames),
			line("", draws), 100.0 * long / frames.size()])
	print("SPECTATOR DONE")
	get_tree().quit()
