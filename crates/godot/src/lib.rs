//! A surface map's floor flown in Godot (gdext): the engine's floor (cell_floor::CellFloor: the point below, the tick,
//! the giant levels, the builds; on a substitution rule's map, sub_tick::SubFloor round it, its levels' tiles kept by
//! levels::Levels for the tick and the builds alike) with Godot drawing it. The node, ErSurfaceMap, loads a map the
//! add-on exported (tools/export_map.py), keeps the camera's place in map units as f64 and draws everything about it (the camera stays
//! at the origin: a float32 scene however deep the drone flies), builds levels on worker threads of its own, and each
//! frame carries out the floor's decisions: a level written as a mesh, its fade a shader parameter (its colors are the
//! floor's mixed with its own by how much it shows: one uniform, not its colors rewritten), let go, placed, pushed
//! apart (in depth alone, by its shader: as if scaled about the eye by 1 + its push, the picture unchanged, the depths
//! apart), the floor tinted by the giant level the drone is in. A script flies the camera (fly(), height()).

mod drone;
mod earth;
mod fractal;
mod frames;
mod low_pass;
mod mandelbrot;
mod map;
mod mesh_data;
mod patches;
mod sub_patches;
mod rays;
mod planet;
mod scene;
mod sphere;
mod syphon;
mod window;
mod workers;

use crate::drone::GodotDrone;
use dashu::integer::IBig;
use drone::{DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::below::{Below, World, below, below_anywhere, cell_place, faces_within, nearest_point_exact};
use eternal_return_engine::cell_floor::{self, BuildAsk, Finished, Ticked};
use eternal_return_engine::chart::{Chart, V3};
use eternal_return_engine::levels::{Here, Levels};
use eternal_return_engine::mesh::Key;
use eternal_return_engine::motion::Motion;
use eternal_return_engine::settle::Action;
use eternal_return_engine::sub_tick::{SubFloor, SubMap};
use eternal_return_engine::tick;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, INode3D, MeshInstance3D, Node3D, Shader, ShaderMaterial, XrServer};
use godot::init::InitStage;
use godot::prelude::*;
use map::Map;
use mesh_data::{MeshData, Upload};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use workers::{Asked, Job, Workers};

struct EternalReturn;

#[gdextension]
unsafe impl ExtensionLibrary for EternalReturn {
    /// At Godot's first stage, before its controller driver starts: SDL told not to read controllers through Apple's
    /// Game Controller framework (MFi), which since macOS 27 hides a radio in USB joystick mode (an EdgeTX
    /// RadioMaster): the add-on's controls.py sets the same hint. Unless the environment says otherwise.
    fn min_level() -> InitLevel {
        InitLevel::Core
    }

    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Core && std::env::var_os("SDL_JOYSTICK_MFI").is_none() {
            // SAFETY: Godot's main thread at its first stage: no thread reads the environment yet
            unsafe { std::env::set_var("SDL_JOYSTICK_MFI", "0") };
        }
        // A test flight's window out of the way as early as an extension can (window.rs; main.gd hides it again once
        // the application has finished coming to the front)
        if stage == InitStage::Scene && window::is_test() {
            window::hide_app();
        }
        // --panic-backtrace: a panic's backtrace printed before godot-rust's own report of it, which in a release
        // build gives the panic's message and the line in the standard library alone (a "capacity overflow" in a
        // replay of the user's flight said nothing of where)
        // (the process's own arguments: Godot's scripts can't be loaded this early, and user_args() loading one hung
        // every launch at its start)
        if stage == InitStage::Scene && std::env::args().any(|a| a == "--panic-backtrace") {
            let godots = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                godot_print!("PANIC BACKTRACE (thread {:?}):\n{}", std::thread::current().name(), std::backtrace::Backtrace::force_capture());
                godots(info);
            }));
        }
    }
}

/// Worker threads for the builds
const WORKERS: usize = 4;

/// The finished builds' meshes waiting to be uploaded are uploaded a surface a tick (mesh_data::CHUNK corners), or
/// all within so many ticks if that's more: a dive finishes a smooth map's levels a million corners a second and more,
/// some 20,000 a tick, so a surface a tick keeps up but for bursts (a loop's levels finishing together), which this
/// drains in a quarter of a second without uploading more than a couple of surfaces in a tick. (More a tick while
/// there was time, under 1.5 ms of uploads, made the worst ticks worse on this Mac: a third surface in a tick was
/// where the renderer stalled, 20 to 28 ms.)
const UPLOAD_TICKS: usize = 16;

/// The map's own surface is built about a base point out to this many clip ends each way (World::face_about()), and
/// built again once the camera is a clip end from it, or the clip end has outgrown it or shrunk to a tenth of it: its
/// floats are never more than a few clip ends, however big the map is or how deep the drone flies
const SURFACE_REACH: f64 = 4.0;
/// The floor's levels are pushed apart in depth by this share of the map's own step (0.006 of the distance a level:
/// 0.0006 with it). A trial of the user's, 7 December 2026: a headset's depth buffer tells 0.0006 apart to some 600
/// drone meters with the lens's clip start at half a meter (tests/xr_depth.gd: a thousandth at a kilometer), so
/// further off two levels' lines that cross may flicker there (not seen in a headset yet); the surface under them
/// is held PLAIN_BEHIND back.
const PUSH_SHARE: f64 = 0.1;
/// The map's own surface is drawn this share of its distance behind the finest level at least. Its cells are flat
/// to a five hundredth of their distance (the engine's FLAT), but seen along the surface a cell that far off the
/// chart's own stands many times that in front of the design in a hollow: at 0.004 a smooth monkey showed 46% of
/// its design at one depth for 56%, a Penrose sphere 20 points less; at 0.012 the sphere 10 less; at 0.02 both as
/// with the old pushes (tests/surface_under_design.gd, 7 December 2026). What's sunk under the floor shows through
/// it by this much (it was 0.006 a level: 0.06 ten levels down).
const PLAIN_BEHIND: f64 = 0.02;
/// ... and by as much as its floats may be off, over the drone's height: its corners are floats out to its reach
/// (SURFACE_REACH clip ends), a polygon of it that holds the view has its depth under the drone from corners that
/// far, and the renderer's own sums are floats of that size too, so it's drawn off its place by some two floats'
/// steps there. In the world it was built in that's a hundredth of the drone's height and PLAIN_BEHIND covers it.
/// In a dive faster than its builds (a smooth map's take longer than a level at the user's 16 levels a second) the
/// one drawn is some levels old, its units that many times k bigger: eight levels back it stood several heights
/// off, in front of every level, and the floor was its one color for a frame or a few (the knot and the monkey,
/// 14 levels a second, 11 December 2026: 12 and 34 of some 690 frames; the flat plane's is built in no time).
/// Pushed by that share it's behind them however old it is.
const PLAIN_FLOATS: f64 = 2.0 * f32::EPSILON as f64;
/// A step of flight stops this share of the surface's distance from where it was built about short of it as it's
/// drawn (MapAround's crossing()): twice the share its cells may be off the chart's own surface by (the engine's FLAT)
/// and a half more
const SURFACE_OFF: f64 = 0.005;
/// How many ticks a nearer part of the body isn't searched for again, once the search of every face found none
const NEARER_WAIT: u32 = 30;
/// The map's own surface is uploaded this many corners a tick (some 0.3 ms of one on this Mac)
const SURFACE_CHUNK: usize = 8192;
/// The drone's height is kept between LOW and LOW k^2 map units by loops (a dive under it, a climb over), so the
/// numbers stay near 1 however deep it flies
const LOW: f64 = 4.0;
/// A tick dives at most this many levels at once (a height of nothing, or not a number, would be endless)
const MOST_DIVES: i64 = 64;

/// How many levels a dive takes the world down for a height (map units) under LOW: as many as bring it back over LOW,
/// one if it's within k of it. A fast dive shrinks the drone more than k times a tick (auto scale up to twice a step),
/// and a world a level a tick behind fell further behind each tick, its heights shrinking toward nothing.
fn dives(height: f64, k: i64) -> i64 {
    let short = (LOW / height).ln() / (k as f64).ln();
    if short.is_finite() { (short.ceil() as i64).clamp(1, MOST_DIVES) } else { MOST_DIVES }
}

/// A level's material: its colors (the vertices') shown by `shown` over the floor's, lit from both sides; the headset's
/// fog in it (the Godot project's fog.gdshaderinc).
///
/// Its push: the levels are ordered in depth (a coarser one behind a finer) as if each were scaled about the eye by
/// 1 + its push: the same place on the screen, farther in depth. Done here, on the depth alone (Godot's is reversed,
/// near / distance: a point 1 + push times as far has it divided by that), so it's about EACH eye. Scaled in the
/// scene about the camera's one point, as it was, the levels kept their places only from that point: a headset's two
/// eyes sit either side of it, each saw the levels shifted its own way, and they stood at different depths (the user,
/// on the monkey).
const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
#include \"res://fog.gdshaderinc\"
uniform float shown = 1.0;
uniform vec4 floor_color : source_color;
uniform float push = 0.0;
void vertex() {
    POSITION = PROJECTION_MATRIX * MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
    POSITION.z /= 1.0 + push;
}
void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = mix(floor_color.rgb, COLOR.rgb, shown) * fog.tint;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
    FOG = fog.fog;
}
";

/// A level is drawn as a patch where the surface strays from the patch's plane by no more than this share of what a
/// bar may stray (the map's bar_flatness of the drone's height)
pub(crate) const PATCH_FLAT: f64 = 0.25;
/// A level drawn as a patch is built as well once it has fewer cells than this to spare
const PATCH_ROOM: f64 = 4.0;
/// A level is a patch of whole cells if its patch is at least this many cells out, and its bars cut to a box round
/// the foot if its cells are bigger: a patch's corners are a float's digits from its lattice point, up to a cell's
/// half diagonal from the drone, so under a sight from it at most (a level a million sights across is drawn too).
/// The levels cut are the ones of a few cells in sight, a few hundred polygons each: they're cut again every few
/// levels of a dive, or seconds of flight (Patches::near()), and with the levels of up to eight cells out among
/// them that was 4,000 polygons and over a millisecond a cut, most ticks.
const PATCH_LEAST: f64 = 2.5;
/// A patch's bars are in parts no more than this many of the drone's heights across (halved till they are:
/// ground::split()), so each part under the drone has its corners near (see ground::near())
const PATCH_PIECE: f64 = 1024.0;
/// The faces across the sides of the drone's that are within this many sights of the foot are drawn with it
/// (ground::grounds()): as far as the coarsest patch and its cells to spare reach (PATCH_ROOM), and a cut level's
/// box twice over
const GROUND_REACH: f64 = 4.5;

/// Whether levels are drawn as patches where they can be: not with --built-floor among the run's arguments (a
/// test's, for a flight flown both ways)
fn patches_on() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !*OFF.get_or_init(|| user_args().iter().any(|a| a == "--built-floor"))
}

/// A level drawn as a patch this tick, on one of the faces near the drone: its lattice there, the patch (its
/// radius in cells, its bars' split, the face's sides) and the face's sides from its point where it's cut at them
struct PatchLevel {
    d: i64,
    lattice: eternal_return_engine::ground::Lattice,
    radius: i64,
    shown: f64,
    split: u32,
    sides: usize,
    clip: Option<[f64; 4]>,
}

/// Whether a level is drawn with no build this tick, or under a bar that holds the view (the stats line's count of
/// the rest)
fn self_drawn(patches: &[PatchLevel], near: &[(i64, usize)], unbuilt: &std::collections::BTreeSet<i64>, d: i64) -> bool {
    patches.iter().any(|level| level.d == d) || near.iter().any(|level| level.0 == d) || unbuilt.contains(&d)
}

/// Whether any of a face is within `reach` cells of a point: its sides from there (the engine's Lattice::sides,
/// or foot_sides). A triangle's long side is counted along both of the lattice's ways at once, so twice as far.
fn face_within(sides: &[f64; 4], triangle: bool, reach: f64) -> bool {
    (0..4).all(|s| sides[s] > -reach * if triangle && s == 1 { 2.0 } else { 1.0 })
}

