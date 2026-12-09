extends Node
## The frames' beams follow the floor (main.gd --map=<a sphere map with frames> --test=res://tests/frames_bend.gd
## --profile=<a test's own>, in a window; OUT=<folder> in the environment for a picture): a dive on the autopilot, and
## every STEP frames, for each level shown, how far a beam's middle stands over the floor less its ends' mean, over
## its length (map.frames_bend(): straight, and bent as the shader bends it). Straight, where the floor bows between
## the posts, a coarse beam's middle stood off it by some 8% of its length on the smooth knot (the user's, 8 December
## 2026: "one of the frames is hovering above the floor"; "bend with the floor"). On a sphere the floor's height is
## exact: every level whose straight beams stand off it by more than FLOOR of their length must stand at most BENT of
## that, bent. (On a surface map the floor as drawn is the measure, coarser than a coarse level's beams a few heights
## off: its numbers show, but aren't held to.) Prints each step and BEND PASS or FAIL.

const STEPS := 10
const STEP := 150
const BENT := 0.4
const FLOOR := 0.002
## Beams this many drone heights from the camera at most are measured
const REACH := 6.0

var main: Node
var failures := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


func run() -> void:
	main.gamepad.set_process(false)
	await frames(300)
	# (long enough for every step: the autopilot ends the run)
	main.camera.autopilot = 200.0
	main.camera.dive = 0.25
	var straightest := 0.0
	var measured := 0
	for k in range(STEPS):
		await frames(STEP)
		# (near the drone, where the floor is drawn as finely as the beams: further it's coarser than they are)
		var g: PackedFloat64Array = main.map.frames_bend(REACH)
		var line := ""
		var worst := 0.0
		for i in range(0, g.size(), 4):
			line += " L%d %d beams: %.4f straight, %.4f bent;" % [int(g[i]), int(g[i + 1]), g[i + 2], g[i + 3]]
			if g[i + 2] > FLOOR:
				worst = maxf(worst, g[i + 3] / g[i + 2])
			straightest = maxf(straightest, g[i + 2])
			measured += int(g[i + 1])
		print("BEND step %d:%s" % [k, line])
		if worst > BENT and main.map.get_class() == "ErSphere":
			failures += 1
			print("BEND WRONG: a level's beams bent still %.2f as far off the floor as straight" % worst)
		if k == 3 and OS.get_environment("OUT") != "":
			await RenderingServer.frame_post_draw
			get_viewport().get_texture().get_image().save_png(OS.get_environment("OUT") + "/bend.png")
	print("BEND straight, the worst: %.4f of a beam's length; %d beams measured" % [straightest, measured])
	print("BEND %s: %d wrong" % ["PASS" if failures == 0 and measured > 0 else "FAIL", failures])
	get_tree().quit()
