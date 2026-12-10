//! The Earth flown in Godot: the node ErEarth streams a 3D Tiles tileset (Google's Photorealistic 3D Tiles: the
//! eternal_return_earth crate, the add-on's tiles3d.py in Rust), draws what its view selects of it and flies the
//! engine's drone over its ground (drone::Drone: the core's physics and flight features), the same calls for the fly
//! script as the other maps' nodes. What the add-on's tools/export_earth.py wrote says where the drone starts, the
//! tiles' source and settings, the Earth's air and the scene's flight.
//!
//! The world is the tiles' own: ECEF meters in float64, so nothing loops and nothing's warped; up is the ellipsoid's
//! normal. Each tile is a mesh of float32 meters from its own center, hung under one stage node at its center's place
//! from a base point; the stage moves about the camera every frame, and the base moves to the camera when it's gone
//! REBASE clip starts from it (ErScene's way), so tiles don't jitter at any size the drone is.
//!
//! Auto scale measures the drone's height over the valley it's in, and a floor of the lens clip's reach holds it off
//! the ground (eternal_return_earth::flight). The Earth is selected as a surface map's floor is (map::Selection): a
//! click whose ray meets its tiles' ground or its ellipsoid within the clip end selects it, one at the sky lets go of
//! it, and so does letting go of the click with Auto Deselect; let go, nothing is measured (no auto scale, tidal lock,
//! gravity toward it or horizon level with it) and the drone flies free at its size, the floor still under it. The
//! air is the Earth's own whatever the drone's size (the Godot project's air.gdshaderinc, the add-on's FOG_SOURCE):
//! haze and clear air thinning with height, in each tile's material.
//!
//! Google's key: the environment's GOOGLE_MAPS_API_KEY, else ~/.config/eternal_return/google_maps_key, else
//! user://google_maps_key (the headset's: pushed there by hand, never in the project). It's never printed.
//!
//! A follower (the spectator view) takes a pilot's pose each frame (flight_state(), follow()) and flies nothing; it
//! streams its own tiles round it.

use crate::drone::GodotDrone;
use crate::drone::{self, DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use crate::map::{Live, Selection, configs, field, floats, ray_meets};
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_earth::content::Content;
use eternal_return_earth::flight::{BASE_LEAST, Ground, Settings};
use eternal_return_earth::geo::{V3, add, length, sub, times, unit, up_and_height};
use eternal_return_earth::tileset::{GOOGLE, Limits, MAX_HOLES, Tileset, View};
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Camera3D, INode3D, Image, ImageTexture, MeshInstance3D, Node3D, Os, ProjectSettings, RenderingServer,
    Shader, ShaderMaterial, XrServer,
};
use godot::prelude::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

/// The tiles are placed again about the camera when it's this many clip starts from where they were placed about
const REBASE: f64 = 1e3;
/// Seconds a frame spends making the GPU's meshes and textures of tiles that came in
const LOAD_BUDGET: f64 = 0.002;
/// The view's sides widened by this (of their tangents) for the selection, so a small turn still finds its edges'
/// tiles selected
const SELECT_MARGIN: f64 = 1.1;
/// The headset's view for the selection: its sides' tangents across and up (both eyes', and the head free to turn a
/// little before the next selection), and the tangent of half the height its pixels are counted over
pub(crate) const HEADSET_TANGENTS: (f64, f64) = (1.5, 1.35);
pub(crate) const HEADSET_HALF_HEIGHT: f64 = 1.1;
/// The headset's tiles' error, as many times the setting's: its eyes' pictures are some three times the screen's
/// pixels per angle (about 1,000 a unit of tangent to the screen's 350), and at the setting's 16 pixels it would draw
/// several times the tiles, each a draw call of its own, where a few hundred are what its processor draws at 72 frames
/// a second. At 2.5 times, about the detail per angle the screen shows.
const HEADSET_ERROR: f64 = 2.5;