fn norm3(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// How far ahead along the drone's flight the chart is asked for the point below (s)
const WARM_AHEAD: [f64; 4] = [0.1, 0.25, 0.5, 1.0];

/// A smooth chart asked ahead of the drone, on a thread of its own, for what the asking leaves in the chart's trees
/// and the world's offsets. The first time a chart is asked about a face it works out the face's pieces (the
/// supplier's give: exact arithmetic, 20 to 45 ms a face in the headset), and each piece it lacks starts the question
/// over. Flying fast high over a smooth map the drone's foot crosses faces every tick, and three things ask in the
/// frame: the map's tick's point below, the flight's measure of the surface (auto scale), and till this the frames'
/// lead. As a climb reached a smooth Darb torus's top that was 135 to 150 ms frames, four seconds at 27 to 54 frames
/// a second (the user's flight of 10 December 2026, followed again from its log; tests/xr_yoyo.gd flies it). Two
/// kinds of ask:
/// - the whole map once (Whole): every face asked for the point below a point on it, nearest the drone first, so
///   that a face's first visit is this thread's;
/// - the point below where the drone will be over the next second (Ahead: its points, map units, walked to from the
///   drone's foot), each tick the drone moves: what a dive needs under it, deeper than the whole map's asking went.
///   Only the latest is answered, and before the whole map's next face.
/// Asked a need at a time (Map::asked_apart()), so the frame's own questions wait for one node's making at most.
struct Warmer {
    asks: std::sync::mpsc::Sender<WarmJob>,
}

enum WarmJob {
    Ahead { map: std::sync::Arc<Map>, world: std::sync::Arc<World>, points: Vec<V3>, start: (usize, IBig, IBig) },
    Whole { map: std::sync::Arc<Map>, world: std::sync::Arc<World>, from: usize, host: String },
}

impl Warmer {
    fn new() -> Warmer {
        let (asks, taken) = std::sync::mpsc::channel::<WarmJob>();
        std::thread::Builder::new()
            .name("er chart warmer".into())
            .spawn(move || {
                // The whole map's asking under way: the map, its world, the faces still to ask (the last first), when
                // it began
                let mut whole: Option<(std::sync::Arc<Map>, std::sync::Arc<World>, Vec<usize>, std::time::Instant, String)> = None;
                loop {
                    // (an ask waited for only with nothing of the whole map left to do)
                    let mut job = if whole.is_some() {
                        match taken.try_recv() {
                            Ok(job) => Some(job),
                            Err(std::sync::mpsc::TryRecvError::Empty) => None,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                        }
                    } else {
                        match taken.recv() {
                            Ok(job) => Some(job),
                            Err(_) => return,
                        }
                    };
                    // (the latest of the asks ahead waiting; a whole map's kept)
                    while let Ok(newer) = taken.try_recv() {
                        if let Some(WarmJob::Whole { map, world, from, host }) = job.take() {
                            whole = Some(Self::faces(map, world, from, host));
                        }
                        job = Some(newer);
                    }
                    match job {
                        Some(WarmJob::Whole { map, world, from, host }) => whole = Some(Self::faces(map, world, from, host)),
                        Some(WarmJob::Ahead { map, world, points, start }) => {
                            let chart = map.chart();
                            let mut start = start;
                            for p in &points {
                                let found = map.asked_apart(|| below(&map.mesh, &chart, &map.search, &world, *p, Some(start.clone())));
                                // (each from the one before: along the flight)
                                if let Ok(found) = found {
                                    start = (found.face, found.base.0.clone(), found.base.1.clone());
                                }
                            }
                        }
                        None => {}
                    }
                    // The whole map's next face: the point below a point a little over its middle, from its middle
                    if let Some((map, world, faces, began, host)) = whole.as_mut() {
                        match faces.pop() {
                            Some(f) => {
                                let chart = map.chart();
                                let third = world.n.clone() / IBig::from(3);
                                let asked = map.asked_apart(|| world.offset(&chart, f, &third, &third)).and_then(|offset| {
                                    let p = offset.map(|x| x * world.rho);
                                    map.asked_apart(|| below(&map.mesh, &chart, &map.search, world, p, Some((f, third.clone(), third.clone()))))
                                });
                                // (a face the chart leaves to the host, by a border: nothing to make ahead)
                                let _ = asked;
                            }
                            None => {
                                godot_print!("{host}: the chart asked about every face ahead of the drone in {:.1} s", began.elapsed().as_secs_f64());
                                whole = None;
                            }
                        }
                    }
                }
            })
            .expect("a thread for the chart's warmer");
        Warmer { asks }
    }

    /// The whole map's faces to ask, the nearest to face from's middle last (taken from the end)
    fn faces(
        map: std::sync::Arc<Map>,
        world: std::sync::Arc<World>,
        from: usize,
        host: String,
    ) -> (std::sync::Arc<Map>, std::sync::Arc<World>, Vec<usize>, std::time::Instant, String) {
        let middle = map.search.middle[from];
        let away = |f: usize| (0..3).map(|i| (map.search.middle[f][i] - middle[i]).powi(2)).sum::<f64>();
        let mut faces: Vec<usize> = (0..map.mesh.len()).collect();
        faces.sort_by(|a, b| away(*b).total_cmp(&away(*a)));
        (map, world, faces, std::time::Instant::now(), host)
    }

    fn ask(&self, job: WarmJob) {
        let _ = self.asks.send(job);
    }
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErSurfaceMap {
    /// The exported map (res:// or a file path)
    #[export]
    map_path: GString,
    map: Option<Arc<Map>>,
    /// The world the drone is in now (its text and levels): loops and recenters make another
    world: Option<Arc<World>>,
    text: String,
    levels: i64,
    loops: i64,
    recenters: i64,
    /// The floor: a cells map's is the CellFloor inside (floor.floor), ticked as a cells floor; a substitution map's
    /// is ticked whole, with the map's kept levels (shared with the workers' builds)
    floor: SubFloor,
    kept: Arc<Levels>,
    motion: Motion,
    /// The host's clip start (drone meters; None: the scene's: set_clip_start())
    host_clip_start: Option<f64>,
    /// The host's Detail (main.gd's, a share of 1): each level of the floor and of the frames drawn out to that share
    /// of its cells
    detail: f64,
    view_reach: bool,
    /// The host's Pieces Most (main.gd's, the panel's: thousands of pieces at Detail 100%, 0 none): the frames' budget;
    /// and the pixels a coarser solid of theirs may be off by (Plainer Far Arches, a test's --frames-lod; 0: in full)
    pieces_most: f64,
    frames_lod: f64,
    /// The drone as the core flies it (its place is the camera's)
    drone: Drone,
    workers: Option<Workers>,
    /// Whether the drone has been sized yet (at the first point below: DRONE_HEIGHT of its meters over the surface)
    started: bool,
    /// Whether the map follows a pilot's flight (follow(): the spectator view): its worlds and the drone's pose are the
    /// pilot's, nothing flies the drone here, and the world neither loops nor recenters on its own
    following: bool,
    /// The mesh's origin (a torus's center: what zoom and orbit turn about) in map units, for the world of that text
    center: Option<(String, V3)>,
    /// The flight's settings as clicks' scaling configs leave them, and whether the map is selected (auto scale and
    /// the rest measure to it; a click on empty sky, or letting go with Auto Deselect, lets go of it)
    live: map::Live,
    selected: bool,
    below: Option<Below>,
    /// Whether the camera was under the surface at the last point below found (the levels' depth pushes go by it)
    under: bool,
    height: f64,
    /// Finished builds' meshes (uploaded: None if empty) and their triangles, until they're written, and what they were
    /// built from
    ready: BTreeMap<i64, (Option<Gd<ArrayMesh>>, usize, BuiltFrom)>,
    /// What each level written was built from (levels_drawn())
    built_from: BTreeMap<i64, BuiltFrom>,
    /// The levels drawn with no builds (patches.rs), and which they were last tick
    patches: patches::Patches,
    /// A substitution map's (sub_patches.rs)
    sub_patches: sub_patches::SubPatches,
    patched: std::collections::BTreeSet<i64>,
    /// Finished builds in the order they finished, their meshes being uploaded, till they're handed to the floor
    uploads: std::collections::VecDeque<Pending>,
    nodes: BTreeMap<i64, Gd<MeshInstance3D>>,
    surface: Option<Gd<MeshInstance3D>>,
    /// The map's 3D frames (frames.rs), if it has them
    frames: Option<frames::Frames>,
    /// What it was last built for, placed in the world now (None: none built yet, or lost)
    surface_base: Option<SurfaceShown>,
    surface_builder: Option<SurfaceBuilder>,
    /// A surface built, its mesh on its way to the renderer (None: an empty one)
    surface_pending: Option<(SurfaceDone, Option<Upload>)>,
    surface_rays: Option<RaysShown>,
    /// The share of the map's own step the floor's levels are pushed apart by (PUSH_SHARE unless a test sets it)
    push_share: f64,
    /// How many of the frames' coarsest levels are kept whole (set_frames_whole())
    frames_whole: i64,
    /// The map's own surface's builds so far: how many, their time in all and the longest (s), and of that the smooth
    /// chart's supplier giving (which every other build waits for)
    surface_builds: (u64, f64, f64, f64),
    /// How many ticks until a nearer part of the body is searched for again (tick())
    nearer_wait: u32,
    /// The chart asked ahead of the drone, off the frame (Warmer), and where the camera was the tick before and
    /// when (the drone's flight over the tick: where it will be)
    warmer: Option<Warmer>,
    warm_from: Option<(V3, f64)>,
    shader: Option<Gd<Shader>>,
    clock: Instant,
    /// The last tick's levels placed, and where it stopped short ("" if it didn't): trace()
    placed: usize,
    /// What the floor's last tick wanted drawn, for the stats line
    wanted_note: String,
    stopped: &'static str,
    spent: f64,
    /// The tick's parts' time (s): the point below, the floor's decisions, its finish, the surface, the world, the
    /// writes, the frames
    parts: [f64; 8],
    ticks: u64,
    /// The last tick's cost, part by part (tick_cost()): a dive's worst frames are single ticks, which the means hide
    cost: TickCost,
    /// The drone's last frame (fly_frame()) (s): its points below are asked on the frame's thread too
    fly_spent: f64,
    /// Where the view was as the last tick left it, and as the tick before did (the drone's shown place and size, in
    /// the units of the world now: carried through loops and recenters as the drawn surface is, enter_world()):
    /// view_before()
    view_last: Option<(V3, f64)>,
    view_before: Option<(V3, f64)>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for ErSurfaceMap {
    fn init(base: Base<Node3D>) -> Self {
        ErSurfaceMap {
            map_path: GString::new(),
            map: None,
            world: None,
            text: String::new(),
            levels: 0,
            loops: 0,
            recenters: 0,
            floor: SubFloor::default(),
            kept: Arc::new(Levels::default()),
            motion: Motion::default(),
            host_clip_start: None,
            detail: 1.0,
            view_reach: false,
            pieces_most: 0.0,
            frames_lod: 0.0,
            drone: Drone::default(),
            workers: None,
            started: false,
            following: false,
            center: None,
            live: map::Live::none(),
            selected: true,
            below: None,
            under: false,
            height: 1.0,
            ready: BTreeMap::new(),
            built_from: BTreeMap::new(),
            patches: Default::default(),
            sub_patches: Default::default(),
            patched: Default::default(),
            uploads: Default::default(),
            nodes: BTreeMap::new(),
            surface: None,
            frames: None,
            surface_base: None,
            surface_builder: None,
            surface_pending: None,
            surface_rays: None,
            push_share: PUSH_SHARE,
            frames_whole: 1,
            surface_builds: (0, 0.0, 0.0, 0.0),
            nearer_wait: 0,
            warmer: None,
            warm_from: None,
            shader: None,
            clock: Instant::now(),
            placed: 0,
            wanted_note: String::new(),
            stopped: "",
            spent: 0.0,
            parts: [0.0; 8],
            ticks: 0,
            cost: TickCost::default(),
            fly_spent: 0.0,
            view_last: None,
            view_before: None,
            base,
        }
    }

    fn ready(&mut self) {
        mesh_data::prime();
        let map = match Map::load(&self.map_path.to_string()) {
            Ok(map) => Arc::new(map),
            Err(error) => {
                godot_error!("ErSurfaceMap: {error}");
                return;
            }
        };
        let kind = map.rule_floor.as_ref().map_or("cells".to_string(), |floor| format!("rule {}", floor.rule.name));
        godot_print!("ErSurfaceMap: {} ({kind}, {} faces, world {}, k {})", map.name, map.corners.len(), map.text, map.k);
        self.live = map.live();
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErSurfaceMap: no drone to fly ({problem}): free flight only");
        }
        // The map's axes are Blender's (z up): turned to Godot's (y up)
        self.base_mut().set_rotation_degrees(Vector3::new(-90.0, 0.0, 0.0));
        let mut shader = Shader::new_gd();
        shader.set_code(&material_code(&looked(SHADER)));
        self.shader = Some(shader);
        self.patches = patches::Patches::new(material_code(&looked(patches::SHADER)));
        self.sub_patches = sub_patches::SubPatches::new(material_code(&looked(sub_patches::SHADER)));
        self.drone = Drone::new(self.live.flight.as_ref().ok(), map.camera.unwrap_or([0.0, -3.0, 2.0]), 1.0);
        self.drone.set_host_clip_start(self.host_clip_start);
        self.surface = Some(self.surface_node(&map));
        if let Some(frames) = map.frames.as_ref() {
            let made = frames::Frames::new(frames, &mut self.base_mut(), "ErSurfaceMap");
            self.frames = Some(made);
        }
        self.kept = Arc::new(Levels::default());
        self.workers = Some(Workers::new(map.clone(), self.kept.clone(), self.clock, WORKERS));
        let Some((levels, world)) = World::from_text(&map.text, map.rho, map.k, &map.mesh) else { return };
        (self.world, self.text, self.levels) = (Some(Arc::new(world)), map.text.clone(), levels);
        self.map = Some(map);
    }

    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        self.cost = TickCost::default();
        self.tick();
        let took = began.elapsed().as_secs_f64();
        self.cost.total = took;
        self.cost.asked = map::asked_tally();
        self.spent += took;
        self.ticks += 1;
    }
}

#[godot_api]
impl ErSurfaceMap {
    /// Free flight: the camera moved by delta (Godot's axes, map units), then a frame of dt with the controls at rest
    /// (auto scale still at work)
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if self.following {
            return;
        }
        self.drone.moved(map_axes(delta));
        let began = Instant::now();
        FLY_CALLS.with(|c| c.set(0));
        self.fly_frame(&[], &BTreeMap::new(), dt);
        FLY_LAST.with(|l| l.set(FLY_CALLS.with(|c| c.get())));
        self.fly_spent = began.elapsed().as_secs_f64();
    }

    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (a control's name to its
    /// effect, -1 to 1, one-way ones 0 to 1: the scene's inverts don't apply to them): drone::Drone::frame(), auto
    /// scale measuring to the surface below
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        let began = Instant::now();
        FLY_CALLS.with(|c| c.set(0));
        self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
        FLY_LAST.with(|l| l.set(FLY_CALLS.with(|c| c.get())));
        self.fly_spent = began.elapsed().as_secs_f64();
    }

    /// The flight as drawn now, for a follower (the spectator view): one line of JSON (drone::flight_state()), its
    /// world the world's text (exact: World::from_text() reads it back) and its selection the map's name while it's
    /// selected
    #[func]
    fn flight_state(&self) -> GString {
        let Some(map) = self.map.as_ref() else { return GString::new() };
        let (world, selected) = (self.text.as_str().into(), self.selected.then_some(map.name.as_str()));
        GString::from(drone::flight_state("surface", &map.name, &self.drone, world, selected).as_str())
    }

    /// The map made to follow a pilot's flight state (flight_state()'s, the pilot's each frame): "" if it's taken,
    /// else what's wrong with it. In the pilot's world (entered as a loop or recenter enters one, everything built
    /// carried through it: enter_world()), the drone held at the pilot's pose (drone::Drone::follow()), the map
    /// selected as the pilot's is (its scaling config applied as a click applies it); from then on nothing flies the
    /// drone here and the world changes only by the pilot's. The tick carries on as ever round it, at this host's own
    /// Detail.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// The controller axis a control is mapped to (a flight stick or a feature control), -1 for none
    #[func]
    fn stick_axis(&self, stick: GString) -> i64 {
        let Ok(f) = self.live.flight.as_ref() else { return -1 };
        let name = stick.to_string();
        stick_index(&name)
            .and_then(|i| f.axes[i])
            .or_else(|| f.controls.iter().find(|(n, _)| *n == name).and_then(|(_, c)| c.axis))
            .unwrap_or(-1)
    }

    /// The camera's horizontal field of view (degrees: the scene's lens), 0 if the map has none
    #[func]
    fn fov(&self) -> f64 {
        self.live.flight.as_ref().ok().and_then(|f| f.fov).unwrap_or(0.0)
    }

    /// The click read from its axis's raw position (-1 to 1) as the scene converts it: pressed past half
    #[func]
    fn click_pressed(&self, raw: f64) -> bool {
        let Ok(f) = self.live.flight.as_ref() else { return false };
        eternal_return_core::features::control_position(raw, f.click_invert, true, f.click_centered, f.click_deadzone)
            > 0.5
    }

    /// The click pressed (the add-on's click()): the map selected if the view points at its surface (points_at()), its
    /// scaling config applied again; at empty sky, nothing selected. A follower's selection is its pilot's
    /// (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let Some(map) = self.map.clone() else { return };
        let Ok(flight) = self.live.flight.as_ref() else { return };
        if self.following {
            return;
        }
        let hit = self.meets(self.drone.view(Some(flight)));
        self.selected = hit;
        if hit && let Some(config) = map.config.as_ref() {
            self.live.apply_config(config);
        }
    }

    /// Which side of the surface as it's drawn a ray from the camera that way (Godot's axes) meets first: 1 the side
    /// its polygons face (their corners counterclockwise), -1 the other, 0 if it meets none within the clip end. A
    /// test's: the side seen from where a flight starts, and after it (tests/fast_approach.gd)
    #[func]
    fn side_met(&self, way: Vector3) -> i64 {
        let w = map_axes(way);
        let length = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
        let Some(shown) = self.surface_rays.as_ref().filter(|shown| shown.scale > 0.0 && length > 0.0) else { return 0 };
        let from = self.drone.shown().position;
        let o = [0, 1, 2].map(|a| (from[a] - shown.base[a]) / shown.scale);
        let way = [w[0] / length, w[1] / length, w[2] / length];
        match shown.rays.first_facing(o, way, self.drone.features.clip_end / shown.scale) {
            Some((_, true)) => 1,
            Some((_, false)) => -1,
            None => 0,
        }
    }

    /// How far the camera is from the nearest point of the surface as it's drawn (map units; -1 with none drawn): a
    /// test's measure of how near any part of the body is (tests/nearest_part.gd)
    #[func]
    fn nearest_drawn(&self) -> f64 {
        let Some(shown) = self.surface_rays.as_ref().filter(|shown| shown.scale > 0.0) else { return -1.0 };
        let from = self.drone.shown().position;
        let o = [0, 1, 2].map(|a| (from[a] - shown.base[a]) / shown.scale);
        shown.rays.nearest(o, f64::INFINITY).map_or(-1.0, |(near, _)| near * shown.scale)
    }

    /// The map's own surface's builds so far: [how many, their time in all (ms), the longest (ms), the supplier's
    /// giving in them (ms)] (a test's: tests/frames_glide.gd)
    #[func]
    fn surface_builds(&self) -> PackedFloat64Array {
        let b = self.surface_builds;
        PackedFloat64Array::from(&[b.0 as f64, 1000.0 * b.1, 1000.0 * b.2, 1000.0 * b.3])
    }

    /// The floor levels shown now as the nodes have them, flat: each level's number, the push its material has and the
    /// log of its node's scale over k to its number (how many levels back its world is, times ln k, less its number's:
    /// a test tells from it which levels are kept from earlier worlds), read off the nodes (a test's: the pushes
    /// must grow as the numbers fall, finest nearest)
    #[func]
    fn floor_pushes(&self) -> PackedFloat64Array {
        let ln_k = self.map.as_ref().map_or(0.0, |m| (m.k as f64).ln());
        let mut flat = Vec::new();
        for (d, node) in self.nodes.iter() {
            if !node.is_visible() {
                continue;
            }
            let push = node
                .get_material_override()
                .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
                .map_or(f64::NAN, |m| m.get_shader_parameter("push").try_to::<f64>().unwrap_or(f64::NAN));
            flat.extend([*d as f64, push, (node.get_scale().x as f64).ln() - *d as f64 * ln_k]);
        }
        // (and the levels drawn with no builds, patches.rs)
        for (d, push, size) in self.patches.pushes().into_iter().chain(self.sub_patches.pushes()) {
            flat.extend([d as f64, push, size.ln() - d as f64 * ln_k]);
        }
        PackedFloat64Array::from(flat.as_slice())
    }

    /// How many triangles the map's own surface was last built with (-1 with none built): 0 is a surface that isn't
    /// there (a test's check: tests/surface_under_design.gd)
    #[func]
    fn surface_triangles(&self) -> i64 {
        self.surface_rays.as_ref().map_or(-1, |shown| shown.rays.triangles() as i64)
    }

    /// Whether the camera is under the surface (inside the body), as of the last point below found
    #[func]
    fn under(&self) -> bool {
        self.under
    }

    /// Whether a ray from the camera that way (Godot's axes) meets the map's surface within the clip end: what a click
    /// with the view that way would select (tests/click_what_you_see.gd holds it to the picture)
    #[func]
    fn points_at(&self, way: Vector3) -> bool {
        let w = map_axes(way);
        let length = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
        length > 0.0 && self.meets([w[0] / length, w[1] / length, w[2] / length])
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, the map let go and the scene's default
    /// config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        let Some(map) = self.map.clone() else { return };
        if self.live.flight.as_ref().is_ok_and(|f| f.auto_deselect) && !self.following {
            self.selected = false;
            if let Some(config) = map.configs.default.as_ref() {
                self.live.apply_config(config);
            }
        }
    }

    /// The click's controller axis, -1 for none
    #[func]
    fn click_axis(&self) -> i64 {
        self.live.flight.as_ref().ok().and_then(|f| f.click).unwrap_or(-1)
    }

    /// Whether the map came with a flight to fly (the scene's sticks and physics)
    #[func]
    fn has_flight(&self) -> bool {
        self.live.flight.is_ok()
    }

    /// The scene's sky (empty: the host's own): color (linear), and with a sun its direction (Godot's axes), color,
    /// whole and starts (the cosines where its disc is whole and starts), brightness, and glow strengths and widths
    #[func]
    fn sky(&self) -> VarDictionary {
        self.map.as_ref().and_then(|m| m.sky.as_ref()).map(sky_dictionary).unwrap_or_default()
    }

    /// The flight's settings as they are now (JSON: the scene's settings groups, by the add-on's names; "" for none)
    #[func]
    fn settings_json(&self) -> GString {
        GString::from(
            if self.live.settings.is_null() { String::new() } else { self.live.settings.to_string() }.as_str(),
        )
    }

    /// The map's own settings, as exported (JSON, as settings_json()): what "reset to the map's defaults" goes back to
    #[func]
    fn defaults_json(&self) -> GString {
        GString::from(self.live.defaults().map(|d| d.to_string()).unwrap_or_default().as_str())
    }

    /// Settings the map was exported without, at defaults (JSON, group -> property -> value: the settings schema's);
    /// the map's own are kept (map::Live::fill())
    #[func]
    fn fill_settings(&mut self, defaults: GString) {
        if let Ok(defaults) = serde_json::from_str(&defaults.to_string()) {
            self.live.fill(&defaults);
        }
    }

    /// One setting changed (the settings panel's): group's property prop to value (JSON); "" if it's taken, else why not
    #[func]
    fn set_setting(&mut self, group: GString, prop: GString, value: GString) -> GString {
        let result = serde_json::from_str(&value.to_string())
            .map_err(|e| e.to_string())
            .and_then(|v| self.live.set(&group.to_string(), &prop.to_string(), v));
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// The HUD's settings (drone::hud_dictionary())
    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the map's surface below (Horizon's Mesh)
    /// or its center, else the drone's gravity with the map let go
    #[func]
    fn horizon_down(&mut self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The horizon's down from the camera moved by eyes (world units, Godot's axes: the headset's eyes off the drone's
    /// camera): toward the map's center as the eyes see it (it turns as the head moves about it), or with Horizon's
    /// Mesh square to the surface below the eyes (the head moving over it moves the foot, not the horizon)
    #[func]
    fn horizon_down_from(&mut self, eyes: Vector3) -> Vector3 {
        let (Some(map), Some(world)) = (self.map.clone(), self.world.clone()) else { return Vector3::ZERO };
        let Some(foot) = self.below.as_ref().map(|b| b.foot) else { return Vector3::ZERO };
        let rho = map.rho;
        let point = [rho * foot[0], rho * foot[1], rho * foot[2]];
        let center = self.mesh_origin(&map.chart(), &world);
        let origin = if center.iter().all(|x| x.abs() <= f32::MAX as f64) { center } else { point };
        // The point below the eyes: the camera's foot moved along the surface by the eyes' offset across it (the
        // surface flat that near), so leaning over it moves the foot with the head and the horizon stays square to it
        let e = drone::map_axes(eyes);
        let c = self.drone.shown().position;
        let up = [c[0] - point[0], c[1] - point[1], c[2] - point[2]];
        let height = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
        let point = if height > 0.0 {
            let n = [up[0] / height, up[1] / height, up[2] / height];
            let along = n[0] * e[0] + n[1] * e[1] + n[2] * e[2];
            [point[0] + e[0] - n[0] * along, point[1] + e[1] - n[1] * along, point[2] + e[2] - n[2] * along]
        } else {
            point
        };
        let target = self.selected.then_some((origin, Some(point)));
        let Ok(flight) = self.live.flight.as_ref() else { return Vector3::ZERO };
        self.drone.horizon_down(flight, &flight.features, target, e).map_or(Vector3::ZERO, godot_axes)
    }

    /// The drone's velocity (Godot's axes, drone meters a second): the HUD's velocity marker
    #[func]
    fn velocity(&self) -> Vector3 {
        godot_axes(self.drone.velocity())
    }

    /// How far the fog's distances reach now (world units): the scene's fog distance at the drone's scale and its
    /// lens clip (Drone::fog_distance()), so it grows and shrinks with the drone and with where the view ends, as
    /// Blender's does; 0 without fog
    #[func]
    fn fog_distance(&self) -> f64 {
        let fog = self.map.as_ref().and_then(|m| m.sky.as_ref()).and_then(|s| s.fog.as_ref());
        fog.map_or(0.0, |f| self.drone.fog_distance(f.distance))
    }

    /// The HUD's readouts (Altitude, Speed, Scale, Scale Speed: those the scene shows), a line each
    #[func]
    fn readouts(&self) -> GString {
        let text = self.live.flight.as_ref().ok().map(|f| self.drone.readouts(f));
        GString::from(text.unwrap_or_default().as_str())
    }

    /// Where the view was a tick ago, seen from where it is now: [x, y, z, size], the camera's place then from its
    /// place now (Godot's axes, map units) and the drone's size then (map units of the world now a drone meter), both
    /// carried through any loop or recenter since (exactly: the world's own placing). Empty before a second tick, and
    /// across a world that couldn't be placed. A test draws the frame again from there (tests/xr_loops.gd): what
    /// differs from the frame before is what the map changed, the view's own motion taken out.
    #[func]
    fn view_before(&self) -> PackedFloat64Array {
        let (Some((before, size)), Some((now, _))) = (self.view_before, self.view_last) else {
            return PackedFloat64Array::new();
        };
        // (Godot's axes from the map's, as drone::godot_axes(), in doubles)
        let d = [0, 1, 2].map(|a| before[a] - now[a]);
        PackedFloat64Array::from(&[d[0], d[2], -d[1], size][..])
    }

    /// The camera's rotation (Godot's axes): the drone's, then the camera's own on it
    #[func]
    fn camera_basis(&self) -> Basis {
        self.drone.camera_basis(self.live.flight.as_ref().ok())
    }

    /// The camera's height over the surface (map units)
    #[func]
    fn height(&self) -> f64 {
        self.height
    }

    /// The drone's size: map units a drone meter (its shown pose's scale), what a VR host's world scale follows so a
    /// real meter of head movement is a meter of the drone's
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

    /// The host's clip start (drone meters, Godot's own: main.gd's Clip Start), in place of the scene's: its Clip Start
    /// (Bounded's lower bound) and the clip start now and whenever the drone starts over; the clip end as it is
    #[func]
    fn set_clip_start(&mut self, drone_meters: f64) {
        self.host_clip_start = (drone_meters > 0.0).then_some(drone_meters);
        self.drone.set_host_clip_start(self.host_clip_start);
    }

    /// The host's Detail (a share of 1, main.gd's: the panel's): each level of the floor and of the frames is drawn
    /// out to that share of the cells the map gives it round the drone, so every level thins out alike, at every
    /// scale, and what's drawn falls as the share's square. A dive draws a dozen levels and more at once, each out
    /// to its own cells whatever the view's reach: where the frame rate matters more than the levels' far cells (a
    /// headset), this is what there is less of.
    #[func]
    fn set_detail(&mut self, share: f64) {
        self.detail = if share.is_finite() { share.clamp(0.05, 1.0) } else { 1.0 };
    }

    /// The host's View Reach (main.gd's: the panel's): a Penrose, Darb-i Imam or smooth map's frames built out to the
    /// map's "ahead" cells where they're built to "build" (the add-on's view reach: each level's pieces as far as the
    /// camera sees them, some ten times as many)
    #[func]
    fn set_view_reach(&mut self, on: bool) {
        self.view_reach = on;
    }

    /// The host's Pieces Most (main.gd's: the panel's, a test's --pieces-most), in thousands: the frames' instanced
    /// pieces drawn at most at Detail 100%, times Detail squared at another (frames::Here::most): over it every level
    /// of them is built less far, alike. 0: no limit.
    #[func]
    fn set_pieces_most(&mut self, thousands: f64) {
        self.pieces_most = if thousands > 0.0 { 1000.0 * thousands } else { 0.0 };
    }

    /// The frames' chunks a side (frames::set_grid(): a test's --frames-grid), for the maps loaded after, a sphere's
    /// too
    #[func]
    fn set_frames_grid(chunks: i64) {
        frames::set_grid(chunks.max(1) as usize);
    }

    /// The host's Plainer Far Arches (main.gd's: the panel's): the frames' pieces a little way off drawn with their
    /// solids' coarser levels of detail, as far as they stay within frames::FAR_PIXELS of a headset's eye of the full
    /// ones (frames::Here::lod); off, every piece in full
    #[func]
    fn set_far_arches(&mut self, on: bool) {
        self.frames_lod = if on { frames::FAR_PIXELS } else { 0.0 };
    }

    /// The share of the map's own step the floor's levels are pushed apart in depth by (PUSH_SHARE; a test's: 1 is
    /// the map's own step, to see what the smaller one changes, tests/xr_far_floor.gd)
    #[func]
    fn set_push_share(&mut self, share: f64) {
        self.push_share = share.max(0.0);
    }

    /// How many of the frames' coarsest levels are kept whole, where they're small enough (1: the coarsest alone, as
    /// the add-on has it): the levels after it stand all over the body from the start, not only round the drone
    /// (the panel's Whole Frame Levels, 2 unless set: in the headset the next level whole costs no frames, 7
    /// December 2026; a third takes up Most Pieces in a dive and the finer levels reach next to nothing)
    #[func]
    fn set_frames_whole(&mut self, levels: i64) {
        self.frames_whole = levels.max(1);
    }

    /// Whether the frames are cut at their ground seen from under the surface (a test's: off shows what the cut is
    /// for, the frames whole behind the floor as its depth pushes leave them)
    #[func]
    fn set_frames_cut(&mut self, cut: bool) {
        if let Some(frames) = self.frames.as_mut() {
            frames.set_cut(cut);
        }
    }

    /// The frames' level of detail in pixels of a headset's eye (a test's --frames-lod, in place of Plainer Far
    /// Arches'): how far a coarser solid's surface may be off from the full one's; 0 every piece in full
    #[func]
    fn set_frames_lod(&mut self, pixels: f64) {
        self.frames_lod = pixels.max(0.0);
    }

    #[func]
    fn clip_end(&self) -> f64 {
        self.drone.shown_clip().1
    }

    /// Up from the camera's point below: toward the camera (Godot's axes); zero before the first tick
    #[func]
    fn up(&self) -> Vector3 {
        let (Some(found), Some(map)) = (self.below.as_ref(), self.map.as_ref()) else { return Vector3::ZERO };
        let rho = map.rho;
        let c = self.drone.shown().position;
        let d = [c[0] - rho * found.foot[0], c[1] - rho * found.foot[1], c[2] - rho * found.foot[2]];
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if length <= 0.0 || length.is_nan() {
            return Vector3::ZERO;
        }
        godot_axes([d[0] / length, d[1] / length, d[2] / length])
    }

    /// The last tick in a line: world level, camera (map units), height, levels placed, where it stopped short
    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        GString::from(
            format!(
                "n {} camera ({:.4}, {:.4}, {:.4}) h {:.4} placed {} {}",
                self.levels, c[0], c[1], c[2], self.height, self.placed, self.stopped
            )
            .as_str(),
        )
    }

    /// The last tick's cost (ms; tests/dive_cost.gd): its total and parts (below, decide, finish, surface, world,
    /// writes, frames), the levels written and their triangles and time, the corners uploaded and their time (their
    /// bytes copied, taken by the renderer) and those left, the frames' writes, the drone's last frame (fly),
    /// and the frame thread's questions of a smooth chart asked again (retries) and their waits for the supplier's
    /// lock and its gives
    #[func]
    fn tick_cost(&self) -> VarDictionary {
        let c = &self.cost;
        let mut out = VarDictionary::new();
        out.set("total", 1000.0 * c.total);
        for (name, value) in ["below", "decide", "finish", "surface", "world", "writes", "frames", "ground"].iter().zip(c.parts) {
            out.set(*name, 1000.0 * value);
        }
        out.set("written", c.written as i64);
        out.set("triangles", c.triangles as i64);
        out.set("write_set", 1000.0 * c.set);
        out.set("uploaded", c.uploaded as i64);
        out.set("upload", 1000.0 * c.upload);
        out.set("upload_copy", 1000.0 * c.copy);
        out.set("upload_take", 1000.0 * c.take);
        out.set("upload_waiting", c.waiting as i64);
        out.set("fly", 1000.0 * self.fly_spent);
        out.set("fly_calls", FLY_LAST.with(|c| c.get()) as f64);
        let (instanced, giant) = self.frames.as_ref().map_or((0.0, 0.0), |f| f.writes_ms());
        out.set("frames_instanced", instanced);
        out.set("frames_giant", giant);
        out.set("retries", c.asked.retries as i64);
        out.set("lock_wait", 1000.0 * c.asked.waited);
        out.set("give", 1000.0 * c.asked.given);
        out
    }

    /// The mesh layout this host writes levels in held against Godot's own conversion (mesh_data::check()): "" if
    /// they agree, else what differs
    #[func]
    fn check_mesh_data() -> GString {
        GString::from(mesh_data::check().as_str())
    }

    /// A line of what the floor is doing: levels drawn and waiting, builds waiting and under way, the tick's mean ms
    #[func]
    fn stats(&self) -> GString {
        let (drawn, ready) = self.floor.floor.records.summary();
        let (waiting, running) = self.workers.as_ref().map(|w| w.load()).unwrap_or((0, 0));
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let frames = self.frames.as_ref().map_or(String::new(), |f| {
            let mean = if f.ticks > 0 { f.total_ms / f.ticks as f64 } else { 0.0 };
            let (giants, pieces) = (f.giant_stats(), f.pieces_text());
            format!(
                ", frames {} levels {pieces}, frames tick {mean:.2} ms (most {:.1}), build most {:.1} ms, giant levels {} \
                 ({} windows, most {:.1} ms)",
                f.shown, f.most_ms, f.most_build_ms, giants.0, giants.1, giants.2
            )
        });
        // The floor's levels placed in the picture, and those drawn that show less than their colors (a level that's in
        // the picture but shows the floor's own color: the user's knot, 9 December 2026), as level:share
        let faint: Vec<String> = drawn.iter().filter(|l| l.1 && l.3 < 0.995).take(8).map(|l| format!("{}:{:.2}", l.0, l.3)).collect();
        let faint = if faint.is_empty() { String::new() } else { format!(" faint {}", faint.join(" ")) };
        let wanted_note = &self.wanted_note;
        // (the levels in the picture: the built ones and those drawn with no builds, or under a bar that holds the
        // view: a flight's report takes the floor for behind where the finest is short of what's wanted)
        let levels: std::collections::BTreeSet<i64> = drawn.iter().map(|d| d.0).chain(self.patched.iter().copied()).collect();
        GString::from(format!(
            "n {} ({} loops, {} recenters), height {:.3e}, levels {} (finest {:?}, placed {}{faint}, {wanted_note}), to write {}, builds waiting {} under way {} uploading {} ({} corners), tick {:.2} ms (below {:.2}, decide {:.2}, finish {:.2}, surface {:.2}, world {:.2}, writes {:.2}, ground {:.2}){frames}",
            self.levels,
            self.loops,
            self.recenters,
            self.height,
            levels.len(),
            levels.last(),
            self.placed,
            ready.len(),
            waiting,
            running,
            self.uploads.len(),
            self.uploads.iter().filter_map(|p| p.upload()).map(|u| u.waiting()).sum::<usize>(),
            ms,
            1000.0 * self.parts[0] / self.ticks.max(1) as f64,
            1000.0 * self.parts[1] / self.ticks.max(1) as f64,
            1000.0 * self.parts[2] / self.ticks.max(1) as f64,
            1000.0 * self.parts[3] / self.ticks.max(1) as f64,
            1000.0 * self.parts[4] / self.ticks.max(1) as f64,
            1000.0 * self.parts[5] / self.ticks.max(1) as f64,
            1000.0 * self.parts[7] / self.ticks.max(1) as f64
        ).as_str())
    }

    /// The 3D frames drawn now, as JSON (tests/sub_floor_flight.gd): each instanced level shown (its posts, beams and
    /// reach in cells: null if whole; what it was built from: its world, on a substitution map the drone's foot and the
    /// corner nearest it, and where it stands: floats as their 64 bits, which tools/sub_frames_compare.py builds again
    /// with the add-on's Python), each giant level drawn (its faces), the boundary between them, and the builds' numbers
    /// (window builds taken in, a substitution map's builds that found no corner near and are asked again, the longest
    /// build and tick in ms); null for a map with no frames
    /// How the frames' beams follow the floor as it's drawn, by level (tests/frames_bend.gd): for each level shown,
    /// [level, beams measured, the worst of (the middle's height over the floor less its ends' mean) over the beam's
    /// length, straight, then bent as drawn], beams within reach drone heights of the camera only
    #[func]
    fn frames_bend(&self, reach: f64) -> PackedFloat64Array {
        let mut out = Vec::new();
        let (Some(frames), Some(shown)) = (self.frames.as_ref(), self.surface_rays.as_ref().filter(|s| s.scale > 0.0)) else {
            return PackedFloat64Array::from(out.as_slice());
        };
        let camera = self.drone.shown().position;
        let within = reach * self.height;
        let height = |at: V3| -> Option<f64> {
            let o = [0, 1, 2].map(|a| (at[a] - shown.base[a]) / shown.scale);
            shown.rays.nearest(o, f64::INFINITY).map(|(near, _)| near * shown.scale)
        };
        let mut worst: std::collections::BTreeMap<i64, (usize, f64, f64)> = std::collections::BTreeMap::new();
        for (level, length, [start, straight, bent, end]) in frames.beam_grounds() {
            let off = ((straight[0] - camera[0]).powi(2) + (straight[1] - camera[1]).powi(2) + (straight[2] - camera[2]).powi(2)).sqrt();
            if !(off <= within) || !(length > 0.0) {
                continue;
            }
            let (Some(a), Some(b), Some(s), Some(t)) = (height(start), height(end), height(straight), height(bent)) else { continue };
            let ends = 0.5 * (a + b);
            let e = worst.entry(level).or_insert((0, 0.0, 0.0));
            e.0 += 1;
            e.1 = e.1.max((s - ends).abs() / length);
            e.2 = e.2.max((t - ends).abs() / length);
        }
        for (level, (count, straight, bent)) in worst {
            out.extend([level as f64, count as f64, straight, bent]);
        }
        PackedFloat64Array::from(out.as_slice())
    }

    #[func]
    fn frames_drawn(&self) -> GString {
        let drawn = self.frames.as_ref().map_or(serde_json::Value::Null, |f| f.drawn());
        GString::from(drawn.to_string().as_str())
    }

    /// The levels drawn now, as JSON (tests/sub_floor_flight.gd): the world (its text and levels), the camera and its
    /// height (map units), the clip end (map units: the sight is the map's window of it) and the Detail, the builds
    /// waiting and under way, and each level drawn, coarsest first: whether it has an object, how much of its colors it
    /// shows, how many bars and triangles it drew, and what it was built from (its world's text, coarse or not, its
    /// middle and reach, the drone's height and foot, the camera it was cut for and the camera when it was asked, its
    /// outline reach). Floats as their 64 bits: the add-on's tools/sub_floor_compare.py builds the same levels again
    /// from them with its Python.
    #[func]
    fn levels_drawn(&self) -> GString {
        let bits = |p: &[f64]| p.iter().map(|x| x.to_bits()).collect::<Vec<u64>>();
        let (drawn, _ready) = self.floor.floor.records.summary();
        let (waiting, running) = self.workers.as_ref().map(|w| w.load()).unwrap_or((0, 0));
        let levels: Vec<serde_json::Value> = drawn
            .iter()
            .map(|(d, object, world, shown)| {
                let mut level = serde_json::json!({"d": d, "object": object, "world": world, "shown": shown});
                if let Some(from) = self.built_from.get(d) {
                    let a = &from.ask;
                    level["bars"] = from.bars.into();
                    level["triangles"] = from.triangles.into();
                    level["built"] = serde_json::json!({
                        "world": from.text, "coarse": a.coarse, "center": bits(&a.center), "reach": a.reach.to_bits(),
                        "height": a.height.to_bits(), "foot": bits(&a.foot), "camera": bits(&a.camera),
                        "asked_camera": bits(&from.camera), "outline_within": a.outline_within.to_bits(),
                    });
                }
                level
            })
            .collect();
        let camera = self.drone.shown().position;
        let out = serde_json::json!({
            "world": self.text, "levels": self.levels, "camera": bits(&camera), "height": self.height,
            "clip_end": self.drone.features.clip_end.to_bits(), "detail": self.detail,
            "waiting": waiting, "running": running, "drawn": levels,
        });
        GString::from(out.to_string().as_str())
    }
}

