extends Node
## The drone flown straight at what auto scale measures to, fast, on any map (main.gd --map=<map>
## --test=res://tests/fast_approach.gd --profile=<a test's own>, in a window; an Earth map with --tiles=synthetic): it
## must never come out on the far side. Each trial loads the map afresh and drives the map node itself (fly.gd's
## flight off: map.fly_controls() with a frame time of the trial's own, the keys' effects as gamepad.gd gives them,
## the thrust in newtons outright): selected (a scene's view's object by select_center(), else the export's), auto
## scale on (a scene with its To Mesh as --mesh= says: on, off or both), the horizon on and to the mesh alike (its
## horizon_down() is then the way to what auto scale measures to); from "far" (where the map starts) or "near" (the
## drone grown by the scale control until it's NEAR of its own meters from it, as one grows it up to a surface); its
## thrust axis turned onto that way (the maps fly in 3D mode: the thrust backward if that's nearer) by the pitch and
## roll sticks, and kept on it; then the thrust held for DIVE seconds of flight. Through: the way to a surface turned
## round in a frame that could reach it (it's behind the drone now: out the far side; not the drone's scale growing
## again, which a map's own loops relabel), a step's straight line through an origin (passed nearer than a tenth of
## the drone meters auto scale kept it at; passed by no nearer than that, it's a flight past it, which ends the
## trial), under a sphere (its own height negative) or under an Earth's ground. A surface's nearest point swung more
## than LOST off the thrust axis (a fractal's, finer levels drawn nearer as it dives) ends the trial too: "lost it".
## --thrusts= (newtons, default 30,100,300,1000), --fps= (frame rates, default 60,20), --starts= (far,near), --trace,
## --shots=<folder> (the view a second after each dive, a picture a trial)
## (every frame of the dives). Prints a line a trial, then APPROACH PASS or APPROACH FAIL (any trial through, or a
## script or node error), and quits.

const Args := preload("res://args.gd")

## How long the thrust is held (s of flight), how near the "near" start is (drone meters), how well the thrust axis
## is aimed before the dive (degrees: kept aimed through it as well), and how far off it a surface's nearest point
## has swung when the flight's no longer straight at it (degrees)
const DIVE := 3.0
const NEAR := 0.25
const AIMED := 0.02
const LOST := 30.0


## Godot's errors while it flies
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		if error_type == Logger.ERROR_TYPE_WARNING:
			return
		lock.lock()
		found.append("%s %s:%d %s %s" % [function, file, line, code, rationale])
		lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		if error:
			lock.lock()
			found.append(message.strip_edges())
			lock.unlock()


var main: Node
var errors := Errors.new()
var path := ""
var thrusts := [30.0, 100.0, 300.0, 1000.0]
var rates := [60.0, 20.0]
var starts := ["far", "near"]
## A scene's To Mesh for each round (null: the map's own, for a map that has no choice)
var meshes := [null]
## The camera's turn on the drone (the rig's), and the rate curve and deadzone of the pitch and roll sticks
var rig := Basis.IDENTITY
var center_rate := 2.53
var max_rate := 9.3
var expo := 0.5
var deadzone := 0.1
var through := 0
var trials := 0


