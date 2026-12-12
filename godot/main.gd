extends Node3D
## The prototype's scene: the map (ErSurfaceMap: the Rust engine's floor, ErScene: a Blender scene of objects, or
## ErEarth: the Earth's 3D tiles, a map named *.earth.json, ErMandelbrot: a Mandelbrot floor, *.mandelbrot.json, ErSphere:
## a sphere map, *.sphere.json, or ErFractal: an endless fractal, *.fractal.json), a
## camera flown about it (fly.gd), a sun, the scene's sky (sky.gdshader: its fog color, the sun's disc and glow) and
## fog (fog.gdshader: Blender's Rendered fog), a readout (the map, the controller and its axes as Godot reads them, and
## the floor's stats), and the drone's HUD (hud.gd: the add-on's ring, gimbals, horizon, velocity marker and readouts,
## the frame rate first). F1 shows or hides the text at the top left (the panel's Engine Stats; the HUD's readouts are its
## Readouts), remembered from run to run. The maps are those the add-on's
## tools/export_map.py wrote into maps/, and the scenes its tools/export_scene.py did (.scene.json); N: the next one;
## --map=<path> starts with another. --record-state=<file> writes down the flight as drawn, a state a frame, for a
## spectator to follow (fly.gd's --spectator, --replay-state=<file>).

const Args := preload("res://args.gd")
const Pads := preload("res://pads.gd")

@export var map_path := "res://maps/torus_strapwork.json"
var map
var camera: Camera3D
var environment: Environment
const SKY := Color(0.55, 0.62, 0.72)
var readout: Label
## The drone's HUD (hud.gd): its ring, gimbals, horizon, velocity marker and readouts
var hud: Control
## The scene's fog, drawn over the whole screen (fog.gdshader), if it has one
var fog: MeshInstance3D
## Whether the text is shown (F1), and where that's remembered
var text_shown := true
## The settings panel (ui.gd): the map's settings and Godot's own, saved for you
var ui: CanvasLayer
## Whether the map has a fog to draw (the panel's Fog setting shows or hides it)
var map_fog := false
var maps: Array[String] = []
## How many maps have been loaded (a map again from its start counts): each a new flight
var loads := 0
## How long the map has been flown, and how long before a map with no picture in the panel's Maps gets one of its view
## (near its start, its levels built)
var since_load := 0.0
## Whether this load's picture has had its turn (taken, or not needed)
var pictured := false
const THUMBNAIL_AFTER := 2.0
## The headset's thumbnails' size (drawn offscreen: xr.gd's picture())
const THUMBNAIL_SIZE := Vector2i(640, 360)
var taking := false
## The headset (xr.gd), when OpenXR started (the Quest)
var xr: Node
## A gamepad's flight by the panel's Gamepad bindings, and what flies (gamepad.gd)
var gamepad: Node
## The headset's fog on the screen too (a test's --headset-fog: tests/fog_match.gd compares the two), and the fog's
## distance times fog_scale (that test's: things deep in the fog from where the map starts)
var headset_fog_shown := false
var fog_scale := 1.0
## The map drawn this many times its size about the camera: 1 / the drone's scale, so a drone meter is a drawn unit,
## its clip planes and fog with it (scale_view()). In the headset that's the room's meter, and OpenXR's world scale
## stays 1 (xr.gd's place()); on the screen it keeps the camera's numbers a float32's: drawn in world units, a drone
## grown past 10^18 had clip planes whose squares overflowed (Godot's "Plane cannot be normalized", then "Vector3
## cannot be normalized" and its light culler's create_frustum_points, a frame each: the user's log of a spectator
## following a flight grown that large, 7 December 2026)
var render_scale := 1.0
## The fog's distance as last set for the frame (drawn units: scale_view())
var fog_drawn := 0.0
## The Earth's sky's material (its stars' size follows the view's pixels), and the line Google's terms require of a map
## of its tiles (ErEarth.attribution()), at the bottom left
var sky_material: ShaderMaterial
## The Earth's sky's quad (earth_sky.gdshader), while an Earth map is flown
var earth_sky: MeshInstance3D
var sky_pixel_angle := 0.0
var attribution: Label
## A pilot's --record-state=<file>: each frame's flight state as drawn (the map's flight_state(), after the frame's
## flight and the map's tick), a line {"t":<seconds flown>,"state":<the state>} (fly.gd's --replay-state plays them
## back); when it was last flushed
var record: FileAccess
## The link to those watching, or to the pilot watched (link.gd): a pilot's --send-state (to the spectators that
## announce themselves on the network, and down the headset's cable) or --send-state=<host> (to that machine too);
## a --spectator's, taking the pilot's states in (not a --replay-state's: its states are the file's)
var link: Node
var map_asked := ""
## The spectator view while this run follows a pilot (spectator.gd), and the view a pilot asks its spectators for
## (bindings.gd's Spectators' View button steps it)
var spectating: Node
var pilot_view := 0
## A --test run (its window hidden: the spectator view leaves it so)
var testing := false
var recorded := 0.0
var record_flushed := 0.0
## The flight log: every flight flown (not a test's, nor a spectator's) written to user://flights/<when>_<map>.jsonl,
## the last FLIGHTS_KEPT of them kept, so what the user sees in a flight can be looked at afterwards and flown again
## (tools/flights.sh pulls a headset's and reports each second; fly.gd's --replay-state follows one). A test's
## --flight-log writes one too. Lines: {"h":...} once (the map, the app's settings as flown, the device);
## {"t":<s>,"state":<the map's flight_state()>} every FLIGHT_STATE s, as --record-state's (the replay reads these);
## {"o":<s>,"own":<own_line(): the view, the head's turn>} beside each; and every second
## {"s":<s>,"wall":<unix time>,"fps":<frames drawn that second>,"worst_ms":<its longest frame>,"worst":<where that
## frame's time went: log_flight()>,"stats":<the map's stats()>}. Until 10 December 2026 nothing of a flight was kept: the user's reports of a frame rate or of frames
## not keeping up on one map had nothing to be held against, and the tests' own dives flew clean.
const FLIGHTS_KEPT := 12
const FLIGHT_STATE := 0.1
var flight_log: FileAccess
var flight_flown := 0.0
var flight_state_at := -1.0
var flight_second := 0.0
var flight_frames := 0
var flight_worst := 0.0
var flight_header := ""
var flight_worst_cost := {}
var flight_wanted := false
var flight_prims := 0
var flight_draws := 0