/// A finished build on its way to the floor: its level, the world it was built in (its text), how long it ran (s),
/// and its mesh being uploaded (None if the floor no longer waits for it), record and what it was built from, or its
/// failure
struct Pending {
    d: i64,
    text: String,
    ran: f64,
    result: Result<(Option<Upload>, eternal_return_engine::records::Built, BuiltFrom), ()>,
}

/// What a level written was built from (levels_drawn()): the build asked, the world it was built in (its text), the
/// camera when it was asked (map units then), and how many bars and triangles it drew
#[derive(Clone)]
struct BuiltFrom {
    ask: BuildAsk,
    text: String,
    camera: V3,
    bars: usize,
    triangles: usize,
}

impl Pending {
    fn upload(&self) -> Option<&Upload> {
        self.result.as_ref().ok().and_then(|(upload, _, _)| upload.as_ref())
    }
}

/// A tick's cost (s), part by part (ErSurfaceMap::tick_cost())
#[derive(Clone, Copy, Default)]
struct TickCost {
    total: f64,
    parts: [f64; 8],
    /// Levels written and their triangles, and the time they took (their nodes set); the corners uploaded and the
    /// time that took
    written: usize,
    triangles: usize,
    set: f64,
    uploaded: usize,
    upload: f64,
    /// The upload's parts: the bytes copied into Godot's arrays, the renderer taking them; and the corners left
    copy: f64,
    take: f64,
    waiting: usize,
    asked: map::AskedTally,
}

