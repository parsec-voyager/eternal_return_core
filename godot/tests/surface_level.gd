extends Node
## Is the map's own surface drawn at the level the drone is over (main.gd --map=<a surface map> --test=
## res://tests/surface_level.gd --profile=<a test's own> [--speed=<share of the height a frame, 0.05>] [--frames=<n>]
## [--glide=<share of the height a frame sideways, 0>], in a window): the drone selected and flown down toward the
## surface by a share of its height a frame (auto scale shrinking it), each frame the distance to the nearest point of
## the surface as it's drawn (nearest_drawn()) against the drone's height over the true one (height()): they agree to
## a share within what the drawn cells are off the chart's by. A frame off by more than OFF (a surface drawn at the
## wrong level: the user's knot, 9 December 2026) is printed with the map's stats. LEVEL DONE with how many. And whether
## the floor keeps up with the dive: each second, the finest level drawn against the finest the floor wants (the stats'
## "finest" and "wants fine a..b"; a level index, not the world's depth: a Darb-i Imam level is 2 phi^3 = 8.5 times
## finer, three of the world's), BEHIND or more short counted after the first START frames.

const Args := preload("res://args.gd")
const OFF := 0.25
const BEHIND := 2
const START := 300

var main: Node
var speed := 0.05
var glide := 0.0
var frames_total := 1600
var up := Vector3.UP


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--speed="):
			speed = float(argument.trim_prefix("--speed="))
		elif argument.begins_with("--frames="):
			frames_total = int(argument.trim_prefix("--frames="))
		elif argument.begins_with("--glide="):
			glide = float(argument.trim_prefix("--glide="))
	run.call_deferred()


func run() -> void:
	main.camera.set_process(false)
	main.gamepad.set_process(false)
	var map = main.map
	for i in range(60):
		map.fly_controls(PackedFloat64Array(), {}, 1.0 / 60.0)
		await get_tree().process_frame
	up = map.up()
	var ahead: Vector3 = up.cross(Vector3.RIGHT if absf(up.x) < 0.9 else Vector3.UP).normalized()
	var off := 0
	var worst := 1.0
	var counted := 0
	var last_off := -100
	var seconds := 0
	var behind := 0
	for f in range(1, frames_total + 1):
		map.fly(-up * speed * map.height() + ahead * glide * map.height(), 1.0 / 60.0)
		await get_tree().process_frame
		if f % 60 == 0:
			var stats := String(map.stats())
			print("LEVEL steady frame ", f, ": ", stats.substr(0, 700))
			var finest := RegEx.create_from_string("finest Some\\((\\d+)\\)").search(stats)
			var wants := RegEx.create_from_string("wants fine (\\d+)\\.\\.(\\d+)").search(stats)
			# A second the floor wants fine levels counts; with none drawn yet (finest None) it's behind, the worst case
			if f > START and wants != null:
				seconds += 1
				if finest == null or int(finest.get_string(1)) <= int(wants.get_string(2)) - BEHIND:
					behind += 1
		if f in [560, 640, 700] and "--shots" in Args.user():
			await RenderingServer.frame_post_draw
			main.hud.visible = false
			get_viewport().get_texture().get_image().save_png("/tmp/er_level_%d.png" % f)
		var drawn: float = map.nearest_drawn()
		var height: float = map.height()
		if drawn < 0.0 or height <= 0.0:
			continue
		counted += 1
		var ratio := drawn / height
		if absf(ratio - 1.0) > absf(worst - 1.0):
			worst = ratio
		if absf(ratio - 1.0) > OFF:
			off += 1
			if f - last_off > 20 or f % 10 == 0:
				print("LEVEL frame ", f, ": the surface drawn ", drawn, ", the drone's height ", height, " (x", snappedf(ratio, 0.001), "): ", String(map.stats()).substr(0, 120))
			last_off = f
	var built: PackedFloat64Array = map.surface_builds()
	print("LEVEL the surface was built %d times, %.0f ms in all, the longest %.0f ms" % [built[0], built[1], built[2]])
	print("LEVEL %d frames read, %d off by more than %d%%, the worst x%.3f" % [counted, off, int(OFF * 100.0), worst])
	print("LEVEL the floor keeping up: %d of %d seconds %d or more levels short of the finest it wants" % [behind, seconds, BEHIND])
	# (No second read at all is a fail, not a pass: the stats line's format changed, or the floor never wanted a level)
	print("LEVEL PASS" if off == 0 and counted > 100 and seconds > 0 and behind * 4 <= seconds else "LEVEL FAIL")
	print("XR LEVEL DONE")
	if Args.user().has("--quit-after") or main.xr == null:
		get_tree().quit()