func _ready() -> void:
	# After the camera's flight and the map's tick, every frame (_process)
	process_priority = 10
	# Maximized, filling the screen as Blender does; a recording (--write-movie: the "movie" feature) keeps its size, as
	# does a test flight given --window (the frame rate at a size of its own)
	if not OS.has_feature("movie") and not Args.user().has("--window"):
		DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MAXIMIZED)
	for argument in Args.user():
		if argument.begins_with("--map="):
			map_path = argument.trim_prefix("--map=")
		elif argument.begins_with("--record-state="):
			record = FileAccess.open(argument.trim_prefix("--record-state="), FileAccess.WRITE)
			if record == null:
				push_error("--record-state: %s unwritable (%s)" % [argument, FileAccess.get_open_error()])
		# A test's window is kept out of the way: Godot comes to the front as it starts, over whatever is being typed
		# in, so a test hides the application (ErWindow: the extension hides it at its start too; here again, after
		# Godot has finished coming forward). macOS doesn't draw a hidden window, and Godot then draws nothing and
		# sleeps between frames: told of an output besides the window, it draws every frame all the same
		if argument.begins_with("--test="):
			testing = true
		if argument.begins_with("--test=") and not Args.user().has("--show"):
			DisplayServer.register_additional_output(self)
			# The test's window watched: brought forward or resized by whoever is at the Mac (the user looks in on test
			# flights, and maximizes them). Its frame rate is then that window's, not the test's: "WATCHED" in the log,
			# which tools/mac_battery.sh marks its line by. Not in a run's first seconds, while the window settles and
			# is hidden.
			var watched := func(what: String) -> void:
				if Time.get_ticks_msec() > 4000:
					print("WATCHED: the window %s (%d x %d)" % [what, get_window().size.x, get_window().size.y])
			get_window().focus_entered.connect(watched.bind("was brought forward"))
			get_window().size_changed.connect(watched.bind("was resized"))
			OS.low_processor_usage_mode_sleep_usec = 1
			if ClassDB.class_exists("ErWindow"):
				for wait in [0.0, 0.3, 1.0, 2.0]:
					get_tree().create_timer(wait).timeout.connect(func() -> void: ClassDB.class_call_static("ErWindow", "hide_app"))
	environment = Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = SKY
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color(0.5, 0.5, 0.55)
	var world := WorldEnvironment.new()
	world.environment = environment
	add_child(world)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-55.0, 35.0, 0.0)
	add_child(sun)
	for file in DirAccess.get_files_at("res://maps"):
		if file.ends_with(".json"):
			maps.append("res://maps/" + file)
	for device in Pads.connected():
		print("controller %d: %s" % [device, Input.get_joy_name(device)])
	camera = Camera3D.new()
	camera.set_script(load("res://fly.gd"))
	add_child(camera)
	camera.make_current()
	ui = CanvasLayer.new()
	ui.set_script(load("res://ui.gd"))
	ui.map_paths = maps
	add_child(ui)
	ui.app_changed.connect(app_changed)
	ui.map_chosen.connect(load_map)
	ui.thumbnail_wanted.connect(take_thumbnail)
	ui.quit_wanted.connect(func() -> void: get_tree().quit())
	ui.shut_wanted.connect(func() -> void:
		if ui.is_open:
			toggle_panel())
	load_map(map_path)
	var layer := CanvasLayer.new()
	readout = Label.new()
	readout.position = Vector2(12, 8)
	readout.add_theme_color_override("font_color", Color.WHITE)
	readout.add_theme_color_override("font_outline_color", Color.BLACK)
	readout.add_theme_constant_override("outline_size", 4)
	layer.add_child(readout)
	attribution = Label.new()
	attribution.add_theme_color_override("font_color", Color(1, 1, 1, 0.9))
	attribution.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.8))
	attribution.add_theme_constant_override("outline_size", 3)
	attribution.add_theme_font_size_override("font_size", 12)
	# Across the window's bottom, wrapped at its width (many providers, or the tiles' trouble, run past one line), the
	# lines growing up from the bottom edge and kept at it as they come and go
	attribution.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	attribution.offset_left = 10.0
	attribution.offset_right = -10.0
	attribution.offset_bottom = -8.0
	attribution.offset_top = -8.0
	attribution.grow_vertical = Control.GROW_DIRECTION_BEGIN
	attribution.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	attribution.vertical_alignment = VERTICAL_ALIGNMENT_BOTTOM
	layer.add_child(attribution)
	hud = Control.new()
	hud.set_script(load("res://hud.gd"))
	hud.map = map
	hud.camera = camera
	layer.add_child(hud)
	add_child(layer)
	show_text(ui.app("text"))
	hud.show_fps = ui.app("fps")
	hud.readouts_shown = ui.app("readouts")
	for part in hud.horizon_parts:
		hud.horizon_parts[part] = ui.app("horizon_" + part)
	# The headset, if OpenXR started (project setting xr/openxr/enabled, on for Android: the Quest)
	var openxr := XRServer.find_interface("OpenXR")
	if openxr != null and openxr.is_initialized():
		xr = Node.new()
		xr.set_script(load("res://xr.gd"))
		add_child(xr)
		xr.start(self)
		show_fog()
	gamepad = Node.new()
	gamepad.set_script(load("res://gamepad.gd"))
	add_child(gamepad)
	gamepad.start(self)
	apply_link()
	# A test flight's --text: the text shown this run, the choice left as it was
	if Args.user().has("--text"):
		show_text(true)
	# A test flight's --ui (and --ui-tab=<n or name>): the settings panel open from the start
	for argument in Args.user():
		if argument == "--ui":
			ui.set_open(true)
		elif argument.begins_with("--ui-tab="):
			var tab := argument.trim_prefix("--ui-tab=")
			for k in range(ui.tab_buttons.size()):
				if str(k) == tab or ui.tab_buttons[k].text == tab:
					ui.tab_buttons[k].button_pressed = true
		elif argument == "--headset-fog":
			headset_fog_shown = true
			show_fog()
		elif argument.begins_with("--test="):
			# --test=<script>: a test of the app (tests/*.gd), a node added here that drives it and quits
			var test := Node.new()
			test.set_script(load(argument.trim_prefix("--test=")))
			add_child(test)
		elif argument.begins_with("--set="):
			# --set=<group>.<id>=<JSON>: a change made as the panel makes it (with --profile=<path>, saved there)
			var parts := argument.trim_prefix("--set=").split("=", true, 1)
			var key := parts[0].split(".")
			ui.change(key[0], key[1], JSON.parse_string(parts[1]))
			print("set %s: %s" % [parts[0], ui.message.text if ui.message.text != "" else "taken"])


