extends Node
## A flight told frame by frame, for how smooth it is (main.gd --map=<map> --test=res://tests/flight_trace.gd with a
## flight of fly.gd's: --autopilot=<s> and --sticks=<throttle>,<yaw>,<pitch>,<roll>, the drone flown by its own physics
## and the map's scaling as it is with a controller). Each frame "TRACE <frame> <its time, ms> <the drone's size>
## <its height> <the camera's turn since the last frame, degrees> | <the map's trace, if it has one>". With Godot's
## --write-movie <file.avi> --fixed-fps 60 before the --, the frames themselves are kept, each a sixtieth of a second
## of flight whatever it took to draw: tools read how much each differs from the last (a smooth flight's differences
## change slowly; a frame that jumps stands out).

var main: Node
var before := Basis.IDENTITY
var frame := 0


func _ready() -> void:
	main = get_parent()


func _process(delta: float) -> void:
	var map = main.map
	if map == null:
		return
	frame += 1
	var basis: Basis = main.camera.global_transform.basis.orthonormalized()
	var turn := rad_to_deg((before.inverse() * basis).get_rotation_quaternion().get_angle())
	before = basis
	print("TRACE %d %.2f %s %s %.4f | %s" % [frame, 1000.0 * delta, String.num_scientific(map.drone_scale()),
		String.num_scientific(map.height()), turn, map.trace() if map.has_method("trace") else ""])
