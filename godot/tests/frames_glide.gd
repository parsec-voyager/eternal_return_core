extends Node
## The frames keep up in a sideways flight after a deep dive (main.gd --map=<a surface map with frames>
## --test=res://tests/frames_glide.gd --profile=<a test's own> [--levels=<n>, default 40: how deep] [--speed=<heights
## a second>, default 2] [--whole=<the panel's Whole Frame Levels>], in a window). The user, 7 December 2026: "frames
## now load pretty slowly when moving horizontally after a deep dive". The drone goes down LEVELS levels (half its
## height a step, auto scale settling it), then flies level along the surface GLIDE s at SPEED heights a second, the
## view 30 degrees under the horizon the way it flies. As it stops, the frames' share of the picture (the pixels
## they change: the view with them and without) is taken at once, and again REST s later, when every build has
## landed: the first must be KEPT of the second, and the levels round the drone must reach REACH of what Detail
## asks ([--detail=<percent>] [--most=<the panel's Most Pieces>]: the headset's are 70 and 24). Prints both, the
## builds' numbers, and GLIDE PASS or FAIL.

const Args := preload("res://args.gd")
const GLIDE := 8.0
const REST := 4.0
const KEPT := 0.7
## The share of their reach the levels round the drone must have left (the frames' budget, Most Pieces, cuts it:
## with a second level kept whole inside the budget it was 0.3, the frames standing 3 cells out for 10)
const REACH := 0.75
## The furthest (cells) the drone's foot may be from the point a whole level's pieces' levels of detail were chosen
## about: they're chosen again from half of what the lay-out allows the drone on ("margin", 3 cells: 1.5; a smooth
## map's, built on a worker and led along the flight, 6: 3), and chosen once, about where the drone was as the map
## loaded, the level's arches stood in their plainest solids wherever else the drone flew up to them (7 cells off
## after this flight, and on)
const LAID := 3.5
const DIFFERS := 0.06

var main: Node
var levels := 40
var speed := 2.0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--levels="):
			levels = int(argument.trim_prefix("--levels="))
		elif argument.begins_with("--speed="):
			speed = float(argument.trim_prefix("--speed="))
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		main.map.fly(Vector3.ZERO, 1.0 / 60.0)
		await get_tree().process_frame


func of_floor(node: Node) -> bool:
	return node is MeshInstance3D and node.material_override is ShaderMaterial and node.material_override.get_shader_parameter("push") != null


func hide_frames(node: Node, hidden: bool) -> void:
	for child in node.get_children():
		if child is VisualInstance3D and not of_floor(child):
			child.layers = 0 if hidden else 1
		hide_frames(child, hidden)


## How many of the picture's pixels (every other one each way) the frames change, the map held as it is meanwhile
func frames_share() -> int:
	main.map.set_process(false)
	await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var with: Image = get_viewport().get_texture().get_image()
	hide_frames(main.map, true)
	await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var without: Image = get_viewport().get_texture().get_image()
	hide_frames(main.map, false)
	main.map.set_process(true)
	var found := 0
	var size := with.get_size()
	for y in range(0, size.y, 2):
		for x in range(0, size.x, 2):
			var a := with.get_pixel(x, y)
			var b := without.get_pixel(x, y)
			if absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) > DIFFERS:
				found += 1
	return found


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	main.hud.visible = false
	# (Plainer Far Arches, as the headset has it: the pieces' levels of detail are what the last check is about)
	main.ui.change("app", "far_arches", true)
	for argument in Args.user():
		if argument.begins_with("--whole="):
			main.ui.change("app", "whole_levels", int(argument.trim_prefix("--whole=")))
		elif argument.begins_with("--detail="):
			main.ui.change("app", "detail", float(argument.trim_prefix("--detail=")))
		elif argument.begins_with("--most="):
			main.ui.change("app", "pieces_most", int(argument.trim_prefix("--most=")))
	var map = main.map
	await frames(60)
	for depth in range(levels):
		map.fly(-map.up() * 0.5 * map.height(), 1.0 / 60.0)
		await frames(12)
	await frames(90)
	var before: PackedFloat64Array = map.surface_builds() if map.has_method("surface_builds") else PackedFloat64Array([0, 0, 0, 0])
	var up: Vector3 = map.up()
	var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var began := Time.get_ticks_msec()
	var flown := 0
	while Time.get_ticks_msec() - began < GLIDE * 1000.0:
		up = map.up()
		ahead = (ahead - up * ahead.dot(up)).normalized()
		main.camera.global_transform.basis = Basis.looking_at(ahead.rotated(ahead.cross(up).normalized(), deg_to_rad(-30.0)), up)
		map.fly(ahead * speed * map.height() / 60.0, 1.0 / 60.0)
		await get_tree().process_frame
		flown += 1
	var at_once: int = await frames_share()
	var stats_then := String(map.stats())
	await frames(int(REST * 60.0))
	var settled: int = await frames_share()
	var after: PackedFloat64Array = map.surface_builds() if map.has_method("surface_builds") else before
	var builds := after[0] - before[0]
	var reach: float = JSON.parse_string(map.frames_drawn())["reach_share"]
	# (and a level kept whole, never built again, has its pieces' levels of detail chosen about where the drone is
	# now: the furthest its foot is from the point the last choice was about, in the level's cells)
	var laid := 0.0
	for level in JSON.parse_string(map.frames_drawn())["shown"]:
		if level["radius"] == null:
			laid = maxf(laid, float(level.get("laid_off", 0.0)))
	var ok := at_once >= KEPT * settled and settled > 0 and reach >= REACH and laid <= LAID
	print("GLIDE %s, %d levels down, %.1f heights a second for %.0f s (%d frames): the frames in %d pixels as it stops, %d settled (%.0f%%); the surface built %d times, %.0f ms each (%.0f ms of the supplier's), the longest %.0f ms" % [
		main.map_path.get_file().get_basename(), levels, speed, GLIDE, flown, at_once, settled, 100.0 * at_once / maxf(settled, 1.0),
		builds, (after[1] - before[1]) / maxf(builds, 1.0), (after[3] - before[3]) / maxf(builds, 1.0), after[2]])
	print("GLIDE as it stopped: %s" % stats_then.substr(0, 400))
	var drawn = JSON.parse_string(map.frames_drawn())
	var lines := []
	for level in drawn["shown"]:
		lines.append("L%d %d%s" % [level["level"], level["posts"] + level["beams"], " whole" if level["radius"] == null else " r%.0f" % level["radius"]])
	print("GLIDE frames: %d pieces, the budget's reach %.2f, a whole level's detail chosen about a point %.1f cells from the drone at most (%s)" % [drawn["pieces"], drawn["reach_share"], laid, ", ".join(lines)])
	print("GLIDE %s" % ("PASS" if ok else "FAIL"))
	get_tree().quit()