## The top left's text shown or hidden (the panel's Engine Stats, F1: the map, the controller, the engine's numbers;
## the readouts at the bottom right are the panel's Readouts)
func show_text(shown: bool) -> void:
	# (with the readouts: the panel's Readouts off hides them all, the user's, 7 December 2026)
	text_shown = shown and bool(ui.app("readouts"))
	readout.visible = text_shown


## One of Godot's own settings changed in the panel (or another map flown, for those kept by map: the HUD's)
func app_changed(id: String, value: Variant) -> void:
	# (the first map's, attached before the HUD is made: _ready() reads them once it is)
	if (hud == null and id in ["readouts", "fps", "horizon_line", "horizon_dots", "horizon_rings"]) or (readout == null and id == "text"):
		return
	match id:
		"text":
			show_text(value)
		"readouts":
			hud.readouts_shown = value
			if readout != null:
				show_text(ui.app("text"))
		"horizon_line", "horizon_dots", "horizon_rings":
			hud.horizon_parts[id.trim_prefix("horizon_")] = value
		"clip_start":
			if map != null and map.has_method("set_clip_start"):
				map.set_clip_start(float(value))
		"detail":
			if map != null and map.has_method("set_detail"):
				map.set_detail(float(value) / 100.0)
		"view_reach":
			if map != null and map.has_method("set_view_reach"):
				map.set_view_reach(bool(value))
		"pieces_most":
			if map != null and map.has_method("set_pieces_most"):
				map.set_pieces_most(float(value))
		"far_arches":
			if map != null and map.has_method("set_far_arches"):
				map.set_far_arches(bool(value))
		"whole_levels":
			if map != null and map.has_method("set_frames_whole"):
				map.set_frames_whole(int(value))
		"fps":
			hud.show_fps = value
		"fog":
			show_fog()
		"send_state", "spectator", "spectator_view", "spectator_fps", "spectator_fullscreen", "spectator_screen":
			apply_link()
		"quest_foveation":
			if xr != null:
				xr.foveate()


