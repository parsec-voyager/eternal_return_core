extends Node
## A click selects the map wherever the map is seen (main.gd --map=<a surface map>
## --test=res://tests/click_what_you_see.gd --profile=<a test's own> [--shots=<folder>: the views that fail], in a
## window): the user couldn't select the monkey at all (6 December 2026), and the selection test clicked each map at one
## aim only. From the map's start, and from a quarter and a sixteenth of that distance, the view is turned five ways
## (ahead and 25 degrees to each side, up and down); in each, the floor is drawn alone, with the fog off, against the
## same view with nothing drawn, and a grid of rays from the camera is asked what a click would say (the map's
## points_at()). A ray through a pixel the floor is drawn at must meet the surface, one through the sky must not;
## pixels by the floor's edge aren't judged. Prints a line a view and CLICK PASS or FAIL.

const Args := preload("res://args.gd")
const GRID := Vector2i(17, 11)
## Two pixels differ when their channels are this far apart in all; a ray's pixel is judged if all those within EDGE
## pixels of it agree
const DIFFERS := 0.03
const EDGE := 6
## The share of the judged rays that may disagree (a hollow's far side just past the clip end, a seam between cells)
const WRONG := 0.01

var main: Node
var folder := ""
var failures := 0
var judged := 0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--shots="):
			folder = argument.trim_prefix("--shots=")
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		main.map.fly(Vector3.ZERO, 1.0 / 60.0)
		await get_tree().process_frame


func of_floor(node: Node) -> bool:
	return node is MeshInstance3D and node.material_override is ShaderMaterial and node.material_override.get_shader_parameter("push") != null


## The map's floor in the camera's layers or out of them; everything else it draws (the 3D frames: a click goes
## through them) out of them
func show(node: Node, floor: bool) -> void:
	for child in node.get_children():
		if child is VisualInstance3D:
			child.layers = 1 if floor and of_floor(child) else 0
		show(child, floor)


func picture() -> Image:
	await frames(2)
	await RenderingServer.frame_post_draw
	return get_viewport().get_texture().get_image()


## Whether the floor is drawn at a pixel (1), isn't (0), or the pixels round it disagree (-1)
func drawn(with: Image, nothing: Image, at: Vector2i) -> int:
	var found := -1
	for dy in [-EDGE, 0, EDGE]:
		for dx in [-EDGE, 0, EDGE]:
			var x := clampi(at.x + dx, 0, with.get_width() - 1)
			var y := clampi(at.y + dy, 0, with.get_height() - 1)
			var p := with.get_pixel(x, y)
			var q := nothing.get_pixel(x, y)
			var here := 1 if absf(p.r - q.r) + absf(p.g - q.g) + absf(p.b - q.b) > DIFFERS else 0
			if found >= 0 and here != found:
				return -1
			found = here
	return found


func view(label: String, basis: Basis) -> void:
	main.camera.global_transform.basis = basis
	show(main.map, true)
	var with: Image = await picture()
	show(main.map, false)
	var nothing: Image = await picture()
	var size := with.get_size()
	# (the picture's pixels to the viewport's own points: the window may be scaled)
	var rect: Vector2 = get_viewport().get_visible_rect().size
	var wrong := 0
	var looked := 0
	var first := ""
	for j in range(GRID.y):
		for i in range(GRID.x):
			var share := Vector2((i + 0.5) / GRID.x, (j + 0.5) / GRID.y)
			var there := drawn(with, nothing, Vector2i(share * Vector2(size)))
			if there < 0:
				continue
			looked += 1
			var met: bool = main.map.points_at(main.camera.project_ray_normal(share * rect))
			if met != (there == 1):
				wrong += 1
				if first == "":
					first = "at %.2f, %.2f of the view the floor is %s and a click %s" % [share.x, share.y, "drawn" if there == 1 else "not drawn", "selects" if met else "doesn't"]
	judged += looked
	var ok := wrong <= WRONG * looked
	failures += 0 if ok else 1
	print("CLICK %s %s: %d of %d rays disagree with the picture%s" % [label, "ok" if ok else "FAIL", wrong, looked, "" if first == "" else " (%s)" % first])
	if not ok and folder != "":
		with.save_png(folder.path_join("%s_%s.png" % [main.map_path.get_file().get_basename(), label.replace(" ", "_")]))


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	main.hud.visible = false
	main.ui.change("app", "fog", false)
	var map = main.map
	await frames(90)
	for near in [1.0, 0.25, 0.0625]:
		if near < 1.0:
			# (toward the nearest point of the surface, selected: auto scale shrinks the drone with it)
			for k in range(12):
				map.fly(-map.up() * (1.0 - pow(0.25, 1.0 / 12.0)) * map.height(), 1.0 / 60.0)
				await get_tree().process_frame
			await frames(60)
		var ahead: Basis = map.camera_basis()
		var turns := {"ahead": ahead, "left": ahead.rotated(ahead.y, deg_to_rad(25.0)), "right": ahead.rotated(ahead.y, deg_to_rad(-25.0)),
			"up": ahead.rotated(ahead.x, deg_to_rad(25.0)), "down": ahead.rotated(ahead.x, deg_to_rad(-25.0))}
		for name in turns:
			await view("%s from %.0f%% of the start" % [name, 100.0 * near], turns[name])
	print("CLICK %s: %d views off, %d rays judged" % ["PASS" if failures == 0 and judged > 500 else "FAIL", failures, judged])
	get_tree().quit()
