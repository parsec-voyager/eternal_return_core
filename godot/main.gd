extends Node3D
## The prototype's scene: the map (ErSurfaceMap: the Rust engine's floor), a camera flown about it (fly.gd), a sun
## and a plain sky. The map exported by the add-on's tools/export_map.py; another with --map=<path>.

@export var map_path := "res://maps/torus_strapwork.json"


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
	var map = ClassDB.instantiate("ErSurfaceMap")
	map.map_path = map_path
	add_child(map)
	var camera := Camera3D.new()
	camera.set_script(load("res://fly.gd"))
	camera.map = map
	add_child(camera)
	camera.make_current()