## The map at path flown from its start, in place of the one before
func load_map(path: String) -> void:
	# (a new flight: the controllers' switches off, bindings.gd and gamepad.gd)
	loads += 1
	# The same map again (the panel's Back to Start) on a node that can start over as it is (the Earth: a new node
	# loads every tile again; it stays in the run's session of Google's all the same, the earth crate's loader keeps
	# the root, so cycling maps back onto the Earth asks for no new one)
	if map != null and path == map_path and map.has_method("restart") and map.restart():
		pass
	else:
		if map != null:
			map.queue_free()
		map_path = path
		# (a test's --frames-grid=<n>: the frames' chunks a side, set before the map makes its slots)
		for argument in Args.user():
			if argument.begins_with("--frames-grid="):
				ClassDB.class_call_static("ErSurfaceMap", "set_frames_grid", int(argument.trim_prefix("--frames-grid=")))
		map = ClassDB.instantiate("ErScene" if path.ends_with(".scene.json") else "ErEarth" if path.ends_with(".earth.json") else "ErMandelbrot" if path.ends_with(".mandelbrot.json") else "ErSphere" if path.ends_with(".sphere.json") else "ErFractal" if path.ends_with(".fractal.json") else "ErSurfaceMap")
		map.map_path = path
		add_child(map)
	# The scene's sky as Blender's Solid mode draws it (sky.gdshader), else its background or a plain one
	var sky: Dictionary = map.sky() if map.has_method("sky") else {}
	if earth_sky != null:
		earth_sky.queue_free()
		earth_sky = null
	if sky.is_empty():
		environment.background_mode = Environment.BG_COLOR
		environment.background_color = map.background() if map.has_method("background") else SKY
	else:
		var material := ShaderMaterial.new()
		# (the Earth's sky is its air's, up into space: earth_sky.gdshader, from the air's own uniforms)
		material.shader = load("res://earth_sky.gdshader" if sky.has("earth") else "res://sky.gdshader")
		var color: Color = sky["color"]
		material.set_shader_parameter("fog_color", Vector3(color.r, color.g, color.b))
		if sky.has("sun_direction"):
			var sun: Color = sky["sun_color"]
			material.set_shader_parameter("sun_direction", sky["sun_direction"])
			material.set_shader_parameter("sun_color", Vector3(sun.r, sun.g, sun.b))
			for name in ["whole", "starts", "brightness", "glow_strength", "glow_width"]:
				material.set_shader_parameter(name, sky[name])
		if sky.has("earth"):
			# The Earth's sky on a quad over the whole view at the far plane (earth_sky.gdshader says why: each of a
			# headset's eyes its own), the air's uniforms as they are each frame; nothing of the Earth is lit by a sky
			sky_material = material
			sky_pixel_angle = 0.0
			material.set_shader_parameter("one_eye", 1.0 if "--sky-one-eye" in Args.user() else 0.0)
			material.set_shader_parameter("from_view", 1.0 if "--sky-from-view" in Args.user() else 0.0)
			earth_sky = MeshInstance3D.new()
			var quad := QuadMesh.new()
			quad.size = Vector2(2.0, 2.0)
			earth_sky.mesh = quad
			earth_sky.material_override = material
			# (never culled: its vertices are put on the view by the shader, wherever the node is, and on the Earth a
			# drone the size of a continent has its clip start tens of kilometers out)
			earth_sky.custom_aabb = AABB(Vector3.ONE * -1.0e15, Vector3.ONE * 2.0e15)
			earth_sky.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
			camera.add_child(earth_sky)
			environment.background_mode = Environment.BG_COLOR
			environment.background_color = Color.BLACK
		else:
			sky_material = null
			var whole_sky := Sky.new()
			whole_sky.sky_material = material
			environment.sky = whole_sky
			environment.background_mode = Environment.BG_SKY
	# Its fog, as Blender's Rendered viewport has it
	if fog == null:
		fog = MeshInstance3D.new()
		var quad := QuadMesh.new()
		quad.size = Vector2(2.0, 2.0)
		fog.mesh = quad
		# (Drawn over the whole screen from its vertex shader: never culled where the camera looks)
		fog.extra_cull_margin = 16384.0
		fog.material_override = ShaderMaterial.new()
		fog.material_override.shader = load("res://fog.gdshader")
		camera.add_child(fog)
	# The sun that lights the materials (look.gdshaderinc): the sky's, none on a map without one; how much, the scene's
	var lighting: Color = sky.get("sun_color", Color.WHITE)
	RenderingServer.global_shader_parameter_set("er_sun_direction", sky.get("sun_direction", Vector3.ZERO))
	RenderingServer.global_shader_parameter_set("er_sun_color", Vector3(lighting.r, lighting.g, lighting.b))
	RenderingServer.global_shader_parameter_set("er_sun_light", sky.get("sun_light", 0.5))
	map_fog = sky.has("fog_extinction")
	if map_fog:
		# The fog's global uniforms (fog.gdshaderinc's: the screen's fog and the headset's materials read them), the sky's
		# sun in them too: the fog builds up to the sky's own light, its glow toward the sun
		var color: Color = sky["color"]
		var sun: Color = sky.get("sun_color", Color.WHITE)
		var globals := {
			"er_fog_color": Vector3(color.r, color.g, color.b), "er_fog_extinction": sky["fog_extinction"],
			"er_fog_airlight": sky["fog_airlight"], "er_sun_direction": sky.get("sun_direction", Vector3.ZERO),
			"er_sun_color": Vector3(sun.r, sun.g, sun.b), "er_sun_whole": sky.get("whole", 1.0),
			"er_sun_starts": sky.get("starts", 1.0), "er_sun_brightness": sky.get("brightness", 0.0),
			"er_glow_strength": sky.get("glow_strength", Vector3.ZERO), "er_glow_width": sky.get("glow_width", Vector3.ONE),
		}
		for name in globals:
			RenderingServer.global_shader_parameter_set(name, globals[name])
	show_fog()
	camera.map = map
	if link != null:
		link.loaded = map_path.get_file()
	if hud != null:
		hud.map = map
	camera.aimed = false
	camera.basis = Basis()
	since_load = 0.0
	pictured = false
	ui.attach(map, map_path.get_file().trim_suffix(".json").trim_suffix(".scene").trim_suffix(".earth").trim_suffix(".mandelbrot"), map_path)
	# Godot's own clip start on every map (the panel's Clip Start, drone lengths), in place of the scene's
	if map.has_method("set_clip_start"):
		map.set_clip_start(float(ui.app("clip_start")))
	# And the panel's Detail: how much of a map's finest geometry is drawn
	if map.has_method("set_detail"):
		var detail := float(ui.app("detail"))
		# (a test's --detail=<percent> in place of the panel's)
		for argument in Args.user():
			if argument.begins_with("--detail="):
				detail = float(argument.trim_prefix("--detail="))
		map.set_detail(detail / 100.0)
	# And its View Reach: a Penrose, Darb-i Imam or smooth map's frames as far as the camera sees them
	# (a test's --view-reach in place of the panel's)
	if map.has_method("set_view_reach"):
		map.set_view_reach(bool(ui.app("view_reach")) or "--view-reach" in Args.user())
	# And its frames' budget, Most Pieces: thousands of pieces at Detail 100% (a test's --pieces-most=<thousands> in
	# place of the panel's)
	if map.has_method("set_pieces_most"):
		var most := float(ui.app("pieces_most"))
		for argument in Args.user():
			if argument.begins_with("--pieces-most="):
				most = float(argument.trim_prefix("--pieces-most="))
		map.set_pieces_most(most)
	# And their Plainer Far Arches (a test's --frames-lod=<pixels> in its place: the error a coarser solid may show)
	if map.has_method("set_far_arches"):
		map.set_far_arches(bool(ui.app("far_arches")))
	if map.has_method("set_frames_whole"):
		map.set_frames_whole(int(ui.app("whole_levels")))
		for argument in Args.user():
			if argument.begins_with("--frames-lod="):
				map.set_frames_lod(float(argument.trim_prefix("--frames-lod=")))
	start_flight_log()


