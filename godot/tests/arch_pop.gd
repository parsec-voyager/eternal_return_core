extends Node
## Things that vanish while still seen (main.gd --test=res://tests/arch_pop.gd, in a window): from the map's start, the
## drone shrunk a step at a time (STEP each), its builds given time, a picture each step; between one step's picture and
## the next, the pixels that were a thing and are the sky alone now are counted, with how far from the sky they were
## (more than SEEN: a thing seen, not fogged away, then gone). Prints each step (the drone's scale, the frames' levels,
## the vanished pixels), saves the pictures (--out=<folder>), then PASS or FAIL and quits.

const Args := preload("res://args.gd")
const SETTLE := 8.0
## Shrunk fast to FROM first, then a STEP at a time down to TO: fine steps, so the fog can't take a thing from SEEN off
## the sky to nothing between two pictures (a step of 7% at the clip end fades its light by at most a third)
const FROM := 0.02
const TO := 0.0005
const STEP := 0.93
const WAIT := 1.0
const SEEN := 6

var main
var out := ""


func _ready() -> void:
	main = get_parent()
	process_priority = -5
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func picture() -> Image:
	for i in range(3):
		await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	return image


func run() -> void:
	await wait(SETTLE)
	main.hud.get_parent().visible = false
	main.ui.panel.visible = false
	main.camera.extra = {"scale": -1.0}
	while main.map.drone_scale() > FROM:
		await get_tree().process_frame
	main.camera.extra = {}
	await wait(WAIT)
	main.map.visible = false
	var sky := await picture()
	main.map.visible = true
	var before := await picture()
	var worst := 0
	var k := 0
	while main.map.drone_scale() > TO:
		var from: float = main.map.drone_scale()
		main.camera.extra = {"scale": -0.3}
		while main.map.drone_scale() > from * STEP:
			await get_tree().process_frame
		main.camera.extra = {}
		await wait(WAIT)
		var now := await picture()
		var s := sky.get_data()
		var b := before.get_data()
		var n := now.get_data()
		var vanished := 0
		var most := 0
		for i in range(0, s.size(), 3):
			var was := maxi(absi(b[i] - s[i]), maxi(absi(b[i + 1] - s[i + 1]), absi(b[i + 2] - s[i + 2])))
			var is_now := maxi(absi(n[i] - s[i]), maxi(absi(n[i + 1] - s[i + 1]), absi(n[i + 2] - s[i + 2])))
			if was > SEEN and is_now <= 1:
				vanished += 1
				most = maxi(most, was)
		print("ARCH step %d: scale %s, %s; vanished %d pixels seen (most %d off the sky)" % [k, String.num_scientific(main.map.drone_scale()), main.map.stats().get_slice(", frames tick", 0).get_slice("tick", 0), vanished, most])
		worst = maxi(worst, vanished)
		if out != "":
			DirAccess.make_dir_recursive_absolute(out)
			now.save_png("%s/step%02d.png" % [out, k])
		before = now
		k += 1
	print("ARCH POP %s: most pixels vanished while seen in a step %d" % ["PASS" if worst < 200 else "FAIL", worst])
	get_tree().quit()
