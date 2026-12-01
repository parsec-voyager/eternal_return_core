extends Camera3D
## Flies the camera about the map. It stays at the origin: the map is drawn about it (ErSurfaceMap.fly()), so the
## scene's floats stay small however deep it flies. WASD or the left stick move along the view, Q/E or the triggers
## down and up, the mouse or the right stick turn it; its speed is its height over the surface a second (times
## speed), so it flies the same at every scale. --autopilot=<s>: dives toward the surface on its own and glides, the
## floor's stats printed every second, then quits (a test flight).

var map
@export var speed := 1.0
@export var turn := 0.003
var autopilot := 0.0
var flown := 0.0
var printed := 0.0
var aimed := false


func _ready() -> void:
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--autopilot"):
			autopilot = float(argument.trim_prefix("--autopilot=")) if "=" in argument else 20.0
	if autopilot == 0.0:
		Input.mouse_mode = Input.MOUSE_MODE_CAPTURED


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and Input.mouse_mode == Input.MOUSE_MODE_CAPTURED:
		rotate(Vector3.UP, -event.relative.x * turn)
		rotate_object_local(Vector3.RIGHT, -event.relative.y * turn)
	elif event is InputEventKey and event.pressed and event.keycode == KEY_ESCAPE:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE if Input.mouse_mode == Input.MOUSE_MODE_CAPTURED else Input.MOUSE_MODE_CAPTURED


func _process(delta: float) -> void:
	var h: float = map.height()
	near = map.clip_start()
	far = map.clip_end()
	var up: Vector3 = map.up()
	if up != Vector3.ZERO and (not aimed or autopilot > 0.0):
		# Looking down at the surface, some 50 degrees under the horizon, ahead the way it looked before
		var ahead := -global_transform.basis.z
		ahead = (ahead - up * ahead.dot(up))
		if ahead.length() < 1e-3:
			ahead = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.FORWARD)
		ahead = ahead.normalized()
		look_at(ahead * 0.8 - up, up)
		aimed = true
	var move := Vector3.ZERO
	if autopilot > 0.0:
		flown += delta
		# Dive: toward the surface at most of the height a second, gliding along the view a share of it
		move = global_transform.basis.inverse() * (-map.up() * 0.8) + Vector3(0.0, 0.0, -0.4)
		if "--trace" in OS.get_cmdline_user_args():
			print("frame %d: %s" % [Engine.get_frames_drawn(), map.trace()])
		if flown - printed >= 1.0:
			printed = flown
			print("t %.1f s: %s" % [flown, map.stats()])
		if flown >= autopilot:
			get_tree().quit()
	else:
		move.x = Input.get_axis("ui_left", "ui_right") + float(Input.is_key_pressed(KEY_D)) - float(Input.is_key_pressed(KEY_A))
		move.z = float(Input.is_key_pressed(KEY_S)) - float(Input.is_key_pressed(KEY_W)) + Input.get_joy_axis(0, JOY_AXIS_LEFT_Y)
		move.x += Input.get_joy_axis(0, JOY_AXIS_LEFT_X)
		move.y = float(Input.is_key_pressed(KEY_E)) - float(Input.is_key_pressed(KEY_Q)) + Input.get_joy_axis(0, JOY_AXIS_TRIGGER_RIGHT) - Input.get_joy_axis(0, JOY_AXIS_TRIGGER_LEFT)
		rotate(Vector3.UP, -Input.get_joy_axis(0, JOY_AXIS_RIGHT_X) * 2.0 * delta)
		rotate_object_local(Vector3.RIGHT, -Input.get_joy_axis(0, JOY_AXIS_RIGHT_Y) * 2.0 * delta)
	if move.length() > 0.0:
		map.fly(global_transform.basis * move * h * speed * delta)
