extends Node
## The headset HUD's pictures drawn on the desktop (main.gd --test=res://tests/xr_hud_pictures.gd, in a window; OUT=<folder>
## in the environment): xr.gd's screen layer (the ring, crosshairs, gimbals with test sticks, the text) and its horizon
## picture, saved as PNGs to look at without the headset (the layers themselves only exist in it).
func _ready() -> void:
	run.call_deferred()
func run() -> void:
	var main = get_parent()
	var until := Time.get_ticks_msec() + 5000
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame
	var xr = load("res://xr.gd").new()
	add_child(xr)
	# (No controllers here: its controls left alone)
	xr.set_process(false)
	xr.main = main
	xr.origin = XROrigin3D.new()
	add_child(xr.origin)
	xr.origin.global_transform = main.camera.global_transform
	xr.head = XRCamera3D.new()
	xr.origin.add_child(xr.head)
	xr.font = FontVariation.new()
	xr.font.base_font = ThemeDB.fallback_font
	xr.font.spacing_glyph = 3
	xr.horizon_layer = OpenXRCompositionLayerEquirect.new()
	xr.screen_layer = OpenXRCompositionLayerEquirect.new()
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
	var view: SubViewport = xr.viewport(Vector2i(roundi(2.0 * xr.SCREEN_SIDE * xr.SCREEN_PPD), roundi((xr.SCREEN_UP + xr.SCREEN_DOWN) * xr.SCREEN_PPD)))
	view.transparent_bg = false
	xr.screen_canvas = Control.new()
	xr.screen_canvas.size = Vector2(view.size)
	xr.screen_canvas.draw.connect(xr.draw_screen)
	view.add_child(xr.screen_canvas)
	xr.sticks = [0.3, -0.5, 0.8, -0.2]
	xr.draw_hud()
	for i in range(5):
		await RenderingServer.frame_post_draw
	view.get_texture().get_image().save_png(OS.get_environment("OUT") + "/screen_layer.png")
	xr.horizon_picture(main.hud.horizon_parts).save_png(OS.get_environment("OUT") + "/horizon_picture.png")
	print("HUD PICTURES saved; horizon visible ", xr.horizon_layer.visible, " velocity visible ", xr.velocity_layer.visible)
	get_tree().quit()
