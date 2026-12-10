extends Node
## What a dive costs the frame's CPU (main.gd --test=res://tests/dive_cost.gd with the autopilot's dive: --map=<map>
## --autopilot=30 --dive=0.5; --disable-vsync before the -- to see frames past 60 Hz): each frame's map tick
## (ErSurfaceMap.tick_cost(): its parts, the levels written and their triangles, the corners uploaded, the smooth
## chart's questions asked again), the frame's time, and the renderer's CPU and GPU time (with vsync off, a frame much
## longer than its tick and render is the GPU's). A line a second (that second's mean and worst tick, the worst's
## parts), then at the end the run's mean and worst over the frames after --skip=<s> (default 2: the first levels'
## builds and the shaders' compiles), and with --budget=<ms> "DIVE PASS" if no tick took longer, else "DIVE FAIL" and
## how many did. A headset's frame is 13.9 ms at 72 Hz and its cores several times slower than a desktop's: a tick of a
## few ms here is a dropped frame there.

const Args := preload("res://args.gd")

var main
var budget := INF
var skip := 2.0
var flown := 0.0
var finished := false
## The run's frames after skip: their count, sums and worsts (ms), the worst tick's parts and when
var frames := 0
var sums := {"frame": 0.0, "render": 0.0, "gpu": 0.0, "tick": 0.0}
var worst := {"frame": 0.0, "render": 0.0, "gpu": 0.0, "tick": 0.0}
var worst_cost := {}
var worst_at := 0.0
var over := 0
var written := 0
var triangles := 0
var retries := 0
## This second's
var second := {"ticks": 0, "sum": 0.0, "worst": 0.0, "cost": {}, "written": 0, "triangles": 0, "retries": 0, "waiting": 0}
var printed := 0.0
## The most corners left to upload after a tick (how far the uploads fell behind)
var most_waiting := 0

const PARTS := ["below", "decide", "finish", "surface", "world", "writes", "frames"]


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--budget="):
			budget = float(argument.trim_prefix("--budget="))
		elif argument.begins_with("--skip="):
			skip = float(argument.trim_prefix("--skip="))
	RenderingServer.viewport_set_measure_render_time(get_viewport().get_viewport_rid(), true)
	# The layout the levels are written in (laid out on the builds' threads) against Godot's own conversion
	if ClassDB.class_has_method("ErSurfaceMap", "check_mesh_data"):
		var differs: String = ClassDB.class_call_static("ErSurfaceMap", "check_mesh_data")
		print("DIVE mesh data: %s" % ("the same as Godot's conversion" if differs == "" else "DIFFERS: " + differs))


## A tick's parts in a few words: those of a tenth of a ms or more, the writes' own parts and the chart's retries
func parts(cost: Dictionary) -> String:
	var out := []
	for part in PARTS:
		if cost.get(part, 0.0) >= 0.1:
			out.append("%s %.2f" % [part, cost[part]])
	if cost.get("written", 0) > 0:
		out.append("%d written (%dk tris, %.2f)" % [cost["written"], cost["triangles"] / 1000, cost["write_set"]])
	if cost.get("uploaded", 0) > 0:
		out.append("%dk corners uploaded (%.2f: copy %.2f, renderer %.2f)" % [cost["uploaded"] / 1000, cost["upload"], cost["upload_copy"], cost["upload_take"]])
	if cost.get("retries", 0) > 0:
		out.append("%d retries (lock %.2f, give %.2f)" % [cost["retries"], cost["lock_wait"], cost["give"]])
	if cost.get("frames_instanced", 0.0) >= 0.1 or cost.get("frames_giant", 0.0) >= 0.1:
		out.append("frames' writes: instanced %.2f, giant %.2f" % [cost["frames_instanced"], cost["frames_giant"]])
	if cost.get("fly", 0.0) >= 0.1:
		out.append("fly %.2f" % cost["fly"])
	return ", ".join(out)


