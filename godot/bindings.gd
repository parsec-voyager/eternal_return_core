extends RefCounted
## A controller flown by the panel's bindings: its controls this frame (by name: a stick's axis -1 to 1, a squeeze 0 to 1,
## a button) into the flight's effects and its switches, each action on the control the panel has for it (an app
## setting, <prefix><action>: "" for none). The Quest controllers' (xr.gd, "quest_") and a gamepad's (gamepad.gd,
## "pad_"): each reads its own controls and makes its own throttle; the rest is here.

## The actions a stick's axis flies
## The thrust a gamepad's or the Quest controllers' throttle is thirds of (newtons): the most a map's Maximum Thrust
## can be set to
const THRUST_FULL := 100.0
const AXES := ["scale", "roll", "pitch", "yaw", "zoom", "lens_clip", "camera"]

var main
var prefix := ""
## The controls' names (a binding to any other counts as none)
var controls: Array = []
## The sticks' deadzone (a share of the throw), this frame's
var dead := 0.2
## The click's and orbit's switches (each on and off by its button), and each action's button as it was last frame
var clicked := false
var orbiting := false
var button_was := {}
## The flight they're for (main.loads): another map, or this one again from its start, is a new flight, the switches off
var flight := -1


func _init(owner_main, settings_prefix: String, control_names: Array) -> void:
	main = owner_main
	prefix = settings_prefix
	controls = control_names


## A stick's axis with its deadzone taken off (0 inside it, full at the end of its throw), then softened round the
## middle by expo (Betaflight's RC expo: (1 - e) x + e x^3, the same full deflection)
func axis(x: float, expo: float) -> float:
	var a := absf(x)
	if a <= dead:
		return 0.0
	var y := signf(x) * minf((a - dead) / (1.0 - dead), 1.0)
	return (1.0 - expo) * y + expo * y * y * y


## The control an action is bound to ("" for none)
func bound(action: String) -> String:
	# (an action this controller has no setting for is bound to nothing: a missing one stopped the frame's switches)
	var set = main.ui.app(prefix + action)
	var id := String(set) if set is String else ""
	return id if id == "" or controls.has(id) else ""


## Whether an action's button went down this frame
func just_pressed(action: String, inputs: Dictionary) -> bool:
	var id := bound(action)
	var now: bool = id != "" and bool(inputs.get(id, false))
	var was: bool = button_was.get(action, false)
	button_was[action] = now
	return now and not was


## Each action's button taken as it is now, nothing done: while the panel has the controller, so a button held as
## it shuts isn't a press the frame after
func rest(inputs: Dictionary) -> void:
	for key in ["orbit", "click", "next_map", "spectator_view", "throttle_forward", "throttle_back", "panel"]:
		var id := bound(key)
		button_was[key] = id != "" and bool(inputs.get(id, false))


## The flight's effects from the controls: the throttle as given (each controller's own), the stick axes' actions each
## through the deadzone and expo (inverted as the panel has it; a control that's taken, as the panel's own while it's
## open, flies nothing), the brake by how far its control goes (a button: all of it), and orbit while its switch is on
## A new flight's switches off: whichever way its map was loaded (this controller's next-map button, the panel's map
## cards, its Back to Start)
func renew() -> void:
	if flight != main.loads:
		flight = main.loads
		clicked = false
		orbiting = false


func effects(inputs: Dictionary, throttle: float, taken: Callable) -> Dictionary:
	renew()
	dead = clampf(float(main.ui.app(prefix + "deadzone")) / 100.0, 0.0, 0.9)
	var expo: float = clampf(float(main.ui.app(prefix + "expo")) / 100.0, 0.0, 1.0)
	var out := {"throttle": throttle}
	for action in AXES:
		var id := bound(action)
		if id == "" or taken.call(id):
			continue
		out[action] = axis(float(inputs[id]), expo) * (-1.0 if main.ui.app("%s%s_invert" % [prefix, action]) else 1.0)
	var brake_id := bound("brake")
	if brake_id != "":
		var amount = inputs[brake_id]
		out["brake"] = (1.0 if amount else 0.0) if amount is bool else clampf(float(amount), 0.0, 1.0)
	# Orbit on and off by its button, as the click (the turns turn the drone about the selected object while it's on)
	if just_pressed("orbit", inputs):
		orbiting = not orbiting
	if orbiting:
		out["orbit"] = 1.0
	for key in out.keys():
		if absf(out[key]) < 0.01:
			out.erase(key)
	return out


## The switches by their buttons: the click, on and off as the radio's switch (pressed once: on, selecting what the view
## points at; again: off, letting go as the scene's Auto Deselect has it), and the next map (the switches off)
func switches(inputs: Dictionary) -> void:
	renew()
	if just_pressed("click", inputs):
		clicked = not clicked
		if clicked and main.map.has_method("select_center"):
			main.map.select_center()
		elif not clicked and main.map.has_method("click_released"):
			main.map.click_released()
	# (the spectators' screen asked for its next view: main.gd's own_line() tells it)
	if just_pressed("spectator_view", inputs):
		main.pilot_view = (main.pilot_view + 1) % 4
	if just_pressed("next_map", inputs) and not main.maps.is_empty():
		main.load_map(main.maps[(main.maps.find(main.map_path) + 1) % main.maps.size()])
