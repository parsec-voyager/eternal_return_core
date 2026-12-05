extends Node
## What a surface map draws from inside it (main.gd --map=<a surface map> --test=res://tests/inside_view.gd
## --shots=<folder> --profile=<a test's own> [--outside: the same views without going through], in a window): the
## user's standard test. The selection let go, the drone flown straight down through the surface, the map selected
## again from inside (Select Nearest), auto scale left to settle it; then pictures toward the horizon at a few
## pitches, the HUD hidden. Prints the map's stats at each step and INSIDE DONE.

const Args := preload("res://args.gd")
const PITCHES := [-60.0, 0.0, 60.0]
const DEPTHS := [0.5, 2.0]
const STEPS := 30

var main: Node
var folder := ""


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--shots="):
			folder = argument.trim_prefix("--shots=")
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		main.map.fly_controls(PackedFloat64Array(), {}, 1.0 / 60.0)
		await get_tree().process_frame


var up := Vector3.UP


func look(pitch: float) -> void:
	# (--fixed-up: the way out of the surface where the drone went in, whichever side of it the drone is now)
	if main.map.up() != Vector3.ZERO and not "--fixed-up" in Args.user():
		up = main.map.up()
	var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var way := ahead.rotated(ahead.cross(up).normalized(), deg_to_rad(pitch))
	main.camera.global_transform.basis = Basis.looking_at(way, up)


## What the map draws: a line a mesh child (its place among them, shown or not, its depth push, its box's size)
func nodes() -> void:
	var k := 0
	for child in main.map.get_children():
		if child is MeshInstance3D:
			var material = child.material_override
			var push = material.get_shader_parameter("push") if material is ShaderMaterial else null
			var color = material.get_shader_parameter("floor_color") if material is ShaderMaterial else null
			print("  mesh %d: %s push %s floor %s shown %s, at %s scale %s, box %s" % [k, "shown" if child.visible else "hidden", push, color,
				material.get_shader_parameter("shown") if material is ShaderMaterial else null, child.position, child.scale.x, child.mesh.get_aabb().size if child.mesh else null])
			k += 1


func shots(label: String) -> void:
	main.hud.visible = false
	if "--nodes" in Args.user():
		nodes()
	# --without=<n>: mesh child n left out of the pictures (the camera's layers: the map shows and hides its own)
	for argument in Args.user():
		if argument.begins_with("--without="):
			var k := 0
			for child in main.map.get_children():
				if child is MeshInstance3D:
					child.layers = 0 if k == int(argument.trim_prefix("--without=")) else 1
					k += 1
	for pitch in PITCHES:
		look(pitch)
		await frames(20)
		look(pitch)
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(folder.path_join("%s_%d.png" % [label, int(pitch) + 60]))
	main.hud.visible = true


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var map = main.map
	await frames(60)
	print("INSIDE start: %s" % map.stats())
	if not "--outside" in Args.user():
		main.ui.change("control_settings", "select_nearest", false)
		main.ui.change("control_settings", "auto_deselect", true)
		up = map.up()
		# Down by a tenth of its height a frame, selected (auto scale shrinking the drone with it), as one flies up to
		# a surface; then let go, through in one step, and on down inside by so many of the heights it had
		for k in range(STEPS):
			map.fly(-up * 0.1 * map.height(), 1.0 / 60.0)
			await get_tree().process_frame
		map.click_released()
		await frames(2)
		var size: float = map.height()
		print("INSIDE low, let go (%s), drone scale %s: %s" % [JSON.parse_string(map.flight_state()).get("selected"), map.drone_scale(), map.stats()])
		await shots("low")
		map.fly(-up * 1.5 * map.height(), 1.0 / 60.0)
		await frames(2)
		var under := 0.5
		for depth in DEPTHS:
			# (a loop makes the world's units bigger: the step told in the height now, the drone that much under)
			map.fly(-up * (depth - under) / under * map.height(), 1.0 / 60.0)
			under = depth
			await frames(30)
			print("INSIDE %s heights under, drone scale %s: %s" % [depth, map.drone_scale(), map.stats()])
			await shots("under%s" % depth)
		main.ui.change("control_settings", "select_nearest", true)
		await frames(240)
		print("INSIDE selected again (%s), height %s: %s" % [JSON.parse_string(map.flight_state()).get("selected"), map.height(), map.stats()])
	await shots("selected")
	print("INSIDE DONE")
	get_tree().quit()
