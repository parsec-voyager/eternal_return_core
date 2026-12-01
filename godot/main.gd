extends Node3D
## The prototype's scene: the map (ErSurfaceMap: the Rust engine's floor), a camera flown about it (fly.gd), a sun,
## a plain sky, and a readout (F1 hides it): the controller and its axes as Godot reads them, and the floor's stats.
## The map exported by the add-on's tools/export_map.py; another with --map=<path>.

@export var map_path := "res://maps/torus_strapwork.json"
var map
var readout: Label


func _ready() -> void:
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--map="):
			map_path = argument.trim_prefix("--map=")
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.55, 0.62, 0.72)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.5, 0.5, 0.55)
	var world := WorldEnvironment.new()
	world.environment = environment
	add_child(world)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-55.0, 35.0, 0.0)
	add_child(sun)
	map = ClassDB.instantiate("ErSurfaceMap")
	map.map_path = map_path
	add_child(map)
	for device in Input.get_connected_joypads():
		print("controller %d: %s" % [device, Input.get_joy_name(device)])
	var camera := Camera3D.new()
	camera.set_script(load("res://fly.gd"))
	camera.map = map
	add_child(camera)
	camera.make_current()
	var layer := CanvasLayer.new()
	readout = Label.new()
	readout.position = Vector2(12, 8)
	readout.add_theme_color_override("font_color", Color.WHITE)
	readout.add_theme_color_override("font_outline_color", Color.BLACK)
	readout.add_theme_constant_override("outline_size", 4)
	layer.add_child(readout)
	add_child(layer)


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and event.keycode == KEY_F1:
		readout.visible = not readout.visible


func _process(_delta: float) -> void:
	if not readout.visible:
		return
	var pads := Input.get_connected_joypads()
	var line := "no controller"
	if not pads.is_empty():
		var axes := []
		for a in range(8):
			axes.append("%d:%+.2f" % [a, Input.get_joy_axis(pads[0], a)])
		line = "%s   %s" % [Input.get_joy_name(pads[0]), "  ".join(axes)]
		for stick in ["throttle", "yaw", "pitch", "roll"]:
			line += "\n%s on axis %d" % [stick, map.stick_axis(stick)] if stick == "throttle" else ", %s on %d" % [stick, map.stick_axis(stick)]
	readout.text = "%s\n%s" % [line, map.stats()]
