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
	OS.remove_logger(errors)
	var clean := errors.found.is_empty()
	print("PAD SWITCHES %s: no script error on the way%s" % ["ok" if clean else "FAIL", "" if clean else " (%d, the first: %s)" % [errors.found.size(), errors.found[0]]])
	print("PAD SWITCHES PASS" if filled and next and clean else "PAD SWITCHES FAIL")
	get_tree().quit()