/// A tile's material: its texture as it is (Google's tiles are unlit photographs), through the Earth's air
/// (air.gdshaderinc); both sides, as the add-on draws them. CLIP lines are the stand-in's: drawn only within its
/// holes' footprints (Tileset::hole_footprint()), three rows a hole: its center and first half length, its first axis
/// and second half length, its second axis.
const TILE: &str = "shader_type spatial;
render_mode unshaded, cull_disabled;
#include \"res://air.gdshaderinc\"
uniform sampler2D tile_color : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
varying float ground_height;
//CLIP varying vec3 tile_point;
//CLIP uniform vec4 holes[24];
void vertex() {
    ground_height = er_air_height((MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz, VIEW_MATRIX);
    //CLIP tile_point = VERTEX;
}
void fragment() {
    //CLIP bool missing = false;
    //CLIP for (int i = 0; i < 8; i++) {
    //CLIP     vec4 a = holes[3 * i];
    //CLIP     vec4 b = holes[3 * i + 1];
    //CLIP     vec4 c = holes[3 * i + 2];
    //CLIP     vec3 q = tile_point - a.xyz;
    //CLIP     missing = missing || (abs(dot(q, b.xyz)) <= a.w && abs(dot(q, c.xyz)) <= b.w);
    //CLIP }
    //CLIP if (!missing) {
    //CLIP     discard;
    //CLIP }
    ALBEDO = er_air_over(texture(tile_color, UV).rgb, VERTEX, ground_height);
}
";

/// A tile on the GPU: its node, its center (ECEF meters), its materials (one a part), and the holes it's clipped to
/// while it stands in for children not in yet
struct Shown {
    node: Gd<MeshInstance3D>,
    center: V3,
    materials: Vec<Gd<ShaderMaterial>>,
    holes: Option<Vec<usize>>,
    visible: bool,
}

/// The Earth's air (the add-on's sphere.fog_rows()): the fog's color (linear), how far you see at sea level (meters),
/// each channel's share of that distance its light gets (EXTINCTION), the haze's scale height, and the clear air's
/// extinction at sea level (per meter) and scale height
struct Air {
    color: [f64; 3],
    distance: f64,
    extinction: [f64; 3],
    haze_height: f64,
    clear: [f64; 3],
    clear_height: f64,
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErEarth {
    /// The exported map (its .earth.json)
    #[export]
    map_path: GString,
    /// A test's arguments (the run's own, as main.gd has them: in the headset they come from a file, which the
    /// command line here doesn't have): "--tiles=<source>" in place of the map's tiles; "--air-in-tick", the air set
    /// in the map's tick alone, as it was (tests/xr_air.gd shows what it did)
    #[export]
    test_args: PackedStringArray,
    /// The air's numbers as last given to the shaders (er_air: the eyes' height and distance from the center at the
    /// scale drawn, the far end's error): a test's (a running game can't read a shader's globals back)
    air_set: Vector4,
    /// ... and its way up (er_air_up); and the camera's place the tiles were last placed about (place())
    air_up: Vector3,
    placed_about: V3,
    /// ... and where in the world the camera the air is for was (er_air_at)
    air_at: Vector3,
    name: String,
    tiles: Option<Tileset>,
    ground: Ground,
    /// The tiles' screen-space error (pixels), and whether the view's motion counts
    error: f64,
    motion: bool,
    /// Auto scale by how far the nearest ground is (the settings' Scale By "surface"), else by the height over the
    /// valley level
    by_surface: bool,
    air: Air,
    stage: Option<Gd<Node3D>>,
    shown: HashMap<usize, Shown>,
    /// The tiles the latest selection shows
    visible: HashSet<usize>,
    origin: Option<V3>,
    shader: Option<Gd<Shader>>,
    clip_shader: Option<Gd<Shader>>,
    white: Option<Gd<ImageTexture>>,
    /// Whether the Earth is selected, and the configs a click and letting go of it apply
    selected: Selection,
    live: Live,
    host_clip_start: Option<f64>,
    /// The host's Detail (main.gd's, a share of 1): the tiles' error that much coarser
    detail: f64,
    drone: Drone,
    /// Whether the Earth follows a pilot's flight (follow(): the spectator view): the drone's pose is the pilot's,
    /// nothing flies it here and a click selects nothing; the tiles are this host's, streamed at its own Tile Error
    following: bool,
    /// How far the lens clip reaches over its clip start (its corners' distance: the view's tangents)
    corner: f64,
    /// The view's pixels per unit of its tangent (the screen-space error's scale), and the error the tiles are selected
    /// for there (the setting's; the headset's HEADSET_ERROR times it)
    pixels: f64,
    /// The headset's eyes off the drone's camera (the map's axes and units: set_eyes()); on the screen the spectators'
    /// camera's, off the drone, else zero
    eyes: V3,
    target: f64,
    attribution: String,
    /// Which selection the Earth is to the flight's features (look_from() makes it another: a jump)
    selection: u64,
    /// The camera's distance to the tiles' nearest ground (meters; None where none's loaded): the Altitude readout
    altitude: Option<f64>,
    spent: f64,
    ticks: u64,
    made: u64,
    base: Base<Node3D>,
}

/// What the drone flies over, for the core's features: the tiles' ground, and whether the Earth is selected
struct Around<'a> {
    tiles: &'a mut Tileset,
    ground: &'a mut Ground,
    clip_reach: f64,
    selection: u64,
    /// Whether auto scale measures how far the nearest ground is (the map's Scale By), not the height over the valley
    by_surface: bool,
    selected: bool,
}

impl Surroundings for Around<'_> {
    /// The Earth from p, while it's selected (let go, nothing): its center (zoom and orbit turn about it), and what
    /// auto scale, tidal lock, gravity and the horizon measure to: the point straight below, as far below as the
    /// nearest ground is from p whichever way it lies (Scale By's "surface": the distance auto scale's Mesh measures on
    /// any map; BASE_LEAST at least, and the height over the valley level where no ground is loaded), or as far as p
    /// is over the valley level ("valley"). Straight below either way, so down stays the Earth's for the horizon,
    /// tidal lock and gravity.
    fn measure(&mut self, p: V3) -> Option<Target> {
        if !self.selected {
            return None;
        }
        let up = up_and_height(p).0;
        let far = match self.by_surface {
            true => self.ground.surface_distance(self.tiles, p).map(|d| d.max(BASE_LEAST)),
            false => None,
        }
        .unwrap_or_else(|| self.ground.base_height(p));
        Some(Target {
            origin: [0.0; 3],
            nearest: Some(sub(p, times(up, far))),
            surface_only: true,
            rotation: [1.0, 0.0, 0.0, 0.0],
            selection: self.selection,
        })
    }

    /// With no floor (the floor setting 0), a step down through the ground stops at it (the add-on's
    /// sphere.crossing()): the ground under the step's start taken as level across it, the heights of its ends over it
    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        if self.ground.settings.floor > 0.0 {
            return None;
        }
        let start = self.ground.ground_height(self.tiles, a)?;
        let end = start + up_and_height(b).1 - up_and_height(a).1;
        (start > 0.0 && end <= 0.0).then_some((start, end))
    }

    /// The floor over the ground (flight::Ground::floor_move()), while the Earth is selected (let go, the drone flies
    /// through the ground, as through a surface map's): given as the point and distance whose keeping off moves the
    /// drone by exactly that move
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        if !self.selected {
            return None;
        }
        let movement = self.ground.floor_move(self.tiles, p, self.clip_reach)?;
        let far = length(movement);
        if far <= 0.0 || !far.is_finite() {
            return None;
        }
        // Off a point `off` back along the move from where it ends: the drone, off - far from it, is put off away
        let off = far + 1.0;
        Some((add(p, times(movement, 1.0 - off / far)), off))
    }
}

#[godot_api]
impl INode3D for ErEarth {
    fn init(base: Base<Node3D>) -> Self {
        ErEarth {
            map_path: GString::new(),
            test_args: PackedStringArray::new(),
            air_set: Vector4::ZERO,
            air_up: Vector3::ZERO,
            air_at: Vector3::ZERO,
            placed_about: [0.0; 3],
            name: String::new(),
            tiles: None,
            ground: Ground::new(Settings::default()),
            error: 16.0,
            motion: true,
            by_surface: true,
            air: Air {
                color: [0.114, 0.352, 0.913],
                distance: 23000.0,
                extinction: [0.349, 0.256, 0.179],
                haze_height: 1200.0,
                clear: [5.8e-6, 13.5e-6, 33.1e-6],
                clear_height: 8000.0,
            },
            stage: None,
            shown: HashMap::new(),
            visible: HashSet::new(),
            origin: None,
            shader: None,
            clip_shader: None,
            white: None,
            selected: Selection::new(&Value::Null),
            live: Live::none(),
            host_clip_start: None,
            detail: 1.0,
            drone: Drone::default(),
            following: false,
            corner: 2.3,
            pixels: 800.0,
            eyes: [0.0; 3],
            target: 16.0,
            attribution: String::new(),
            selection: 0,
            altitude: None,
            spent: 0.0,
            ticks: 0,
            made: 0,
            base,
        }
    }

