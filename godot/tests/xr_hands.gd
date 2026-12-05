extends Node
## Either Quest controller working the panel (main.gd --test=res://tests/xr_hands.gd via user://launch_args, in the
## headset): the panel opened, a stand-in controller for each hand (no tracker: each stays where it's put) under the
## head, the right one aimed at the panel's right half and the left one at its left, their triggers pulled by the
## test (xr.gd's test_pull). The beam starts on the right hand; the left trigger pulled takes it over to the left
## hand, and that pull clicks nothing; let go and pulled again, it clicks; the right trigger takes it back. "XR SHOT
## hands_<side>" for the headset's picture of each, "XR HANDS PASS" or FAIL.

var main
var failures := 0


func _ready() -> void:
	main = get_parent()
	process_mode = Node.PROCESS_MODE_ALWAYS
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func check(what: String, ok: bool, got = null) -> void:
	print("XR HANDS %s: %s%s" % ["ok" if ok else "NOT", what, "" if ok else " (got %s)" % [got]])
	if not ok:
		failures += 1


func stand_in(xr, aside: float) -> XRController3D:
	var hand := XRController3D.new()
	hand.tracker = &"none"
	xr.origin.add_child(hand)
	var at: Vector3 = xr.head.transform.origin + xr.head.transform.basis * Vector3(aside, -0.35, -0.15)
	# (aimed a quarter of the panel's width to its own side of the panel's middle)
	var to: Vector3 = xr.panel_place.origin + xr.panel_place.basis.x * signf(aside) * 0.25 * xr.panel_layer.quad_size.x
	hand.transform = Transform3D(Basis.looking_at(to - at, Vector3.UP), at)
	return hand


func run() -> void:
	await wait(6.0)
	var xr = main.xr
	xr.set_panel(true)
	await wait(1.5)
	var real := [xr.left, xr.right]
	xr.test_pull = {"left": 0.0, "right": 0.0}
	xr.left = stand_in(xr, -0.15)
	xr.right = stand_in(xr, 0.15)
	var middle: float = xr.PANEL_SIZE.x / 2.0
	await wait(1.0)
	check("at first the right hand points: the dot on the panel's right half", xr.pointing == "right" and xr.cursor.visible and xr.pointed.x > middle, [xr.pointing, xr.pointed])
	print("XR SHOT hands_right")
	await wait(2.5)
	xr.test_pull["left"] = 1.0
	await wait(0.5)
	check("the left trigger pulled: the left hand points, the dot on the left half", xr.pointing == "left" and xr.cursor.visible and xr.pointed.x >= 0.0 and xr.pointed.x < middle, [xr.pointing, xr.pointed])
	check("and that pull clicks nothing", not xr.pressing, xr.pressing)
	print("XR SHOT hands_left")
	await wait(2.5)
	xr.test_pull["left"] = 0.0
	await wait(0.3)
	xr.test_pull["left"] = 1.0
	await wait(0.3)
	check("let go and pulled again: it clicks", xr.pressing, xr.pressing)
	xr.test_pull["left"] = 0.0
	await wait(0.3)
	check("let go: the click ends", not xr.pressing, xr.pressing)
	xr.test_pull["right"] = 1.0
	await wait(0.5)
	check("the right trigger: the right hand points again", xr.pointing == "right" and xr.pointed.x > middle and not xr.pressing, [xr.pointing, xr.pointed, xr.pressing])
	xr.test_pull = {}
	xr.left.queue_free()
	xr.right.queue_free()
	xr.left = real[0]
	xr.right = real[1]
	xr.set_panel(false)
	# (no quit: the lines printed as the app goes are lost to the log's follower, which ends the run at the verdict)
	await wait(1.0)
	print("XR HANDS %s" % ("PASS" if failures == 0 else "FAIL"))
