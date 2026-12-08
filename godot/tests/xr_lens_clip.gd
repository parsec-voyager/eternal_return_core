extends Node
## The lens clip pushed far out in the headset (main.gd --map=<a map with fog> --test=res://tests/xr_lens_clip.gd
## --profile=<a test's own>; tools/quest_test.sh): Bounded off, the Lens Clip control held out in steps, the clip
## planes growing STEPS times by some 4 each. The view's far plane never past xr.gd's FAR_MOST and the fog brought in
## with it, the same share of the way to where the view ends at every step; the engine logs no error (past some
## 500 km Godot's culling for the two eyes failed, create_frustum_points every frame, and the whole map was gone: the
## user's, 8 December 2026, "with bounded off, if i expand the length, everything in the map disappears"); the map's
## frames still drawn. A picture at each step (XR SHOT lens_<k>). XR LENS PASS or FAIL.

const STEPS := 6

var main: Node
var failures := 0
## The Lens Clip control held (its effect), set after xr.gd's controls each frame
var pushing := 0.0


class Errors extends Logger:
	var found := 0

	func _log_error(_function: String, _file: String, _line: int, _code: String, _rationale: String, _editor_notify: bool,
			_error_type: int, _script_backtraces: Array) -> void:
		found += 1

	func _log_message(_message: String, _error: bool) -> void:
		pass


var errors := Errors.new()


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	# (after xr.gd's controls, -10, before fly.gd reads them, 0)
	process_priority = -5
	run.call_deferred()


func _process(_delta: float) -> void:
	if pushing != 0.0:
		main.camera.extra["lens_clip"] = pushing


func wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func check(what: String, ok: bool, got = null) -> void:
	print("XR LENS %s: %s" % ["ok" if ok else "WRONG (%s)" % str(got), what])
	if not ok:
		failures += 1


## The fog's distance (drawn units) over the view's far plane
func fog_share() -> float:
	return main.fog_drawn / main.xr.head.far


func pieces() -> int:
	var drawn = JSON.parse_string(str(main.map.frames_drawn()))
	return int(drawn.get("pieces", 0)) if drawn is Dictionary else 0


func run() -> void:
	# (the headset's log is followed from a few seconds in)
	await wait(9.0)
	OS.add_logger(errors)
	var ui = main.ui
	var xr = main.xr
	var map = main.map
	ui.change("app", "fly_with", "quest")
	ui.change("control_settings", "bounded", false)
	ui.change("drone_physics", "gravity", 0.0)
	await wait(1.5)
	var share := fog_share()
	var start := pieces()
	check("at rest: the view ends at %.0f m, the fog %.3f of the way, %d pieces of frames drawn" % [xr.head.far, share, start], start > 0 and share > 0.0, [xr.head.far, share])
	print("XR SHOT lens_0")
	await wait(3.0)
	for k in range(STEPS):
		pushing = 1.0
		await wait(0.7)
		pushing = 0.0
		var before: int = errors.found
		await wait(1.5)
		var end: float = map.clip_end() * main.render_scale
		check("pushed out %d: the clip end %s m, the view ending at %s m (at most %s), the fog the same %.3f of the way, %d engine errors, %d pieces" % [
			k + 1, String.num_scientific(snappedf(end, end * 0.001)), str(xr.head.far), str(xr.FAR_MOST), fog_share(), errors.found - before, pieces()],
			xr.head.far <= xr.FAR_MOST and absf(fog_share() / share - 1.0) < 1e-4 and errors.found == before and pieces() > 0,
			[xr.head.far, fog_share(), errors.found - before, pieces()])
		print("XR SHOT lens_%d" % (k + 1))
		await wait(3.0)
	check("the clip end pushed past where the view may reach", map.clip_end() * main.render_scale > xr.FAR_MOST, map.clip_end() * main.render_scale)
	print("XR LENS %s: %d wrong, %d engine errors" % ["PASS" if failures == 0 and errors.found == 0 else "FAIL", failures, errors.found])
	print("XR LENS DONE")