    fn ready(&mut self) {
        if let Err(error) = self.load() {
            godot_error!("ErEarth: {error}");
        }
    }

    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        self.stream();
        self.place();
        self.set_air();
        self.spent += began.elapsed().as_secs_f64();
        self.ticks += 1;
    }

    fn exit_tree(&mut self) {
        // The air off for the next map's materials
        RenderingServer::singleton().global_shader_parameter_set("er_air", &Vector4::ZERO.to_variant());
    }
}

/// Google's key (never printed): the environment's, else the file in the user's configuration, else user://'s
fn google_key() -> Option<String> {
    let clean = |text: String| text.lines().next().map(|l| l.trim().to_string()).filter(|k| !k.is_empty());
    if let Some(key) = std::env::var("GOOGLE_MAPS_API_KEY").ok().and_then(clean) {
        return Some(key);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let path = std::path::Path::new(&home).join(".config/eternal_return/google_maps_key");
        if let Some(key) = std::fs::read_to_string(path).ok().and_then(clean) {
            return Some(key);
        }
    }
    crate::read_file("user://google_maps_key").ok().and_then(|b| String::from_utf8(b).ok()).and_then(clean)
}

impl ErEarth {
    fn load(&mut self) -> Result<(), String> {
        let path = self.map_path.to_string();
        let text = String::from_utf8(crate::read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        self.name = field(&data, "name")?.as_str().unwrap_or("earth").to_string();
        let camera: V3 = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        let number = |table: &str, name: &str, default: f64| {
            data.get(table).and_then(|t| t.get(name)).and_then(|x| x.as_f64()).unwrap_or(default)
        };
        let three = |table: &str, name: &str, default: [f64; 3]| -> [f64; 3] {
            data.get(table)
                .and_then(|t| t.get(name))
                .and_then(|v| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?]))
                .unwrap_or(default)
        };
        // The Earth's own settings, a group among the scene's (the panel's Earth section changes them as it does the
        // flight's: set_setting())
        let earth = serde_json::json!({
            "tiles_error": number("earth", "error", 16.0),
            "tiles_motion": data.pointer("/earth/motion").and_then(|m| m.as_bool()).unwrap_or(true),
            "tiles_scale_by": data.pointer("/earth/scale_by").and_then(|m| m.as_str()).unwrap_or("surface"),
            "tiles_valley": number("earth", "valley", 2.0),
            "tiles_floor": number("earth", "floor", 1.1),
            "tiles_base": number("earth", "base", -430.0),
        });
        self.air = Air {
            color: three("air", "color", self.air.color),
            distance: number("air", "distance", self.air.distance),
            extinction: three("air", "extinction", self.air.extinction),
            haze_height: number("air", "haze_height", self.air.haze_height),
            clear: three("air", "clear", self.air.clear),
            clear_height: number("air", "clear_height", self.air.clear_height),
        };
        // (selected, as its flight was exported: again from the start too)
        self.selected = Selection::new(&data);
        let mut scene = data.get("scene").filter(|s| s.is_object()).cloned();
        if let Some(groups) = scene.as_mut().and_then(|s| s.as_object_mut()) {
            groups.insert("earth".into(), earth);
        }
        self.live = Live::new(scene, data.get("rig").cloned().unwrap_or(Value::Null), configs(data.get("configs")), true);
        self.ground = Ground::new(Settings::default());
        self.apply_earth();
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErEarth: no drone to fly ({problem}): free flight only");
        }
        let scale = self.live.flight.as_ref().map_or(1.0, |f| f.drone_scale);
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, scale);
        self.drone.set_host_clip_start(self.host_clip_start);
        if self.tiles.is_some() {
            // The map again from its start (restart()): the tiles it has stay
            return Ok(());
        }
        // The tiles: Google's, or a tileset's URL or path (Godot's res:// and user:// as the files they are)
        let mut source = field(&data, "tiles")?.as_str().ok_or("the tiles' source")?.to_string();
        if source.starts_with("res://") || source.starts_with("user://") {
            source = ProjectSettings::singleton().globalize_path(&source).to_string();
        }
        // A test's --tiles=<source> in place of the map's; "synthetic": a small made-up tileset about where the drone
        // starts, written into the user's folder (eternal_return_earth::synthetic: no network, no Google)
        for argument in Os::singleton().get_cmdline_user_args().as_slice().iter().chain(self.test_args.as_slice()) {
            if let Some(other) = argument.to_string().strip_prefix("--tiles=") {
                source = other.to_string();
            }
        }
        if source == "synthetic" {
            let folder = ProjectSettings::singleton().globalize_path("user://synthetic_tiles").to_string();
            let (lat, lon, _) = eternal_return_earth::geo::geodetic(camera);
            source = eternal_return_earth::synthetic::write(std::path::Path::new(&folder), (lat.to_degrees(), lon.to_degrees()), 2.0, 7)?;
        }
        let key = if source == GOOGLE { google_key() } else { None };
        if source == GOOGLE && key.is_none() {
            godot_warn!("ErEarth: no Google Maps key (GOOGLE_MAPS_API_KEY, ~/.config/eternal_return/google_maps_key or user://google_maps_key)");
        }
        // The headset's processor is a phone's: fewer connections, and less kept
        let headset = Os::singleton().has_feature("android");
        let limits = if headset {
            Limits { workers: 24, decoders: 2, in_flight: 32, memory: 400_000_000 }
        } else {
            Limits::default()
        };
        self.tiles = Some(Tileset::new(&source, key, limits));
        let mut stage = Node3D::new_alloc();
        self.base_mut().add_child(&stage);
        stage.set_name("tiles");
        self.stage = Some(stage);
        let mut shader = Shader::new_gd();
        shader.set_code(TILE);
        self.shader = Some(shader);
        let mut clip = Shader::new_gd();
        clip.set_code(&TILE.replace("//CLIP ", ""));
        self.clip_shader = Some(clip);
        let pixel = PackedByteArray::from([255u8, 255, 255, 255].as_slice());
        self.white = Image::create_from_data(1, 1, false, Format::RGBA8, &pixel).and_then(|i| ImageTexture::create_from_image(&i));
        let (lat, lon, height) = eternal_return_earth::geo::geodetic(camera);
        godot_print!(
            "ErEarth: {} (tiles {}, over {:.4}, {:.4} at {:.0} m, drone {:.3e} m)",
            self.name,
            if source == GOOGLE { "Google's" } else { source.as_str() },
            lat.to_degrees(),
            lon.to_degrees(),
            height,
            scale
        );
        Ok(())
    }

    /// The Earth's own settings as they are now (the settings' "earth" group) taken up: the tiles' error and whether
    /// motion counts, the valley's reach, the floor and the lowest level
    fn apply_earth(&mut self) {
        let Some(earth) = self.live.settings.get("earth") else { return };
        let number = |name: &str, default: f64| earth.get(name).and_then(|x| x.as_f64()).unwrap_or(default);
        self.error = number("tiles_error", 16.0).clamp(1.0, 1024.0);
        self.motion = earth.get("tiles_motion").and_then(|m| m.as_bool()).unwrap_or(true);
        self.by_surface = earth.get("tiles_scale_by").and_then(|m| m.as_str()) != Some("valley");
        self.ground.settings = Settings {
            base: number("tiles_base", -430.0),
            valley: number("tiles_valley", 2.0),
            floor: number("tiles_floor", 1.1),
        };
    }

    /// The view the tiles are selected for: the camera drawn from (the screen's, or the headset's head), from the
    /// drone's place (the screen's moved by its eyes: the spectators' chase view)
    fn view(&mut self) -> Option<View> {
        let camera: Gd<Camera3D> = self.base().get_viewport()?.get_camera_3d()?;
        let basis = camera.get_global_transform().basis;
        let (right, above, ahead) = (unit(map_axes(basis.col_a())), unit(map_axes(basis.col_b())), unit(map_axes(-basis.col_c())));
        let headset = XrServer::singleton().find_interface("OpenXR").filter(|x| x.is_initialized());
        let headset_view = headset.is_some();
        let (tangent_x, tangent_y, pixels) = match headset {
            Some(xr) => {
                let size = xr.get_render_target_size();
                (HEADSET_TANGENTS.0, HEADSET_TANGENTS.1, 0.5 * size.y as f64 / HEADSET_HALF_HEIGHT)
            }
            None => {
                let size = self.base().get_viewport()?.get_visible_rect().size;
                let aspect = (size.x / size.y.max(1.0)) as f64;
                let half = (0.5 * camera.get_fov() as f64).to_radians().tan();
                // (fly.gd keeps the lens's width: the field of view is across)
                let (x, y) = if camera.get_keep_aspect_mode() == godot::classes::camera_3d::KeepAspect::WIDTH {
                    (half, half / aspect)
                } else {
                    (half * aspect, half)
                };
                (x, y, 0.5 * size.y as f64 / y)
            }
        };
        self.corner = (1.0 + tangent_x * tangent_x + tangent_y * tangent_y).sqrt();
        self.pixels = pixels;
        self.target = self.error * if headset_view { HEADSET_ERROR } else { 1.0 } / self.detail;
        let side = |axis: V3, tangent: f64, sign: f64| -> [f64; 4] {
            let n = unit(add(times(ahead, tangent * SELECT_MARGIN), times(axis, sign)));
            [n[0], n[1], n[2], 0.0]
        };
        let far = self.drone.shown_clip().1;
        let planes = vec![
            side(right, tangent_x, 1.0),
            side(right, tangent_x, -1.0),
            side(above, tangent_y, 1.0),
            side(above, tangent_y, -1.0),
            [-ahead[0], -ahead[1], -ahead[2], far],
        ];
        // From where the screen's camera is: off the drone's by the eyes (the spectators' chase view stands behind it).
        // The headset's tiles are chosen from the drone's, its head covered by their margin (HEADSET_TANGENTS)
        let eyes = if headset_view { [0.0; 3] } else { self.eyes };
        Some(View { camera: add(self.drone.shown().position, eyes), forward: ahead, planes, k: pixels, target: self.target })
    }

    /// A tile that came in made its node: a mesh of its parts in Godot's axes from its center, each part's texture in
    /// a material of its own; hidden until a selection shows it
    fn make(&mut self, index: usize, content: &Content) {
        let (Some(stage), Some(shader)) = (self.stage.as_mut(), self.shader.as_ref()) else { return };
        let mut mesh = ArrayMesh::new_gd();
        let mut materials = Vec::new();
        for part in &content.parts {
            let vertices: Vec<Vector3> = part.positions.iter().map(|p| Vector3::new(p[0], p[2], -p[1])).collect();
            let uv: Vec<Vector2> = part.uv.iter().map(|t| Vector2::new(t[0], t[1])).collect();
            let indices: Vec<i32> = part.triangles.iter().flat_map(|t| [t[0] as i32, t[1] as i32, t[2] as i32]).collect();
            let mut arrays = VarArray::new();
            arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
            arrays.set(ArrayType::VERTEX.ord() as usize, &PackedVector3Array::from(vertices.as_slice()).to_variant());
            arrays.set(ArrayType::TEX_UV.ord() as usize, &PackedVector2Array::from(uv.as_slice()).to_variant());
            arrays.set(ArrayType::INDEX.ord() as usize, &PackedInt32Array::from(indices.as_slice()).to_variant());
            mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
            let texture = part
                .pixels
                .as_ref()
                .and_then(|p| {
                    let bytes = PackedByteArray::from(p.rgba.as_slice());
                    Image::create_from_data(p.width as i32, p.height as i32, true, Format::RGBA8, &bytes)
                })
                .and_then(|image| ImageTexture::create_from_image(&image))
                .or_else(|| self.white.clone());
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(shader);
            if let Some(texture) = texture {
                material.set_shader_parameter("tile_color", &texture.to_variant());
            }
            let surface = mesh.get_surface_count() - 1;
            mesh.surface_set_material(surface, &material);
            materials.push(material);
        }
        let mut node = MeshInstance3D::new_alloc();
        node.set_mesh(&mesh);
        node.set_visible(false);
        if let Some(o) = self.origin {
            node.set_position(godot_axes(sub(content.center, o)));
        }
        stage.add_child(&node);
        self.shown.insert(index, Shown { node, center: content.center, materials, holes: None, visible: false });
        self.made += 1;
    }

    /// A frame's streaming: the tiles dropped freed, those that came in made (within LOAD_BUDGET), the view's
    /// selection made or kept, and what it shows shown
    fn stream(&mut self) {
        let Some(mut tiles) = self.tiles.take() else { return };
        for index in tiles.dropped() {
            if let Some(mut gone) = self.shown.remove(&index) {
                gone.node.queue_free();
            }
            self.visible.remove(&index);
        }
        let began = Instant::now();
        let mut came: Vec<(usize, Content)> = Vec::new();
        // (taken one at a time: each is made before the next is asked for, within the budget)
        loop {
            let mut one = true;
            let taken = tiles.take_results(
                &mut || std::mem::take(&mut one) && began.elapsed().as_secs_f64() < LOAD_BUDGET,
                &mut |index, content| came.push((index, content.clone())),
            );
            for (index, content) in came.drain(..) {
                if let Some(mut old) = self.shown.remove(&index) {
                    old.node.queue_free();
                }
                self.make(index, &content);
            }
            // (a result with no tile to make, a tileset's or one no longer wanted, isn't the last one in)
            if taken == 0 || began.elapsed().as_secs_f64() >= LOAD_BUDGET {
                break;
            }
        }
        if let Some(view) = self.view() {
            // The drone's distance to the ground (searched again only as the drone moves): the Altitude readout's,
            // and what the tiles select the ground around the drone by
            self.altitude = self.ground.surface_distance(&mut tiles, self.drone.shown().position);
            let around = self.altitude.map_or(0.0, |d| d.max(0.0));
            // How far the view may move before it's selected for again: a share of the drone's distance to the ground
            // (under the ground, or with none loaded below: of its distance to the nearest tile selected)
            let nearest = if around > 0.0 {
                around
            } else {
                tiles.nearest_selected(view.camera).unwrap_or_else(|| up_and_height(view.camera).1.abs().max(1.0))
            };
            if tiles.selection(&view, nearest, around, self.motion) {
                self.show(&tiles);
            }
        }
        self.tiles = Some(tiles);
    }

    /// The latest selection shown: its tiles visible, its stand-ins clipped to their holes, the rest hidden
    fn show(&mut self, tiles: &Tileset) {
        let Some(selection) = tiles.latest() else { return };
        let mut visible: HashSet<usize> = HashSet::with_capacity(selection.draw.len() + selection.fallbacks.len());
        for index in &selection.draw {
            visible.insert(*index);
            if let Some(tile) = self.shown.get_mut(index)
                && tile.holes.take().is_some()
                && let Some(shader) = self.shader.as_ref()
            {
                for material in tile.materials.iter_mut() {
                    material.set_shader(shader);
                }
            }
        }
        for (index, holes) in &selection.fallbacks {
            visible.insert(*index);
            let Some(tile) = self.shown.get_mut(index) else { continue };
            if tile.holes.as_ref() == Some(holes) {
                continue;
            }
            let mut rows: Vec<Vector4> = vec![Vector4::new(0.0, 0.0, 0.0, -1.0); 3 * MAX_HOLES];
            for (k, hole) in holes.iter().take(MAX_HOLES).enumerate() {
                let f = tiles.hole_footprint(tile.center, *hole);
                // (in Godot's axes, as the tile's mesh is)
                let turned = |v: [f32; 3]| [v[0], v[2], -v[1]];
                let (c, a, b) = (turned(f.center), turned(f.axes[0]), turned(f.axes[1]));
                rows[3 * k] = Vector4::new(c[0], c[1], c[2], f.halves[0]);
                rows[3 * k + 1] = Vector4::new(a[0], a[1], a[2], f.halves[1]);
                rows[3 * k + 2] = Vector4::new(b[0], b[1], b[2], 0.0);
            }
            let rows = PackedVector4Array::from(rows.as_slice());
            if let Some(shader) = self.clip_shader.as_ref() {
                for material in tile.materials.iter_mut() {
                    if tile.holes.is_none() {
                        material.set_shader(shader);
                    }
                    material.set_shader_parameter("holes", &rows.to_variant());
                }
            }
            tile.holes = Some(holes.clone());
        }
        for index in self.visible.difference(&visible) {
            if let Some(tile) = self.shown.get_mut(index)
                && tile.visible
            {
                tile.node.set_visible(false);
                tile.visible = false;
                // (a stand-in hidden is a plain tile again: by the time it's shown, its holes' rows may be other
                // nodes', and the same numbers would keep the old footprints)
                if tile.holes.take().is_some()
                    && let Some(shader) = self.shader.as_ref()
                {
                    for material in tile.materials.iter_mut() {
                        material.set_shader(shader);
                    }
                }
            }
        }
        for index in &visible {
            if let Some(tile) = self.shown.get_mut(index)
                && !tile.visible
            {
                tile.node.set_visible(true);
                tile.visible = true;
            }
        }
        self.visible = visible;
        self.attribution = tiles.attribution();
    }

    /// The tiles about the camera shown: the stage moved, the tiles placed again when the camera's far from where
    /// they were placed about
    fn place(&mut self) {
        let shown = self.drone.shown().position;
        self.placed_about = shown;
        let reach = REBASE * self.drone.features.clip_start;
        if self.origin.is_none_or(|o| !(length(sub(o, shown)) <= reach)) {
            for tile in self.shown.values_mut() {
                tile.node.set_position(godot_axes(sub(tile.center, shown)));
            }
            self.origin = Some(shown);
        }
        if let (Some(stage), Some(o)) = (self.stage.as_mut(), self.origin) {
            stage.set_position(godot_axes(sub(o, shown)));
        }
    }

    /// The air's global uniforms for this frame (air.gdshaderinc), in drawn units (the node's scale: the headset draws
    /// the map at 1 / the drone's size): the camera's height and its distance from the Earth's center, the far end's
    /// height error per unit of distance, the way up (Godot's axes), and each layer's extinction at the ground and
    /// scale height. The clear air never more than the whole fog, so a fog distance past the clear air's own still
    /// thins it all away.
    fn set_air(&mut self) {
        let per_meter = self.base().get_scale().x as f64;
        // From the eyes, not the drone's camera: a head a step off the camera is thousands of kilometers off it once
        // the drone is the size of a continent, and the sky's planet (the rays that meet the ground: earth_sky.gdshader)
        // stood a whole disc beside the tiles' globe
        let camera = add(self.drone.shown().position, self.eyes);
        let (up, height) = up_and_height(camera);
        let mut server = RenderingServer::singleton();
        let fit = |x: f64| x.clamp(-1e30, 1e30) as f32;
        let a = &self.air;
        let fog: Vec<f64> = a.extinction.iter().map(|e| 1.0 / (a.distance * e)).collect();
        let clear: Vec<f64> = (0..3).map(|c| a.clear[c].min(fog[c])).collect();
        let haze: Vec<f64> = (0..3).map(|c| fog[c] - clear[c]).collect();
        let row = |layer: &[f64], scale_height: f64| {
            Vector4::new(fit(layer[0] / per_meter), fit(layer[1] / per_meter), fit(layer[2] / per_meter), fit(scale_height * per_meter))
        };
        let error = self.target / self.pixels.max(1.0);
        self.air_set = Vector4::new(fit(height * per_meter), fit((length(camera) * per_meter).min(1e18)), fit(error), 1.0);
        server.global_shader_parameter_set("er_air", &self.air_set.to_variant());
        self.air_up = godot_axes(up);
        server.global_shader_parameter_set("er_air_up", &self.air_up.to_variant());
        // Where that camera is in the world: the view's own (the headset's head, the drone's camera on a screen)
        if let Some(camera) = self.base().get_viewport().and_then(|view| view.get_camera_3d()) {
            self.air_at = camera.get_global_position();
            server.global_shader_parameter_set("er_air_at", &self.air_at.to_variant());
        }
        server.global_shader_parameter_set("er_air_haze", &row(&haze, a.haze_height).to_variant());
        server.global_shader_parameter_set("er_air_clear", &row(&clear, a.clear_height).to_variant());
        server.global_shader_parameter_set(
            "er_air_color",
            &Vector3::new(a.color[0] as f32, a.color[1] as f32, a.color[2] as f32).to_variant(),
        );
    }

    /// A frame of dt: Select Nearest's selection, the valley level followed (the floor stands on it, the Earth selected
    /// or not), then the drone flown by the raw axes and the keyboard's overrides (Drone::frame()) over the tiles'
    /// ground; a follower's, nothing
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        if self.following || self.tiles.is_none() {
            return;
        }
        self.selected.nearest(&mut self.live);
        let (Ok(flight), Some(tiles)) = (self.live.flight.as_ref(), self.tiles.as_mut()) else { return };
        self.ground.follow_base(tiles, self.drone.pose.position);
        let clip_reach = self.drone.features.clip_start * self.corner;
        let mut around = Around {
            tiles,
            ground: &mut self.ground,
            clip_reach,
            selection: self.selection,
            by_surface: self.by_surface,
            selected: self.selected.on,
        };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let state = drone::read_state(text, "earth", &self.name)?;
        // Where the last state had the drone (in the same world: the Earth's never changes)
        let was = self.following.then(|| self.drone.shown().position);
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        self.following = true;
        self.selected.follow(&mut self.live, &state);
        // A jump (the first state followed, one from a standing start, or states lost or late: the drone more than
        // DRONE_HEIGHT of its meters from where the last state had it): the view's motion forgotten, by which the
        // tiles' selection leaves out the detail it smears. Measured across the jump, it was a flight of the jump's
        // length in a frame, and the selections till it had died down loaded nothing finer than what was in already.
        let shown = self.drone.shown();
        if !was.is_some_and(|p| length(sub(shown.position, p)) <= DRONE_HEIGHT * shown.scale)
            && let Some(tiles) = self.tiles.as_mut()
        {
            tiles.forget_motion();
        }
        Ok(())
    }
}

