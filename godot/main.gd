extends Node3D
## The prototype's scene: the map (ErSurfaceMap: the Rust engine's floor), a camera flown about it (fly.gd), a sun,
## the scene's sky (sky.gdshader: its fog color, the sun's disc and glow), a readout (the map, the controller and its
## axes as Godot reads them, and the floor's stats), and the HUD's readouts, bottom right (the frame rate, then Altitude,
## Speed, Scale, Scale Speed: those the scene shows). F1 shows or hides all the text, remembered from run to run. The maps are those the add-on's tools/export_map.py wrote into
## maps/, and the scenes its tools/export_scene.py did (.scene.json: ErScene, a Blender scene of objects); N: the next
## one; --map=<path> starts with another.

@export var map_path := "res://maps/torus_strapwork.json"
var map
var camera: Camera3D
var environment: Environment
const SKY := Color(0.55, 0.62, 0.72)
var readout: Label
var readings: Label
## Whether the text is shown (F1), and where that's remembered
var text_shown := true
const SETTINGS := "user://settings.cfg"
var maps: Array[String] = []


func _ready() -> void:
	# Maximized, filling the screen as Blender does; a recording (--write-movie: the "movie" feature) keeps its size
	if not OS.has_feature("movie"):
		DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MAXIMIZED)
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--map="):
			map_path = argument.trim_prefix("--map=")
	environment = Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = SKY
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.5, 0.5, 0.55)
	var world := WorldEnvironment.new()
	world.environment = environment
	add_child(world)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-55.0, 35.0, 0.0)
	add_child(sun)
	for file in DirAccess.get_files_at("res://maps"):
		if file.ends_with(".json"):
			maps.append("res://maps/" + file)
	for device in Input.get_connected_joypads():
		print("controller %d: %s" % [device, Input.get_joy_name(device)])
	camera = Camera3D.new()
	camera.set_script(load("res://fly.gd"))
	add_child(camera)
	camera.make_current()
	load_map(map_path)
	var layer := CanvasLayer.new()
	readout = Label.new()
	readout.position = Vector2(12, 8)
	readout.add_theme_color_override("font_color", Color.WHITE)
	readout.add_theme_color_override("font_outline_color", Color.BLACK)
	readout.add_theme_constant_override("outline_size", 4)
	layer.add_child(readout)
	readings = Label.new()
	readings.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_RIGHT, Control.PRESET_MODE_KEEP_SIZE, 12)
	readings.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	readings.grow_vertical = Control.GROW_DIRECTION_BEGIN
	readings.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	readings.add_theme_color_override("font_color", Color.WHITE)
	readings.add_theme_color_override("font_outline_color", Color.BLACK)
	readings.add_theme_constant_override("outline_size", 4)
	layer.add_child(readings)
	add_child(layer)
	var settings := ConfigFile.new()
	if settings.load(SETTINGS) == OK:
		text_shown = settings.get_value("view", "text", true)
	show_text(text_shown)


## All the text shown or hidden (F1), and the choice remembered
func show_text(shown: bool) -> void:
	text_shown = shown
	readout.visible = shown
	readings.visible = shown
	var settings := ConfigFile.new()
	settings.load(SETTINGS)
	settings.set_value("view", "text", shown)
	settings.save(SETTINGS)


## The map at path flown from its start, in place of the one before
func load_map(path: String) -> void:
	if map != null:
		map.queue_free()
	map_path = path
	map = ClassDB.instantiate("ErScene" if path.ends_with(".scene.json") else "ErSurfaceMap")
	map.map_path = path
	add_child(map)
	# The scene's sky as Blender's Solid mode draws it (sky.gdshader), else its background or a plain one
	var sky: Dictionary = map.sky() if map.has_method("sky") else {}
	if sky.is_empty():
		environment.background_mode = Environment.BG_COLOR
		environment.background_color = map.background() if map.has_method("background") else SKY
	else:
		var material := ShaderMaterial.new()
		material.shader = load("res://sky.gdshader")
		var color: Color = sky["color"]
		material.set_shader_parameter("fog_color", Vector3(color.r, color.g, color.b))
		if sky.has("sun_direction"):
			var sun: Color = sky["sun_color"]
			material.set_shader_parameter("sun_direction", sky["sun_direction"])
			material.set_shader_parameter("sun_color", Vector3(sun.r, sun.g, sun.b))
			for name in ["whole", "starts", "brightness", "glow_strength", "glow_width"]:
				material.set_shader_parameter(name, sky[name])
		var whole_sky := Sky.new()
		whole_sky.sky_material = material
		environment.sky = whole_sky
		environment.background_mode = Environment.BG_SKY
	camera.map = map
	camera.aimed = false
	camera.basis = Basis()


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and event.keycode == KEY_F1:
		show_text(not text_shown)
	elif event is InputEventKey and event.pressed and event.keycode == KEY_N and not maps.is_empty():
		load_map(maps[(maps.find(map_path) + 1) % maps.size()])


func _process(_delta: float) -> void:
	# (Loading a big scene's glTF lets frames go by before _ready has made the map and the text)
	if map == null or readings == null:
		return
	if not text_shown:
		return
	var lines: String = map.readouts() if map.has_method("readouts") else ""
	readings.text = "FPS: %d" % Engine.get_frames_per_second() + ("\n" + lines if lines != "" else "")
	var pads := Input.get_connected_joypads()
	var line := "no controller"
	if not pads.is_empty():
		var axes := []
		for a in range(8):
			axes.append("%d:%+.2f" % [a, Input.get_joy_axis(pads[0], a)])
		line = "%s   %s" % [Input.get_joy_name(pads[0]), "  ".join(axes)]
		for stick in ["throttle", "yaw", "pitch", "roll"]:
			line += "\n%s on axis %d" % [stick, map.stick_axis(stick)] if stick == "throttle" else ", %s on %d" % [stick, map.stick_axis(stick)]
	readout.text = "%s   (N: next map, F1: hide the text)\n%s\n%s" % [map_path.get_file().trim_suffix(".json").trim_suffix(".scene"), line, map.stats()]
