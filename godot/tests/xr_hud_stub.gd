extends Node
## The headset's screen HUD drawn on the desktop from a made-up flight (main.gd --test=res://tests/xr_hud_stub.gd, in a
## window; OUT=<folder> in the environment): every thing it can show at once (the ring, crosshairs, gimbals with their
## values and deadzones, the readouts, the top left's text, a map's credit line), with the sticks at --sticks (four
## numbers, default 0.3,-0.5,0.8,-0.2), saved as <OUT>/screen_whole.png (to look at, and to hold against another
## version's). And when it's drawn: once, not again while nothing changes, at once when a stick moves, and for a
## changed text alone only after xr.gd's TEXT_EVERY.


class StubMap extends Node:
	func hud() -> Dictionary:
		return {"ring": true, "crosshairs": true, "gimbals": true, "gimbal_values": true, "deadzones": true, "velocity": false}
	func horizon_down() -> Vector3:
		return Vector3.DOWN
	func velocity() -> Vector3:
		return Vector3.ZERO
	var told := "Altitude: 12.3 m"
	func readouts() -> String:
		return told + "\nSpeed: 4.56 m/s\nScale: 1.00\nScale Speed: 1.00x/s"
	func attribution() -> String:
		return "Map data: a credit line long enough to cross the middle of the view, as the Earth's is"


class StubHud extends Node:
	var pivot_shown := true
	var horizon_parts := {"line": true, "dots": true, "rings": true}
	var readouts_shown := true
	var show_fps := false


class StubMain extends Node:
	var map: Node
	var camera: Node3D
	var hud: Node
	var readout: Label
	var ui: Node
	var render_scale := 1.0
	var text_shown := true


func _ready() -> void:
	run.call_deferred()


func run() -> void:
	var real = get_parent()
	for i in range(60):
		await get_tree().process_frame
	var main := StubMain.new()
	main.map = StubMap.new()
	main.camera = real.camera
	main.hud = StubHud.new()
	main.readout = Label.new()
	main.readout.text = "torus_strapwork\nA text at the top left, two lines of it"
	main.ui = real.ui
	var xr = load("res://xr.gd").new()
	add_child(xr)
	xr.set_process(false)
	xr.main = main
	xr.origin = XROrigin3D.new()
	add_child(xr.origin)
	xr.head = XRCamera3D.new()
	xr.origin.add_child(xr.head)
	xr.font = FontVariation.new()
	xr.font.base_font = ThemeDB.fallback_font
	xr.font.spacing_glyph = int(round(xr.LETTER_SPACING * xr.FONT_PX))
	xr.horizon_layer = OpenXRCompositionLayerEquirect.new()
	xr.screen_layer = OpenXRCompositionLayerEquirect.new()
	xr.horizon_layer.layer_viewport = xr.viewport(Vector2i(8, 8))
	xr.horizon_drawn = main.hud.horizon_parts.duplicate()
	xr.velocity_layer = OpenXRCompositionLayerQuad.new()
	# (the marks' own layers: the crosshairs', orbit's pivot's, the horizon's two dots')
	for layer in ["cross_layer", "pivot_layer"]:
		var made := OpenXRCompositionLayerQuad.new()
		made.layer_viewport = xr.viewport(Vector2i(8, 8))
		xr.set(layer, made)
	for k in range(2):
		var dot := OpenXRCompositionLayerQuad.new()
		dot.layer_viewport = xr.viewport(Vector2i(8, 8))
		xr.dot_layers.append(dot)
	xr.sticks = [0.3, -0.5, 0.8, -0.2]
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--sticks="):
			xr.sticks = Array(argument.trim_prefix("--sticks=").split(",")).map(func(x): return float(x))
	var out := OS.get_environment("OUT")
	var size := Vector2i(roundi(2.0 * xr.SCREEN_SIDE * xr.SCREEN_PPD), roundi((xr.SCREEN_UP + xr.SCREEN_DOWN) * xr.SCREEN_PPD))
	var whole := Image.create(size.x, size.y, false, Image.FORMAT_RGBA8)
	whole.fill(Color.BLACK)
	var view: SubViewport = xr.viewport(size)
	xr.screen_canvas = Control.new()
	xr.screen_canvas.size = Vector2(size)
	xr.screen_canvas.draw.connect(xr.draw_screen)
	view.add_child(xr.screen_canvas)
	var draws := [0]
	xr.screen_canvas.draw.connect(func() -> void: draws[0] += 1)
	xr.draw_hud()
	for i in range(5):
		await RenderingServer.frame_post_draw
	# A second frame of the same: nothing is drawn again. A stick moved: drawn at once. The text alone changed: not
	# till TEXT_EVERY has passed.
	var first: int = draws[0]
	xr.draw_hud()
	await RenderingServer.frame_post_draw
	var same: int = draws[0] - first
	xr.sticks[0] += 0.1
	xr.draw_hud()
	await RenderingServer.frame_post_draw
	var moved: int = draws[0] - first - same
	main.map.told = "Altitude: 12.4 m"
	xr.draw_hud()
	await RenderingServer.frame_post_draw
	var soon: int = draws[0] - first - same - moved
	await get_tree().create_timer(2.0 * xr.TEXT_EVERY).timeout
	xr.draw_hud()
	await RenderingServer.frame_post_draw
	var later: int = draws[0] - first - same - moved - soon
	print("HUD PICTURE drawn: first %d, the same again %d, a stick moved %d, the text changed %d at once and %d after a wait: %s" % [
		first, same, moved, soon, later, "PASS" if [first, same, moved, soon, later] == [1, 0, 1, 0, 1] else "FAIL"])
	xr.sticks[0] -= 0.1
	main.map.told = "Altitude: 12.3 m"
	xr.screen_drawn = [null, null]
	xr.draw_hud()
	for i in range(5):
		await RenderingServer.frame_post_draw
	var picture: Image = view.get_texture().get_image()
	picture.convert(Image.FORMAT_RGBA8)
	whole.blend_rect(picture, Rect2i(Vector2i.ZERO, size), Vector2i.ZERO)
	whole.save_png(out.path_join("screen_whole.png"))
	print("HUD PICTURE DONE")
	get_tree().quit()
