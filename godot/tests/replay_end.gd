extends Node
## A recorded flight followed to its end (main.gd --spectator --replay-state=<a flight's log> --flight-log
## --test=res://tests/replay_end.gd: tools/flights.sh replay): nothing is measured here, the run's own flight log is
## (main.gd's, read by tools/flight_report.py); this ends the run once the replay has, prints REPLAY DONE and quits.

var main: Node
var waited := 0.0


func _ready() -> void:
	main = get_parent()


func _process(_delta: float) -> void:
	var camera = main.camera
	if camera == null or camera.replay_states.is_empty():
		# (no states to follow: the file isn't there, or isn't a flight's)
		waited += _delta
		if waited > 10.0:
			print("REPLAY FAIL: no states to follow")
			print("XR REPLAY FAIL")
			set_process(false)
			get_tree().quit()
		return
	if camera.replayed > camera.replay_end() + 1.0:
		print("REPLAY DONE: %d states over %.1f s followed" % [camera.replay_states.size(), camera.replay_end()])
		print("XR REPLAY DONE")
		set_process(false)
		get_tree().quit()
