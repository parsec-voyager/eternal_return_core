extends Node
## The bindings flown (main.gd --test=res://tests/bindings_check.gd with --profile=user://test_profile.json, in a
## window: a headless run's window has no size, and the panel's things no places for the sticks to move between):
## a gamepad's (gamepad.gd fed a test's controls in place of a pad's: the throttle's switch by the bumpers and what the
## triggers add, the sticks, the D-pad, the click's and orbit's switches, the panel opened by the pad's button and worked by it (the pad at rest meanwhile), a
## radio's stick command and its sticks in the panel, what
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
	check("a tap of RB: forward at a third of the full thrust", near(main.camera.extra.get("thrust"), 100.0 / 3.0), main.camera.extra)
	await hold("right_trigger", 1.0)
	check("a trigger: two thirds", near(main.camera.extra.get("thrust"), 200.0 / 3.0), main.camera.extra)
	await hold("left_trigger", 1.0)
	check("both triggers: all of it", near(main.camera.extra.get("thrust"), 100.0), main.camera.extra)
	await hold("left_trigger", 0.0)
	await hold("right_trigger", 0.0)
	await tap("lb")
	check("moving, a tap of LB: off", not main.camera.extra.has("thrust"), main.camera.extra)
	await tap("lb")
	check("then LB: back at a third", near(main.camera.extra.get("thrust"), -100.0 / 3.0), main.camera.extra)
	await tap("rb")
	check("moving back, a tap of RB: off", not main.camera.extra.has("thrust"), main.camera.extra)
	await hold("right_trigger", 1.0)
	check("a trigger with the throttle off: nothing", not main.camera.extra.has("thrust"), main.camera.extra)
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
	# The panel: the pad's Panel button (Menu / Start) opens it, and while it's open the pad works it and the flight goes
	# on as the pad's controls were
	await tap("rb")
	await tap("menu")
	check("Menu opens the panel", main.ui.is_open, main.ui.is_open)
	check("the panel open: the flight goes on as the pad had it (its throttle on at a third)", near(main.camera.extra.get("thrust"), 100.0 / 3.0), main.camera.extra)
	var view: Viewport = main.ui.get_viewport()
	var first: Control = view.gui_get_focus_owner()
	check("the panel open: a setting has the focus", first != null, first)
	await hold("dpad_y", -1.0)
	await hold("dpad_y", 0.0)
	var second: Control = view.gui_get_focus_owner()
	check("D-pad down: the next setting", second != null and second != first, [first, second])
	var tab: int = main.ui.current_tab()
	await tap("rb")
	check("RB: the next tab", main.ui.current_tab() == tab + 1, main.ui.current_tab())
	await tap("lb")
	check("LB: the tab before", main.ui.current_tab() == tab, main.ui.current_tab())
	await tap("lb")
	await tap("b")
	check("B shuts the panel", not main.ui.is_open, main.ui.is_open)
	check("and isn't a press of orbit the frame after", not main.camera.extra.has("orbit"), main.camera.extra)
	check("the throttle is on as it was", near(main.camera.extra.get("thrust"), 100.0 / 3.0), main.camera.extra)
	await tap("rb")
	# A radio flying: the pad's effects taken back, fly.gd reads the radio
	main.ui.change("app", "fly_with", "joypad")
	await frames(3)
	check("Fly With a radio: the pad flies nothing, fly.gd reads the radio's axes", main.camera.extra.is_empty() and main.camera.joypad_flies and main.camera.shown_sticks.is_empty(), [main.camera.extra, main.camera.joypad_flies])
	main.gamepad.test_inputs = {}
	# A radio's stick command: both sticks down and inward ([right x, right y, left y, left x]) held opens the panel,
	# its sticks then work it and fly nothing; the command again shuts it
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await get_tree().create_timer(0.3).timeout
	check("a radio's stick command held a moment: nothing yet", not main.ui.is_open, main.ui.is_open)
	await get_tree().create_timer(0.7).timeout
	check("held: the panel opens", main.ui.is_open, main.ui.is_open)
	check("the panel open: the radio's sticks are the panel's", main.camera.radio_rests, main.camera.radio_rests)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	var radio_view: Viewport = main.ui.get_viewport()
	var before: Control = radio_view.gui_get_focus_owner()
	# (the sticks' rests are taken a moment after the panel opens: all four spring back here)
	await get_tree().create_timer(0.4).timeout
	before = radio_view.gui_get_focus_owner()
	# Either stick, from a tenth of its travel: the right one a third of the way down, then the left one
	main.gamepad.test_sticks = [0.0, -0.3, 0.0, 0.0]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	var second_setting: Control = radio_view.gui_get_focus_owner()
	check("the right stick a third down: the next thing down", second_setting != before and second_setting != null, [before, second_setting])
	main.gamepad.test_sticks = [0.0, 0.0, -0.3, 0.0]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	check("the left stick a third down: the one after", radio_view.gui_get_focus_owner() != second_setting and radio_view.gui_get_focus_owner() != null, [second_setting, radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [0.0, 0.05, 0.0, 0.0]
	await frames(3)
	check("a stick inside its deadzone: nothing", main.ui.nav_held == Vector2i.ZERO, main.ui.nav_held)
	# The panels' list, down the panel's left side: a stick left from a setting goes to it, on the panel shown; down
	# it, the panel below, shown as it's come to; right (or the click) back into the open panel
	var radio_tab: int = main.ui.current_tab()
	var left_from: Control = radio_view.gui_get_focus_owner()
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, -0.3]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	check("a stick left from a setting: the panels' list, on the panel shown", radio_view.gui_get_focus_owner() == main.ui.tab_buttons[radio_tab] and main.ui.current_tab() == radio_tab, [radio_tab, radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.3]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	check("right from the list: back on the setting it left", radio_view.gui_get_focus_owner() == left_from, [left_from, radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, -0.3]
	await frames(3)
	# (down the list, or up it from its last panel)
	var step := 1 if radio_tab < main.ui.tab_buttons.size() - 1 else -1
	main.gamepad.test_sticks = [0.0, -0.3 * step, 0.0, 0.0]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	var next_tab: int = radio_tab + step
	check("on the list, a stick down (up, from the last): the panel beside it there, shown", radio_view.gui_get_focus_owner() == main.ui.tab_buttons[next_tab] and main.ui.current_tab() == next_tab, [next_tab, main.ui.current_tab(), radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [-0.3, 0.0, 0.0, 0.0]
	await frames(3)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	check("the other stick left on the list: nothing further", radio_view.gui_get_focus_owner() == main.ui.tab_buttons[next_tab], radio_view.gui_get_focus_owner())
	main.gamepad.test_click = true
	await frames(3)
	main.gamepad.test_click = false
	await frames(3)
	check("the click on the list: into that panel", main.ui.current_tab() == next_tab and main.ui.pages[next_tab].is_ancestor_of(radio_view.gui_get_focus_owner()), [next_tab, main.ui.current_tab(), radio_view.gui_get_focus_owner()])
	# A switch: the sticks' left and right leave it as it is, the click flips it
	var switch: BaseButton = null
	var stack: Array = [main.ui.pages[main.ui.current_tab()]]
	while not stack.is_empty() and switch == null:
		var node: Node = stack.pop_front()
		if node is CheckButton and (node as Control).is_visible_in_tree():
			switch = node
		stack.append_array(node.get_children())
	if switch != null:
		switch.grab_focus()
		var was_on := switch.button_pressed
		for way in [0.3, -0.3]:
			main.gamepad.test_sticks = [way, 0.0, 0.0, 0.0]
			await frames(3)
			main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
			await frames(3)
		check("a switch: a stick left or right doesn't flip it", switch.button_pressed == was_on, switch.button_pressed)
		switch.grab_focus()
		main.gamepad.test_click = true
		await frames(3)
		main.gamepad.test_click = false
		await frames(3)
		check("the click flips it", switch.button_pressed != was_on, switch.button_pressed)
		main.gamepad.test_click = true
		await frames(3)
		main.gamepad.test_click = false
		await frames(3)
		check("and again, back", switch.button_pressed == was_on, switch.button_pressed)
	else:
		print("BINDINGS: no switch on this tab to try the click on")
	# A stick that stays where it's put (a throttle with no spring): the panel opened with it low, each tenth of
	# its travel it's moved is a step
	main.ui.shut_wanted.emit()
	await frames(3)
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await get_tree().create_timer(1.0).timeout
	main.gamepad.test_sticks = [0.0, 0.0, -1.0, 0.0]
	await get_tree().create_timer(0.4).timeout
	var low: Control = radio_view.gui_get_focus_owner()
	main.gamepad.test_sticks = [0.0, 0.0, -1.0, 0.0]
	await frames(3)
	check("a stick resting low: it doesn't run through the panel", radio_view.gui_get_focus_owner() == low, [low, radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [0.0, 0.0, -1.15 + 0.0, 0.0]
	main.gamepad.test_sticks = [0.0, 0.0, -0.85, 0.0]
	await frames(3)
	var raised: Control = radio_view.gui_get_focus_owner()
	main.gamepad.test_sticks = [0.0, 0.0, -1.0, 0.0]
	await frames(3)
	check("moved a tenth of its travel down again: a step down", radio_view.gui_get_focus_owner() != raised, [raised, radio_view.gui_get_focus_owner()])
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	main.gamepad.radio_rest = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	# The page scrolls with the setting the sticks are on (in the headset the panel's own viewport: its scroller is
	# told, it doesn't follow by itself)
	for k in range(main.ui.tab_buttons.size()):
		if main.ui.tab_buttons[k].text == "Scaling":
			main.ui.go_to_tab(k, false, false)
	await frames(2)
	for _k in range(30):
		main.ui.nav("down")
		await frames(1)
	check("far down the tab: the page has scrolled", main.ui.page_scroll.scroll_vertical > 0, main.ui.page_scroll.scroll_vertical)
	var mark: Rect2 = main.ui.nav_mark.get_global_rect()
	var shown: Rect2 = main.ui.page_scroll.get_global_rect()
	# (a headless run's window has no height: the panel's page neither)
	if shown.size.y > 50.0:
		check("and the setting it's on is in view", main.ui.nav_mark.visible and shown.grow(8.0).encloses(mark), [mark, shown])
	# A number: the click on it opens the number pad, the sticks move between its keys, the click presses them
	var slider: Control = null
	var sliders: Array = [main.ui.pages[main.ui.current_tab()]]
	while not sliders.is_empty() and slider == null:
		var node: Node = sliders.pop_front()
		if node is LineEdit and (node as Control).is_visible_in_tree() and node.has_meta("pad"):
			slider = node
		sliders.append_array(node.get_children())
	if slider != null:
		slider.grab_focus()
		main.ui.nav("press")
		await frames(2)
		check("the click on a number: its pad opens, a key marked", main.ui.pad.visible and main.ui.pad.is_ancestor_of(radio_view.gui_get_focus_owner()), radio_view.gui_get_focus_owner())
		main.ui.nav("press")
		main.ui.nav("up")
		main.ui.nav("press")
		check("5, then up to 8: typed", main.ui.pad_field.text == "58", main.ui.pad_field.text)
		main.ui.nav("right")
		main.ui.nav("right")
		main.ui.nav("press")
		check("right twice from 8: back a character", main.ui.pad_field.text == "5", main.ui.pad_field.text)
		for _k in range(4):
			main.ui.nav("down")
		for _k in range(4):
			main.ui.nav("right")
		check("down and right to the end: OK", radio_view.gui_get_focus_owner() == main.ui.pad_keys["OK"], radio_view.gui_get_focus_owner())
		main.ui.nav("press")
		await frames(2)
		check("OK: the pad shuts, back on the number", not main.ui.pad.visible and radio_view.gui_get_focus_owner() == slider, radio_view.gui_get_focus_owner())
	else:
		print("BINDINGS: no number on this tab to try the pad on")
	# The Maps tab: left and right move between the maps' cards
	for k in range(main.ui.tab_buttons.size()):
		if main.ui.tab_buttons[k].text == "Maps":
			main.ui.go_to_tab(k, false, false)
	await frames(2)
	var card: Control = radio_view.gui_get_focus_owner()
	for _k in range(6):
		if main.ui.map_cards.values().has(radio_view.gui_get_focus_owner()):
			break
		main.ui.nav("down")
	card = radio_view.gui_get_focus_owner()
	main.ui.nav("right")
	var beside: Control = radio_view.gui_get_focus_owner()
	check("on the maps, right: the card beside it", main.ui.map_cards.values().has(card) and main.ui.map_cards.values().has(beside) and beside != card and beside.global_position.x > card.global_position.x, [card, beside])
	main.ui.nav("left")
	check("and left: back", radio_view.gui_get_focus_owner() == card, radio_view.gui_get_focus_owner())
	# The panel's X shuts it too
	main.ui.shut_wanted.emit()
	await frames(3)
	check("the panel's X shuts it", not main.ui.is_open, main.ui.is_open)
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await get_tree().create_timer(1.0).timeout
	check("the stick command opens it again", main.ui.is_open, main.ui.is_open)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	main.gamepad.test_sticks = [-1.0, -1.0, -1.0, 1.0]
	await get_tree().create_timer(1.0).timeout
	check("the stick command again: the panel shuts", not main.ui.is_open, main.ui.is_open)
	main.gamepad.test_sticks = [0.0, 0.0, 0.0, 0.0]
	await frames(3)
	check("shut: the radio flies again", not main.camera.radio_rests, main.camera.radio_rests)
	main.gamepad.test_sticks = []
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