impl ErSurfaceMap {
    /// A part of the tick (its index in parts) since began, added to the means and to this tick's cost
    fn part(&mut self, index: usize, began: Instant) {
        let took = began.elapsed().as_secs_f64();
        self.parts[index] += took;
        self.cost.parts[index] += took;
    }

    fn material(&self, shown: f64, floor: [f32; 4]) -> Gd<ShaderMaterial> {
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(self.shader.as_ref().expect("made at ready"));
        material.set_shader_parameter("shown", &shown.to_variant());
        material.set_shader_parameter(
            "floor_color",
            &Color::from_rgba(floor[0], floor[1], floor[2], floor[3]).to_variant(),
        );
        material
    }

    /// The map's own surface's node, under every level: the floor's color (or the tint); its mesh is built about the
    /// camera as it flies (surface_about())
    fn surface_node(&mut self, map: &Map) -> Gd<MeshInstance3D> {
        let mut node = MeshInstance3D::new_alloc();
        node.set_material_override(&self.material(0.0, map.colors.floor));
        self.base_mut().add_child(&node);
        node
    }

    /// Level d's finished build written as a mesh (none if it came out empty), showing shown of its colors
    /// (its mesh uploaded already, take_builds(); a level written again keeps its node and material, its colors'
    /// share set anew)
    fn write_level(&mut self, map: &Map, d: i64, mesh: Option<Gd<ArrayMesh>>, triangles: usize, shown: f64) {
        let Some(mesh) = mesh else {
            if let Some(mut node) = self.nodes.remove(&d) {
                node.queue_free();
            }
            return;
        };
        let set = Instant::now();
        self.cost.written += 1;
        self.cost.triangles += triangles;
        let mut node = match self.nodes.get(&d) {
            Some(node) => node.clone(),
            None => {
                let mut node = MeshInstance3D::new_alloc();
                node.set_material_override(&self.material(shown, map.colors.floor));
                self.base_mut().add_child(&node);
                self.nodes.insert(d, node.clone());
                node
            }
        };
        node.set_mesh(&mesh);
        self.set_shown(d, shown);
        node.set_visible(false);
        self.cost.set += set.elapsed().as_secs_f64();
    }

    /// The builds finished since the last tick, handed to the floor once their meshes are uploaded (laid out on the
    /// workers, a few surfaces a tick here: the floor writes a level as soon as it has it, and a smooth map's level
    /// uploaded whole in one tick was 2 to 13 ms of it on this Mac), in the order they finished, a level's never
    /// before an earlier one of its own; those the floor still waits for (it takes in only those) kept to write
    fn take_builds(&mut self) -> Vec<Finished> {
        let jobs: Vec<i64> = self.floor.floor.jobs.iter().map(|(d, _)| *d).collect();
        for done in self.workers.as_ref().map(|w| w.finished()).unwrap_or_default() {
            let result = match done.result {
                Ok((mesh, built, bars)) => {
                    let from = BuiltFrom { ask: done.ask, text: done.text.clone(), camera: done.camera, bars, triangles: 0 };
                    Ok((jobs.contains(&done.d).then(|| Upload::new(mesh)), built, from))
                }
                Err(error) => {
                    godot_warn!("ErSurfaceMap: level {} failed: {error}", done.d);
                    Err(())
                }
            };
            self.uploads.push_back(Pending { d: done.d, text: done.text, ran: done.ran, result });
        }
        // A surface a tick, more while a lot waits: all of it in UPLOAD_TICKS ticks. The builds of levels that aren't
        // in the picture yet first, then the rest as they finished. In a fast dive half the levels wanted are in this
        // line at once, built again as the drone moves on, and a new fine level waited its turn behind them, ten
        // ticks: the Penrose plane at 50 levels a second was drawn 8 to 11 levels short of what it wanted, its
        // pattern gone from a fifth of the frames (the Mac battery's fast dive, 11 December 2026). More surfaces a
        // tick is no way out: past two the renderer stalls (uploads for 1.5 ms of every tick took 10).
        let began = Instant::now();
        let waiting: usize = self.uploads.iter().filter_map(|p| p.upload()).map(|u| u.waiting()).sum();
        let budget = mesh_data::CHUNK.max(waiting / UPLOAD_TICKS);
        let mut uploaded = 0;
        let mut order: Vec<usize> = (0..self.uploads.len()).collect();
        order.sort_by_key(|&at| self.nodes.contains_key(&self.uploads[at].d));
        for at in order {
            let Ok((Some(upload), _, _)) = &mut self.uploads[at].result else { continue };
            while uploaded < budget {
                let (corners, copied, taken) = upload.step();
                if corners == 0 {
                    break;
                }
                uploaded += corners;
                self.cost.copy += copied;
                self.cost.take += taken;
            }
            if uploaded >= budget {
                break;
            }
        }
        self.cost.uploaded += uploaded;
        self.cost.waiting = waiting - uploaded.min(waiting);
        self.cost.upload += began.elapsed().as_secs_f64();
        let (mut finished, mut held, mut kept) = (Vec::new(), Vec::new(), std::collections::VecDeque::new());
        for pending in self.uploads.drain(..) {
            let uploaded = pending.upload().is_none_or(|u| u.finished().is_some());
            if !uploaded || held.contains(&pending.d) {
                held.push(pending.d);
                kept.push_back(pending);
                continue;
            }
            match pending.result {
                Ok((upload, built, from)) => {
                    if let Some(upload) = upload
                        && jobs.contains(&pending.d)
                    {
                        let triangles = upload.triangles();
                        self.ready.insert(pending.d, (upload.finished().flatten(), triangles, BuiltFrom { triangles, ..from }));
                    }
                    finished.push(Finished::Built { d: pending.d, world: pending.text, built, ran: Some(pending.ran) });
                }
                Err(()) => finished.push(Finished::Failed { d: pending.d }),
            }
        }
        self.uploads = kept;
        finished
    }

