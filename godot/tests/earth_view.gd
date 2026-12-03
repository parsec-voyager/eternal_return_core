extends Node
## The Earth's tiles on the screen (main.gd --map=res://maps/google_earth.earth.json --test=res://tests/earth_view.gd,
## with --autopilot=<s> and --sticks or --dive for a flight): each second the map's stats ("EARTH"), whether the view
## has settled (everything it wants loaded) and how far the ground is; --shots=<s>,<s>,... saves the view at those
## times into --out=<folder> (earth_<s>.png). A billed request each run (Google's root): run it sparingly.

const Args := preload("res://args.gd")

var main
var out := ""
var shots: Array = []
var flown := 0.0
var printed := -1.0
var settled_at := -1.0
var worst := 0.0
var frames := 0
## The most tiles standing in for ones not in yet (clipped to their holes) in any frame
var most_stand_ins := 0
## --place=<latitude>,<longitude>,<height m>,<heading>,<pitch>: the drone put there, looking that way, at the start
var place: Array = []


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--place="):
			place = Array(argument.trim_prefix("--place=").split(",")).map(func(x): return float(x))
		elif argument.begins_with("--shots="):
			shots = Array(argument.trim_prefix("--shots=").split(",")).map(func(x): return float(x))


func _process(delta: float) -> void:
	flown += delta
	frames += 1
	worst = maxf(worst, delta)
	var map = main.map
	if map == null or not map.has_method("settled"):
		return
	if place.size() == 5:
		map.look_from(place[0], place[1], place[2], place[3], place[4])
		place = []
	if settled_at < 0.0 and map.settled():
		settled_at = flown
		print("EARTH settled at %.1f s" % flown)
	var stand_ins := RegEx.create_from_string("\\((\\d+) standing in\\)").search(String(map.stats()))
	if stand_ins != null:
		most_stand_ins = maxi(most_stand_ins, int(stand_ins.get_string(1)))
	if flown - printed >= 1.0:
		printed = flown
		print("EARTH t %.1f s, %d fps (worst frame %.0f ms), ground %.1f m away, settled %s, most standing in %d: %s | %s" % [flown, Engine.get_frames_per_second(), worst * 1000.0, map.ground_distance(), map.settled(), most_stand_ins, map.stats(), map.attribution()])
		worst = 0.0
	if not shots.is_empty() and flown >= shots[0] and out != "":
		var at: float = shots.pop_front()
		DirAccess.make_dir_recursive_absolute(out)
		await RenderingServer.frame_post_draw
		var image := get_viewport().get_texture().get_image()
		image.save_png("%s/earth_%03d.png" % [out, int(at)])
		print("EARTH shot at %.1f s" % at)