## A new flight's log (see flight_log) made ready: the file itself is made when the pilot first touches a control
## (begin_flight_log()), so an app left idle (a test's plain restart of it, the headset on a table) logs no flight and
## pushes none out. (Not when the drone first moves: auto scale sizes it at once on its own.)
func start_flight_log() -> void:
	flight_log = null
	flight_wanted = Args.user().has("--flight-log") or (not testing and spectating == null and camera != null and not camera.spectator)
	flight_wanted = flight_wanted and map != null and map.has_method("flight_state")
	flight_flown = 0.0
	flight_state_at = -1.0
	flight_second = 0.0
	flight_frames = 0
	flight_worst = 0.0


## The flight's file made, the oldest let go past FLIGHTS_KEPT
func begin_flight_log() -> void:
	DirAccess.make_dir_recursive_absolute("user://flights")
	var kept: Array = Array(DirAccess.get_files_at("user://flights")).filter(func(f): return f.ends_with(".jsonl"))
	kept.sort()
	while kept.size() >= FLIGHTS_KEPT:
		DirAccess.remove_absolute("user://flights".path_join(kept.pop_front()))
	var when := Time.get_datetime_string_from_system().replace("-", "").replace(":", "").replace("T", "-")
	flight_log = FileAccess.open("user://flights/%s_%s.jsonl" % [when, map_path.get_file().get_basename()], FileAccess.WRITE)
	flight_header = when
	RenderingServer.viewport_set_measure_render_time(get_viewport().get_viewport_rid(), true)