    fn set_shown(&mut self, d: i64, shown: f64) {
        if let Some(node) = self.nodes.get(&d)
            && let Some(material) = node.get_material_override()
        {
            material.cast::<ShaderMaterial>().set_shader_parameter("shown", &shown.to_variant());
        }
    }

    fn tick(&mut self) {
        let Some(map) = self.map.clone() else { return };
        self.stopped = "start";
        let now = self.clock.elapsed().as_secs_f64();
        let chart = map.chart();
        let part = std::time::Instant::now();
        self.view_before = self.view_last;
        self.keep_world(&map, &chart);
        self.part(4, part);
        let shown = self.drone.shown();
        self.view_last = Some((shown.position, shown.scale));
        let camera = shown.position;
        let Some(world) = self.world.clone() else { return };
        let text = self.text.clone();
        let start = self.below.as_ref().map(|b| (b.face, b.base.0.clone(), b.base.1.clone()));
        let part = std::time::Instant::now();
        let found = match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
            Ok(found) => found,
            Err(error) => {
                godot_warn!("ErSurfaceMap: the point below: {error:?}");
                return;
            }
        };
        // The point below where the drone will be over the next second, asked on a thread of its own (Warmer): what
        // the chart is asked there for the first time is worked out off the frame
        if map.smooth.is_some() {
            if let Some((was, then)) = self.warm_from
                && now > then
            {
                let speed = (0..3).map(|i| (camera[i] - was[i]).powi(2)).sum::<f64>().sqrt() / (now - then);
                // (a drone all but still asks nothing new)
                if speed * WARM_AHEAD[WARM_AHEAD.len() - 1] > 0.25 * found.height.abs() * map.rho {
                    let points =
                        WARM_AHEAD.map(|t| [0, 1, 2].map(|i| camera[i] + (camera[i] - was[i]) / (now - then) * t)).to_vec();
                    let start = (found.face, found.base.0.clone(), found.base.1.clone());
                    self.warmer.get_or_insert_with(Warmer::new).ask(WarmJob::Ahead { map: map.clone(), world: world.clone(), points, start });
                }
            } else if self.warm_from.is_none() {
                // (the map's first tick: every face asked about once, from the drone's outward)
                let host = format!("ErSurfaceMap {}", map.name);
                self.warmer.get_or_insert_with(Warmer::new).ask(WarmJob::Whole { map: map.clone(), world: world.clone(), from: found.face, host });
            }
            self.warm_from = Some((camera, now));
        }
        // The nearest part of the body, if it's another than the one the walk stays on (a knot's next strand, a
        // monkey's ear): the surface as it's drawn says when one is nearer, and a search of every face then finds it.
        // Looked for again only after a while where the search finds nothing nearer (the drawn one a little off)
        let mut found = found;
        self.nearer_wait = self.nearer_wait.saturating_sub(1);
        if self.nearer_wait == 0
            && let Some(drawn) = self.surface_rays.as_ref().filter(|shown| shown.scale > 0.0)
            && nearer_part(&drawn.rays, drawn.base, drawn.scale, camera, found.height.abs() * map.rho).is_some()
        {
            match map.asked(|| below_anywhere(&map.mesh, &chart, &map.search, &world, camera)) {
                Ok(other) if other.height.abs() < found.height.abs() => found = other,
                _ => self.nearer_wait = NEARER_WAIT,
            }
        }
        // Whether the camera is under the surface (inside the body): the side of it the point below is seen from, its
        // height's sign along the chart's normal there. A smooth chart with pieces no split makes regular gives the
        // point below no normal (the triangle monkey: its height is the distance alone, and the map was never
        // under: from inside its frames stood whole behind the floor): there by the chart's normal asked for at
        // that one point, as the frames stand by it.
        let under = match found.normal {
            Some(_) => Some(found.height < 0.0),
            None => {
                let u = (eternal_return_engine::numbers::quotient(&found.base.0, &world.n) + found.d[0] * eternal_return_engine::numbers::quotient(&IBig::ONE, &world.n)).clamp(0.0, 1.0);
                let v = (eternal_return_engine::numbers::quotient(&found.base.1, &world.n) + found.d[1] * eternal_return_engine::numbers::quotient(&IBig::ONE, &world.n)).clamp(0.0, 1.0);
                map.asked(|| chart.normal(found.face, u, v)).ok().map(|normal| {
                    (0..3).map(|a| (camera[a] / map.rho - found.foot[a]) * normal[a]).sum::<f64>() < 0.0
                })
            }
        };
        self.under = under.unwrap_or(self.under);
        self.part(0, part);
        self.height = (found.height.abs() * map.rho).max(1e-300);
        if !self.started {
            // The drone sized at the first point below: DRONE_HEIGHT of its meters over the surface
            self.drone =
                Drone::new(self.live.flight.as_ref().ok(), self.drone.pose.position, self.height / DRONE_HEIGHT);
            self.drone.set_host_clip_start(self.host_clip_start);
            self.started = true;
        }
        let part = std::time::Instant::now();
        let finished = self.take_builds();
        self.part(5, part);
        let s = &map.settings;
        let settings = tick::Settings {
            focal: s.focal,
            bar: 2.0 * s.half_width,
            outline: s.outline,
            radius: s.radius * self.detail,
            min_bar_px: s.min_bar_px,
            sight: s.window * self.drone.features.clip_end,
            fade: s.fade.clone(),
            fade_grain: map.fade_grain,
            fade_steps: map.fade_steps,
        };
        let at = cell_floor::Map {
            text: &text,
            world: &world,
            levels: self.levels,
            k: map.k,
            mesh: &map.mesh,
            chart: &chart,
            corner_edges: &map.corner_edges,
            motif: &map.motif,
            face: found.face,
            sides: map.mesh.sides(found.face),
            sigma: map.sigma[found.face],
            base: (&found.base.0, &found.base.1),
            d: found.d,
            height: found.height,
            foot: found.foot,
        };
        // A substitution map's view of the world now: what its kept levels read of the map, the world and the point
        // below, and the outlined motif's bars a kind (a giant level's bar under the drone)
        let rule_map = map.levels_map(&chart);
        let sub = map.rule_floor.as_ref().zip(rule_map.as_ref()).map(|(floor, of)| SubMap {
            map: of,
            rule: floor.rule,
            here: Here { text: &text, world: &world, levels: self.levels },
            below: &found,
            bars: &floor.inside,
            box_corner: map.constants.box_corner,
        });
        let kept = self.kept.clone();
        // (asked again if a smooth chart's trees lacked something: the builds finished kept for it)
        let part = std::time::Instant::now();
        let decided = match map.asked(|| match sub.as_ref() {
            Some(sub) => self.floor.tick(&mut self.motion, sub, &kept, camera, settings.clone(), &map.tunables, now, now, false, true, finished.clone()),
            None => self.floor.floor.tick(&mut self.motion, &at, camera, settings.clone(), &map.tunables, now, now, false, true, finished.clone()),
        }) {
            Ok(Ticked::Flight(decided)) => decided,
            Ok(Ticked::Start) => {
                self.stopped = "a start";
                return;
            }
            Err(error) => {
                godot_warn!("ErSurfaceMap: the tick: {error:?}");
                return;
            }
        };
        self.part(1, part);
        // The levels drawn with no builds this tick (patches.rs): a cells map's, each where what's drawn of it stays
        // inside the drone's face and on the surface (the engine's ground.rs). A level whose cells are small next to
        // the sight is a patch of cells round its lattice point under the drone, as far as its build would reach;
        // one whose cells are bigger is its bars near the drone cut to a box round the foot, and the levels coarser
        // than one whose bar holds that box aren't drawn at all. A level with little room to spare (to a side of its
        // face, or of its bend) is built as well, so the build is there by the time it can't be drawn this way.
        let mut patch_levels: Vec<PatchLevel> = Vec::new();
        let mut near_levels: Vec<(i64, usize)> = Vec::new();
        let mut left_why = String::new();
        let mut unbuilt = std::collections::BTreeSet::new();
        let mut faces_near = 1;
        let part = std::time::Instant::now();
        if map.rule_floor.is_none() && !map.outlined.is_empty() && patches_on() {
            let sight = s.window * self.drone.features.clip_end;
            match map.asked(|| eternal_return_engine::ground::grounds(&map.mesh, &chart, &world, self.levels, map.k, &found, GROUND_REACH * sight)) {
                Ok(grounds) => {
                    faces_near = grounds.len();
                    let full = (s.radius * self.detail).ceil().max(2.0);
                    // (how far the surface may stray from a level's plane so far out: a share of that distance)
                    let allowed = |reach: f64| PATCH_FLAT * map.constants.measures[0] * reach.max(self.height);
                    let mut covered = false;
                    let today = patches::Today {
                        world: &world,
                        levels: self.levels,
                        place: &|other, levels| map.place(&world, self.levels, other, levels).ok(),
                    };
                    let mut patches = std::mem::take(&mut self.patches);
                    // (finest first: decided.wanted's order)
                    for &(d, shown, _coarse) in &decided.wanted {
                        if covered {
                            // (under a bar that holds the view: neither drawn nor built)
                            unbuilt.insert(d);
                            continue;
                        }
                        // The level on each face near the drone (the drone's own first)
                        let lattices: Vec<eternal_return_engine::ground::Lattice> = grounds.iter().map(|ground| ground.level(d)).collect();
                        if !lattices.iter().all(|l| [l.origin, l.eu, l.ev].iter().flatten().all(|x| x.is_finite())) {
                            continue;
                        }
                        let cell = norm3(lattices[0].eu).max(norm3(lattices[0].ev)).max(1e-300);
                        // (as far as the sight from the foot, which is up to a cell's half diagonal from the point)
                        let cells = sight / cell + 0.75;
                        if cells >= PATCH_LEAST || cells >= full {
                            let radius = cells.ceil().min(full);
                            // (a patch's cells reach two past its radius: the faces any of it is on)
                            let on: Vec<usize> = (0..grounds.len()).filter(|&g| face_within(&lattices[g].sides, grounds[g].sides == 3, radius + 2.0)).collect();
                            let fits = |spare: f64| {
                                on.iter().all(|&g| lattices[g].room >= radius + spare && lattices[g].bend * (radius + spare).powi(2) <= allowed((radius + spare) * cell))
                            };
                            if fits(1.0) {
                                let split = (cell / (PATCH_PIECE * self.height)).log2().ceil().clamp(0.0, 8.0) as u32;
                                for &g in &on {
                                    let lattice = lattices[g];
                                    let clip = lattice.sides.iter().any(|&side| side < radius + 2.0).then_some(lattice.sides);
                                    patch_levels.push(PatchLevel { d, lattice, radius: radius as i64, shown, split, sides: grounds[g].sides, clip });
                                }
                                if fits(PATCH_ROOM) {
                                    unbuilt.insert(d);
                                }
                            } else if left_why.is_empty() {
                                let worst = on.iter().map(|&g| lattices[g]).min_by(|a, b| a.room.total_cmp(&b.room)).unwrap_or(lattices[0]);
                                left_why = format!(" ({d}: {:.3} cells to a side for {radius}, bent {:.2e} of {:.2e})", worst.room, worst.bend * (radius + 1.0).powi(2), allowed((radius + 1.0) * cell));
                            }
                        } else {
                            // (the box the sight and a quarter each way: it's cut again once the drone has flown that
                            // quarter, or sooner for its depth, Patches::near())
                            let half = patches::NEAR_REACH * sight / cell;
                            let on: Vec<usize> = (0..grounds.len()).filter(|&g| face_within(&lattices[g].foot_sides, grounds[g].sides == 3, half)).collect();
                            let fits = |spare: f64| {
                                on.iter().all(|&g| lattices[g].foot_room >= spare * half && lattices[g].bend * (spare * half).powi(2) <= allowed(spare * half * cell))
                            };
                            if fits(1.0) {
                                // (held by a bar on every face it's on: nothing coarser is seen)
                                let (mut held, mut drawn) = (true, false);
                                for &g in &on {
                                    let ground = &grounds[g];
                                    if let Some(cover) = patches.near(&map, &today, d, ground.face, ground.sides, &lattices[g], ground.place, half, sight, self.height) {
                                        near_levels.push((d, ground.face));
                                        held &= cover;
                                        drawn = true;
                                    }
                                }
                                covered = drawn && held;
                                if fits(2.0) {
                                    unbuilt.insert(d);
                                }
                            } else if left_why.is_empty() {
                                let worst = on.iter().map(|&g| lattices[g]).min_by(|a, b| a.foot_room.total_cmp(&b.foot_room)).unwrap_or(lattices[0]);
                                left_why = format!(" ({d}: {:.3} cells to a side for {half:.3}, bent {:.2e} of {:.2e})", worst.foot_room, worst.bend * half.powi(2), allowed(half * cell));
                            }
                        }
                    }
                    self.patches = patches;
                }
                Err(error) => godot_warn!("ErSurfaceMap: the ground: {error:?}"),
            }
        }
        // A substitution map's levels drawn with no builds (sub_patches.rs): as supertiles where the sight is a few of
        // their tiles or more, cut near the foot where it's fewer
        let mut sub_drawn = sub_patches::Drawn::default();
        let foot_place = [0, 1, 2].map(|a| map.rho * found.foot[a]);
        if let (Some(sub), Some(of), true) = (sub.as_ref(), rule_map.as_ref(), patches_on()) {
            let sight = s.window * self.drone.features.clip_end;
            let full = (s.radius * self.detail).ceil().max(2.0);
            let today = patches::Today { world: &world, levels: self.levels, place: &|other, levels| map.place(&world, self.levels, other, levels).ok() };
            let mut subs = std::mem::take(&mut self.sub_patches);
            let height = self.height;
            // (how far a level's outlines reach from the drone, if the drone is that near: a build's)
            let measured = self.floor.measured().cloned();
            let outlines = |d: i64| measured.as_ref().map(|m| m.outline_within(d)).filter(|&within| height < within);
            match map.asked(|| subs.tick(&map, of, &sub.here, &found, &kept, &today, &decided.wanted, foot_place, sight, height, full, &outlines)) {
                Ok(drawn) => {
                    unbuilt.extend(drawn.unbuilt.iter().copied());
                    if left_why.is_empty() {
                        left_why = drawn.why.clone();
                    }
                    sub_drawn = drawn;
                }
                Err(error) => godot_warn!("ErSurfaceMap: the substitution floor's levels: {error:?}"),
            }
            self.sub_patches = subs;
        }
        self.part(7, part);
        let acting = std::time::Instant::now();
        for action in &decided.actions {
            match action {
                Action::Write { d, shown } => {
                    if let Some((mesh, triangles, from)) = self.ready.remove(d) {
                        self.write_level(&map, *d, mesh, triangles, *shown);
                        self.built_from.insert(*d, from);
                    }
                }
                Action::Drop { d } => {
                    self.ready.remove(d);
                }
                Action::Recolor { d, shown } => self.set_shown(*d, *shown),
                Action::Ask { d, priority, urgent, coarse, center, reach, .. } => {
                    // (a level drawn as a patch, with room to spare, is not built)
                    if unbuilt.contains(d) {
                        continue;
                    }
                    let (Some(ask), Some(workers)) = (self.floor.floor.build_ask(action), self.workers.as_ref()) else {
                        continue;
                    };
                    // (a build whose mesh is being uploaded is still under way to the floor)
                    let uploading = self.uploads.iter().any(|p| p.d == *d && p.result.is_ok());
                    // A substitution map's build still waiting is only rated again, not handed in again, while its
                    // middle is within FRESH of its reach of the new one, in the same world, and it's coarse if this one
                    // is (the add-on's build_level()): handed in again it went to the back of its level's work, and in
                    // a glide asked anew every tick it would wait for ever
                    let fresh = sub.is_some()
                        && self.floor.floor.jobs.iter().any(|(e, job)| {
                            let apart = (0..3).map(|a| (job.center[a] - center[a]).powi(2)).sum::<f64>().sqrt();
                            e == d && job.world == text && (job.coarse || !*coarse) && apart < map.fresh * reach
                        });
                    let asked = if uploading {
                        Asked::Running
                    } else if let Some(rated) = fresh.then(|| workers.rate(*d, *priority)).flatten() {
                        rated
                    } else {
                        let (world, text, levels) = (world.clone(), text.clone(), self.levels);
                        let below = sub.is_some().then(|| found.clone());
                        workers.ask(Job { d: *d, priority: *priority, ask, world, text, levels, camera, below })
                    };
                    match asked {
                        Asked::Submitted => self.floor.floor.submitted(
                            *d,
                            cell_floor::Job {
                                asked: now,
                                priority: *priority,
                                center: *center,
                                world: text.clone(),
                                coarse: *coarse,
                                urgent: *urgent,
                            },
                        ),
                        Asked::Running | Asked::Rated => self.floor.floor.rerated(*d, *priority, *urgent),
                    }
                }
                Action::Free { d } => {
                    if let Some(mut node) = self.nodes.remove(d) {
                        node.queue_free();
                    }
                    self.built_from.remove(d);
                }
                Action::Cancel { d } => {
                    if let Some(workers) = self.workers.as_ref() {
                        workers.cancel(*d);
                    }
                }
            }
        }
        self.part(5, acting);
        // What the floor wants drawn, for the stats line: its fine levels (the plain ones, fading in), its coarse ones
        // (whole bars, out to where one holds the view) and whether one does (9 December 2026: the knot's floor
        // pattern missing in a screenshot: which levels were wanted then)
        {
            let range = |coarse: bool| {
                let mut ds = decided.wanted.iter().filter(|w| w.2 == coarse).map(|w| w.0);
                let first = ds.next();
                first.map(|a| ds.fold((a, a), |(lo, hi), d| (lo.min(d), hi.max(d)))).map_or(String::from("-"), |(lo, hi)| format!("{lo}..{hi}"))
            };
            // (and how it's drawn: the levels with no builds, as patches or cut near the drone, and those left to the
            // builds, why the first of them is: too near a side of its face, or the surface too bent across it)
            let sub_level = |d: i64| sub_drawn.supers.contains(&d) || sub_drawn.near.iter().any(|level| level.0 == d);
            let left = decided.wanted.iter().filter(|w| !self_drawn(&patch_levels, &near_levels, &unbuilt, w.0) && !sub_level(w.0)).count();
            self.wanted_note = format!(
                "wants fine {} coarse {}{}, {} as patches {} cut near on {} faces ({} triangles; {} cuts so far, {:.2} ms and {:.0} polygons each{}) {} built{}",
                range(false),
                range(true),
                if decided.covered { " covered" } else { "" },
                patch_levels.iter().map(|level| level.d).chain(sub_drawn.supers.iter().copied()).collect::<std::collections::BTreeSet<_>>().len(),
                near_levels.iter().map(|level| level.0).chain(sub_drawn.near.iter().map(|level| level.0)).collect::<std::collections::BTreeSet<_>>().len(),
                faces_near,
                self.patches.triangles + self.sub_patches.triangles,
                self.patches.cut.0,
                1000.0 * self.patches.cut.1 / self.patches.cut.0.max(1) as f64,
                self.patches.cut.2 as f64 / self.patches.cut.0.max(1) as f64,
                if map.rule_floor.is_some() {
                    let (rungs, near) = (self.sub_patches.rung_cuts, self.sub_patches.near_cuts);
                    format!(
                        "; rungs {} cut, {:.2} ms each; near {} cut, {:.2} ms each; placing {:.2} ms",
                        rungs.0,
                        1000.0 * rungs.1 / rungs.0.max(1) as f64,
                        near.0,
                        1000.0 * near.1 / near.0.max(1) as f64,
                        1000.0 * self.sub_patches.placing
                    )
                } else {
                    String::new()
                },
                left,
                left_why
            );
            if user_args().iter().any(|a| a == "--sub-debug") {
                self.wanted_note.push_str(&self.sub_patches.debug());
            }
        }
        let part = std::time::Instant::now();
        let done = match map.asked(|| match sub.as_ref() {
            Some(sub) => self.floor.finish(sub, &kept, &decided.wanted, decided.covered),
            None => self.floor.floor.finish(&at, &decided.wanted, decided.covered),
        }) {
            Ok(done) => done,
            Err(error) => {
                godot_warn!("ErSurfaceMap: the finish: {error:?}");
                return;
            }
        };
        self.part(2, part);
        // Each level placed about the camera, and pushed in depth by its shader (1 + its push), finer on top: the
        // finest at its true depth, each coarser one a step further and the map's own surface furthest, behind them
        // all. From under the surface (the camera inside the body) the same: the floor is where it is from both
        // sides, and of the 3D frames, which stand on its far side, one sees from inside what reaches through it,
        // their sunk feet. That's the frames' own doing (Frames::set_under(): each piece drawn up to its own ground
        // and no further), not the floor's depth: the surface as it's drawn is off the chart's own by a share of its
        // distance, more than a far frame's foot is deep, and every way of hiding the frames behind it moved with
        // the distance (6 and 7 December 2026: drawn a step or two back it cut them off a tenth of their distance
        // high, "the floor moves as i get closer to it"; at its true depth their feet were "growing out of the
        // floor"; far back they stood whole, which isn't what's there).
        //
        // The pushes are PUSH_SHARE of the map's own (the add-on's, for Blender's depth): what's sunk under the
        // floor, a frame's foot, shows through it as far as the plain surface is pushed, by a share of its distance
        // (posts that run on under the design's lines, longer the further off), and the user is trying them ten
        // times smaller (7 December 2026: "ill see how i like it"). The surface no nearer than PLAIN_BEHIND all the
        // same: its cells stand off the chart's own, and nearer than that it covered the design in the hollows.
        //
        // Ranked by the levels' numbers, the engine's own order (the add-on's): finest first. A level's number is its
        // size whatever world it was built in: one kept from before a loop is the same level, and its place's scale
        // only says how much smaller today's units are. (From 9 to 11 December 2026 they were ranked by that scale
        // over k to the number, taken for the cells' size: a level built some loops back, as the fine ones a dive
        // builds ahead are, was ranked that many levels coarser than it is and pushed behind coarser levels, whose
        // bars then covered its design: the user's "strapwork pattern missing or flickering on the floor". Flown
        // both ways with the frames hidden, 3 heights a second: 106 pops, the most 8.9% of the picture, 12 of them
        // at a loop, by the scale; 52, 2.6% and 1 by the number, those left a level landing.)
        //
        // The levels drawn as patches take their places in the one order, and their builds, if they have any, aren't
        // drawn.
        let step = self.push_share * map.push_step;
        let sub_levels: Vec<i64> = sub_drawn.supers.iter().copied().chain(sub_drawn.near.iter().map(|level| level.0)).collect();
        self.patched =
            patch_levels.iter().map(|level| level.d).chain(near_levels.iter().map(|level| level.0)).chain(sub_levels.iter().copied()).chain(unbuilt.iter().copied()).collect();
        let mut order: Vec<i64> = done
            .pushed
            .iter()
            .copied()
            .filter(|d| !self.patched.contains(d))
            .chain(patch_levels.iter().map(|level| level.d))
            .chain(near_levels.iter().map(|level| level.0))
            .chain(sub_levels.iter().copied())
            .collect();
        order.sort_unstable_by(|a, b| b.cmp(a));
        order.dedup();
        let mut push = BTreeMap::new();
        for (rank, d) in order.iter().enumerate() {
            push.insert(*d, rank as f64 * step);
        }
        let deepest = (order.len() as f64 * step).max(PLAIN_BEHIND);
        let shown: Vec<i64> = done.places.iter().map(|(d, _, _)| *d).filter(|d| !self.patched.contains(d)).collect();
        for (d, node) in self.nodes.iter_mut() {
            if !shown.contains(d) {
                node.set_visible(false);
            }
        }
        self.placed = shown.len() + patch_levels.len() + near_levels.len() + sub_drawn.supers.len() + sub_drawn.near.len();
        {
            // Each patch from its own units (a cell a unit) to the map's, about the camera: its lattice point, a
            // cell's two sides, and the face's normal there
            let placed: Vec<patches::Placed> = patch_levels
                .iter()
                .map(|level| {
                    let column = |a: V3| Vector3::new(a[0] as f32, a[1] as f32, a[2] as f32);
                    let (eu, ev) = (column(level.lattice.eu), column(level.lattice.ev));
                    let normal = eu.cross(ev).normalized() * eu.length();
                    let at = column([0, 1, 2].map(|a| level.lattice.origin[a] - camera[a]));
                    let transform = Transform3D::new(Basis::from_cols(eu, ev, normal), at);
                    patches::Placed {
                        d: level.d,
                        sides: level.sides,
                        radius: level.radius,
                        split: level.split,
                        clip: level.clip,
                        transform,
                        push: push.get(&level.d).copied().unwrap_or(0.0),
                        shown: level.shown,
                    }
                })
                .collect();
            let near: Vec<patches::PlacedNear> =
                near_levels.iter().map(|&(d, face)| patches::PlacedNear { d, face, push: push.get(&d).copied().unwrap_or(0.0) }).collect();
            let part = std::time::Instant::now();
            let mut patches = std::mem::take(&mut self.patches);
            patches.place(&mut self.base_mut(), &map, &placed);
            // (a level's node is made when it's first cut, with the built levels' material)
            let (shader, floor) = (self.shader.clone().expect("made at ready"), map.colors.floor);
            let material = || {
                let mut material = ShaderMaterial::new_gd();
                material.set_shader(&shader);
                material.set_shader_parameter("shown", &1.0f64.to_variant());
                material.set_shader_parameter("floor_color", &Color::from_rgba(floor[0], floor[1], floor[2], floor[3]).to_variant());
                material
            };
            patches.place_near(&mut self.base_mut(), camera, &near, &material);
            self.patches = patches;
            // A substitution map's (sub_patches.rs)
            let mut subs = std::mem::take(&mut self.sub_patches);
            if map.rule_floor.is_some() {
                let shown = |d: i64| decided.wanted.iter().find(|w| w.0 == d).map_or(1.0, |w| w.1);
                let mut levels: Vec<i64> = sub_levels.clone();
                levels.sort_unstable();
                levels.dedup();
                // (outlined where the drone is within a level's outlines' reach, if it's that near, as a build's:
                // cell_floor.rs's build_ask(); each level's from the first's by the loop factor, a level's shrink being
                // worked out exactly each time)
                let height = self.height;
                let loop_factor = map.rule_floor.as_ref().map_or(1.0, |floor| floor.rule.loop_factor);
                let first = levels.first().copied().unwrap_or(0);
                let reference = self.floor.measured().map(|m| m.outline_within(first));
                let placed: Vec<sub_patches::Placed> = levels
                    .iter()
                    .map(|&d| {
                        let outline_within = reference.map(|within| within * loop_factor.powi((first - d) as i32)).filter(|&within| height < within);
                        sub_patches::Placed { d, push: push.get(&d).copied().unwrap_or(0.0), shown: shown(d), outline_within }
                    })
                    .collect();
                let (here_levels, height) = (self.levels, self.height);
                let today = patches::Today { world: &world, levels: here_levels, place: &|other, levels| map.place(&world, here_levels, other, levels).ok() };
                subs.place(&mut self.base_mut(), &map, &today, camera, foot_place, height, &placed, &material);
            }
            self.sub_patches = subs;
            self.part(7, part);
        }
        for (d, center, scale) in &done.places {
            if self.patched.contains(d) {
                continue;
            }
            if let Some(node) = self.nodes.get_mut(d) {
                let at = [center[0] - camera[0], center[1] - camera[1], center[2] - camera[2]];
                let (at, scale) = (Vector3::new(at[0] as f32, at[1] as f32, at[2] as f32), *scale as f32);
                // (a level built many levels up, in a dive faster than its builds, placed past a float's range here:
                // not drawn, as Godot can't place it)
                if !(at.is_finite() && scale.is_finite()) {
                    node.set_visible(false);
                    continue;
                }
                node.set_position(at);
                node.set_scale(Vector3::splat(scale));
                node.set_visible(true);
                set_push(node, push.get(d).copied().unwrap_or(0.0));
            }
        }
        // The map's own surface, under them all: the giant level's color the drone is in, else the floor's
        let tint = match done.tint {
            Some((source, (strip, paint))) => {
                if strip {
                    map.colors.outline
                } else {
                    let table = map.level_colors(source);
                    table.get(3 * paint.max(0) as usize).copied().unwrap_or(map.colors.floor)
                }
            }
            None => map.colors.floor,
        };
        // The map's own surface, built about the camera (again once it's left where it was built, or in another world),
        // pushed under every level: built on its own thread, the last one drawn till the next is in
        let part = std::time::Instant::now();
        if let Some(mut done) = self.surface_builder.as_mut().and_then(|b| b.finished()) {
            self.surface_builds.0 += 1;
            self.surface_builds.1 += done.ran;
            self.surface_builds.2 = self.surface_builds.2.max(done.ran);
            self.surface_builds.3 += done.asked.given;
            // Its polygons for rays at once (a click, a step of flight: they don't wait for the renderer)
            let placed = if done.text == self.text {
                Some(([0.0; 3], 1.0))
            } else {
                map.place(&world, self.levels, &done.world, done.levels).ok()
            };
            if let Some((offset, scale)) = placed {
                let base = [0, 1, 2].map(|a| offset[a] + scale * done.base[a]);
                self.surface_rays = Some(RaysShown { rays: done.rays.clone(), base, scale });
            }
            let upload = done.mesh.take().map(Upload::new);
            self.surface_pending = Some((done, upload));
        }
        // The one built last is uploaded a surface a tick (a smooth map's is tens of thousands of triangles: whole, 13
        // to 15 ms of a frame on this Mac), then drawn in the one before's place
        if let Some(upload) = self.surface_pending.as_mut().and_then(|(_, upload)| upload.as_mut()) {
            if upload.finished().is_none() {
                upload.step();
            }
        }
        if self.surface_pending.as_ref().is_some_and(|(_, upload)| upload.as_ref().is_none_or(|u| u.finished().is_some())) {
            let (done, upload) = self.surface_pending.take().expect("a pending surface");
            let placed = if done.text == self.text {
                Some(([0.0; 3], 1.0))
            } else {
                map.place(&world, self.levels, &done.world, done.levels).ok()
            };
            if let (Some((offset, scale)), Some(surface)) = (placed, self.surface.as_mut()) {
                surface.set_mesh(&upload.and_then(|u| u.finished().flatten()).unwrap_or_else(ArrayMesh::new_gd));
                let base = [0, 1, 2].map(|a| offset[a] + scale * done.base[a]);
                self.surface_base =
                    Some(SurfaceShown { built: done.text, base, reach: scale * done.reach, scale });
            }
        }
        let clip_end = self.drone.features.clip_end;
        let stale = self.surface_base.as_ref().is_none_or(|shown| {
            let (base, reach) = (shown.base, shown.reach);
            let moved =
                ((base[0] - camera[0]).powi(2) + (base[1] - camera[1]).powi(2) + (base[2] - camera[2]).powi(2)).sqrt();
            shown.built != self.text
                || moved > clip_end
                || moved.is_nan()
                || 2.0 * clip_end > reach
                || reach > 10.0 * SURFACE_REACH * clip_end
        });
        // (not while the last build is still being uploaded: it would be asked for again)
        if stale && self.surface_pending.is_none() {
            let builder = self.surface_builder.get_or_insert_with(SurfaceBuilder::new);
            builder.ask(SurfaceJob {
                map: map.clone(),
                world: world.clone(),
                text: text.clone(),
                levels: self.levels,
                base: camera,
                reach: SURFACE_REACH * clip_end,
            });
        }
        self.part(3, part);
        // (the last surface built, in a dive faster than its builds a hundred levels up, scaled here past a float's
        // range: not drawn till the next is in, as Godot can't place it)
        let placed = self.surface_base.as_ref().map(|shown| {
            let place = [0, 1, 2].map(|a| (shown.base[a] - camera[a]) as f32);
            (Vector3::new(place[0], place[1], place[2]), shown.scale as f32)
        });
        let placed = placed.filter(|(at, scale)| at.is_finite() && scale.is_finite());
        if let Some(surface) = self.surface.as_mut() {
            surface.set_visible(placed.is_some());
        }
        if let (Some(surface), Some((at, scale))) = (self.surface.as_mut(), placed) {
            surface.set_position(at);
            surface.set_scale(Vector3::splat(scale));
            if let Some(material) = surface.get_material_override() {
                let mut material = material.cast::<ShaderMaterial>();
                // (behind every level, and by as much as its floats may be off: see PLAIN_FLOATS)
                let floats = self.surface_base.as_ref().map_or(0.0, |shown| PLAIN_FLOATS * shown.reach / self.height);
                material.set_shader_parameter("push", &deepest.max(floats).to_variant());
                material.set_shader_parameter(
                    "floor_color",
                    &Color::from_rgba(tint[0], tint[1], tint[2], tint[3]).to_variant(),
                );
            }
        }
        // The 3D frames, standing on the floor's surface (not pushed)
        if let (Some(frames_map), Some(frames)) = (map.frames.as_ref(), self.frames.as_mut()) {
            frames.set_under(self.under);
            let here = frames::Here {
                on: frames::Lattice::Surface(frames::Surface {
                    map: &map,
                    mesh: &map.mesh,
                    world: &world,
                    k: map.k,
                    below: &found,
                    kept: &kept,
                    clock: self.clock,
                }),
                text: &text,
                levels: self.levels,
                camera,
                forward: self.drone.view(self.live.flight.as_ref().ok()),
                h: self.height,
                clip_end,
                detail: self.detail,
                reach: self.view_reach,
                most: self.pieces_most,
                lod: self.frames_lod,
                whole: self.frames_whole,
            };
            let part = std::time::Instant::now();
            frames.tick(frames_map, &here, &mut self.motion, &map.tunables);
            self.part(6, part);
        }
        self.below = Some(found);
        self.stopped = "";
    }
}

