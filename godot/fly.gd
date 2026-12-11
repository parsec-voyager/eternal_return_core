extends Camera3D
## Flies the camera about the map. It stays at the origin: the map is drawn about it, so the scene's floats stay small
## however deep it flies.
## - The drone (a controller connected, or --drone): the scene's sticks fly the engine's drone (ErSurfaceMap
##   .fly_controls(): the core's rates, physics and scaling features), its axes mapped as the scene maps them; without
##   a controller the keys: W/S throttle, A/D yaw, the arrows pitch and roll, Z/X scale, C/V zoom, [ and ] lens clip, B brake,
##   O orbit (held: the turns turn the drone about the selected object).
## - The click (the scene's click axis on the controller, or Space) selects what the view points at, its scaling config
##   applied, as the add-on's click does; with the scene's Auto Deselect, letting go lets go of it.
## - Free flight otherwise: WASD move along the view, Q/E down and up, the mouse turns it while it's locked to the
##   window (Esc locks it, and frees it again: free at the start); its speed is its height over the surface a second
##   (times speed), so it flies the same at every scale.
## --autopilot=<s>: a test flight of that long, the floor's stats printed every second, then quit: a dive toward the
## surface (--look=<degrees under the horizon>, --dive=<heights a second>), or with --sticks=<throttle>,<yaw>,<pitch>,<roll> (effects: forward thrust is positive) and
## --controls=<control>:<effect>,... (scale, zoom, lens_clip, brake, orbit) the drone flown by those held; --click=<s>
## clicks then (and lets go 0.2 s later). --trace prints every
## frame.
## --spectator: the map follows a pilot's flight and is never flown here (no controller, keys, mouse or autopilot):
## each frame the latest flight state (following: set by whoever receives the pilot's states) goes to the map's
## follow(), and the camera is turned as the drone it gives. --replay-state=<file> (a spectator too): the states a
## pilot's --record-state wrote (main.gd) played back by their times, in real time.

const Args := preload("res://args.gd")
const Pads := preload("res://pads.gd")

var map
@export var speed := 1.0
@export var turn := 0.003
var autopilot := 0.0
## The autopilot's view (degrees under the horizon) and how fast it dives (heights a second; it glides along the view
## half that)
var look := 51.3
var dive := 0.8
## A test flight's click (--click=<s>): pressed then, let go 0.2 s later
var click_at := -1.0
var click_state := 0
var sticks := []
var held := {}
## The keyboard's controls: each control's keys (more, less)
const KEYS := {"throttle": [KEY_W, KEY_S], "yaw": [KEY_D, KEY_A], "pitch": [KEY_UP, KEY_DOWN], "roll": [KEY_RIGHT, KEY_LEFT],
	"scale": [KEY_X, KEY_Z], "zoom": [KEY_V, KEY_C], "lens_clip": [KEY_BRACKETRIGHT, KEY_BRACKETLEFT], "brake": [KEY_B, KEY_NONE], "orbit": [KEY_O, KEY_NONE]}
var drone := false
## Whether the pilot has touched a control since the app started (touched()): main.gd's flight log begins then, so an
## app left idle logs no flight; the controller's axes as they first read
var handled := false
var rest_axes := PackedFloat64Array()
## Controls' effects from elsewhere (xr.gd: the headset's controllers), on top of the keyboard's
var extra := {}
## Whether a radio connected flies the drone by its axes (and clicks): while the panel's Fly With says a radio
## (gamepad.gd sets it); and the sticks for the HUD's gimbals while a gamepad flies (the radio's axes 0 to 3; empty:
## the controller's own)
var joypad_flies := true
## Whether a radio's sticks are the panel's for now (gamepad.gd: the panel opened by its stick command): they fly
## nothing, every control at rest
var radio_rests := false
## The controller's axes as they last were while it flew (not while its sticks made the panel's command:
## commanding, gamepad.gd's): what the flight goes on with while the panel has the controller
var kept_axes := PackedFloat64Array()
var commanding := false
var shown_sticks := []
var flown := 0.0
var printed := 0.0
var aimed := false
var clicked := false
## The controller axes that have reported a position (device, axis): Godot reads an axis as 0 until it first moves, which
## for a one-way control (the orbit switch, a throttle at the bottom of its stick) is halfway on; until then it's at rest
var reported := {}
## --spectator: the pilot's latest flight state (its map's flight_state(); "" before the first), followed each frame,
## what the map last said was wrong with one (told once while it stays), and how long the last follow() took (us)
var spectator := false
var following := ""
## A spectator's link to its pilot (main.gd's: link.gd), whose newest state is the one followed
var link: Node
var follow_problem := ""
var follow_usec := 0
## --replay-state: the recorded states and their times (s), the one shown now, and how long the replay has run
var replay_times := PackedFloat64Array()
var replay_states := PackedStringArray()
var replay_at := 0
## --replay-speed=<x>: the flight followed x times as fast as it was flown (2: every dive, climb and turn of the
## pilot's at twice their speed, a test's); --replay-to=<s>: only the flight's first so many seconds
var replay_speed := 1.0
var replay_to := 0.0
var replay_loop := false
var replayed := 0.0
## --replay-from=<s>: the replay begins that far into the flight (its state there followed from a standing start);
## --replay-hold=<s>: and stops there, the state then held (a test's: one moment of a flight looked at for a while)
var replay_hold := 0.0