## The frame written to the flight's log: its state every FLIGHT_STATE s, its numbers every second
func log_flight(delta: float) -> void:
	# (the header with the first frame: the headset's side is up by then, and says its display's rate)
	if flight_header != "":
		var settings := {}
		for id in ["detail", "pieces_most", "far_arches", "view_reach", "whole_levels", "quest_foveation", "fog"]:
			settings[id] = ui.app(id)
		flight_log.store_string(JSON.stringify({"h": {"map": map_path.get_file(), "when": flight_header, "headset": xr != null,
			"device": OS.get_model_name(), "app": settings,
			"refresh": xr.refresh if xr != null else DisplayServer.screen_get_refresh_rate()}}) + "\n")
		flight_header = ""
	flight_flown += delta
	flight_frames += 1
	# The second's longest frame, with where its time went: the map's own tick by its parts (a surface map's
	# tick_cost(): the tick that ran in the frame just drawn), all the frame's work before drawing (Godot's process
	# time), and the drawing (the renderer's CPU time and the GPU's, measured for the log)
	# (the most triangles and draw calls of the second's frames)
	flight_prims = maxi(flight_prims, RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME))
	flight_draws = maxi(flight_draws, RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME))
	if delta > flight_worst:
		flight_worst = delta
		var view := get_viewport().get_viewport_rid()
		flight_worst_cost = {"process_ms": 1000.0 * Performance.get_monitor(Performance.TIME_PROCESS),
			"render_ms": RenderingServer.viewport_get_measured_render_time_cpu(view) + RenderingServer.get_frame_setup_time_cpu(),
			"gpu_ms": RenderingServer.viewport_get_measured_render_time_gpu(view),
			# (what that frame drew: the same pieces cost the headset's GPU twice as long on a dive's first pass)
			"prims": RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_PRIMITIVES_IN_FRAME),
			"draws": RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME)}
		if map.has_method("tick_cost"):
			var cost: Dictionary = map.tick_cost()
			var parts := {}
			for part in cost:
				if cost[part] is float and cost[part] >= 1.0:
					parts[part] = snappedf(cost[part], 0.1)
			flight_worst_cost["tick"] = parts
	if flight_flown - flight_state_at >= FLIGHT_STATE:
		flight_state_at = flight_flown
		flight_log.store_string("{\"t\":%s,\"state\":%s}\n" % [flight_flown, map.flight_state()])
		flight_log.store_string("{\"o\":%s,\"own\":%s}\n" % [flight_flown, own_line()])
	if flight_flown - flight_second >= 1.0:
		flight_log.store_string(JSON.stringify({"s": flight_flown, "wall": Time.get_unix_time_from_system(),
			"fps": flight_frames / (flight_flown - flight_second), "worst_ms": 1000.0 * flight_worst,
			# (the headset's display's rate this second: it has gone from 72 to 90 Hz by itself on a table)
			"hz": xr.refresh if xr != null else DisplayServer.screen_get_refresh_rate(),
			"prims_most": flight_prims, "draws_most": flight_draws,
			"worst": flight_worst_cost,
			"stats": String(map.stats()) if map.has_method("stats") else ""}) + "\n")
		flight_log.flush()
		flight_second = flight_flown
		flight_frames = 0
		flight_worst = 0.0
		flight_worst_cost = {}
		flight_prims = 0
		flight_draws = 0


## The fog shown or hidden (the map's, if it has one, as the panel's Fog has it): on the screen fog.gdshader's, drawn
## over the view from its depth; in the headset (or with --headset-fog) each material's own (fog.gdshaderinc's
## er_material_fog(): two eyes, no one screen's depth to read), the same fog
func show_fog() -> void:
	var wanted: bool = map_fog and ui.app("fog")
	var headset := xr != null or headset_fog_shown
	if fog != null:
		fog.visible = wanted and not headset
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", wanted and headset)