impl ErSurfaceMap {
    /// Whether a ray from the camera along way (a unit vector, the map's axes) meets the surface within the clip end:
    /// tried against the map's own surface as it's drawn (its polygons, built about the camera: what's seen is what's
    /// clicked). It was sphere traced by the point below's height, which on a body with hollows isn't how far the
    /// surface is: on the monkey a third of the rays over the view were wrong (most met the sky), and on a smooth
    /// chart a step landed just past the surface and ran on inside (the user couldn't select the monkey, 6 December
    /// 2026; tests/click_what_you_see.gd). Before the first surface is built, traced that way still.
    fn meets(&self, way: V3) -> bool {
        let from = self.drone.shown().position;
        let reach = self.drone.features.clip_end;
        if let Some(shown) = self.surface_rays.as_ref().filter(|shown| shown.scale > 0.0) {
            let o = [0, 1, 2].map(|a| (from[a] - shown.base[a]) / shown.scale);
            return shown.rays.first(o, way, reach / shown.scale).is_some();
        }
        let (Some(map), Some(world)) = (self.map.clone(), self.world.clone()) else { return false };
        let chart = map.chart();
        let mut start = self.below.as_ref().map(|b| (b.face, b.base.0.clone(), b.base.1.clone()));
        let mut along = 0.0;
        for _ in 0..256 {
            let p = [from[0] + way[0] * along, from[1] + way[1] * along, from[2] + way[2] * along];
            let Ok(found) = map.asked(|| below(&map.mesh, &chart, &map.search, &world, p, start.clone())) else { break };
            let height = found.height.abs() * map.rho;
            if height <= 1e-6 * (along + height) {
                return true;
            }
            along += height;
            if along > reach {
                break;
            }
            start = Some((found.face, found.base.0.clone(), found.base.1.clone()));
        }
        false
    }

