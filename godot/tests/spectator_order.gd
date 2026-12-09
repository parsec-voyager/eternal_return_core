extends Node
## A map reads the spectator view's camera, not the drone's (main.gd --spectator --replay-state=<a recording>
## --test=res://tests/spectator_order.gd --profile=<a test's own>, in a window): a node added after the map, as the
## maps' own frames are, sees the camera each frame; another, run last (main.gd's priority), sees what the frame
## drew from. The chase view's camera turns off the drone's, so a map reading the drone's would differ from the
## drawn one. ORDER PASS if every frame's two agree and the chase view differed from the drone's camera.

var main: Node
var seen := Basis.IDENTITY
var worst := 0.0
var apart := 0.0
var frames := 0


class Reader extends Node:
	var basis := Basis.IDENTITY
	var camera: Camera3D

	func _process(_delta: float) -> void:
		basis = camera.global_transform.basis


class Last extends Node:
	var reader: Reader
	var test: Node

	func _process(_delta: float) -> void:
		test.compare(reader.basis, test.main.camera.global_transform.basis)


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func compare(read: Basis, drawn: Basis) -> void:
	frames += 1
	worst = maxf(worst, (read.inverse() * drawn).get_rotation_quaternion().get_angle())


func run() -> void:
	await get_tree().create_timer(3.0).timeout
	main.ui.change("app", "spectator_view", "chase")
	var reader := Reader.new()
	reader.camera = main.camera
	main.add_child(reader)
	var last := Last.new()
	last.reader = reader
	last.test = self
	last.process_priority = 20
	main.add_child(last)
	await get_tree().create_timer(3.0).timeout
	print("ORDER %d frames, the most a map's read of the camera was off the drawn: %.6f deg" % [frames, rad_to_deg(worst)])
	var passed: bool = frames > 60 and worst < 1e-4 and main.spectating != null and main.spectating.view == "chase"
	print("ORDER PASS" if passed else "ORDER FAIL")
	get_tree().quit()