## The view as the map's picture in the panel's Maps: drawn once without the panel, the HUD and the text
func take_thumbnail() -> void:
	if taking or DisplayServer.get_name() == "headless":
		return
	taking = true
	if xr != null:
		# The headset's frames go to its display, not to a texture to read: drawn offscreen from the drone's camera
		var picture: Image = await xr.picture(THUMBNAIL_SIZE)
		taking = false
		if picture != null and not picture.is_empty():
			ui.keep_thumbnail(picture)
		return
	var shown := [ui.panel.visible, hud.visible, readout.visible]
	ui.panel.visible = false
	hud.visible = false
	readout.visible = false
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	ui.panel.visible = shown[0]
	hud.visible = shown[1]
	readout.visible = shown[2]
	taking = false
	if image != null and not image.is_empty():
		ui.keep_thumbnail(image)


## The panel opened or shut by a controller (gamepad.gd: a gamepad's Panel button, a radio's stick command): in the
## headset where the head looks (xr.gd's), on the screen with the first setting given the focus
func toggle_panel() -> void:
	if xr != null:
		xr.set_panel(not ui.is_open)
		if ui.is_open:
			ui.nav("down")
	else:
		ui.toggle(true)


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and event.keycode == KEY_F1:
		ui.change("app", "text", not bool(ui.app("text")))
	elif event is InputEventKey and event.pressed and event.keycode == KEY_N and not maps.is_empty():
		load_map(maps[(maps.find(map_path) + 1) % maps.size()])


## The link and the spectator view as the launch arguments and the panel have them now: a pilot that sends its flight
## (--send-state, --send-state=<host> for a machine named outright, or the panel's Send to Spectators), a spectator
## that follows one (--spectator or the panel's Follow a Pilot; --no-link: a spectator given its states by a test or a
## file, tests/follow_check.gd's, which takes none in and keeps its window as it is). Following wins over sending.
## Leaving the spectator view, the map is loaded again: its node has given its flight up for the pilot's.
func apply_link() -> void:
	var host := ""
	var drop := 0.0
	var sends: bool = ui.app("send_state")
	var follows: bool = ui.app("spectator")
	for argument in Args.user():
		if argument == "--send-state" or argument.begins_with("--send-state="):
			sends = true
			host = argument.trim_prefix("--send-state").trim_prefix("=")
		elif argument.begins_with("--link-drop="):
			drop = float(argument.trim_prefix("--link-drop="))
		elif argument == "--spectator":
			follows = true
	if "--no-link" in Args.user() or xr != null:
		follows = false
	sends = sends and not follows
	var has := 0 if link == null else 1 if link.pilot else 2
	var wants := 2 if follows else 1 if sends else 0
	if has != wants:
		if link != null:
			link.queue_free()
			link = null
		if spectating != null:
			spectating.stop()
			spectating = null
		camera.link = null
		if wants != 0:
			link = Node.new()
			link.set_script(load("res://link.gd"))
			# (before the camera's frame: a spectator follows the state that came in this frame)
			link.process_priority = -10
			add_child(link)
		if wants == 1:
			link.drop = drop
			link.start_pilot(host)
		elif wants == 2:
			link.start_spectator()
			link.raw = "--link-raw" in Args.user()
			link.loaded = map_path.get_file()
			camera.link = link
			camera.spectator = true
			camera.following = ""
			spectating = Node.new()
			spectating.set_script(load("res://spectator.gd"))
			add_child(spectating)
			spectating.start(self)
		if has == 2 and not "--spectator" in Args.user():
			camera.spectator = false
			camera.following = ""
			load_map(map_path)
	elif spectating != null:
		spectating.settings()


## The map scaled to the drone about the camera (render_scale), and the fog's distance with it: the frame's, set
## after its flight and the map's tick (in the headset by xr.gd's place(), just before the frame is drawn, the view
## ending no further than far_most drawn units)
func scale_view(far_most := INF) -> void:
	# (the viewer's size: the drone's times its camera's own, the Camera control's)
	var drone: float = map.view_scale() if map.has_method("view_scale") else (map.drone_scale() if map.has_method("drone_scale") else 1.0)
	render_scale = 1.0 / drone if drone > 0.0 and is_finite(drone) else 1.0
	map.scale = Vector3.ONE * render_scale
	if map_fog:
		# (a view ended short of the map's clip end, far_most drawn units, has its fog brought in by as much: the fog
		# always hides where the view ends)
		var end: float = map.clip_end() * render_scale
		var share: float = minf(1.0, far_most / end) if end > 0.0 else 1.0
		fog_drawn = map.fog_distance() * fog_scale * render_scale * share
		RenderingServer.global_shader_parameter_set("er_fog_distance", fog_drawn)