    /// A frame of dt: the drone flown by the raw axes and the keyboard's overrides (drone::Drone::frame()), auto scale
    /// measuring to the surface below (the point below the camera at each step)
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        let (Some(map), Some(world)) = (self.map.clone(), self.world.clone()) else { return };
        if !self.started || self.live.flight.is_err() || self.following {
            return;
        }
        // Select Nearest: the map is the one object there is, selected (its config applied) whenever it's let go
        if !self.selected && self.live.flight.as_ref().is_ok_and(|f| f.select_nearest) {
            self.selected = true;
            if let Some(config) = map.config.as_ref() {
                self.live.apply_config(config);
            }
        }
        let start = self.below.as_ref().map(|b| (b.face, b.base.0.clone(), b.base.1.clone()));
        let chart = map.chart();
        let origin = self.mesh_origin(&chart, &world);
        // Past float32's range (a map over 2^128 units deep: the endless planes start 1,000 levels down), the point
        // below: the add-on's get_pivot_vector() falls back to it past a float's range, and Blender's float32 drone
        // can't be turned about a point further out (pivoting about one 10^301 away flung the drone out of range)
        let center = Some(origin).filter(|c| c.iter().all(|x| x.abs() <= f32::MAX as f64));
        let Ok(flight) = self.live.flight.as_ref() else { return };
        let drawn = self.surface_rays.as_ref().filter(|shown| shown.scale > 0.0).map(|s| (s.rays.clone(), s.base, s.scale));
        let mut around = MapAround { map: &map, chart, world: &world, start, center, selected: self.selected, drawn };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }
}

/// What the drone flies over on a surface map, for the core's features: the point below, from near where the last was
/// found (start), and the mesh's origin (None past a float's range)
struct MapAround<'a> {
    map: &'a Map,
    chart: Chart<'a>,
    world: &'a World,
    start: Option<(usize, IBig, IBig)>,
    center: Option<V3>,
    selected: bool,
    /// The map's own surface as it's drawn, for rays: its polygons, and where its base is and how many times bigger
    /// its units are in the world now
    drawn: Option<(Arc<rays::Rays>, V3, f64)>,
}

impl MapAround<'_> {
    fn below(&self, p: V3) -> Option<Below> {
        FLY_CALLS.with(|c| c.set(c.get() + 1));
        self.map.asked(|| below(&self.map.mesh, &self.chart, &self.map.search, self.world, p, self.start.clone())).ok()
    }
}
thread_local! {
    /// How many times the flight's step asked for the point below (MapAround::below()): counted through a step, and
    /// the last step's count kept (tick_cost()'s "fly_calls", beside "fly", the step's time)
    static FLY_CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static FLY_LAST: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl Surroundings for MapAround<'_> {
    /// The point below p: the map's surface, which auto scale and gravity always measure to (surface_only); its
    /// origin the mesh's (a torus's center), which zoom and orbit turn about and tidal lock without its Mesh setting
    /// measures to, as in the add-on (the point below past a float's range)
    fn measure(&mut self, p: V3) -> Option<Target> {
        if !self.selected {
            return None;
        }
        let found = self.below(p)?;
        let rho = self.map.rho;
        let mut point = [rho * found.foot[0], rho * found.foot[1], rho * found.foot[2]];
        // (the nearest part of the body, where it's another than the one the point below is on: the drawn surface's
        // own nearest point, until the tick's search has moved the point below there)
        if let Some((rays, base, scale)) = &self.drawn
            && let Some(nearer) = nearer_part(rays, *base, *scale, p, found.height.abs() * rho)
        {
            point = nearer;
        }
        Some(Target {
            origin: self.center.unwrap_or(point),
            nearest: Some(point),
            surface_only: true,
            rotation: [1.0, 0.0, 0.0, 0.0],
            selection: 1,
        })
    }

    /// A step through the surface (the add-on's surface.crossing()): how far along it the surface as it's drawn is
    /// met, and how far past that the step ends. It was told by the point below's height at both ends, the first over
    /// the surface and the last under it: on a body with hollows the point below a step's end is another part's
    /// (skimming one face into another, a wall, a fold: the end is over the face it skimmed still), and a fast drone
    /// flew through what it had selected (the user, 6 December 2026: "i wonder if the drone doesnt have enough time to
    /// tell which plane is closest"). Told that way as well, and the nearer of the two taken.
    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        let step = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        // Where the step meets the surface as it's drawn (how far along it)
        // (short of it by how far off the chart's own surface it may be there: its cells are flat to a share of their
        // distance from where it was built about, SURFACE_OFF of it with room to spare. Built from far, flown up to
        // fast, it stood inside the chart's by more than the drone's height, and a drone stopped at it was through;
        // the next one, built from nearer, lets the drone on)
        let met = self.drawn.as_ref().filter(|_| step > 0.0).and_then(|(rays, base, scale)| {
            let from = [0, 1, 2].map(|x| (a[x] - base[x]) / scale);
            let way = [0, 1, 2].map(|x| (b[x] - a[x]) / step);
            let reach = step / scale;
            // (a ray as long as the step and the band: the surface just past the step's end is within its band too)
            let most = reach + SURFACE_OFF * (from.iter().map(|x| x * x).sum::<f64>().sqrt() + reach) / (1.0 - SURFACE_OFF);
            rays.first(from, way, most).and_then(|met| {
                let at = [0, 1, 2].map(|x| from[x] + way[x] * met);
                let short = (met - SURFACE_OFF * at.iter().map(|x| x * x).sum::<f64>().sqrt()).max(0.0);
                (short <= reach).then_some(short * scale)
            })
        });
        // ... and by the point below, the chart's own surface where the step starts over it: the one drawn is off it
        // by its cells' share of their distance when it was built, which after a dive of many levels is more than the
        // drone's whole height (the last one drawn until the next is built), and a drone stopped at that one only
        // was through the chart's
        let below = (|| {
            let s = self.below(a)?.height * self.map.rho;
            if s <= 0.0 || s > step {
                return None;
            }
            let e = self.below(b)?.height * self.map.rho;
            (e <= 0.0).then_some((s, e))
        })();
        match (met, below) {
            (Some(met), Some((s, e))) if met > step * s / (s - e) => Some((s, e)),
            (Some(met), _) => Some((met, met - step)),
            (None, below) => below,
        }
    }
}

impl ErSurfaceMap {
    /// The mesh's origin in map units, for the world now (worked out once a world)
    fn mesh_origin(&mut self, chart: &Chart, world: &World) -> V3 {
        if let Some((text, origin)) = &self.center
            && *text == self.text
        {
            return *origin;
        }
        let origin = self.map.as_ref().map_or(world.origin(chart), |map| map.asked(|| world.origin(chart))).unwrap_or([f64::INFINITY; 3]);
        self.center = Some((self.text.clone(), origin));
        origin
    }

    /// A loop or a recenter if the drone has left the world's comfort (the add-on's surface.loop() and recenter()):
    /// lower than LOW, a dive (the anchor's own point on the next finer lattice: everything in map units k times
    /// bigger), as many levels as it takes to come back over LOW (dives()); higher than LOW k^2, a climb (onto the
    /// coarser lattice point under the drone first); further from the anchor than the map's recenter reach (so many
    /// units, or heights), a recenter (onto the lattice point under it), a dive that far out onto the finer lattice
    /// point under it at once. The camera is carried over as the new world places the old one (enter_world()). A
    /// follower's world is its pilot's alone: it neither loops nor recenters on its own.
    fn keep_world(&mut self, map: &Map, chart: &Chart) {
        if self.following {
            return;
        }
        let (Some(found), Some(world)) = (self.below.clone(), self.world.clone()) else { return };
        let k = map.k;
        let units = found.height.abs();
        let height = units * map.rho;
        let level = if height < LOW {
            self.levels + dives(height, k)
        } else if height > LOW * (k * k) as f64 && self.levels > 0 {
            self.levels - 1
        } else {
            self.levels
        };
        let c = self.drone.pose.position;
        let far = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / map.rho;
        let near = far < map.recenter_units.max(units * map.recenter_heights);
        let key = if level > self.levels && near {
            let kb = IBig::from(k).pow((level - self.levels) as usize);
            map.mesh.key(world.face, &(&world.u * &kb), &(&world.v * &kb), &(&world.n * &kb))
        } else {
            if level == self.levels && near {
                return;
            }
            // The lattice point of the level nearest the point below (a dive too, far out: a fast dive dived every
            // tick and never recentered, and the drone's place off the anchor, k times further in map units with each
            // dive while its height stayed, outgrew the floats' room for its height in a second)
            let m = IBig::from(k).pow(level as usize);
            let Some((u, v)) = cell_place(self.levels, k, (&found.base.0, &found.base.1), found.d, level) else {
                return;
            };
            let (i, j) = nearest_point_exact(map.mesh.sides(found.face), &u, &v, &m);
            map.mesh.key(found.face, &i, &j, &m)
        };
        let text = world_text(level, &key);
        if text == self.text {
            return;
        }
        let Some((levels, new)) = World::from_text(&text, map.rho, k, &map.mesh) else { return };
        if let Err(error) = self.enter_world(map, chart, text.clone(), levels, new, true) {
            godot_warn!("ErSurfaceMap: placing the world {text}: {error:?}");
        }
    }

