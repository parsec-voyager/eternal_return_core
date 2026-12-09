extends Node
## The Earth's tiles are chosen for the spectators' chase camera, off the drone (main.gd --spectator
## --replay-state=<an Earth flight's recording> --map=res://maps/google_earth.earth.json --tiles=synthetic
## --test=res://tests/spectator_eyes.gd --profile=<a test's own>, in a window): in the chase view the map has the
## camera's offset as its eyes (spectator.gd place(), before the map's frame), a drone length or more off the drone, in
## the map's units. EYES PASS if the map's eyes, taken off, move their distance from the Earth's center by something and
## by no more than the offset, and the camera is at the drone again in the drone's view.

var main: Node
var failed := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	failed += 0 if passed else 1
	print("EYES %s: %s" % ["ok" if passed else "NOT", text])


func frames(count: int) -> void:
	for i in count:
		await get_tree().process_frame


func run() -> void:
	await get_tree().create_timer(3.0).timeout
	var map: Node = main.map
	main.ui.change("app", "spectator_view", "chase")
	await frames(10)
	var scale: float = map.get_scale().x
	var length: float = map.drone_scale()
	# The camera's offset off the drone in the map's units, as the camera stands in the drawn world
	var eyes: Vector3 = main.camera.global_transform.origin / main.render_scale
	var with_eyes: float = map.eyes_from_center()
	# (the same frame: the drone hasn't moved between the two readings)
	map.set_eyes(Vector3.ZERO)
	var without: float = map.eyes_from_center()
	var moved := absf(with_eyes - without)
	print("EYES drone length ", length, ", camera offset ", eyes.length(), " (", eyes.length() / length, " lengths), render scale ", main.render_scale, ", node scale ", scale, ", eyes' distance from the center: with ", with_eyes, ", without ", without, " (off by ", moved, ", at most ", eyes.length() * scale, ")")
	# (read with this frame's render scale and last frame's camera: the drone's size moves some percent a frame in a dive)
	var offset := Vector2(main.spectating.BEHIND, main.spectating.ABOVE).length()
	check(absf(eyes.length() / length / offset - 1.0) < 0.05, "the chase camera stands %.3f drone lengths off the drone" % offset)
	check(moved > 0.0 and moved <= eyes.length() * scale * 1.000001, "the chase view's eyes are off the drone's, by no more than the offset")
	main.ui.change("app", "spectator_view", "drone")
	await frames(10)
	var here: Vector3 = main.camera.global_transform.origin
	check(here.is_zero_approx(), "in the drone's view the camera is at the drone")
	print("EYES PASS" if failed == 0 else "EYES FAIL")
	get_tree().quit()
