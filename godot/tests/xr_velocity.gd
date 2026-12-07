extends Node
## The headset HUD's velocity marker, flying forward and backward (main.gd --test=res://tests/xr_velocity.gd via
## user://launch_args, in the headset; a test's own profile). The marker is a layer out the way the drone flies. Flown
## backward that way is behind the drone's camera, where the wearer doesn't look: the marker stands the opposite way
## then, with an X on it, as the screen's HUD and the add-on have it (it stood behind the wearer, unseen: "the
## backwards velocity marker in the hud is gone", the user, 6 December 2026). The app's own flight flies (fly.gd's
## sticks). Forward: the marker ahead of the camera, no X. Backward: ahead of the camera still, with the X, and the
## drone really moving backward. "XR SHOT velocity_<way>" for the headset's picture of each, "XR VELOCITY PASS" or FAIL.

var main
var failures := 0


class Errors extends Logger:
	var found := 0

	func _log_error(_function: String, _file: String, _line: int, _code: String, _rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type != Logger.ERROR_TYPE_WARNING:
			found += 1

	func _log_message(_message: String, _error: bool) -> void:
		pass


var errors := Errors.new()


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	OS.add_logger(errors)
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func check(what: String, ok: bool, got = null) -> void:
	print("XR VELOCITY %s: %s%s" % ["ok" if ok else "NOT", what, "" if ok else " (got %s)" % [got]])
	if not ok:
		failures += 1


func run() -> void:
	await wait(6.0)
	var xr = main.xr
	main.ui.change("drone_hud", "velocity", true)
	main.camera.drone = true
	for way in [["forward", 1.0], ["backward", -1.0]]:
		main.camera.sticks = [way[1] * 0.6, 0.0, 0.0, 0.0]
		await wait(2.5)
		# The way the drone flies, in the drone's camera's own frame (it looks along -z)
		var flown: Vector3 = main.camera.global_transform.basis.orthonormalized().inverse() * main.map.velocity()
		var at: Vector3 = xr.velocity_layer.transform.origin
		var backward: bool = way[1] < 0.0
		check("flying %s: the drone moves that way (%.1f m/s along its view)" % [way[0], -flown.z], (flown.z > 0.0) == backward and flown.length() > 0.5, flown)
		check("the marker is shown, ahead of the camera", xr.velocity_layer.visible and at.z < 0.0, [xr.velocity_layer.visible, at])
		check("the X is on it only flying backward", xr.velocity_behind == backward, xr.velocity_behind)
		print("XR SHOT velocity_%s" % way[0])
		await wait(6.0)
		main.camera.sticks = [0.0, 0.0, 0.0, 0.0]
		await wait(2.0)
	main.camera.sticks = []
	OS.remove_logger(errors)
	failures += errors.found
	await wait(1.0)
	print("XR VELOCITY %s" % ("PASS" if failures == 0 else "FAIL (%d, %d of them script errors)" % [failures, errors.found]))
	await wait(1.0)
