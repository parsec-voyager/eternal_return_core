extends Node
## The panel's Spectators switches worked as the panel works them (main.gd --test=res://tests/spectator_switch.gd
## --profile=<a test's own>, in a window): Follow a Pilot on (the spectator view up: the picture 1920 x 1080, the HUD
## as it was, the link listening), its view changed, off again (the window and the HUD as they were, the map loaded again
## and flown by this machine), then Send to Spectators on and off (the link a pilot's, then none). SWITCH PASS if
## each step left things so.

var main: Node
var failed := 0


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	failed += 0 if passed else 1
	print("SWITCH %s: %s" % ["ok" if passed else "NOT", text])


func wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func run() -> void:
	await wait(3.0)
	var window := get_window()
	var size_before := window.content_scale_size
	var hud_before: bool = main.hud.visible
	var map_before: Node = main.map
	main.ui.change("app", "spectator", true)
	await wait(1.5)
	check(main.spectating != null and main.link != null and not main.link.pilot, "Follow a Pilot on: the spectator view and its link up")
	check(window.content_scale_size == Vector2i(1920, 1080) and main.hud.visible == hud_before, "the picture 1920 x 1080, the HUD as it was")
	check(main.camera.spectator, "the camera flies nothing")
	main.ui.change("app", "spectator_view", "chase")
	await wait(0.5)
	check(main.spectating != null and main.spectating.view == "chase", "the view changed to chase")
	main.ui.change("app", "spectator_view", "drone")
	main.ui.change("app", "spectator", false)
	await wait(2.0)
	check(main.spectating == null and main.link == null, "Follow a Pilot off: the spectator view and the link gone")
	check(window.content_scale_size == size_before and main.hud.visible == hud_before, "the window and the HUD as they were")
	check(not main.camera.spectator and main.map != map_before and is_instance_valid(main.map), "the map loaded again, flown here")
	var height: float = main.map.height()
	await wait(1.0)
	check(height > 0.0 and main.camera.follow_problem == "", "the map flies (height %.3f)" % height)
	main.ui.change("app", "send_state", true)
	await wait(1.0)
	check(main.link != null and main.link.pilot and main.link.count > 0, "Send to Spectators on: a pilot's link, sending")
	main.ui.change("app", "send_state", false)
	await wait(0.5)
	check(main.link == null, "Send to Spectators off: no link")
	print("SWITCH PASS" if failed == 0 else "SWITCH FAIL")
	get_tree().quit()
