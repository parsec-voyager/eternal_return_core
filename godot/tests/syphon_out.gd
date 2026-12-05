extends Node
## Syphon out (main.gd --test=res://tests/syphon_out.gd): the window's picture drawn at 1920x1080 whatever the window's
## size (its content scale in viewport mode, as the spectator view will draw) and published as a Syphon server
## (ErSyphon, --syphon=<name>, default "Eternal Return") for other apps to read: target/syphon/syphon_check receive
## <name> <png> lists and receives it. --no-syphon draws the same without publishing: the cost's baseline, with
## tests/dive_cost.gd beside it (--test= twice). Prints what Godot hands out for the viewport (ErSyphon.probe()), then
## a line a second: frames published, the publishing's CPU and GPU ms a frame, whether a client is there.
## --shot=<s>: the viewport's own picture then, as Godot has it (<out>/godot_<s>.png, to set beside what a client
## received); --seconds=<s>: quits then (a run without the autopilot). --own-output: main.gd's output besides the
## hidden window let go once the server has started, so only the server's own keeps Godot drawing (ErSyphon registers
## one, for a window that's hidden or under a VJ app). --toggle=<s>: publishing switched on and off every so many seconds
## of the same flight, and the mean frame time of each half compared at the end (the machine's other load and the
## flight's own changes fall on both halves alike: separate runs on this Mac differed by more than publishing costs).

const Args := preload("res://args.gd")

var syphon = null
var server_name := "Eternal Return"
var toggle := 0.0
var publishing := false
## --toggle's halves: frames and their summed times (ms), publishing and not; frames after a switch left out
var halves := {true: [0, 0.0], false: [0, 0.0]}
var settle := 0
var out := ""
var shot := -1.0
var seconds := 0.0
var flown := 0.0
var printed := 0.0


func _ready() -> void:
	var publish := true
	for argument in Args.user():
		if argument.begins_with("--syphon="):
			server_name = argument.trim_prefix("--syphon=")
		elif argument.begins_with("--toggle="):
			toggle = float(argument.trim_prefix("--toggle="))
		elif argument == "--no-syphon":
			publish = false
		elif argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--shot="):
			shot = float(argument.trim_prefix("--shot="))
		elif argument.begins_with("--seconds="):
			seconds = float(argument.trim_prefix("--seconds="))
	var window := get_tree().root
	window.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	window.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_IGNORE
	window.content_scale_size = Vector2i(1920, 1080)
	# (the render target made at that size by the next frame)
	await RenderingServer.frame_post_draw
	if not ClassDB.class_exists("ErSyphon"):
		print("SYPHON no ErSyphon class (the extension's dylib is older)")
		return
	print("SYPHON window %s, viewport %s" % [window.size, get_viewport().get_texture().get_size()])
	print("SYPHON probe: %s" % ClassDB.class_call_static("ErSyphon", "probe", get_viewport()))
	if publish:
		syphon = ClassDB.instantiate("ErSyphon")
		add_child(syphon)
		publishing = syphon.start(server_name, get_viewport())
		print("SYPHON server \"%s\": %s" % [server_name, "started" if publishing else "NOT started: " + syphon.stats()["failed"]])
	# (with --no-syphon too: then nothing keeps a hidden window drawing, the frames drawn a second say so)
	if Args.user().has("--own-output"):
		DisplayServer.unregister_additional_output(get_parent())
		print("SYPHON main.gd's output let go")


func _process(delta: float) -> void:
	flown += delta
	if toggle > 0.0 and syphon != null:
		var on := int(flown / toggle) % 2 == 0
		if on != publishing:
			if on:
				syphon.start(server_name, get_viewport())
			else:
				syphon.stop()
			publishing = on
			settle = 3
		elif settle > 0:
			settle -= 1
		elif flown >= 2.0:
			halves[on][0] += 1
			halves[on][1] += delta * 1000.0
	if shot >= 0.0 and flown >= shot and out != "":
		var at := shot
		shot = -1.0
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png("%s/godot_%d.png" % [out, int(at)])
		print("SYPHON godot's own picture at %.1f s saved" % at)
	if flown - printed >= 1.0:
		printed = flown
		var line := "SYPHON t %.0f: %d frames drawn" % [flown, Engine.get_frames_drawn()]
		if syphon != null:
			var stats: Dictionary = syphon.stats()
			line += ", %d published, cpu %.3f ms, gpu %.3f ms a frame, client %s%s" % [stats["frames"], stats["cpu_ms"], stats["gpu_ms"], stats.get("clients", false), "" if stats["failed"] == "" else ", FAILED: " + stats["failed"]]
		print(line)
	if seconds > 0.0 and flown >= seconds:
		get_tree().quit()


func _exit_tree() -> void:
	if toggle > 0.0 and syphon != null:
		var on: float = halves[true][1] / maxi(halves[true][0], 1)
		var off: float = halves[false][1] / maxi(halves[false][0], 1)
		print("SYPHON toggled every %.1f s: publishing %d frames, %.2f ms a frame (%.1f fps); not %d frames, %.2f ms (%.1f fps): publishing costs %.2f ms a frame" % [toggle, halves[true][0], on, 1000.0 / on, halves[false][0], off, 1000.0 / off, on - off])
	if syphon != null:
		var stats: Dictionary = syphon.stats()
		print("SYPHON published %d frames (%s): cpu %.3f ms, gpu %.3f ms a frame" % [stats["frames"], stats.get("texture", ""), stats["cpu_ms"], stats["gpu_ms"]])
		syphon.stop()