func _ready() -> void:
	for argument in Args.user():
		if argument.begins_with("--autopilot"):
			autopilot = float(argument.trim_prefix("--autopilot=")) if "=" in argument else 20.0
		elif argument.begins_with("--sticks="):
			sticks = Array(argument.trim_prefix("--sticks=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--click="):
			click_at = float(argument.trim_prefix("--click="))
		elif argument.begins_with("--look="):
			look = float(argument.trim_prefix("--look="))
		elif argument.begins_with("--dive="):
			dive = float(argument.trim_prefix("--dive="))
		elif argument.begins_with("--controls="):
			for pair in argument.trim_prefix("--controls=").split(","):
				held[pair.get_slice(":", 0)] = float(pair.get_slice(":", 1))
		elif argument == "--spectator":
			spectator = true
		elif argument == "--replay-loop":
			replay_loop = true
		elif argument.begins_with("--replay-from="):
			replayed = float(argument.trim_prefix("--replay-from="))
		elif argument.begins_with("--replay-hold="):
			replay_hold = float(argument.trim_prefix("--replay-hold="))
		elif argument.begins_with("--replay-speed="):
			replay_speed = float(argument.trim_prefix("--replay-speed="))
		elif argument.begins_with("--replay-to="):
			replay_to = float(argument.trim_prefix("--replay-to="))
		elif argument.begins_with("--replay-state="):
			spectator = true
			load_replay(argument.trim_prefix("--replay-state="))
	drone = "--drone" in Args.user() or not sticks.is_empty() or not held.is_empty()


## A recorded flight's states (main.gd's --record-state: a line {"t":<s>,"state":<the state>} a frame), each kept as
## the text it was written as: parsed and written again, its floats would no longer be exactly the pilot's
func load_replay(path: String) -> void:
	if not FileAccess.file_exists(path):
		push_error("--replay-state: no file %s" % path)
		return
	for line in FileAccess.get_file_as_string(path).split("\n", false):
		var at := line.find(",\"state\":")
		if not line.begins_with("{\"t\":") or at < 0 or not line.ends_with("}"):
			continue
		replay_times.append(float(line.substr(5, at - 5)))
		replay_states.append(line.substr(at + 9, line.length() - at - 10))
	print("replaying %d states over %.1f s from %s" % [replay_states.size(), replay_end(), path])


## How long the replay runs (s): its last state's time
func replay_end() -> float:
	var end: float = replay_times[replay_times.size() - 1] if not replay_times.is_empty() else 0.0
	return minf(end, replay_to) if replay_to > 0.0 else end


## A spectator's frame: the replay's state for now (the last whose time has come), then the latest state followed and
## the camera turned as the drone it gives
func follow_frame(delta: float) -> void:
	if not replay_states.is_empty():
		if replay_hold <= 0.0 or replayed < replay_hold:
			replayed += delta * replay_speed
		while replay_at + 1 < replay_states.size() and replay_times[replay_at + 1] <= replayed:
			replay_at += 1
		# (--replay-loop: from the start again, for a long run of a short flight)
		if replay_loop and replayed > replay_end():
			replayed = 0.0
			replay_at = 0
		following = replay_states[replay_at]
	if link != null and link.state != "":
		# (the pilot on another map: nothing to follow till main.gd has loaded it)
		following = link.shown() if link.map_file == link.loaded else ""
	if following == "" or not map.has_method("follow"):
		return
	var began := Time.get_ticks_usec()
	var problem: String = map.follow(following)
	follow_usec = Time.get_ticks_usec() - began
	if problem != follow_problem:
		follow_problem = problem
		if problem != "":
			push_error("following: %s" % problem)
	global_transform.basis = map.camera_basis()


func _input(event: InputEvent) -> void:
	if event is InputEventJoypadMotion:
		reported[Vector2i(event.device, event.axis)] = true


## An axis's raw position, NAN until it has reported one (the core takes that as the control at rest). Reported: its
## event seen (_input), or its position read as anything but the 0 Godot gives an axis that hasn't moved yet. Not by
## the event alone: the panel takes a flying controller's events before this node sees them (ui.gd's _input, so
## Godot's own way with a controller doesn't work the panel too), and on the screen the radio then never flew
func axis(device: int, a: int) -> float:
	var key := Vector2i(device, a)
	if not reported.has(key):
		if Input.get_joy_axis(device, a) == 0.0:
			return NAN
		reported[key] = true
	return Pads.position(device, a)


func _unhandled_input(event: InputEvent) -> void:
	if spectator:
		return
	if event is InputEventMouseMotion and Input.mouse_mode == Input.MOUSE_MODE_CAPTURED:
		rotate(Vector3.UP, -event.relative.x * turn)
		rotate_object_local(Vector3.RIGHT, -event.relative.y * turn)
	elif event is InputEventKey and event.keycode == KEY_SPACE and not event.echo and map.has_method("select_center"):
		# The click: pressed selects what the view points at, let go lets go of it with Auto Deselect
		if event.pressed:
			map.select_center()
		elif map.has_method("click_released"):
			map.click_released()
	elif event is InputEventKey and event.pressed and event.keycode == KEY_ESCAPE:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE if Input.mouse_mode == Input.MOUSE_MODE_CAPTURED else Input.MOUSE_MODE_CAPTURED


## Whether these controls say the pilot has touched one: a controller's axis moved from where it first read (a radio's
## throttle rests at an end, not at 0), or a key's or the headset's control in effect (not the head's own small moves)
func touched(axes: PackedFloat64Array, effects: Dictionary) -> bool:
	if rest_axes.size() != axes.size():
		rest_axes = axes.duplicate()
	for a in range(axes.size()):
		if absf(axes[a] - rest_axes[a]) > 0.2:
			return true
	for control in effects:
		if not str(control).begins_with("shift_") and absf(float(effects[control])) > 0.2:
			return true
	return false


## The keyboard's controls, as effects (-1 to 1: the scene's inverts don't apply), those pressed; --sticks and
## --controls (a test flight's) held instead
func keys() -> Dictionary:
	if not sticks.is_empty() or not held.is_empty():
		var out := held.duplicate()
		for k in range(mini(sticks.size(), 4)):
			out[["throttle", "yaw", "pitch", "roll"][k]] = sticks[k]
		return out
	var out := extra.duplicate()
	for control in KEYS:
		var plus: Key = KEYS[control][0]
		var minus: Key = KEYS[control][1]
		var effect := float(Input.is_key_pressed(plus)) - float(Input.is_key_pressed(minus))
		if effect != 0.0:
			out[control] = effect
	return out


## The camera's clip planes (in drawn units: the map is drawn at render_scale, main.gd's) and lens as the map has them,
## set by main.gd each frame after this frame's flight and the
## map's tick: set before a loop (a scene's in the flight, a surface map's in its tick), the frame drew with the clip end
## the loop's factor short of the drone's new size, black where things lay past it
func view(render_scale: float) -> void:
	near = map.clip_start() * render_scale
	far = map.clip_end() * render_scale
	if map.has_method("fov") and map.fov() > 0.0:
		keep_aspect = Camera3D.KEEP_WIDTH
		fov = map.fov()


func _process(delta: float) -> void:
	if spectator:
		follow_frame(delta)
		# The spectator view's camera set here, before any map's own frame reads the camera (the Earth's tiles are
		# chosen for it, the sphere's, the fractal's and the Mandelbrot's views too): placed later in the frame, they
		# were chosen for the drone's camera, not the one the picture is drawn from
		var spectating: Node = get_parent().spectating
		if spectating != null:
			spectating.place(delta)
		return
	var h: float = map.height()
	if click_at >= 0.0 and map.has_method("select_center"):
		if click_state == 0 and flown >= click_at:
			map.select_center()
			click_state = 1
			print("click at %.2f s: %s" % [flown, map.stats()])
		elif click_state == 1 and flown >= click_at + 0.2:
			if map.has_method("click_released"):
				map.click_released()
			click_state = 2
			print("let go at %.2f s: %s" % [flown, map.stats()])
	var pads := Pads.connected()
	# (a radio's click is the panel's while its sticks are: radio_rests)
	if joypad_flies and not radio_rests and map.has_method("click_pressed") and not pads.is_empty() and map.click_axis() >= 0:
		var raw := axis(pads[0], map.click_axis())
		var pressed: bool = not is_nan(raw) and map.click_pressed(raw)
		if pressed and not clicked:
			map.select_center()
		elif clicked and not pressed and map.has_method("click_released"):
			map.click_released()
		clicked = pressed
	# A controller found since (Godot finds them a few frames in) flies the drone too
	var flying := drone or (autopilot == 0.0 and not Pads.connected().is_empty())
	if flying and map.has_flight() and h > 0.0 and map.up() != Vector3.ZERO:
		var axes := PackedFloat64Array()
		if joypad_flies and not pads.is_empty() and sticks.is_empty() and held.is_empty():
			if radio_rests:
				# The panel has the controller: the flight goes on as its controls were when the panel took it (a
				# throttle that was on stays on: the drone keeps flying past while a setting is changed)
				axes = kept_axes
			else:
				for a in range(8):
					axes.append(axis(pads[0], a))
				# (not the sticks held in the panel's stick command: as they were before it)
				if not commanding:
					kept_axes = axes
		var effects := keys()
		if not handled:
			handled = touched(axes, effects)
		map.fly_controls(axes, effects, delta)
		global_transform.basis = map.camera_basis()
		if autopilot > 0.0:
			flown += delta
			if "--trace" in Args.user():
				print("frame %d: %s" % [Engine.get_frames_drawn(), map.trace()])
			if flown - printed >= 1.0:
				printed = flown
				print("t %.1f s, %d fps, clip end %s, fog %s: %s | %s" % [flown, Engine.get_frames_per_second(), String.num_scientific(map.clip_end()), String.num_scientific(map.fog_distance()), map.stats(), map.readouts().replace("\n", ", ")])
			if flown >= autopilot:
				get_tree().quit()
		return
	var up: Vector3 = map.up()
	if up != Vector3.ZERO and (not aimed or autopilot > 0.0):
		# Looking down at the surface, some 50 degrees under the horizon (--look), ahead the way it looked before
		var ahead := -global_transform.basis.z
		ahead = (ahead - up * ahead.dot(up))
		if ahead.length() < 1e-3:
			ahead = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.FORWARD)
		ahead = ahead.normalized()
		look_at(ahead * cos(deg_to_rad(look)) - up * sin(deg_to_rad(look)), up)
		aimed = true
	var move := Vector3.ZERO
	if autopilot > 0.0:
		flown += delta
		# Dive: toward the surface at most of the height a second (--dive), gliding along the view half that
		move = global_transform.basis.inverse() * (-map.up() * dive) + Vector3(0.0, 0.0, -0.5 * maxf(dive, 0.4))
		if "--trace" in Args.user():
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
	# (and the host's own move of the drone, the headset's Head Moves Drone, as the flown drone takes it)
	var shift := Vector3(extra.get("shift_x", 0.0), extra.get("shift_y", 0.0), extra.get("shift_z", 0.0))
	# (the autopilot's dive on a long frame: no more than a third of a second's dive at once. A step is so much of the
	# height as the frame began, and a frame of 137 ms at 6 heights a second, the glide's own descent with it, was more
	# than the whole height: through the surface, the height 40 times less in a frame)
	var step := minf(delta, 0.35 / absf(dive)) if autopilot > 0.0 and dive != 0.0 else delta
	handled = handled or move != Vector3.ZERO
	map.fly(global_transform.basis * move * h * speed * step + shift, delta)