func _process(delta: float) -> void:
	var map = main.map
	if map == null or not map.has_method("tick_cost"):
		return
	flown += delta
	var cost: Dictionary = map.tick_cost()
	var tick: float = cost["total"]
	var rid := get_viewport().get_viewport_rid()
	var render := RenderingServer.viewport_get_measured_render_time_cpu(rid) + RenderingServer.get_frame_setup_time_cpu()
	var gpu := RenderingServer.viewport_get_measured_render_time_gpu(rid)
	second["ticks"] += 1
	second["sum"] += tick
	# (what the GPU was given: the most triangles and draw calls a frame this second, and the video memory in use)
	second["triangles_drawn"] = maxi(second.get("triangles_drawn", 0), RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME))
	second["draws"] = maxi(second.get("draws", 0), RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME))
	second["gpu_most"] = maxf(second.get("gpu_most", 0.0), gpu)
	second["frame_most"] = maxf(second.get("frame_most", 0.0), delta * 1000.0)
	# (a stall: the frame or its tick over 100 ms, said at once with what was drawn)
	if flown >= skip and (delta > 0.1 or tick > 100.0):
		print("DIVE SLOW wall %.3f at %.2f s: frame %.1f ms, tick %.2f ms (%s), drawn %dk triangles in %d draws, GPU %.1f ms, %d MB video memory, %d pipelines" % [Time.get_unix_time_from_system(), flown, delta * 1000.0, tick, parts(cost), RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME) / 1000, RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME), gpu, RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_VIDEO_MEM_USED) / 1048576, RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_PIPELINE_COMPILATIONS_DRAW)])
	second["written"] += cost["written"]
	second["triangles"] += cost["triangles"]
	second["retries"] += cost["retries"]
	second["uploaded"] = second.get("uploaded", 0) + cost.get("uploaded", 0)
	second["waiting"] = maxi(second["waiting"], cost.get("upload_waiting", 0))
	if tick > second["worst"]:
		second["worst"] = tick
		second["cost"] = cost
	if flown >= skip:
		frames += 1
		var now := {"frame": delta * 1000.0, "render": render, "gpu": gpu, "tick": tick}
		for key in now:
			sums[key] += now[key]
			worst[key] = maxf(worst[key], now[key])
		if tick >= worst_cost.get("total", -1.0):
			worst_cost = cost
			worst_at = flown
		if tick > budget:
			over += 1
		written += cost["written"]
		triangles += cost["triangles"]
		retries += cost["retries"]
		most_waiting = maxi(most_waiting, cost.get("upload_waiting", 0))
	if flown - printed >= 1.0:
		printed = flown
		var n: int = maxi(second["ticks"], 1)
		# (the renderer's pipelines compiled so far: one compiled while drawing is a stall of its own, of tenths of a
		# second on a Mac's Metal)
		var pipelines := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_PIPELINE_COMPILATIONS_DRAW)
		var memory := RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_VIDEO_MEM_USED)
		print("DIVE wall %.3f" % Time.get_unix_time_from_system())
		print("DIVE t %.0f: %d frames, tick mean %.2f most %.2f ms (%s), %d levels written (%dk tris), %d retries, at most %dk corners left to upload, %d pipelines compiled while drawing; drawn at most %dk triangles in %d draws a frame, GPU %.1f ms at most, %d MB video memory, worst frame %.1f ms, %dk corners uploaded" % [flown, second["ticks"], second["sum"] / n, second["worst"], parts(second["cost"]), second["written"], second["triangles"] / 1000, second["retries"], second["waiting"] / 1000, pipelines, second.get("triangles_drawn", 0) / 1000, second.get("draws", 0), second.get("gpu_most", 0.0), memory / 1048576, second.get("frame_most", 0.0), second.get("uploaded", 0) / 1000])
		second = {"ticks": 0, "sum": 0.0, "worst": 0.0, "cost": {}, "written": 0, "triangles": 0, "retries": 0, "waiting": 0}


func _exit_tree() -> void:
	if finished:
		return
	finished = true
	var n := maxi(frames, 1)
	var seconds := maxf(flown - skip, 1e-3)
	print("DIVE %s: %d frames after %.0f s (%.1f fps)" % [main.map_path, frames, skip, frames / seconds])
	for key in ["frame", "render", "gpu", "tick"]:
		# (the GPU's time where the renderer measures it: not Metal's)
		if key != "gpu" or worst[key] > 0.0:
			print("DIVE %s ms: mean %.2f, worst %.2f" % [key, sums[key] / n, worst[key]])
	print("DIVE worst tick at %.1f s: %.2f ms (%s)" % [worst_at, worst_cost.get("total", 0.0), parts(worst_cost)])
	print("DIVE written: %.1f levels a second, %.0fk triangles a second, at most %dk corners left to upload; %.1f chart retries a second" % [written / seconds, triangles / seconds / 1000.0, most_waiting / 1000, retries / seconds])
	if budget < INF:
		if over == 0:
			print("DIVE PASS: no tick over %.1f ms" % budget)
		else:
			print("DIVE FAIL: %d ticks over %.1f ms (worst %.2f)" % [over, budget, worst["tick"]])
