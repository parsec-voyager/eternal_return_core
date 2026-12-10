extends Node
## A recorded flight followed and looked at (main.gd --spectator --replay-state=<a flight's log> --map=<its map>
## --test=res://tests/replay_shots.gd --at=<seconds into the flight, commas between> --shots=<folder>, in a window):
## at each of those moments the follower's picture is saved (shot_<s>.png) with the map's stats (REPLAY SHOT lines),
## what the pilot saw there as this host draws it: a screenshot's moment found by its clock time in the flight's
## report (tools/flight_report.py --around). Then REPLAY DONE and quit.

const Args := preload("res://args.gd")

var main: Node
var times: Array = []
var folder := ""
var taken := 0
var busy := false


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--at="):
			for t in argument.trim_prefix("--at=").split(","):
				times.append(float(t))
		elif argument.begins_with("--shots="):
			folder = argument.trim_prefix("--shots=")
	times.sort()


func _process(_delta: float) -> void:
	var camera = main.camera
	if busy or camera == null or camera.replay_states.is_empty():
		return
	if taken < times.size() and camera.replayed >= times[taken]:
		busy = true
		await RenderingServer.frame_post_draw
		var image: Image = get_viewport().get_texture().get_image()
		image.save_png(folder.path_join("shot_%.1f.png" % times[taken]))
		print("REPLAY SHOT %.1f s: %s" % [times[taken], String(main.map.stats())])
		taken += 1
		busy = false
	if taken >= times.size() or camera.replayed > camera.replay_end() + 1.0:
		print("REPLAY DONE: %d pictures" % taken)
		set_process(false)
		get_tree().quit()
