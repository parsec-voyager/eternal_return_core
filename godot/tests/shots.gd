extends Node
## Pictures of the view at times (main.gd --test=res://tests/shots.gd --out=<folder> --shots=<s>,<s>,...): shot_<s>.png
## each, whatever the map and the flight (--autopilot and the rest are the flight's own). --frozen holds the drone where
## the map starts it (a map with set_frozen()) and hides the text: the view its scene was saved with in Blender, for a
## picture beside Blender's of the same file.

const Args := preload("res://args.gd")

var out := ""
var shots: Array = []
var flown := 0.0


func _ready() -> void:
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--shots="):
			shots = Array(argument.trim_prefix("--shots=").split(",")).map(func(x): return float(x))
	if Args.user().has("--frozen"):
		var main := get_parent()
		if main.map.has_method("set_frozen"):
			main.map.set_frozen(true)
		main.show_text(false)


func _process(delta: float) -> void:
	flown += delta
	if not shots.is_empty() and flown >= shots[0] and out != "":
		var at: float = shots.pop_front()
		DirAccess.make_dir_recursive_absolute(out)
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png("%s/shot_%03d.png" % [out, int(at)])
		print("SHOT at %.1f s" % at)
