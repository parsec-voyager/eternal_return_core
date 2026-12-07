extends Node
## The floor far off in the headset, for its levels' depth pushes (main.gd --map=<a surface map>
## --test=res://tests/xr_far_floor.gd [--share=<the map's set_push_share(): 1 the map's own step>] --profile=<a
## test's own>, via tools/quest_test.sh): the levels are pushed apart by a tenth of the map's step (lib.rs
## PUSH_SHARE), and a headset's depth buffer tells that apart to some 600 drone meters only: further off, two levels'
## lines that cross, or a line and the surface under it, may come out in each other's place. fly.gd's autopilot dives
## as tests/xr_loops.gd's does; at AT seconds it holds still a moment for the headset's picture ("XR SHOT far_<n>"),
## the same moments whatever the share, to set two runs' pictures side by side. Then XR FAR DONE.

const Args := preload("res://args.gd")
const AT := [4.0, 10.0, 16.0, 22.0, 28.0]
const HOLD := 2.5

var main
var started := 0.0
var flown := 0.0
var held := 0.0
var shots := 0
var going := false


func _ready() -> void:
	main = get_parent()
	process_priority = 1001
	begin.call_deferred()


func begin() -> void:
	for i in range(120):
		await get_tree().process_frame
	for argument in Args.user():
		if argument.begins_with("--share=") and main.map.has_method("set_push_share"):
			main.map.set_push_share(float(argument.trim_prefix("--share=")))
	print("XR FAR begins")
	going = true


func _process(delta: float) -> void:
	if not going:
		return
	main.camera.drone = false
	main.camera.autopilot = 1e6
	if shots < AT.size() and flown >= AT[shots]:
		# Still for the picture: asked for a little way into the hold, so the builds have landed
		main.camera.dive = 0.0
		main.camera.speed = 0.0
		held += delta
		if held >= 1.0 and not asked:
			asked = true
			print("XR SHOT far_%d" % shots)
			print("XR FAR %d: %s" % [shots, String(main.map.stats()).substr(0, 60)])
		if held >= HOLD:
			held = 0.0
			asked = false
			shots += 1
			main.camera.speed = saved_speed
		return
	main.camera.dive = 0.3
	flown += delta
	if shots >= AT.size():
		print("XR FAR DONE")
		set_process(false)


var asked := false
var saved_speed := 1.0
