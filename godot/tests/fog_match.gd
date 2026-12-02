extends Node
## The headset's fog against the screen's (main.gd --test=res://tests/fog_match.gd, in a window: headless Godot draws
## nothing; with --rendering-method mobile, the Quest's renderer). From where the map starts, its things (the pixels
## that aren't the sky) found and the sun put behind them, on their middle and beside it; the fog brought in
## (main.gd's fog_scale) so they're partly, then wholly in it. Each view drawn three ways: the sky alone (the map
## hidden), the screen's fog (fog.gdshader), the headset's (each material's own, fog.gdshaderinc's er_material_fog()). Where the screen's fog
## has left only the sky (within SKY_MATCH of it), the headset's should too: a pixel there more than SHOWS off the sky
## is a thing showing through the fog (a silhouette against the sun's glow, then gone at the clip end). Prints each
## view's count of those and how far off the worst is, saves the pictures (--out=<folder>: each view's sky, screen and
## headset, and the headset's with those pixels red), then PASS or FAIL and quits.

const Args := preload("res://args.gd")

## Wait this long for the map's builds before looking (s), and this many frames after each change before a picture
const SETTLE := 8.0
const FRAMES := 20
## Within this of the sky (8-bit, any channel): the sky; more than SHOWS off it: something showing
const SKY_MATCH := 1
const SHOWS := 3
## Pixels allowed showing through, a share of each picture (stray edge pixels)
const ALLOWED := 1e-4
## The views: the fog's distance times this, the sun turned this many degrees from the things' middle (about the view's
## up), or the map's own sun (NAN)
const VIEWS := [[1.0, NAN], [0.01, 0.0], [0.003, 0.0], [0.003, 6.0], [0.001, 0.0], [0.001, 3.0], [0.001, 15.0], [0.0003, 0.0]]

var main
var out := ""


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		await RenderingServer.frame_post_draw


func picture() -> Image:
	await frames(FRAMES)
	var image := get_viewport().get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	return image


## The three pictures: the sky alone, the screen's fog, the headset's
func pictures() -> Array:
	main.map.visible = false
	var alone := await picture()
	main.map.visible = true
	main.headset_fog_shown = false
	main.show_fog()
	var screen := await picture()
	main.headset_fog_shown = true
	main.show_fog()
	var headset := await picture()
	return [alone, screen, headset]


## The sun the way direction is, in the sky and in the fog (fog.gdshaderinc's global uniform)
func sun_toward(direction: Vector3) -> void:
	main.environment.sky.sky_material.set_shader_parameter("sun_direction", direction)
	RenderingServer.global_shader_parameter_set("er_sun_direction", direction)


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("FOG MATCH FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var sky: Dictionary = main.map.sky() if main.map.has_method("sky") else {}
	if not sky.has("fog_extinction") or not sky.has("sun_direction"):
		print("FOG MATCH FAIL: %s has no fog or no sun" % main.map_path)
		get_tree().quit(1)
		return
	var started := Time.get_ticks_msec()
	while Time.get_ticks_msec() - started < SETTLE * 1000.0:
		await get_tree().process_frame
	# Held where it is from here
	main.camera.set_process(false)
	main.hud.get_parent().visible = false
	main.ui.panel.visible = false
	# The things' middle: the mean of the pixels that aren't the sky, the way it is from the camera
	var first: Array = await pictures()
	var a: PackedByteArray = first[0].get_data()
	var s: PackedByteArray = first[1].get_data()
	var width: int = first[0].get_width()
	var sum := Vector2.ZERO
	var count := 0
	for i in range(0, a.size(), 3):
		if absi(s[i] - a[i]) + absi(s[i + 1] - a[i + 1]) + absi(s[i + 2] - a[i + 2]) > 6:
			sum += Vector2((i / 3) % width, (i / 3) / width)
			count += 1
	if count == 0:
		print("FOG MATCH FAIL: nothing of the map in view")
		get_tree().quit(1)
		return
	var scale := Vector2(get_viewport().get_visible_rect().size) / Vector2(first[0].get_size())
	var middle: Vector3 = main.camera.project_ray_normal(sum / count * scale)
	var up: Vector3 = main.camera.global_transform.basis.y
	print("the map's things: %d pixels, their middle %s" % [count, sum / count])
	var total := 0
	var worst := 0
	var allowed := int(ALLOWED * a.size() / 3)
	var failed := false
	for k in range(VIEWS.size()):
		var fog_scale: float = VIEWS[k][0]
		var turn: float = VIEWS[k][1]
		main.fog_scale = fog_scale
		sun_toward(sky["sun_direction"] if is_nan(turn) else middle.rotated(up, deg_to_rad(turn)))
		var three: Array = await pictures()
		var alone: Image = three[0]
		var screen: Image = three[1]
		var headset: Image = three[2]
		var marked := headset.duplicate()
		a = alone.get_data()
		s = screen.get_data()
		var h := headset.get_data()
		var hidden := 0
		var showing := 0
		var off := 0
		var mean := 0.0
		for i in range(0, a.size(), 3):
			var screen_off := 0
			var headset_off := 0
			for c in range(3):
				screen_off = maxi(screen_off, absi(s[i + c] - a[i + c]))
				headset_off = maxi(headset_off, absi(h[i + c] - a[i + c]))
				mean += absi(s[i + c] - h[i + c])
			if screen_off <= SKY_MATCH:
				hidden += 1
				if headset_off > SHOWS:
					showing += 1
					off = maxi(off, headset_off)
					marked.set_pixel((i / 3) % width, (i / 3) / width, Color.RED)
		mean /= a.size()
		var sun := "the map's sun" if is_nan(turn) else "the sun %+.0f deg from the things' middle" % turn
		print("view %d (fog x%s, %s): %d of the %d pixels the screen's fog leaves as the sky show in the headset's (worst %d off); screen vs headset %.2f a channel on average" % [k, fog_scale, sun, showing, hidden, off, mean])
		total += showing
		worst = maxi(worst, off)
		failed = failed or showing > allowed
		if out != "":
			DirAccess.make_dir_recursive_absolute(out)
			alone.save_png("%s/view%d_sky.png" % [out, k])
			screen.save_png("%s/view%d_screen.png" % [out, k])
			headset.save_png("%s/view%d_headset.png" % [out, k])
			marked.save_png("%s/view%d_showing.png" % [out, k])
	print("FOG MATCH %s: %d pixels showing through in %d views (allowed %d a view), worst %d off the sky" % ["FAIL" if failed else "PASS", total, VIEWS.size(), allowed, worst])
	get_tree().quit(1 if failed else 0)