## A pilot's own line of each packet (link.gd): the view it asks its spectators for, and in the headset the head's
## turn from the drone's camera (a quaternion), for the views that follow it
func own_line() -> String:
	var own := {"view": pilot_view}
	if xr != null:
		var turn: Quaternion = (camera.global_transform.basis.orthonormalized().inverse()
			* xr.head.global_transform.basis.orthonormalized()).get_rotation_quaternion()
		own["head"] = [turn.x, turn.y, turn.z, turn.w]
	return JSON.stringify(own)


func _process(delta: float) -> void:
	# (Loading a big scene's glTF lets frames go by before _ready has made the map and the text)
	if map == null or hud == null:
		return
	if flight_wanted and map.has_method("flight_state"):
		# (nothing logged till the pilot touches a control, fly.gd's handled; a test's --flight-log logs from the start)
		if flight_log == null and (camera.handled or Args.user().has("--flight-log")):
			begin_flight_log()
		if flight_log != null:
			log_flight(delta)
	var sends: bool = link != null and link.pilot
	if (record != null or sends) and map.has_method("flight_state"):
		# (the state's text as the map wrote it: its floats exact)
		var state: String = map.flight_state()
		if sends:
			link.send(state, map_path.get_file(), own_line())
		if record != null:
			recorded += delta
			record.store_string("{\"t\":%s,\"state\":%s}\n" % [recorded, state])
			if recorded - record_flushed >= 1.0:
				record_flushed = recorded
				record.flush()
	# A spectator on another map than its pilot's loads the pilot's, if it has it (asked for once a map)
	if link != null and not link.pilot and link.map_file != "" and link.map_file != map_path.get_file() \
			and link.map_file != map_asked:
		map_asked = link.map_file
		var path: String = "res://maps/".path_join(link.map_file)
		if FileAccess.file_exists(path):
			load_map(path)
			return
		push_warning("link: the pilot's map %s isn't among this machine's" % link.map_file)
	# A map with no picture yet gets one of its view a few seconds in (not a headless run's: it draws nothing)
	since_load += delta
	# (once a load, and of a map that streams its picture in, the Earth's tiles, once it has what its view takes)
	if not pictured and since_load >= THUMBNAIL_AFTER and (not map.has_method("settled") or map.settled()):
		pictured = true
		if not ui.is_open and DisplayServer.get_name() != "headless" and not ui.has_thumbnail():
			take_thumbnail()
	# The view's clip planes and lens, and the fog's distance, as the frame's flight and the map's tick left the drone
	# (this runs after both: process_priority): a surface map's loop or recenter rescales the world in its tick, and set
	# before it, both were a loop's factor off for that frame
	if xr == null:
		scale_view()
	camera.view(render_scale)
	# The camera the materials' MatCap is looked up from (look.gdshaderinc): the one the picture is drawn from, in the
	# headset the drone's (the light turns with the drone, as in Blender, never with the head)
	var looking: Camera3D = camera if xr != null else get_viewport().get_camera_3d()
	if looking != null:
		RenderingServer.global_shader_parameter_set("er_look_view", looking.global_transform.basis.orthonormalized().inverse())
	# A map of Google's tiles says whose they are, always (their terms), text shown or not
	var credit: String = map.attribution() if map.has_method("attribution") else ""
	if credit != attribution.text:
		attribution.text = credit
		# (its height fitted to its lines anew: a control grows to fit what it holds and never shrinks back)
		attribution.offset_top = attribution.offset_bottom
	if sky_material != null:
		# (set only when it changes: a sky material's change has its radiance map made again)
		var angle: float = map.pixel_angle() if map.has_method("pixel_angle") else 0.001
		if not is_equal_approx(angle, sky_pixel_angle):
			sky_pixel_angle = angle
			sky_material.set_shader_parameter("pixel_angle", angle)
	if not text_shown:
		return
	var pads := Pads.connected()
	var line := "no controller"
	if not pads.is_empty():
		var axes := []
		for a in range(8):
			axes.append("%d:%+.2f" % [a, Pads.position(pads[0], a)])
		line = "%s   %s" % [Input.get_joy_name(pads[0]), "  ".join(axes)]
		for stick in ["throttle", "yaw", "pitch", "roll"]:
			line += "\n%s on axis %d" % [stick, map.stick_axis(stick)] if stick == "throttle" else ", %s on %d" % [stick, map.stick_axis(stick)]
	readout.text = "%s   (N: next map, F1: hide these lines)\n%s\n%s" % [map_path.get_file().trim_suffix(".json").trim_suffix(".scene").trim_suffix(".earth").trim_suffix(".mandelbrot"), line, map.stats()]
