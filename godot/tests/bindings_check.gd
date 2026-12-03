extends Node
## The bindings flown (main.gd --test=res://tests/bindings_check.gd, headless, with --profile=user://test_profile.json):
## a gamepad's (gamepad.gd fed a test's controls in place of a pad's: the throttle's switch by the bumpers and what the
## triggers add, the sticks, the D-pad, the click's and orbit's switches, the pad flying on while the panel's open, what
## flies by Fly With) and the Quest controllers' (bindings.gd by itself, a frame's controls into its effects). Prints
## BINDINGS PASS, or what's wrong and BINDINGS FAIL.

const Bindings := preload("res://bindings.gd")
const QUEST := ["left_x", "left_y", "right_x", "right_y", "left_grip", "right_grip", "left_trigger", "right_trigger",
	"a", "b", "x", "y", "left_stick", "right_stick"]

var main
var wrong := 0
var pad := {}


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func frames(n: int) -> void:
	for i in range(n):
		await get_tree().process_frame


func check(what: String, ok: bool, got) -> void:
	if not ok:
		wrong += 1
		print("BINDINGS WRONG: %s (got %s)" % [what, got])


## A control held a few frames, then let go
func tap(id: String) -> void:
	pad[id] = true
	main.gamepad.test_inputs = pad
	await frames(3)
	pad[id] = false
	main.gamepad.test_inputs = pad
	await frames(3)


func hold(id: String, value) -> void:
	pad[id] = value
	main.gamepad.test_inputs = pad
	await frames(3)


func near(a, b: float) -> bool:
	return a != null and absf(float(a) - b) < 0.005


