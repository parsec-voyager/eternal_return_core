extends Node
## A gamepad's frame run to its end (main.gd --test=res://tests/pad_switches.gd --profile=<a test's own>, in a window):
## Fly With set to the gamepad, a made-up pad's controls given (gamepad.gd's test_inputs), and after some frames the
## panel's live table of the pad must be filled (the last thing a gamepad's frame does: an action the gamepad has no
## setting for once threw in the frame's switches, every frame, and stopped all after it), and its Next Map button
## must fly the next map, with no script error on the way. Prints "PAD SWITCHES PASS" or FAIL.

## Godot's script errors while it runs
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type == Logger.ERROR_TYPE_SCRIPT:
			lock.lock()
			found.append("%s %s:%d %s %s" % [function, file, line, code, rationale])
			lock.unlock()

	func _log_message(_message: String, _error: bool) -> void:
		pass


const Pads := preload("res://pads.gd")

var main: Node
var errors := Errors.new()


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func frames(count: int) -> void:
	for i in range(count):
		await get_tree().process_frame


func run() -> void:
	while main.map == null:
		await get_tree().process_frame
	OS.add_logger(errors)
	main.ui.change("app", "fly_with", "gamepad")
	var now: Dictionary = main.gamepad.inputs(0)
	main.gamepad.test_inputs = now
	await frames(20)
	var filled: bool = main.ui.pad_state.has("throttle")
	print("PAD SWITCHES %s: the gamepad's frame runs to its end (the panel's table of it filled)" % ("ok" if filled else "FAIL"))
	var loads: int = main.loads
	var button := String(main.ui.app("pad_next_map"))
	now = now.duplicate()
	now[button] = true
	main.gamepad.test_inputs = now
	await frames(5)
	now = now.duplicate()
	now[button] = false
	main.gamepad.test_inputs = now
	await frames(40)
	var next: bool = main.loads > loads
	print("PAD SWITCHES %s: its Next Map button (%s) flies the next map" % ["ok" if next else "FAIL", button])
	# The throttle: its button gives a third of the full thrust (33 of 100 newtons) whatever the map's Maximum Thrust,
	# which the panel hides while a gamepad flies
	var forward := String(main.ui.app("pad_throttle_forward"))
	var gained := []
	for most in [30.0, 5.0]:
		main.load_map(main.map_path)
		await frames(30)
		main.ui.change("control_settings", "max_thrust", most)
		now = main.gamepad.inputs(0)
		now[forward] = true
		main.gamepad.test_inputs = now
		await frames(3)
		now = now.duplicate()
		now[forward] = false
		main.gamepad.test_inputs = now
		var until := Time.get_ticks_msec() + 1000
		while Time.get_ticks_msec() < until:
			await get_tree().process_frame
		gained.append([main.camera.extra.get("thrust"), main.map.velocity().length() / main.map.drone_scale()])
	var thirds: bool = gained[0][0] != null and absf(gained[0][0] - 100.0 / 3.0) < 0.01 and absf(gained[1][0] - 100.0 / 3.0) < 0.01
	# (with no controller connected at all the app flies nothing, a made-up pad's effects neither: the speeds then
	# say nothing, and only the thrust asked for is held)
	var flown: bool = not Pads.connected().is_empty()
	var same: bool = not flown or (gained[0][1] > 0.0 and absf(gained[1][1] / gained[0][1] - 1.0) < 0.1)
	print("PAD SWITCHES %s: the throttle's button gives 33.3 newtons, and the same speed after a second with Maximum Thrust at 30 and at 5 (%s)%s" % [
		"ok" if thirds and same else "FAIL", str(gained), "" if flown else " (no controller connected: nothing flew, the speeds not held)"])
	var hidden := false
	var shown_for_radio := false
	for pair in main.ui.by_input:
		if String(pair[1]).begins_with("!gamepad"):
			hidden = not pair[0].visible
	main.ui.change("app", "fly_with", "joypad")
	await frames(5)
	for pair in main.ui.by_input:
		if String(pair[1]).begins_with("!gamepad"):
			shown_for_radio = pair[0].visible
	print("PAD SWITCHES %s: the panel's Maximum Thrust is hidden while a gamepad flies, and back for a radio" % ("ok" if hidden and shown_for_radio else "FAIL"))
	filled = filled and thirds and same and hidden and shown_for_radio
	OS.remove_logger(errors)
	var clean := errors.found.is_empty()
	print("PAD SWITCHES %s: no script error on the way%s" % ["ok" if clean else "FAIL", "" if clean else " (%d, the first: %s)" % [errors.found.size(), errors.found[0]]])
	print("PAD SWITCHES PASS" if filled and next and clean else "PAD SWITCHES FAIL")
	get_tree().quit()