#[godot_api]
impl ErEarth {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (ErSurfaceMap.fly_controls())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
    }

    /// Free flight: the camera moved by delta (Godot's axes, meters), then a frame of dt with the controls at rest
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if self.following {
            return;
        }
        self.drone.moved(map_axes(delta));
        self.fly_frame(&[], &BTreeMap::new(), dt);
    }

    /// The flight as drawn now, for a follower (the spectator view): one line of JSON (drone::flight_state()). The
    /// Earth's world never changes (null: ECEF meters, nothing loops), and its selection is the map's name while it's
    /// selected: the pose and the selection are all. What else the frame is drawn by is the follower's own: its tiles,
    /// streamed at its own Tile Error and Detail, and the air's uniforms, worked out from its camera (the pose) and its
    /// own eyes; Scale By, the valley level and the floor only change how the pilot flies.
    #[func]
    fn flight_state(&self) -> GString {
        let selected = self.selected.name(&self.name);
        GString::from(drone::flight_state("earth", &self.name, &self.drone, Value::Null, selected).as_str())
    }

    /// The Earth made to follow a pilot's flight state (flight_state()'s, the pilot's each frame): "" if it's taken,
    /// else what's wrong with it. The drone held at the pilot's pose (drone::Drone::follow()), the Earth selected as
    /// the pilot's is (its scaling config applied as a click applies it); from then on nothing flies it here. The
    /// tiles stream round it as ever, at this host's own Tile Error, the view's motion forgotten at a jump.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// The click pressed (the add-on's click()): the Earth selected if the view points at it within the clip end, its
    /// scaling config applied again: a ray from the camera along the view meets the tiles' ground (the drawn tiles'
    /// surfaces, as the ground straight down is found), or else the ellipsoid (sphere traced by the height over it,
    /// the planet the sky draws where no tile is: ahead of a camera over it). At the sky, nothing selected. A
    /// follower's selection is its pilot's (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let (Ok(flight), Some(tiles)) = (self.live.flight.as_ref(), self.tiles.as_mut()) else { return };
        if self.following {
            return;
        }
        let (from, way) = (self.drone.shown().position, self.drone.view(Some(flight)));
        let reach = self.drone.features.clip_end;
        let ground = tiles.ground(from, way).is_some_and(|t| t > 0.0 && t <= reach);
        let hit = ground
            || up_and_height(from).1 > 0.0 && ray_meets(from, way, reach, |p| Some(up_and_height(p).1));
        self.selected.click(&mut self.live, hit);
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, the Earth let go and the scene's default
    /// config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        if !self.following {
            self.selected.release(&mut self.live);
        }
    }

    /// The selected object's name: the map's while the Earth is selected, else ""
    #[func]
    fn selected_name(&self) -> GString {
        GString::from(self.selected.name(&self.name).unwrap_or_default())
    }

    /// The camera's horizontal field of view (degrees: the scene's lens), 0 if none
    #[func]
    fn fov(&self) -> f64 {
        self.live.flight.as_ref().ok().and_then(|f| f.fov).unwrap_or(0.0)
    }

    #[func]
    fn click_axis(&self) -> i64 {
        self.live.flight.as_ref().ok().and_then(|f| f.click).unwrap_or(-1)
    }

    #[func]
    fn click_pressed(&self, raw: f64) -> bool {
        let Ok(f) = self.live.flight.as_ref() else { return false };
        eternal_return_core::features::control_position(raw, f.click_invert, true, f.click_centered, f.click_deadzone)
            > 0.5
    }

    /// How far the camera is over the valley level (meters): what auto scale measures
    #[func]
    fn height(&self) -> f64 {
        self.ground.base_height(self.drone.shown().position)
    }

    /// The drone's size: meters a drone meter (its shown pose's scale)
    #[func]
    fn drone_scale(&self) -> f64 {
        self.drone.shown().scale
    }


    /// The view's size: world units a meter of the viewer's (the drone's times its camera's own, the Camera

    /// control's): the host draws the map at one over it

    #[func]

    fn view_scale(&self) -> f64 {

        self.drone.view_scale()

    }

    #[func]
    fn clip_start(&self) -> f64 {
        self.drone.shown_clip().0
    }

    /// The host's clip start (drone meters, Godot's own), in place of the scene's
    #[func]
    fn set_clip_start(&mut self, drone_meters: f64) {
        self.host_clip_start = (drone_meters > 0.0).then_some(drone_meters);
        self.drone.set_host_clip_start(self.host_clip_start);
    }

    #[func]
    fn clip_end(&self) -> f64 {
        self.drone.shown_clip().1
    }

    /// The way up at the camera (Godot's axes)
    #[func]
    fn up(&self) -> Vector3 {
        godot_axes(up_and_height(self.drone.shown().position).0)
    }

    /// The controller axis a control is mapped to (a flight stick or a feature control), -1 for none
    #[func]
    fn stick_axis(&self, stick: GString) -> i64 {
        let Ok(f) = self.live.flight.as_ref() else { return -1 };
        let name = stick.to_string();
        crate::stick_index(&name)
            .and_then(|i| f.axes[i])
            .or_else(|| f.controls.iter().find(|(n, _)| *n == name).and_then(|(_, c)| c.axis))
            .unwrap_or(-1)
    }

    #[func]
    fn has_flight(&self) -> bool {
        self.live.flight.is_ok()
    }

    #[func]
    fn camera_basis(&self) -> Basis {
        self.drone.camera_basis(self.live.flight.as_ref().ok())
    }

    /// The sky's color where there's no air to see (space)
    #[func]
    fn background(&self) -> Color {
        Color::from_rgba(0.0, 0.0, 0.0, 1.0)
    }

    #[func]
    fn settings_json(&self) -> GString {
        GString::from(
            if self.live.settings.is_null() { String::new() } else { self.live.settings.to_string() }.as_str(),
        )
    }

    #[func]
    fn defaults_json(&self) -> GString {
        GString::from(self.live.defaults().map(|d| d.to_string()).unwrap_or_default().as_str())
    }

    #[func]
    fn fill_settings(&mut self, defaults: GString) {
        if let Ok(defaults) = serde_json::from_str(&defaults.to_string()) {
            self.live.fill(&defaults);
            self.apply_earth();
        }
    }

    #[func]
    fn set_setting(&mut self, group: GString, prop: GString, value: GString) -> GString {
        let result = serde_json::from_str(&value.to_string())
            .map_err(|e| e.to_string())
            .and_then(|v| self.live.set(&group.to_string(), &prop.to_string(), v));
        self.apply_earth();
        GString::from(result.err().unwrap_or_default().as_str())
    }

    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): straight down, else with the Earth let go
    /// the drone's gravity
    #[func]
    fn horizon_down(&self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The air's numbers as last given to the shaders (set_air()), for tests/xr_air.gd
    #[func]
    fn air(&self) -> Vector4 {
        self.air_set
    }

    /// The air's way up as last given to the shaders (Godot's axes), for tests/xr_air.gd
    #[func]
    fn air_up(&self) -> Vector3 {
        self.air_up
    }

    /// Where in the world the camera the air's numbers are for was (er_air_at), for tests/xr_air.gd
    #[func]
    fn air_at(&self) -> Vector3 {
        self.air_at
    }

    /// Where the Earth's center is as the tiles are placed, in the node's own space (meters from the camera the
    /// tiles were placed about, Godot's axes): the node's transform takes it to where the globe is drawn
    #[func]
    fn center_placed(&self) -> Vector3 {
        godot_axes([-self.placed_about[0], -self.placed_about[1], -self.placed_about[2]])
    }

    /// How far the eyes are from the Earth's center as the map is drawn now (meters times the scale it's drawn at):
    /// what the air's distance must be this frame (tests/xr_air.gd)
    #[func]
    fn eyes_from_center(&self) -> f64 {
        length(add(self.drone.shown().position, self.eyes)) * self.base().get_scale().x as f64
    }

    /// Where the headset's eyes are off the drone's camera (meters, Godot's axes; xr.gd's, each frame): the air and the
    /// sky are worked out from there (set_air())
    #[func]
    fn set_eyes(&mut self, eyes: Vector3) {
        let e = map_axes(eyes);
        self.eyes = if e.iter().all(|x| x.is_finite()) { e } else { [0.0; 3] };
        // The air again, for this frame's eyes and the scale the map is drawn at now: xr.gd places the head and
        // scales the map last in the frame, after process() set the air from the frame before's. At rest the two are
        // the same; with the drone's size changing (a fast flight under auto scale: some percent a frame) the sky's
        // planet was that much bigger or smaller than the tiles' globe and a share of the head's offset beside it
        // (the user's blue orb beside the Earth, 6 December 2026: a disc 8% wider, 15% of its radius off)
        if !self.test_args.as_slice().iter().any(|a| a.to_string() == "--air-in-tick") {
            self.set_air();
        }
    }

    /// The horizon's down from the camera moved by eyes (meters, Godot's axes: the headset's eyes off the drone's
    /// camera)
    #[func]
    fn horizon_down_from(&self, eyes: Vector3) -> Vector3 {
        let Ok(flight) = self.live.flight.as_ref() else { return Vector3::ZERO };
        let e = map_axes(eyes);
        let at = add(self.drone.shown().position, e);
        let up = up_and_height(at).0;
        let below = sub(at, times(up, self.ground.base_height(at)));
        let target = self.selected.on.then_some(([0.0; 3], Some(below)));
        self.drone.horizon_down(flight, &flight.features, target, e).map_or(Vector3::ZERO, godot_axes)
    }

    /// The drone's velocity (Godot's axes, drone meters a second): the HUD's velocity marker
    #[func]
    fn velocity(&self) -> Vector3 {
        godot_axes(self.drone.velocity())
    }

    /// The Earth's sky for main.gd: its air's color, and that it's the Earth's (drawn by earth_sky.gdshader from the
    /// air's uniforms)
    #[func]
    fn sky(&self) -> VarDictionary {
        let mut out = VarDictionary::new();
        let c = self.air.color;
        out.set("color", Color::from_rgba(c[0] as f32, c[1] as f32, c[2] as f32, 1.0));
        out.set("earth", true);
        out
    }

    /// No fog by the drone's size: the air is the Earth's own (set_air())
    #[func]
    fn fog_distance(&self) -> f64 {
        0.0
    }

    #[func]
    fn readouts(&self) -> GString {
        GString::from(
            self.live.flight.as_ref().map(|f| self.drone.readouts_over(f, self.altitude)).unwrap_or_default().as_str(),
        )
    }

    /// Radians a pixel of the view spans, about (the sky's stars are a pixel or two)
    #[func]
    fn pixel_angle(&self) -> f64 {
        1.0 / self.pixels.max(1.0)
    }

    /// The attribution Google's terms require: Google's name, then the data providers of the tiles shown; or what's
    /// wrong with the tiles
    #[func]
    fn attribution(&self) -> GString {
        let Some(tiles) = self.tiles.as_ref() else { return GString::new() };
        let mut text = String::from(if tiles.google { "Google" } else { "3D Tiles" });
        // (the providers but Google itself, named first)
        let providers: Vec<&str> = self.attribution.split("; ").filter(|p| !p.is_empty() && *p != "Google").collect();
        if !providers.is_empty() {
            text = format!("{text}  ·  {}", providers.join("; "));
        }
        if let Some(error) = tiles.error_message.as_ref().filter(|_| self.visible.is_empty()) {
            text = format!("{text}  ·  {error}");
        }
        GString::from(text.as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let camera = self.drone.shown().position;
        let (lat, lon, height) = eternal_return_earth::geo::geodetic(camera);
        let info = self.tiles.as_ref().map(|t| t.info()).unwrap_or_default();
        let latest = self.tiles.as_ref().and_then(|t| t.latest());
        let complete = latest.is_some_and(|s| s.complete);
        let stand_ins = latest.map_or(0, |s| s.fallbacks.len());
        GString::from(
            format!(
                "drone x{:.3e} at {:.4}, {:.4}, {:.0} m ({:.0} m over the valley level {:.0}), {} shown ({stand_ins} standing in){}, {info}, {} made, tick {:.2} ms",
                self.drone.pose.scale,
                lat.to_degrees(),
                lon.to_degrees(),
                height,
                self.ground.base_height(camera),
                self.ground.base(),
                self.visible.len(),
                if complete { "" } else { " (holes)" },
                self.made,
                ms
            )
            .as_str(),
        )
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        GString::from(format!("camera ({:.3}, {:.3}, {:.3}) x{:.4e}", c[0], c[1], c[2], self.drone.pose.scale).as_str())
    }

    /// The drone put over a latitude and longitude (degrees) at a height over the ellipsoid (meters), its camera
    /// looking heading degrees east of north and pitch degrees over the horizon (under it: negative), its size kept in
    /// step with its height as auto scale would have it
    #[func]
    fn look_from(&mut self, latitude: f64, longitude: f64, height: f64, heading: f64, pitch: f64) {
        use eternal_return_core::physics::quat_multiply;
        let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
        let at = eternal_return_earth::geo::ecef(lat, lon, height);
        let east = [-lon.sin(), lon.cos(), 0.0];
        let north = [-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos()];
        let up = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
        let (sh, ch) = heading.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let level = add(times(north, ch), times(east, sh));
        let right = sub(times(east, ch), times(north, sh));
        let view = add(times(level, cp), times(up, sp));
        let above = sub(times(up, cp), times(level, sp));
        // The camera's rotation: its x to the right, its y above, its -z the view (as a quaternion w, x, y, z)
        let m = [[right[0], above[0], -view[0]], [right[1], above[1], -view[1]], [right[2], above[2], -view[2]]];
        let trace = m[0][0] + m[1][1] + m[2][2];
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [0.25 * s, (m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s]
        } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            [(m[2][1] - m[1][2]) / s, 0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s]
        } else if m[1][1] > m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            [(m[0][2] - m[2][0]) / s, (m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s]
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            [(m[1][0] - m[0][1]) / s, (m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s]
        };
        let c = self.live.flight.as_ref().map_or([1.0, 0.0, 0.0, 0.0], |f| f.camera);
        let before = self.ground.base_height(self.drone.pose.position);
        self.drone.pose.position = at;
        self.drone.pose.orientation = quat_multiply(q, [c[0], -c[1], -c[2], -c[3]]);
        self.drone.pose.frame = [1.0, 0.0, 0.0, 0.0];
        // (the valley level there isn't known yet: over the lowest, till the tiles are in)
        self.ground = Ground::new(self.ground.settings);
        let after = self.ground.base_height(at);
        // Another selection to the flight's features: a jump, not flight (tidal lock and auto scale start over from
        // here, the drone sized for its height)
        self.selection += 1;
        self.drone.rescale_about_camera(after / before);
        self.origin = None;
    }

    /// The host's Detail (a share of 1, main.gd's: the panel's): the tiles' error that much bigger, so fewer and
    /// coarser tiles (as a surface map's levels are drawn out to that share of their cells)
    #[func]
    fn set_detail(&mut self, share: f64) {
        self.detail = if share.is_finite() { share.clamp(0.05, 1.0) } else { 1.0 };
    }

    /// The map flown again from its start, as it was loaded (the panel's Back to Start), on the tiles it has: a new
    /// node's tileset is a new session of Google's, the one request it bills, and every tile loaded again. Whether
    /// it could (its file read again).
    #[func]
    fn restart(&mut self) -> bool {
        if self.tiles.is_none() {
            return false;
        }
        // (a jump, not flight: another selection to the flight's features, the picture placed anew)
        self.selection += 1;
        self.origin = None;
        match self.load() {
            Ok(()) => true,
            Err(error) => {
                godot_error!("ErEarth: {error}");
                false
            }
        }
    }

    /// How far the camera is from the tiles' nearest ground (meters; negative under it, NaN where none's loaded): a
    /// test's measure
    #[func]
    fn ground_distance(&mut self) -> f64 {
        let at = self.drone.shown().position;
        match self.tiles.as_mut() {
            Some(tiles) => self.ground.surface_distance(tiles, at).unwrap_or(f64::NAN),
            None => f64::NAN,
        }
    }

    /// How many tiles the latest selection shows (a test's measure)
    #[func]
    fn tiles_shown(&self) -> i64 {
        self.visible.len() as i64
    }

    /// Whether the latest selection covers the view and wants nothing more loaded
    #[func]
    fn settled(&self) -> bool {
        self.tiles.as_ref().is_some_and(|t| t.latest().is_some_and(|s| s.complete && s.wanted() == 0) && t.requests().1 == 0)
    }
}