func run() -> void:
	await frames(10)
	var was = main.ui.app("fly_with")
	for id in main.gamepad.CONTROLS:
		pad[id] = false if main.gamepad.BUTTONS.has(id) else 0.0
	main.ui.change("app", "fly_with", "gamepad")
	main.gamepad.test_inputs = pad
	await frames(3)
	var extra: Dictionary = main.camera.extra
	check("idle, a gamepad flies nothing", extra.is_empty() and not main.camera.joypad_flies, [extra, main.camera.joypad_flies])
	await tap("rb")
	check("a tap of RB: forward at a third", near(main.camera.extra.get("throttle"), 1.0 / 3.0), main.camera.extra)
	await hold("right_trigger", 1.0)
	check("a trigger: two thirds", near(main.camera.extra.get("throttle"), 2.0 / 3.0), main.camera.extra)
	await hold("left_trigger", 1.0)
	check("both triggers: all of it", near(main.camera.extra.get("throttle"), 1.0), main.camera.extra)
	await hold("left_trigger", 0.0)
	await hold("right_trigger", 0.0)
	await tap("lb")
	check("moving, a tap of LB: off", not main.camera.extra.has("throttle"), main.camera.extra)
	await tap("lb")
	check("then LB: back at a third", near(main.camera.extra.get("throttle"), -1.0 / 3.0), main.camera.extra)
	await tap("rb")
	check("moving back, a tap of RB: off", not main.camera.extra.has("throttle"), main.camera.extra)
	await hold("right_trigger", 1.0)
	check("a trigger with the throttle off: nothing", not main.camera.extra.has("throttle"), main.camera.extra)
	await hold("right_trigger", 0.0)
	await hold("left_y", 1.0)
	await hold("right_y", 1.0)
	check("left stick up: scale up", near(main.camera.extra.get("scale"), 1.0), main.camera.extra)
	check("right stick up: pitch, inverted", near(main.camera.extra.get("pitch"), -1.0), main.camera.extra)
	await hold("left_y", 0.0)
	await hold("right_y", 0.0)
	await hold("dpad_y", 1.0)
	check("D-pad up: lens clip", near(main.camera.extra.get("lens_clip"), 1.0), main.camera.extra)
	await hold("dpad_y", -1.0)
	check("D-pad down: lens clip the other way", near(main.camera.extra.get("lens_clip"), -1.0), main.camera.extra)
	await hold("dpad_y", 0.0)
	await tap("b")
	check("B: orbit on", near(main.camera.extra.get("orbit"), 1.0), main.camera.extra)
	await tap("b")
	check("B again: orbit off", not main.camera.extra.has("orbit"), main.camera.extra)
	await tap("a")
	check("A: the click on", main.gamepad.binds.clicked, main.gamepad.binds.clicked)
	await tap("a")
	check("A again: the click off", not main.gamepad.binds.clicked, main.gamepad.binds.clicked)
	check("the HUD's gimbals take the pad's sticks", main.camera.shown_sticks.size() == 4, main.camera.shown_sticks)
	# The panel open: the pad flies on, its switches too (the table shows them live)
	await tap("rb")
	main.ui.set_open(true)
	await frames(3)
	check("the panel open: the throttle stays on", near(main.camera.extra.get("throttle"), 1.0 / 3.0), main.camera.extra)
	await tap("b")
	check("the panel open: B turns orbit on, the table's state with it", near(main.camera.extra.get("orbit"), 1.0) and main.ui.pad_state.get("orbit", false), [main.camera.extra, main.ui.pad_state.get("orbit")])
	await tap("b")
	main.ui.set_open(false)
	await frames(3)
	# A radio flying: the pad's effects taken back, fly.gd reads the radio
	main.ui.change("app", "fly_with", "joypad")
	await frames(3)
	check("Fly With a radio: the pad flies nothing, fly.gd reads the radio's axes", main.camera.extra.is_empty() and main.camera.joypad_flies and main.camera.shown_sticks.is_empty(), [main.camera.extra, main.camera.joypad_flies])
	main.gamepad.test_inputs = {}
	# The Quest controllers' bindings, a frame's controls into effects
	var quest := Bindings.new(main, "quest_", QUEST)
	var controls := {}
	for id in QUEST:
		controls[id] = false if id.length() == 1 or id.ends_with("_stick") else 0.0
	controls["left_y"] = 1.0
	controls["right_y"] = 1.0
	controls["right_x"] = 0.5
	var out: Dictionary = quest.effects(controls, 0.5, func(_id: String) -> bool: return false)
	check("Quest: the throttle given, scale, pitch inverted", near(out.get("throttle"), 0.5) and near(out.get("scale"), 1.0) and near(out.get("pitch"), -1.0), out)
	# Half a stick past a 20% deadzone, 50% expo: 0.375 of the throw left, (0.375 + 0.375^3) / 2
	check("Quest: yaw through the deadzone and expo", near(out.get("yaw"), 0.5 * 0.375 + 0.5 * 0.375 ** 3), out)
	out = quest.effects(controls, 0.5, func(id: String) -> bool: return id.begins_with("right_"))
	check("Quest: the right stick taken (the panel's) flies nothing", not out.has("pitch") and not out.has("yaw") and out.has("scale"), out)
	controls["right_stick"] = true
	out = quest.effects(controls, 0.0, func(_id: String) -> bool: return false)
	check("Quest: the right stick's click turns orbit on", near(out.get("orbit"), 1.0), out)
	out = quest.effects(controls, 0.0, func(_id: String) -> bool: return false)
	check("Quest: held, orbit stays on", near(out.get("orbit"), 1.0), out)
	controls["right_stick"] = false
	quest.effects(controls, 0.0, func(_id: String) -> bool: return false)
	controls["right_stick"] = true
	out = quest.effects(controls, 0.0, func(_id: String) -> bool: return false)
	check("Quest: pressed again, orbit off", not out.has("orbit"), out)
	main.ui.change("app", "fly_with", was)
	print("BINDINGS PASS" if wrong == 0 else "BINDINGS FAIL (%d)" % wrong)
	get_tree().quit()