func _ready() -> void:
	main = get_parent()
	OS.add_logger(errors)
	for argument in Args.user():
		if argument.begins_with("--thrusts="):
			thrusts = Array(argument.trim_prefix("--thrusts=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--fps="):
			rates = Array(argument.trim_prefix("--fps=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--starts="):
			starts = Array(argument.trim_prefix("--starts=").split(","))
	run.call_deferred()


func wait_frames(count: int) -> void:
	for k in range(count):
		await get_tree().process_frame


## The map's file read for the rig's camera and the sticks' rates
func read_map() -> void:
	var data = JSON.parse_string(FileAccess.get_file_as_string(path))
	if typeof(data) != TYPE_DICTIONARY:
		return
	var c: Array = data.get("rig", {}).get("camera", [1.0, 0.0, 0.0, 0.0])
	rig = Basis(Quaternion(c[1], c[2], c[3], c[0]).normalized())
	var scene: Dictionary = data.get("scene", {}) if data.get("scene") is Dictionary else {}
	var r: Dictionary = scene.get("stick_rates", {})
	center_rate = float(r.get("pitch_center_sensitivity", center_rate))
	max_rate = float(r.get("pitch_max_rate", max_rate))
	expo = float(r.get("pitch_expo", expo))
	deadzone = float(scene.get("control_settings", {}).get("pitch_deadzone", 10.0)) / 100.0


func run() -> void:
	path = main.map_path
	read_map()
	if path.ends_with(".scene.json"):
		meshes = [false, true]
		for argument in Args.user():
			if argument == "--mesh=on":
				meshes = [true]
			elif argument == "--mesh=off":
				meshes = [false]
	for mesh in meshes:
		for start in starts:
			for fps in rates:
				for thrust in thrusts:
					await trial(mesh, start, fps, thrust)
	var problems := errors.found.duplicate()
	for problem in problems:
		print("APPROACH error: %s" % problem)
	var passed := through == 0 and problems.is_empty()
	print("APPROACH %s: %d of %d trials through, %d errors" % ["PASS" if passed else "FAIL", through, trials, problems.size()])
	get_tree().quit(0 if passed else 1)


## The way to what auto scale measures to (Godot's axes, world units): the HUD horizon's, from the camera shown
func target() -> Vector3:
	return main.map.horizon_down()


## The drone's own axes in Godot's (x, y, z): the camera's turn less its turn on the drone
func drone_axes() -> Array:
	var b: Basis = main.map.camera_basis()
	var back := rig.transposed()
	return [b * (back * Vector3.RIGHT), b * (back * Vector3.UP), b * (back * Vector3.BACK)]


## The stick (an effect, -1 to 1) that turns at rate (rad/s) by the rate curve, past the deadzone
func stick(rate: float) -> float:
	var want := absf(rate)
	var low := 0.0
	var high := 1.0
	for k in range(30):
		var x := (low + high) / 2.0
		var shaped := pow(x, expo) * (expo * pow(x, 5) + (1.0 - expo) * x)
		if center_rate * x + (max_rate - center_rate) * shaped < want:
			low = x
		else:
			high = x
	var x := (low + high) / 2.0
	if x < 1e-4:
		return 0.0
	return signf(rate) * minf(1.0, deadzone + (1.0 - deadzone) * x)


## The sticks that turn the thrust axis (its back, if sign is -1) onto the way to the target within a frame of dt, and
## the angle between them now (degrees); empty sticks with no target
func steer(sign: float, dt: float) -> Array:
	var t := target()
	if t == Vector3.ZERO:
		return [{}, 180.0]
	t = t.normalized()
	var axes := drone_axes()
	var a: Vector3 = axes[2] * sign
	var axis := a.cross(t)
	var angle := atan2(axis.length(), a.dot(t))
	if axis.length() == 0.0:
		return [{}, rad_to_deg(angle)]
	var turn := axis.normalized() * minf(angle, 0.15) / dt
	return [{"pitch": stick(turn.dot(axes[0])), "roll": stick(turn.dot(axes[1]))}, rad_to_deg(angle)]


## The thrust axis turned onto the way to the target, or its back if that's nearer (the maps fly in 3D mode), by the
## pitch and roll sticks, a frame at a time, until it's within AIMED with the sticks let go a few frames (the pose
## shown is between the last two steps: a turn's last step shows only in part); the sign of the thrust that flies
## toward it, and the angle left (degrees)
func aim() -> Array:
	var t := target()
	var sign := 1.0 if t == Vector3.ZERO or drone_axes()[2].dot(t) >= 0.0 else -1.0
	var angle := 180.0
	for round in range(8):
		for k in range(120):
			var steered: Array = steer(sign, 1.0 / 60.0)
			angle = steered[1]
			if angle < AIMED:
				break
			main.map.fly_controls(PackedFloat64Array(), steered[0], 1.0 / 60.0)
			await wait_frames(1)
		# The sticks let go a few frames (the brake has the drone still), and looked at again
		for k in range(4):
			main.map.fly_controls(PackedFloat64Array(), {}, 1.0 / 60.0)
			await wait_frames(1)
		angle = steer(sign, 1.0 / 60.0)[1]
		if angle < AIMED:
			break
	return [sign, angle]


func setting(prop: String, value: Variant) -> void:
	var problem: String = main.map.set_setting("control_settings", prop, JSON.stringify(value))
	if problem != "":
		print("APPROACH setting %s: %s" % [prop, problem])


func trial(mesh: Variant, start: String, fps: float, thrust: float) -> void:
	trials += 1
	main.load_map(path)
	main.camera.set_process(false)
	var map = main.map
	var name := "%s %s %s %d fps %d N" % [path.get_file(), "" if mesh == null else ("to mesh" if mesh else "to origin"), start, int(fps), int(thrust)]
	# Ready: the first ticks done (the point below found), an Earth's view settled
	var until := Time.get_ticks_msec() + 30000
	await wait_frames(3)
	while Time.get_ticks_msec() < until and (map.up() == Vector3.ZERO or (map.has_method("settled") and not map.settled())):
		await wait_frames(1)
	if map.has_method("selected_name"):
		map.select_center()
		if map.selected_name() == "":
			# (nothing in view: the export's selection, the map loaded again)
			main.load_map(path)
			main.camera.set_process(false)
			map = main.map
			await wait_frames(3)
	setting("auto_scale", true)
	setting("horizon", true)
	if mesh != null:
		setting("auto_scale_mesh", mesh)
		setting("horizon_mesh", mesh)
	else:
		setting("horizon_mesh", true)
	await wait_frames(2)
	var selected: String = map.selected_name() if map.has_method("selected_name") else ""
	if start == "near":
		# Grown by the scale control where it is until it's NEAR of its meters from what it measures to
		for k in range(600):
			var d := target().length()
			if d > 0.0 and d / map.drone_scale() <= NEAR:
				break
			map.fly_controls(PackedFloat64Array(), {"scale": 1.0}, 1.0 / 60.0)
			await wait_frames(1)
	var aimed: Array = await aim()
	var sign: float = aimed[0]
	var t0 := target()
	var k0: float = t0.length() / map.drone_scale()
	var start_scale: float = map.drone_scale()
	var least_scale := start_scale
	var least_k: float = k0
	var dt := 1.0 / fps
	var result := "held"
	var detail := ""
	var flown := 0.0
	var frames := 0
	# An origin is a point that stays put: passed by (a flight that wasn't quite straight at it, or turned off it as it
	# shrank) it's no nearer, in the drone's meters, than auto scale kept it; flown through, the step's straight line
	# passed it much nearer than that. A surface's nearest point turns round in a frame only as the drone goes through
	# it, within the frame's reach.
	var point: bool = mesh != null and not mesh
	var sphere := path.ends_with(".sphere.json")
	while flown < DIVE:
		var before_t := target()
		var before_scale: float = map.drone_scale()
		# Kept aimed at it: the sticks to turn the thrust axis onto it, with the thrust
		var keys: Dictionary = steer(sign, dt)[0]
		keys["thrust"] = sign * thrust
		map.fly_controls(PackedFloat64Array(), keys, dt)
		flown += dt
		frames += 1
		await wait_frames(1)
		var t := target()
		var scale: float = map.drone_scale()
		if t != Vector3.ZERO and scale > 0.0:
			least_k = minf(least_k, t.length() / scale)
		least_scale = minf(least_scale, scale)
		var speed: float = map.velocity().length()
		if "--trace" in Args.user():
			var z: Vector3 = drone_axes()[2] * sign
			print("  frame %d: %s drone m (%s units), scale %s, %.1f m/s, turned %.2f deg from the start, %.2f in the frame; thrust axis off it %.3f deg | %s" % [
				frames, num(t.length() / scale), num(t.length()), num(scale), speed, rad_to_deg(t.angle_to(t0)),
				rad_to_deg(t.angle_to(before_t)), rad_to_deg(z.angle_to(t)), map.trace()])
		var why := ""
		# (a surface's nearest point turned round in a frame it was out of the drone's reach is another point of it:
		# the drone slid round a curve, or what's drawn of a fractal changed under it)
		var reach := 1.5 * speed * maxf(before_scale, scale) * dt
		if sphere:
			# (a sphere's own height, under it negative: the drone slides round a small sphere's curve)
			if map.height() < 0.0:
				why = "under the sphere"
		elif t != Vector3.ZERO and before_t != Vector3.ZERO and t.dot(before_t) < 0.0 and (point or before_t.length() <= reach):
			if point:
				# The nearest the frame's straight line (the camera from the point: -before_t to -t) came to it
				var a := -before_t
				var b := -t
				var along := clampf(-a.dot(b - a) / maxf((b - a).length_squared(), 1e-300), 0.0, 1.0)
				var nearest := (a + (b - a) * along).length() / minf(before_scale, scale)
				if nearest < 0.1 * k0:
					why = "passed it %s drone m off" % num(nearest)
				else:
					result = "passed by"
					detail = "%s drone m off it at %.3f s: %s" % [num(nearest), flown, map.stats()]
					break
			else:
				why = "the way to it turned round"
		elif map.has_method("ground_distance") and map.ground_distance() < 0.0:
			why = "under the ground"
		if why != "":
			result = "THROUGH"
			detail = "%s at %.3f s (frame %d): before it %s drone m from it (%s units, scale %s), %.1f m/s (%s drone m a step); after %s units, scale %s" % [
				why, flown, frames, num(before_t.length() / before_scale), num(before_t.length()), num(before_scale), speed,
				num(speed * 0.01), num(t.length()), num(scale)]
			break
		# Lost: the nearest point swung off the thrust axis faster than the sticks turn it (a fractal's, as finer levels
		# are drawn nearer): no longer a flight straight at it, which ends the trial
		var off := rad_to_deg((drone_axes()[2] * sign).angle_to(t)) if t != Vector3.ZERO else 0.0
		if not point and not sphere and off > LOST:
			result = "lost it"
			detail = "the way to it %.1f deg off the thrust at %.3f s: %s" % [off, flown, map.stats()]
			break
	if result == "THROUGH":
		through += 1
	# --shots=<folder>: the view a second after the dive, the drone at rest (what's drawn after a dive that fast)
	for argument in Args.user():
		if argument.begins_with("--shots="):
			for k in range(60):
				map.fly_controls(PackedFloat64Array(), {}, 1.0 / 60.0)
				await wait_frames(1)
			main.camera.global_transform.basis = map.camera_basis()
			main.hud.visible = false
			await RenderingServer.frame_post_draw
			await RenderingServer.frame_post_draw
			get_viewport().get_texture().get_image().save_png(argument.trim_prefix("--shots=").path_join(name.replace(" ", "_").replace(".", "_") + ".png"))
			main.hud.visible = true
	print("APPROACH %s: %s [%s] aimed %.3f deg, from %s drone m; least %s drone m, shrunk %sx; %s" % [
		name, result, selected, aimed[1], num(k0), num(least_k), num(start_scale / maxf(least_scale, 1e-300)),
		detail if detail != "" else map.stats()])


## A number to four figures
func num(x: float) -> String:
	if x == 0.0 or (absf(x) >= 1e-3 and absf(x) < 1e5):
		return "%.4f" % x
	var power := floori(log(absf(x)) / log(10.0))
	return "%.3fe%d" % [x / pow(10.0, power), power]