    /// Into the world of that text (levels and new: World::from_text()'s), placed where it is in the world now
    /// (World::place_of(): exactly): the surface drawn, built in an earlier world, carried into it as the camera is
    /// till it's built again, and with carry_drone the drone too (a loop's or a recenter's: a follower's pose is its
    /// pilot's, in the new world already). The floor and the frames place what they built in another world
    /// themselves. A world that can't be placed is entered all the same by a follower, with no surface till it's
    /// built in it; a loop or a recenter stays where it is (Err). The placing: where the world before is in this one
    /// (offset, and how many times bigger its units are here), None if it couldn't be placed.
    fn enter_world(
        &mut self,
        map: &Map,
        chart: &Chart,
        text: String,
        levels: i64,
        new: World,
        carry_drone: bool,
    ) -> Result<Option<(V3, f64)>, eternal_return_engine::smooth::Stop> {
        let placed = match self.world.clone() {
            Some(world) => map.asked(|| new.place_of(chart, &world, map.k, levels, self.levels)).map(Some),
            None => Ok(None),
        };
        let placing = placed.as_ref().ok().copied().flatten();
        match placed {
            Ok(Some((offset, scale))) => {
                if carry_drone {
                    self.drone.rescale(scale, offset);
                }
                for view in [&mut self.view_last, &mut self.view_before].into_iter().flatten() {
                    *view = ([0, 1, 2].map(|a| offset[a] + scale * view.0[a]), scale * view.1);
                }
                if let Some(shown) = self.surface_rays.as_mut() {
                    shown.base = [0, 1, 2].map(|a| offset[a] + scale * shown.base[a]);
                    shown.scale *= scale;
                }
                if let Some(shown) = self.surface_base.as_mut() {
                    shown.base = [0, 1, 2].map(|a| offset[a] + scale * shown.base[a]);
                    shown.reach *= scale;
                    shown.scale *= scale;
                    if !(shown.scale.is_finite() && shown.scale > 0.0) {
                        self.surface_base = None;
                    }
                }
            }
            Err(error) if carry_drone => return Err(error),
            _ => {
                (self.surface_base, self.surface_rays) = (None, None);
                (self.view_last, self.view_before) = (None, None);
            }
        }
        if levels == self.levels {
            self.recenters += 1;
        } else {
            self.loops += 1;
        }
        (self.world, self.text, self.levels, self.below) = (Some(Arc::new(new)), text, levels, None);
        Ok(placing)
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let Some(map) = self.map.clone() else { return Err("no map loaded".into()) };
        let state = drone::read_state(text, "surface", &map.name)?;
        let world = state.get("world").and_then(|w| w.as_str()).ok_or("no world's text")?;
        // Where the last state had the drone, in the world of this one
        let mut was = self.following.then(|| self.drone.shown().position);
        if world != self.text {
            let (levels, new) =
                World::from_text(world, map.rho, map.k, &map.mesh).ok_or_else(|| format!("a world {world} unread"))?;
            let chart = map.chart();
            // (never an Err for a follower: unplaced, it's entered all the same)
            let placing = self.enter_world(&map, &chart, world.to_string(), levels, new, false).ok().flatten();
            was = was.zip(placing).map(|(p, (offset, scale))| [0, 1, 2].map(|a| offset[a] + scale * p[a]));
        }
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        // A jump (the first state followed, one from a standing start, or states lost or late: the drone more than
        // DRONE_HEIGHT of its meters from where the last state had it): the drone's motion over the surface forgotten,
        // which the floor and the frames build ahead by. Measured across the jump, it was a flight of thousands of
        // heights a second, every level was built round a point that far ahead, and those builds, round where the
        // drone would be, stood (a jump from a Penrose sphere's bottom halfway back up drew no frames).
        let shown = self.drone.shown();
        let apart = |p: V3| (0..3).map(|a| (shown.position[a] - p[a]).powi(2)).sum::<f64>().sqrt();
        if !was.is_some_and(|p| apart(p) <= DRONE_HEIGHT * shown.scale) {
            (self.motion.last, self.motion.descent) = (None, 0.0);
        }
        // (the pilot's drone is sized already: the first point below doesn't size this one)
        (self.started, self.following) = (true, true);
        let selected = state.get("selected").is_some_and(|s| s.is_string());
        if selected != self.selected {
            self.selected = selected;
            if let (true, Some(config)) = (selected, map.config.as_ref()) {
                self.live.apply_config(config);
            }
        }
        Ok(())
    }
}

/// A level's push given to its material (its shader moves its depth by it)
fn set_push(node: &mut Gd<MeshInstance3D>, push: f64) {
    if let Some(material) = node.get_material_override() {
        material.cast::<ShaderMaterial>().set_shader_parameter("push", &push.to_variant());
    }
}

/// A lit material's shader code as this host draws it: in a headset (OpenXR running: the Quest's Mobile renderer, half
/// floats) without the sun's specular, whose half-float math overflowed on far pieces and, with the fog's share there
/// rounded to all of it, came out NaN: black specks on the arches the fog had all but hidden against the sky
/// (tests/xr_specks.gd: 625 specks, 0 without specular, 2026-12-02). The pieces are rough: their specular is a faint sheen.
pub(crate) fn material_code(code: &str) -> String {
    let headset = XrServer::singleton().find_interface("OpenXR").is_some_and(|openxr| openxr.is_initialized());
    if !headset {
        code.to_string()
    } else if code.contains("specular_schlick_ggx") {
        code.replacen("specular_schlick_ggx", "specular_disabled", 1)
    } else {
        code.replacen("render_mode ", "render_mode specular_disabled, ", 1)
    }
}

/// A material's code lit as Blender's Rendered look lights it (the project's look.gdshaderinc: unshaded, its color
/// times the MatCap and the sun's term), where the code says its color as "ALBEDO = <color> * fog.tint;": the frames'
/// pieces' and the floors' (the user's, 10 December 2026, Blender's picture beside the host's own: "apply the blender
/// look"; the fractal maps' cells have it in their own code; a scene map's objects are lit as before, as their glTF's
/// materials). Godot's sun and ambient light lit them before: brighter, paler. The code as it was where it isn't
/// written so, and for a run with --lit among its arguments (a test's: the old light, for what the look costs the
/// headset's GPU beside it).
pub(crate) fn looked(code: &str) -> String {
    look_code(code).unwrap_or_else(|| code.to_string())
}

fn look_code(code: &str) -> Option<String> {
    static LIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    const FOG: &str = "#include \"res://fog.gdshaderinc\"";
    if *LIT.get_or_init(|| user_args().iter().any(|a| a == "--lit")) || code.contains("look.gdshaderinc") || !code.contains(FOG) {
        return None;
    }
    let from = code.find("    ALBEDO = ")?;
    let to = from + code[from..].find(" * fog.tint;")?;
    let color = &code[from + "    ALBEDO = ".len()..to];
    let lit = format!("    ALBEDO = er_look({color}, FRONT_FACING ? NORMAL : -NORMAL, INV_VIEW_MATRIX)");
    let code = format!("{}{lit}{}", &code[..from], &code[to..]);
    let code = code.replacen(FOG, &format!("{FOG}\n#include \"res://look.gdshaderinc\""), 1);
    Some(code.replacen("render_mode ", "render_mode unshaded, ", 1))
}

/// A file's bytes as Godot reads it (FileAccess: res:// in the project or the APK, user://, or a path on disk), so a
/// map's files load where res:// is no folder (the Quest: inside the APK, where std::fs can't reach)
pub(crate) fn read_file(path: &str) -> Result<Vec<u8>, String> {
    use godot::classes::FileAccess;
    let gpath = GString::from(path);
    if !FileAccess::file_exists(&gpath) {
        return Err(format!("{path}: no such file"));
    }
    let bytes = FileAccess::get_file_as_bytes(&gpath);
    if bytes.is_empty() {
        return Err(format!("{path}: {:?}", FileAccess::get_open_error()));
    }
    Ok(bytes.to_vec())
}

/// The run's own arguments as the project's scripts take them (args.gd's user(): the command line's after --, and in
/// the Quest the lines of user://launch_args too, which args.gd reads once and deletes, so a node asks args.gd, not the
/// file); the command line's alone if args.gd isn't there
pub(crate) fn user_args() -> Vec<String> {
    use godot::classes::{Os, ResourceLoader, Script};
    let words = ResourceLoader::singleton()
        .load("res://args.gd")
        .and_then(|resource| resource.try_cast::<Script>().ok())
        .and_then(|mut script| script.call("user", &[]).try_to::<PackedStringArray>().ok())
        .unwrap_or_else(|| Os::singleton().get_cmdline_user_args());
    words.as_slice().iter().map(|word| word.to_string()).collect()
}

/// A scene's sky for main.gd's sky and fog (sky.gdshader, fog.gdshader): color (linear), and with a sun its direction
/// (Godot's axes), color, whole and starts (the cosines where its disc is whole and starts), brightness, how much it
/// lights the surfaces (sun_light), and glow strengths and widths; with fog, its extinction and airlight distances (fog distances)
pub(crate) fn sky_dictionary(sky: &map::Sky) -> VarDictionary {
    let mut out = VarDictionary::new();
    let rgb = |c: [f64; 3]| Color::from_rgba(c[0] as f32, c[1] as f32, c[2] as f32, 1.0);
    let vector = |v: [f64; 3]| Vector3::new(v[0] as f32, v[1] as f32, v[2] as f32);
    out.set("color", rgb(sky.color));
    if let Some(sun) = &sky.sun {
        out.set("sun_direction", godot_axes(sun.direction));
        out.set("sun_color", rgb(sun.color));
        out.set("whole", sun.whole);
        out.set("starts", sun.starts);
        out.set("brightness", sun.brightness);
        out.set("sun_light", sun.light);
        let glow = |k: usize| -> Vector3 {
            let pick = |i: usize| sun.glow.get(i).map_or(0.0, |g| if k == 0 { g.0 } else { g.1 }) as f32;
            Vector3::new(pick(0), pick(1), pick(2))
        };
        out.set("glow_strength", glow(0));
        out.set("glow_width", glow(1));
    }
    if let Some(fog) = &sky.fog {
        out.set("fog_extinction", vector(fog.extinction));
        out.set("fog_airlight", vector(fog.airlight));
    }
    out
}

/// A stick's place in a flight's per-stick arrays (throttle, yaw, pitch, roll)
pub(crate) fn stick_index(stick: &str) -> Option<usize> {
    ["throttle", "yaw", "pitch", "roll"].iter().position(|s| *s == stick)
}

/// A world's text (the add-on's World.text(): its levels, then its anchor's key (kind, a, b, c) in hex)
fn world_text(levels: i64, key: &Key) -> String {
    match key {
        Key::Vertex(v) => format!("{levels} 0 {v:x} 0 0"),
        Key::Edge(e, t) => format!("{levels} 1 {e:x} {t:x} 0"),
        Key::Face(f, i, j) => format!("{levels} 2 {f:x} {i:x} {j:x}"),
    }
}

/// The map's own surface about base: each face within the cube reach map units each way, as its lattice's cells about
/// the camera (World::face_about(): flat however deep, a bent face too), in map units from base; None if none of it is
/// there
fn surface_about(map: &Map, chart: &Chart, world: &World, base: V3, reach: f64) -> (Option<MeshData>, Vec<Vec<V3>>) {
    let mut mesh = mesh_data::MeshBuilder::chunked(SURFACE_CHUNK);
    let mut all = Vec::new();
    // (only the faces that may reach the cube: below::faces_within())
    let faces = map.asked(|| faces_within(&map.search, world, chart, base, reach)).unwrap_or_else(|_| (0..map.corners.len()).collect());
    for f in faces {
        let Ok(cells) = map.asked(|| world.face_about(chart, f, map.mesh.sides(f), base, reach, map.k as u32)) else { continue };
        for p in &cells {
            let normal = polygon_normal(p);
            mesh.polygon(p.iter().map(|q| [q[0] as f32, q[1] as f32, q[2] as f32]), normal, Color::WHITE);
        }
        all.extend(cells);
    }
    if mesh.triangles() == 0 {
        return (None, all);
    }
    (Some(mesh.finish()), all)
}

/// The nearest point of the surface as it's drawn (its polygons, its base and its units' size in the world now) to
/// p, if it's clearly nearer than far, the point below's distance: by more than twice what the drawn surface may be
/// off the chart's own there (SURFACE_OFF of its distance from where it was built about) and a tenth of far. Auto
/// scale measures to the point below the part of the body the drone is over (the add-on's way); beside another part,
/// a knot's next strand a hair away, it left the drone a hundred times too big for where it was, and when the search
/// came round to the nearer part the drone shrank 128 times in a frame (6 December 2026).
fn nearer_part(rays: &rays::Rays, base: V3, scale: f64, p: V3, far: f64) -> Option<V3> {
    let from = [0, 1, 2].map(|a| (p[a] - base[a]) / scale);
    let (near, at) = rays.nearest(from, 0.9 * far / scale)?;
    let band = SURFACE_OFF * at.iter().map(|x| x * x).sum::<f64>().sqrt();
    (near + 2.0 * band < 0.9 * far / scale).then(|| [0, 1, 2].map(|a| base[a] + scale * at[a]))
}

/// The map's own surface as drawn: the world it was built in (its text), and its base point and reach placed in the
/// world now, and how many times bigger its mesh's units are here (1 in the world it was built in)
struct SurfaceShown {
    built: String,
    base: V3,
    reach: f64,
    scale: f64,
}

/// The map's own surface for rays (the last one built, drawn yet or not): its polygons as built (its own units, from
/// its base), and where its base is and how many times bigger its units are in the world now. What a click selects
/// (meets()) and what a step of flight would pass through (MapAround's crossing()).
struct RaysShown {
    rays: Arc<rays::Rays>,
    base: V3,
    scale: f64,
}

/// A surface build asked for: the map, the world (its text and levels), the base point and the reach (map units)
struct SurfaceJob {
    map: Arc<Map>,
    world: Arc<World>,
    text: String,
    levels: i64,
    base: V3,
    reach: f64,
}

/// A surface built: what it was asked for, and its mesh's surface (None: none of it is there)
struct SurfaceDone {
    world: Arc<World>,
    text: String,
    levels: i64,
    base: V3,
    reach: f64,
    mesh: Option<MeshData>,
    rays: Arc<rays::Rays>,
    /// How long the build ran (s), and of that how long it waited for the smooth chart's supplier and was given by it
    ran: f64,
    asked: map::AskedTally,
}

/// The map's own surface built on a thread of its own, one build at a time: on a smooth map its faces' cells about the
/// camera follow its curve (World::face_about(), every face's: tens of thousands of them), 70 to 420 ms a build on this
/// Mac in a dive
/// and asked again at every loop; built on the frame's thread, they were a dive's worst frames by far
struct SurfaceBuilder {
    jobs: std::sync::mpsc::Sender<SurfaceJob>,
    done: std::sync::mpsc::Receiver<SurfaceDone>,
    busy: bool,
}

impl SurfaceBuilder {
    fn new() -> SurfaceBuilder {
        let (jobs, asked) = std::sync::mpsc::channel::<SurfaceJob>();
        let (finished, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(job) = asked.recv() {
                let chart = job.map.chart();
                let began = std::time::Instant::now();
                map::asked_tally();
                let (mesh, cells) = surface_about(&job.map, &chart, &job.world, job.base, job.reach);
                let SurfaceJob { world, text, levels, base, reach, .. } = job;
                let rays = Arc::new(rays::Rays::new(&cells));
                let (ran, asked) = (began.elapsed().as_secs_f64(), map::asked_tally());
                if finished.send(SurfaceDone { world, text, levels, base, reach, mesh, rays, ran, asked }).is_err() {
                    return;
                }
            }
        });
        SurfaceBuilder { jobs, done, busy: false }
    }

    /// A build asked for, unless one is under way (the next tick asks again if it's still wanted)
    fn ask(&mut self, job: SurfaceJob) {
        if !self.busy {
            self.busy = self.jobs.send(job).is_ok();
        }
    }

    /// The build finished since the last look, if one has
    fn finished(&mut self) -> Option<SurfaceDone> {
        let done = self.done.try_recv().ok()?;
        self.busy = false;
        Some(done)
    }
}

pub(crate) fn polygon_normal(p: &[V3]) -> Vector3 {
    if p.len() < 3 {
        return Vector3::UP;
    }
    let (a, b) = (
        [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]],
        [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]],
    );
    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        Vector3::new((n[0] / length) as f32, (n[1] / length) as f32, (n[2] / length) as f32)
    } else {
        Vector3::UP
    }
}

pub(crate) fn array_mesh(
    vertices: Vec<Vector3>,
    normals: Vec<Vector3>,
    colors: Vec<Color>,
    indices: Vec<i32>,
) -> Gd<ArrayMesh> {
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &PackedVector3Array::from(vertices.as_slice()).to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &PackedVector3Array::from(normals.as_slice()).to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &PackedColorArray::from(colors.as_slice()).to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &PackedInt32Array::from(indices.as_slice()).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}
