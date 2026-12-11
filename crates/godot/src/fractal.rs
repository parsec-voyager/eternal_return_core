//! An endless fractal flown in Godot: the node ErFractal draws an endless digit fractal (the add-on's fractal.py: the
//! Sierpinski tetrahedron, the gem galaxy's Cantor dust of cubes) round the drone and flies the engine's drone through
//! it (drone::Drone: the core's physics and flight features), the same calls for the scripts as the other maps' nodes.
//! The fractal's logic is the engine's fractal module, the add-on's function for function; this node keeps its
//! world (the exact anchor, the levels held) and draws it.
//!
//! Map coordinates are the map object's own, from its origin, which the anchor puts somewhere in the endless lattice
//! (exactly: whole steps in big integers); the drone's pose is float64 in them. The world is kept about the drone as
//! the add-on's flight keeps it (its loop() with endless.scale_anchor(), its recenter_endless()):
//! - a loop when the drone's scale leaves the scene's Min and Max Scale with its Loop on (a selected endless map's
//!   scaling config sets them: 0.49 to 1 for the Sierpinski tetrahedron, its loop's factor 2): the drone scaled by the
//!   loop's factor (a power of the lattice's) about the map's origin, the anchor with it, exactly, and climbing, the
//!   drone moved by the anchor's remainder, the random digits made up as it goes (fractal.choose_digit());
//! - a recenter once the drone is more than a step from the map's origin: the drone back by whole steps, the anchor
//!   forward by them.
//!
//! Each leaves the view the same, so the core's loop stays off (the add-on loops an endless map about its origin, the
//! core about the point auto scale measures to) and the node loops by the scene's settings itself, after the frame's
//! flight: both relabel the world (the drone's true scale is kept), so auto scale, the readouts and the HUD carry on.
//!
//! Auto scale (its Mesh setting), tidal lock, gravity and the horizon measure to the closest point on what's drawn
//! (fractal::search, searched near the last distance found, as the add-on keeps it: fractal::Measures), and a step
//! through what's drawn is the march fractal::crossing makes (stop at surface). All that while the fractal is
//! selected, as a surface map's floor is (map::Selection): a click whose ray meets what the camera draws within the
//! clip end and the fog's reach selects it, one at the sky lets go of it, and so does letting go of the click with
//! Auto Deselect; let go, nothing is measured and the drone flies free at its size, through the cells (nothing stops it
//! at their surfaces). The world's loops go on as the drone's size changes by the scale control all the same, by the
//! loop the selection last had (deselected, the scene's settings are its default config's, whose loop is off): they
//! relabel the world without moving the drone, and without them a drone shrunk by hand would be flown deeper than a
//! float64's numbers hold.
//!
//! Drawing: the levels that can draw something for the drone (fractal::refresh: from the coarsest whose cells open
//! within the window to the finest that can reach the closest shape or the near clip, no more than the add-on's pool of
//! level objects), each built round the drone (fractal::build_level: its cells within reach for margin cells of
//! flight) on worker threads, and built again once the drone is margin cells from where it was built for. A loop or a
//! recenter only relabels what's built (fractal::scale_frame, shift_frame), a build landing from before them too. Each
//! level is two MultiMeshes, of the map's closed shape and of its middle (each face's tint as its vertices' color), an
//! instance a cell: its center in the level's cells from its frame, its parent's center and both their palette colors
//! as its custom data; the middles' only of the cells near enough the eye to show theirs before the level is built
//! again. Its nodes are placed where its frame is from the camera, scaled to its cells. What each cell shows is worked out on the GPU every frame from the drone's camera, as the map's geometry
//! nodes do it in Blender (Fractal_cells): its openness by its distance in its cells, the closed shape drawn while its
//! parent opens and it doesn't (with bud, grown out of its parent's center), its middle while it opens, shrinking away,
//! nothing further than Reach of the drone's sizes (the fog's reach), colored by the cell's color times the face's
//! tint (an accent face's cell color turned Accent round the color wheel).
//!
//! Its light is Blender's Rendered look (each face's color times the basic_bright MatCap and the sun's term: the
//! project's look.gdshaderinc, the add-on's tools/fog_look.py). Where it differs from Blender: the timing of builds (Blender builds a level within the tick that wants it; here a
//! worker does and it lands a frame or two later, the level held as it was meanwhile, as far as margin cells of flight
//! allow).
//!
//! A follower (the spectator view: flight_state(), follow()) is in its pilot's world, the anchor exactly, with the
//! drone at the pilot's pose and the fractal selected as the pilot's is; it neither loops nor recenters on its own,
//! never makes digits up, and builds its levels round that drone, relabeling what it built as the pilot's loops and
//! recenters relabel the world.

use crate::drone::GodotDrone;
use crate::drone::{Drone, godot_axes, map_axes, overrides};
use crate::map::{Live, Selection, Sky, configs, field, floats, ray_meets};
use dashu::base::{BitTest, DivRemEuclid};
use dashu::integer::IBig;
use dashu::rational::RBig;
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::fractal::{
    self as engine, Build, Cells, Fractal, Lattice, Measures, build_reach, recenter_steps, scale_anchor, scale_frame,
    shift_frame,
};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{
    ArrayMesh, INode3D, MultiMesh, MultiMeshInstance3D, Node3D, RenderingServer, Shader, ShaderMaterial,
};
use godot::prelude::*;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// Worker threads for the levels' builds
const WORKERS: usize = 2;
/// The most loops a frame: a scale far out of the scene's range (a jump) loops again until it's within it
const MOST_LOOPS: usize = 64;
/// The most palette colors the shader holds (a cell's digit and its parent's are indices into them): a lattice of 4
/// along each axis keeps at most 64 digits
const PALETTE: usize = 64;
/// Floats an instance of a level's MultiMesh: its transform (3 x 4) and its custom data
const INSTANCE_FLOATS: usize = 16;
/// A follower's drone further than so many steps from where the last state had it (relabeled into this one's world)
/// has jumped: a recenter keeps the drone within half a step of the map's origin and a frame's flight is a sliver of
/// that, while a world placed wrong (made-up digits taken for a recenter's steps) is a step off at least
const JUMP_STEPS: f64 = 0.5;
/// A level's cells that may show their middle while it's held, in its cells from its frame past r_out: the eye is within
/// one of its frame's cells when it's built (1.7 cells), and is built again once it's margin cells from it, which lands
/// a frame or two later; twice the margin and 2 more leaves room for that. Every cell runs its shapes' vertices every
/// frame, a cell too far to show its middle for nothing: on the Sierpinski tetrahedron the middles' MultiMesh holds a
/// third of the cells, on the gem galaxy (whose middle is three slabs, 72 corners to its closed cube's 24) a tenth.
const MIDDLE_SLACK: f64 = 2.0;

/// The cells' material: a cell's shapes as the map's geometry nodes draw them (see the module's docs), lit as Blender's
/// Rendered look lights them (look.gdshaderinc), both sides; the headset's fog in it (the Godot project's fog.gdshaderinc). A vertex's UV is its
/// face's accent ("part") and which shape it's of (0 the closed shape, 1 the middle); its color the face's tint. An
/// instance's custom data: its parent's center from its own (cells) and its palette colors, digit + 64 x the parent's.
const SHADER: &str = "shader_type spatial;
render_mode cull_disabled, unshaded;
#include \"res://fog.gdshaderinc\"
#include \"res://look.gdshaderinc\"
// The drone's camera (world), and how far from it anything's drawn (Reach of the drone's sizes, world units)
uniform vec3 eye_world;
uniform float reach_world;
uniform float r_in;
uniform float r_out;
uniform float factor;
uniform bool bud;
uniform float accent;
uniform vec4 palette[64];

// fractal.openness(): smoothstep from r_out (0) down to r_in (1)
float er_openness(float r) {
    float t = clamp((r_out - r) / (r_out - r_in), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

vec3 er_hsv(vec3 c) {
    vec4 k = vec4(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
    vec4 p = mix(vec4(c.bg, k.wz), vec4(c.gb, k.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
}

vec3 er_rgb(vec3 c) {
    vec3 p = abs(fract(c.xxx + vec3(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0);
    return c.z * mix(vec3(1.0), clamp(p - 1.0, 0.0, 1.0), c.y);
}

void vertex() {
    // (the instance's transform is in MODEL_MATRIX: its center, and the level's cell, in world units)
    vec3 center = (MODEL_MATRIX * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
    vec3 parent = (MODEL_MATRIX * vec4(INSTANCE_CUSTOM.xyz, 1.0)).xyz;
    float cell = length(MODEL_MATRIX[0].xyz);
    float away = distance(center, eye_world);
    float open = er_openness(away / cell);
    float parent_open = er_openness(distance(parent, eye_world) / (factor * cell));
    bool in_reach = away < reach_world + 2.0 * cell;
    int code = int(INSTANCE_CUSTOM.w + 0.5);
    vec4 own = palette[code % 64];
    vec4 color = own;
    float size = 0.0;
    vec3 shift = vec3(0.0);
    if (UV.y < 0.5) {
        if (parent_open > 0.0 && open <= 0.0 && in_reach) {
            size = bud ? parent_open : 1.0;
        }
        if (bud) {
            shift = INSTANCE_CUSTOM.xyz * (1.0 - parent_open);
            color = mix(palette[code / 64], own, parent_open);
        }
    } else if (open > 0.0 && open < 1.0 && in_reach) {
        size = 1.0 - open;
    }
    if (UV.x > 0.5) {
        vec3 hsv = er_hsv(color.rgb);
        color = vec4(er_rgb(vec3(fract(hsv.x + accent), hsv.y, hsv.z)), 1.0);
    }
    VERTEX = VERTEX * size + shift;
    COLOR = vec4(COLOR.rgb * color.rgb, 1.0);
}

void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    vec3 normal = FRONT_FACING ? NORMAL : -NORMAL;
    ALBEDO = er_look(COLOR.rgb, normal, INV_VIEW_MATRIX) * fog.tint;
    FOG = fog.fog;
}
";

/// A level's build asked of the workers: its level then, the anchor and the eye it's built for, and the world change
/// it was asked after (an index into the node's changes)
struct Job {
    id: u64,
    level: i64,
    anchor: [IBig; 3],
    eye: V3,
}

/// A build done: the level's cells and their instances laid out as the MultiMeshes take them (every cell for the
/// closed shapes, those near enough to show their middle for the middles), and how long it took (s)
struct Done {
    id: u64,
    build: Build,
    closed: Vec<f32>,
    middle: Vec<f32>,
    ran: f64,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    done: Vec<Done>,
    running: usize,
    stop: bool,
}

/// The builds' worker threads: a queue taken first come first served, each worker with a lattice of its own (moved to
/// each job's anchor, what it knows of which cells are alive kept)
struct Builder {
    shared: Arc<(Mutex<Queue>, Condvar)>,
    threads: Vec<JoinHandle<()>>,
}

/// A build's cells as the MultiMeshes' instances, (every cell, those within reach cells of its frame): each its center
/// as its transform's origin (the level's cells from its frame), its parent's center from it and its digit and its
/// parent's as its custom data
fn instances(fractal: &Fractal, build: &Build, reach: f64) -> (Vec<f32>, Vec<f32>) {
    let mut all = Vec::with_capacity(build.points.len() * INSTANCE_FLOATS);
    let mut near = Vec::new();
    for ((p, &digit), &parent) in build.points.iter().zip(&build.digits).zip(&build.parents) {
        let o = fractal.parent_offset(digit);
        let code = (digit % PALETTE + PALETTE * (parent % PALETTE)) as f32;
        let at = all.len();
        all.extend_from_slice(&[1.0, 0.0, 0.0, p[0] as f32, 0.0, 1.0, 0.0, p[1] as f32, 0.0, 0.0, 1.0, p[2] as f32]);
        all.extend_from_slice(&[o[0] as f32, o[1] as f32, o[2] as f32, code]);
        if engine::norm(*p) <= reach {
            near.extend_from_slice(&all[at..]);
        }
    }
    (all, near)
}

impl Builder {
    fn new(fractal: Arc<Fractal>) -> Builder {
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let threads = (0..WORKERS)
            .map(|_| {
                let (shared, fractal) = (shared.clone(), fractal.clone());
                std::thread::spawn(move || {
                    let (lock, ready) = &*shared;
                    let mut lattice: Option<Lattice> = None;
                    loop {
                        let job = {
                            let mut queue = lock.lock().expect("the queue's lock");
                            while queue.jobs.is_empty() && !queue.stop {
                                queue = ready.wait(queue).expect("the queue's lock");
                            }
                            if queue.stop {
                                return;
                            }
                            queue.running += 1;
                            queue.jobs.pop_front().expect("a job")
                        };
                        let began = Instant::now();
                        let lat = match lattice.take() {
                            Some(lat) if lat.anchor == job.anchor => lat,
                            Some(lat) => lat.moved(job.anchor.clone()),
                            None => Lattice::new(fractal.clone(), job.anchor.clone()),
                        };
                        let build = engine::build_level(&lat, job.level, job.eye);
                        let reach = fractal.r_out + 2.0 * fractal.margin + MIDDLE_SLACK;
                        let (closed, middle) = instances(&fractal, &build, reach);
                        lattice = Some(lat);
                        let ran = began.elapsed().as_secs_f64();
                        let mut queue = lock.lock().expect("the queue's lock");
                        queue.running -= 1;
                        queue.done.push(Done { id: job.id, build, closed, middle, ran });
                    }
                })
            })
            .collect();
        Builder { shared, threads }
    }

    fn ask(&self, job: Job) {
        let (lock, ready) = &*self.shared;
        lock.lock().expect("the queue's lock").jobs.push_back(job);
        ready.notify_one();
    }

    fn finished(&self) -> Vec<Done> {
        std::mem::take(&mut self.shared.0.lock().expect("the queue's lock").done)
    }

    /// The builds waiting let go (a follower's jump: of a world it has left); those under way land and are dropped
    fn forget(&self) {
        self.shared.0.lock().expect("the queue's lock").jobs.clear();
    }

    /// (waiting, under way)
    fn load(&self) -> (usize, usize) {
        let queue = self.shared.0.lock().expect("the queue's lock");
        (queue.jobs.len(), queue.running)
    }
}

impl Drop for Builder {
    fn drop(&mut self) {
        self.shared.0.lock().expect("the queue's lock").stop = true;
        self.shared.1.notify_all();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// A change of the world a build landing from before it is relabeled by: a loop by factor^power with the anchor as it
/// was, or a recenter by whole steps
#[derive(Clone)]
enum Change {
    Loop { power: i64, before: [IBig; 3] },
    Recenter([i64; 3]),
}

/// A level held: its frame (exactly, and as floats), its nodes (a MultiMesh of its cells' closed shapes, one of the
/// middles of those near enough to show theirs) and how many cells it has
struct Level {
    frame: [RBig; 3],
    frame_f: V3,
    nodes: [Gd<MultiMeshInstance3D>; 2],
    cells: usize,
}

/// A build asked and not back: its level as the world is labeled now, and how many changes there were when it was
/// asked
struct Asked {
    level: i64,
    changes: usize,
}

/// What a tick cost (s): its parts (the world's loops and recenter, the builds landing, the refresh's decisions, the
/// placing) and the drone's frame of flight before it (the searches auto scale and stop at surface make)
#[derive(Default, Clone, Copy)]
struct TickCost {
    world: f64,
    landed: f64,
    refresh: f64,
    place: f64,
    fly: f64,
}

/// What the drone flies through, for the core's features: the shapes drawn, measured to their closest point, and
/// whether the fractal is selected
struct Around<'a> {
    lat: &'a Lattice,
    measures: &'a mut Measures,
    selected: bool,
}

impl Surroundings for Around<'_> {
    /// The fractal from p, while it's selected (let go, nothing): the closest point on what's drawn (or the map's
    /// origin if nothing is drawn within the window, as the add-on's closest_point()), and the map's origin, which a
    /// selected object's origin is
    fn measure(&mut self, p: V3) -> Option<Target> {
        if !self.selected {
            return None;
        }
        let (point, _) = self.measures.visible(self.lat, p);
        Some(Target {
            origin: [0.0; 3],
            nearest: Some(point.unwrap_or([0.0; 3])),
            surface_only: false,
            rotation: [1.0, 0.0, 0.0, 0.0],
            selection: 1,
        })
    }

    /// A step through what's drawn (the add-on's crossing()): how far along it from each end
    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        let first = self.measures.visible(self.lat, a).1;
        engine::crossing(self.lat, a, b, first)
    }
}

/// The closest point to p on what the camera at eye draws, within bound of p, and its distance, or (None, bound): the
/// engine's search() with its eye in two, what's drawn seen from eye and the distance measured from p, which a click's
/// ray is traced by. Traced by what's drawn seen from each of its own points (the engine's search() and crossing()),
/// the ray met another fractal than the picture's: near a cell that cell is open, the shape the camera draws gone, and
/// the ray goes on through its gaps (a gem galaxy's cube's empty cross, a Sierpinski tetrahedron's middle). Of 441 rays
/// over the start's view, those that meet what the camera draws, and those of them the other way met: the gem galaxy
/// 222 and 82, the Sierpinski tetrahedron 266 and 152 (2026-12-05).
fn search_seen(lat: &Lattice, eye: V3, p: V3, bound: f64) -> (Option<V3>, f64) {
    let fractal = &lat.fractal;
    if !(bound > 0.0 && bound.is_finite() && p.iter().all(|x| x.is_finite())) {
        return (None, bound);
    }
    let mut level = lat.top_level(bound);
    let mut cells = lat.top(level, p, bound);
    let (mut best, mut best_distance): (Option<V3>, f64) = (None, bound);
    while !cells.is_empty() {
        let seen: Vec<engine::Drawn> =
            cells.cells.iter().zip(&cells.digits).map(|(&c, &d)| engine::drawn(lat, level, c, d, eye)).collect();
        // The closed shapes first, then the middles, as the engine's search() takes them
        for (shapes, middles) in [(&fractal.closed, false), (&fractal.middle, true)] {
            for s in &seen {
                let (at, size) = match (middles, s.closed, s.middle) {
                    (false, Some((at, size)), _) => (at, size),
                    (true, _, Some(size)) => (s.center, size),
                    _ => continue,
                };
                if let Some((q, d)) = engine::shapes_closest(shapes, [0, 1, 2].map(|k| p[k] - at[k]), size)
                    && d < best_distance
                {
                    (best, best_distance) = (Some([0, 1, 2].map(|k| q[k] + at[k])), d);
                }
            }
        }
        // Only cells the camera sees open have children drawn, and only within the closest found can they be closer
        let mut open = Cells::default();
        for (i, s) in seen.iter().enumerate() {
            if s.open > 0.0 && lat.cube_distance(level, cells.cells[i], p) < best_distance {
                open.cells.push(cells.cells[i]);
                open.digits.push(cells.digits[i]);
                open.parents.push(cells.parents[i]);
            }
        }
        if open.is_empty() {
            break;
        }
        cells = lat.children(level, &open);
        level += 1;
    }
    (best, best_distance)
}

/// search_seen() within twice guess (a distance it's likely about), then further out until something's found, as far
/// as the window (the engine's search_near()): (None, the window) if nothing the camera draws is within it
fn search_seen_near(lat: &Lattice, eye: V3, p: V3, guess: Option<f64>) -> (Option<V3>, f64) {
    let window = lat.fractal.window;
    let mut bound = match guess {
        Some(g) if g > 0.0 => (2.0 * g).min(window),
        _ => window,
    };
    loop {
        let (point, distance) = search_seen(lat, eye, p, bound);
        if point.is_some() || bound >= window {
            return (point, distance);
        }
        bound = (4.0 * bound).min(window);
    }
}

/// A random place among count (the add-on's random.choice() of a kept digit): xorshift64*, seeded from the clock
fn pick(state: &mut u64, count: usize) -> usize {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    (state.wrapping_mul(0x2545F4914F6CDD1D) >> 33) as usize % count.max(1)
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErFractal {
    /// The map's file (its .fractal.json)
    #[export]
    map_path: GString,
    name: String,
    fractal: Option<Arc<Fractal>>,
    /// The lattice with the anchor as it is, and the highest digit made up so far
    lat: Option<Lattice>,
    horizon: Option<i64>,
    /// The anchor's text (engine::anchor_text()), kept as the anchor moves: flight_state()'s world, and what follow()
    /// tells the pilot's world from
    anchor_text: String,
    /// Whether the map follows a pilot's flight (follow(): the spectator view): its worlds and the drone's pose are the
    /// pilot's, nothing flies the drone here, and the world neither loops nor recenters on its own
    following: bool,
    /// The levels the add-on's pool holds at once, and the geometry nodes' Reach (the drone's sizes) and Accent
    pool: usize,
    reach: f64,
    measures: Measures,
    /// The closest point on what's drawn to the drone's camera (shown), and its distance: the height the scripts read
    closest: Option<(V3, f64)>,
    levels: BTreeMap<i64, Level>,
    /// The levels the last refresh wanted, coarse to fine
    range: (i64, i64),
    /// The builds asked and not back (by id), the world's changes since the first of them was asked (and how many came
    /// before the first kept), and the next build's id
    asked: BTreeMap<u64, Asked>,
    changes: Vec<Change>,
    changes_dropped: usize,
    next_id: u64,
    builder: Option<Builder>,
    /// The map's axes (Blender's, z up), under which the levels hang; the cells' meshes (the closed shape, the middle)
    /// and material; levels' nodes let go
    root: Option<Gd<Node3D>>,
    meshes: Option<[Gd<ArrayMesh>; 2]>,
    material: Option<Gd<ShaderMaterial>>,
    free: Vec<[Gd<MultiMeshInstance3D>; 2]>,
    sky: Option<Sky>,
    /// Whether the fractal is selected, and the configs a click and letting go of it apply; and the loop the world
    /// keeps to (loop_settings() as the selection last had it)
    selected: Selection,
    world_loop: Option<(f64, f64, f64)>,
    live: Live,
    host_clip_start: Option<f64>,
    drone: Drone,
    random: u64,
    /// A test's: the drone held where it is
    frozen: bool,
    dives: u64,
    climbs: u64,
    recenters: u64,
    builds: u64,
    build_ms: f64,
    build_most_ms: f64,
    cost: TickCost,
    tick_most: f64,
    spent: f64,
    ticks: u64,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for ErFractal {
    fn init(base: Base<Node3D>) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E3779B97F4A7C15, |d| d.as_nanos() as u64)
            | 1;
        ErFractal {
            map_path: GString::new(),
            name: String::new(),
            fractal: None,
            lat: None,
            horizon: None,
            anchor_text: String::new(),
            following: false,
            pool: 16,
            reach: f64::INFINITY,
            measures: Measures::default(),
            closest: None,
            levels: BTreeMap::new(),
            range: (0, -1),
            asked: BTreeMap::new(),
            changes: Vec::new(),
            changes_dropped: 0,
            next_id: 0,
            builder: None,
            root: None,
            meshes: None,
            material: None,
            free: Vec::new(),
            sky: None,
            selected: Selection::new(&Value::Null),
            world_loop: None,
            live: Live::none(),
            host_clip_start: None,
            drone: Drone::default(),
            random: seed,
            frozen: false,
            dives: 0,
            climbs: 0,
            recenters: 0,
            builds: 0,
            build_ms: 0.0,
            build_most_ms: 0.0,
            cost: TickCost::default(),
            tick_most: 0.0,
            spent: 0.0,
            ticks: 0,
            base,
        }
    }

    fn ready(&mut self) {
        if let Err(error) = self.load() {
            godot_error!("ErFractal: {error}");
        }
    }

    /// After the frame's flight (the fly script's): the world kept about the drone, the builds landed, the levels
    /// refreshed for where it is
    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        let fly = self.cost.fly;
        self.cost = TickCost { fly, ..TickCost::default() };
        if self.lat.is_some() {
            let t = Instant::now();
            self.keep_world();
            self.cost.world = t.elapsed().as_secs_f64();
            let t = Instant::now();
            self.land();
            self.cost.landed = t.elapsed().as_secs_f64();
            let t = Instant::now();
            self.refresh();
            self.cost.refresh = t.elapsed().as_secs_f64();
            // The levels' nodes placed here, in the frame's processing, not at frame_pre_draw: a node moved there
            // reaches the renderer a frame late (Godot hands the frame's transforms over before it), and a build
            // landed this frame, its cells written at once, was drawn a frame where the build before it stood: a level
            // of cells flashed out of place some ten times a second in flight
            self.place_levels();
        }
        let total = began.elapsed().as_secs_f64();
        self.spent += total;
        self.ticks += 1;
        self.tick_most = self.tick_most.max(total + self.cost.fly);
    }
}

impl ErFractal {
    fn load(&mut self) -> Result<(), String> {
        let path = self.map_path.to_string();
        let text = String::from_utf8(crate::read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        self.name = data.get("name").and_then(Value::as_str).unwrap_or("fractal").to_string();
        let fractal = Arc::new(Fractal::from_settings(field(&data, "endless")?)?);
        if fractal.kept.len() > PALETTE {
            return Err(format!("{} kept digits: the cells' shader holds {PALETTE} colors", fractal.kept.len()));
        }
        let anchor = engine::parse_anchor(data.get("anchor").and_then(Value::as_str).unwrap_or(""))
            .ok_or("the anchor: not whole numbers")?;
        self.horizon = data.get("horizon").and_then(Value::as_i64);
        self.pool = data.get("pool").and_then(Value::as_u64).map_or(16, |p| p as usize).max(1);
        self.reach = data.get("reach").and_then(Value::as_f64).filter(|r| *r > 0.0).unwrap_or(f64::INFINITY);
        let camera: V3 = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        self.sky = data.get("sky").and_then(crate::map::sky);
        // (selected, as its flight was exported)
        self.selected = Selection::new(&data);
        let scene = data.get("scene").filter(|s| s.is_object()).cloned();
        // (an endless map loops about its origin, which the node does by the scene's settings: the core's loop stays
        // off, as on the other endless maps)
        self.live =
            Live::new(scene, data.get("rig").cloned().unwrap_or(Value::Null), configs(data.get("configs")), true);
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErFractal: no drone to fly ({problem}): free flight only");
        }
        let scale = self.live.flight.as_ref().map_or(1.0, |f| f.drone_scale);
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, scale);
        self.drone.set_host_clip_start(self.host_clip_start);
        // The cells' meshes: the closed shape's faces and the middle's, each face's tint and accent
        let shapes = field(&data, "shapes")?;
        let meshes = [cell_mesh(field(shapes, "closed")?, 0)?, cell_mesh(field(shapes, "middle")?, 1)?];
        let mut shader = Shader::new_gd();
        shader.set_code(&crate::material_code(SHADER));
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let mut colors = vec![Vector4::ZERO; PALETTE];
        for (slot, c) in colors.iter_mut().zip(&fractal.palette) {
            *slot = Vector4::new(c[0], c[1], c[2], c[3]);
        }
        material.set_shader_parameter("palette", &PackedVector4Array::from(colors.as_slice()).to_variant());
        material.set_shader_parameter("r_in", &(fractal.r_in as f32).to_variant());
        material.set_shader_parameter("r_out", &(fractal.r_out as f32).to_variant());
        material.set_shader_parameter("factor", &(fractal.factor as f32).to_variant());
        material.set_shader_parameter("bud", &fractal.bud.to_variant());
        let accent = data.get("accent").and_then(Value::as_f64).unwrap_or(0.0);
        material.set_shader_parameter("accent", &(accent as f32).to_variant());
        let mut root = Node3D::new_alloc();
        root.set_name("levels");
        // (the map's axes are Blender's, z up: turned to Godot's, y up)
        root.set_rotation_degrees(Vector3::new(-90.0, 0.0, 0.0));
        self.base_mut().add_child(&root);
        // The levels' places and the cells' uniforms set once every node has moved the view's camera, right before
        // the frame is drawn
        let draw = self.base().callable("sync_view");
        RenderingServer::singleton().connect("frame_pre_draw", &draw);
        godot_print!(
            "ErFractal: {} (factor {}, {} kept digits, anchor {}, horizon {:?}, pool {}, camera {camera:?})",
            self.name,
            fractal.factor,
            fractal.kept.len(),
            engine::anchor_text(&anchor),
            self.horizon,
            self.pool
        );
        self.builder = Some(Builder::new(fractal.clone()));
        self.anchor_text = engine::anchor_text(&anchor);
        self.lat = Some(Lattice::new(fractal.clone(), anchor));
        self.fractal = Some(fractal);
        (self.root, self.meshes, self.material) = (Some(root), Some(meshes), Some(material));
        // The flight's random digits made up now, as the add-on's endless.prepare() does before a flight
        self.prepare();
        Ok(())
    }

    /// endless.prepare(): the random digits a flight needs made up before it starts
    fn prepare(&mut self) {
        let (Some(fractal), Some(lat)) = (self.fractal.clone(), self.lat.as_ref()) else { return };
        let random = &mut self.random;
        let (anchor, horizon) = engine::make_up_digits(
            &fractal,
            &lat.anchor,
            self.horizon,
            self.drone.pose.position,
            None,
            &mut |count| pick(random, count),
        );
        if anchor != lat.anchor {
            self.move_anchor(anchor);
        }
        self.horizon = horizon;
    }

    /// The lattice with the anchor moved (by a loop, a recenter, made-up digits)
    fn move_anchor(&mut self, anchor: [IBig; 3]) {
        if let Some(lat) = self.lat.as_ref() {
            self.anchor_text = engine::anchor_text(&anchor);
            self.lat = Some(lat.moved(anchor));
        }
    }

    /// A change of the world: the levels held relabeled, the builds asked with it, kept for those landing later
    fn relabel(&mut self, change: Change) {
        let Some(fractal) = self.fractal.clone() else { return };
        let levels = std::mem::take(&mut self.levels);
        for (level, mut held) in levels {
            let level = match &change {
                Change::Loop { power, before } => {
                    held.frame = scale_frame(&fractal, &held.frame, *power, before);
                    level - power
                }
                Change::Recenter(steps) => {
                    held.frame = shift_frame(&fractal, &held.frame, *steps);
                    level
                }
            };
            held.frame_f = held.frame.clone().map(|v| engine::float(&v));
            self.levels.insert(level, held);
        }
        if let Change::Loop { power, .. } = &change {
            for asked in self.asked.values_mut() {
                asked.level -= power;
            }
        }
        self.changes.push(change);
    }

    /// The scene's loop as a selected endless map's scaling config sets it: on, its factor, Min and Max Scale (the
    /// core's loop is off: Live's)
    fn loop_settings(&self) -> Option<(f64, f64, f64)> {
        let s = self.live.settings.get("control_settings")?;
        if !s.get("loop")?.as_bool()? {
            return None;
        }
        let number = |k: &str| s.get(k).and_then(Value::as_f64);
        let (factor, low, high) = (number("loop_factor")?, number("min_scale")?, number("max_scale")?);
        (factor > 1.0 && low > 0.0 && high > low).then_some((factor, low, high))
    }

    /// The world kept about the drone (see the module's docs): the loops the drone's scale calls for, by the loop the
    /// selection last had (let go, the scale control still changes the drone's size, which the loops keep the numbers
    /// near 1 through), then a recenter. A follower's world is its pilot's alone: it neither loops nor recenters on its
    /// own.
    fn keep_world(&mut self) {
        if self.following {
            return;
        }
        let Some(fractal) = self.fractal.clone() else { return };
        if self.selected.on {
            self.world_loop = self.loop_settings();
        }
        if let Some((factor, low, high)) = self.world_loop {
            for _ in 0..MOST_LOOPS {
                let s = self.drone.pose.scale;
                let k = if s < low {
                    (low / s).log(factor).ceil()
                } else if s > high {
                    -(s / high).log(factor).ceil()
                } else {
                    break;
                };
                if !k.is_finite() || k == 0.0 {
                    break;
                }
                self.loop_by(&fractal, factor.powf(k));
            }
        }
        let Some(lat) = self.lat.as_ref() else { return };
        let steps = recenter_steps(&fractal, self.drone.pose.position);
        if steps != [0; 3] {
            let anchor: [IBig; 3] = std::array::from_fn(|k| &lat.anchor[k] + IBig::from(steps[k]));
            self.relabel(Change::Recenter(steps));
            self.move_anchor(anchor);
            let step = fractal.step_value;
            self.drone.rescale(1.0, steps.map(|s| -(s as f64) * step));
            self.recenters += 1;
        }
    }

    /// A loop by factor (the drone scaled by it) about the map's origin, as the add-on's loop() of an endless map: the
    /// anchor with it (endless.scale_anchor(): not for a factor that isn't a power of the lattice's, which the add-on
    /// leaves alone too), climbing the drone moved by the anchor's remainder, the levels relabeled
    fn loop_by(&mut self, fractal: &Arc<Fractal>, factor: f64) {
        let Some(lat) = self.lat.as_ref() else { return };
        let p = self.drone.pose.position;
        let camera = p.map(|x| x * factor);
        let random = &mut self.random;
        let scaled =
            scale_anchor(fractal, &lat.anchor, self.horizon, factor, camera, &mut |count| pick(random, count));
        let Some(scaled) = scaled else {
            self.drone.rescale(factor, [0.0; 3]);
            return;
        };
        self.drone.rescale(factor, scaled.remainder.unwrap_or([0.0; 3]));
        self.relabel(Change::Loop { power: scaled.power, before: scaled.before.clone() });
        self.measures.looped((fractal.factor as f64).powi(scaled.power as i32));
        self.move_anchor(scaled.anchor);
        self.horizon = scaled.horizon;
        if scaled.power > 0 {
            self.dives += scaled.power as u64;
        } else {
            self.climbs += scaled.power.unsigned_abs();
        }
    }

    /// The builds back since the last tick: each relabeled by the world's changes since it was asked, held if its
    /// level is still one to draw
    fn land(&mut self) {
        let Some(builder) = self.builder.as_ref() else { return };
        let finished = builder.finished();
        let Some(fractal) = self.fractal.clone() else { return };
        // (the range the last refresh asked for, a level either way for the loops since: the next refresh lets go of
        // what's out of it)
        let (coarse, fine) = self.range;
        for done in finished {
            let Some(asked) = self.asked.remove(&done.id) else { continue };
            let ms = 1000.0 * done.ran;
            self.builds += 1;
            self.build_ms += ms;
            self.build_most_ms = self.build_most_ms.max(ms);
            let mut frame = done.build.frame.clone();
            let mut level = done.build.level;
            for change in &self.changes[asked.changes.saturating_sub(self.changes_dropped).min(self.changes.len())..] {
                match change {
                    Change::Loop { power, before } => {
                        frame = scale_frame(&fractal, &frame, *power, before);
                        level -= power;
                    }
                    Change::Recenter(steps) => frame = shift_frame(&fractal, &frame, *steps),
                }
            }
            if !(coarse - 1..=fine + 1).contains(&level) {
                continue;
            }
            self.hold(level, frame, [&done.closed, &done.middle], &fractal);
        }
        // The changes no build waits for any more let go
        let oldest = self.asked.values().map(|a| a.changes).min().unwrap_or(self.changes_dropped + self.changes.len());
        let drop = oldest.saturating_sub(self.changes_dropped).min(self.changes.len());
        self.changes.drain(..drop);
        self.changes_dropped += drop;
    }

    /// A build held as level: its cells written into a level's nodes (its own, or free ones), the closed shapes' and
    /// the middles'
    fn hold(&mut self, level: i64, frame: [RBig; 3], instances: [&[f32]; 2], fractal: &Fractal) {
        let mut nodes = match self.levels.remove(&level) {
            Some(held) => held.nodes,
            None => match self.free.pop() {
                Some(nodes) => nodes,
                None => {
                    let (Some(meshes), Some(material), Some(root)) =
                        (self.meshes.as_ref(), self.material.as_ref(), self.root.as_mut())
                    else {
                        return;
                    };
                    // (its cells reach this far from its frame, in cells, and a shape a cell beyond)
                    let reach = (build_reach(fractal) + 2.0) as f32;
                    meshes.clone().map(|mesh| {
                        let mut node = MultiMeshInstance3D::new_alloc();
                        let mut multimesh = MultiMesh::new_gd();
                        multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
                        multimesh.set_use_custom_data(true);
                        multimesh.set_mesh(&mesh);
                        node.set_multimesh(&multimesh);
                        node.set_material_override(material);
                        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                        node.set_custom_aabb(Aabb::new(Vector3::splat(-reach), Vector3::splat(2.0 * reach)));
                        root.add_child(&node);
                        node
                    })
                }
            },
        };
        for (node, instances) in nodes.iter_mut().zip(instances) {
            if let Some(mut multimesh) = node.get_multimesh() {
                let count = instances.len() / INSTANCE_FLOATS;
                multimesh.set_instance_count(count as i32);
                if count > 0 {
                    multimesh.set_buffer(&PackedFloat32Array::from(instances));
                }
            }
            node.set_visible(true);
        }
        let cells = instances[0].len() / INSTANCE_FLOATS;
        let frame_f = frame.clone().map(|v| engine::float(&v));
        self.levels.insert(level, Level { frame, frame_f, nodes, cells });
    }

    /// The levels for where the drone is (fractal.refresh()): those out of range let go, the builds the range wants
    /// asked (none for a level whose build is under way)
    fn refresh(&mut self) {
        let (Some(lat), Some(builder)) = (self.lat.as_ref(), self.builder.as_ref()) else { return };
        let eye = self.drone.pose.position;
        let distance = self.measures.at_most(lat, eye);
        let held: Vec<(i64, V3)> = self.levels.iter().map(|(level, held)| (*level, held.frame_f)).collect();
        let near = self.drone.features.clip_start;
        let (coarse, fine, wanted) = engine::refresh(lat, &held, eye, distance, near, Some(self.pool), false);
        self.range = (coarse, fine);
        let gone: Vec<i64> = self.levels.keys().copied().filter(|l| !(coarse..=fine).contains(l)).collect();
        for level in gone {
            if let Some(mut nodes) = self.levels.remove(&level).map(|h| h.nodes) {
                for node in nodes.iter_mut() {
                    node.set_visible(false);
                }
                self.free.push(nodes);
            }
        }
        let waiting: BTreeSet<i64> = self.asked.values().map(|a| a.level).collect();
        for level in wanted {
            if waiting.contains(&level) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.asked.insert(id, Asked { level, changes: self.changes_dropped + self.changes.len() });
            builder.ask(Job { id, level, anchor: lat.anchor.clone(), eye });
        }
        // The closest point to the camera shown, for the scripts' height and way up
        let shown = self.drone.shown().position;
        let (point, d) = self.measures.visible(lat, shown);
        self.closest = point.map(|p| (p, d));
    }

    /// A frame of dt: Select Nearest's selection, then the drone flown by the raw axes and the keyboard's overrides
    /// (Drone::frame()) through the fractal
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        let began = Instant::now();
        if self.lat.is_none() {
            return;
        }
        self.selected.nearest(&mut self.live);
        let (Ok(flight), Some(lat)) = (self.live.flight.as_ref(), self.lat.as_ref()) else { return };
        let mut around = Around { lat, measures: &mut self.measures, selected: self.selected.on };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
        self.cost.fly = began.elapsed().as_secs_f64();
    }

    /// The level nodes where their frames are from the drone's camera (shown), scaled to their cells
    fn place_levels(&mut self) {
        let shown = self.drone.shown();
        let Some(lat) = self.lat.as_ref() else { return };
        for (level, held) in self.levels.iter_mut() {
            let at = [0, 1, 2].map(|k| (held.frame_f[k] - shown.position[k]) as f32);
            let size = lat.size_f(*level) as f32;
            for node in held.nodes.iter_mut() {
                node.set_position(Vector3::new(at[0], at[1], at[2]));
                node.set_scale(Vector3::splat(size));
            }
        }
    }

    /// The cells' uniforms for the frame about to be drawn (a material's reach the renderer at once): where the eye
    /// is and how far the cells reach, by the node's transform as the frame's last movers left it (a headset's scale)
    fn place(&mut self) {
        let shown = self.drone.shown();
        let transform = self.base().get_global_transform();
        let eye = transform.origin;
        let scale = transform.basis.col_a().length() as f64;
        if let Some(material) = self.material.as_mut() {
            material.set_shader_parameter("eye_world", &eye.to_variant());
            let reach = (self.reach * shown.scale * scale).min(f32::MAX as f64) as f32;
            material.set_shader_parameter("reach_world", &reach.to_variant());
        }
    }

    /// Into a pilot's world (a follower's: its anchor and its loops, flight_state()'s), the pilot's drone in it
    /// already: with relabel (the last state's world this one's), what's built and asked relabeled as the pilot's loops
    /// and recenters between the two relabeled its own (relabel_to()); the loops counted, and the pilot's anchor taken,
    /// the digits it made up climbing among them. The placing: where the world before is in this one (its origin, how
    /// many times bigger its units are here), None where it isn't relabeled: the first state, or one so many loops off
    /// that nothing held would stay in the levels' range (a jump: follow_state() lets go of everything built).
    fn enter_world(&mut self, fractal: &Fractal, anchor: [IBig; 3], loops: i64, relabel: bool) -> Option<(V3, f64)> {
        let power = loops - self.loops();
        let placing = if relabel && power.abs() <= self.pool as i64 + 1 {
            self.relabel_to(fractal, &anchor, power)
        } else {
            None
        };
        if power > 0 {
            self.dives += power as u64;
        } else {
            self.climbs += power.unsigned_abs();
        }
        self.move_anchor(anchor);
        placing
    }

    /// What's built relabeled from the world now to one power loops away with that anchor (enter_world()'s): a loop by
    /// factor^power with the anchor as it is (endless.scale_anchor()'s without its made-up digits: climbing, the
    /// remainder moves everything, as it moves the drone), then a recenter by the steps left, which the pilot's loops
    /// and recenters between the two come to in whatever order they came (a recenter before a loop is one scaled by
    /// it after: exact either way). The steps left are the anchors' difference below the place the random digits are
    /// made up from (the random settings' "from"; all of it without them), the nearest either way round: a recenter's
    /// are a few steps, and every digit made up climbing is at that place or above (choose_digit(): from "from" to
    /// "to"), which changes nothing in view and relabels nothing for the pilot either. The placing, or None (nothing
    /// relabeled) if the steps are past an i64.
    fn relabel_to(&mut self, fractal: &Fractal, anchor: &[IBig; 3], power: i64) -> Option<(V3, f64)> {
        let before = self.lat.as_ref()?.anchor.clone();
        let f = IBig::from(fractal.factor);
        let (scaled, remainder): ([IBig; 3], V3) = if power >= 0 {
            let k = f.pow(power as usize);
            (before.clone().map(|a| a * &k), [0.0; 3])
        } else {
            let divisor = f.pow(power.unsigned_abs() as usize);
            let split = before.clone().map(|a| a.div_rem_euclid(divisor.clone()));
            let d = RBig::from(divisor);
            let remainder = std::array::from_fn(|k| {
                engine::float(&(RBig::from(IBig::from(split[k].1.clone())) * &fractal.step / &d))
            });
            (split.map(|(q, _)| q), remainder)
        };
        let below = fractal.random.as_ref().map(|random| f.pow(random.from.max(0) as usize));
        let mut steps = [0i64; 3];
        for k in 0..3 {
            let mut d = &anchor[k] - &scaled[k];
            if let Some(below) = below.as_ref() {
                let r = IBig::from(d.div_rem_euclid(below.clone()).1);
                d = if IBig::from(2u8) * &r > *below { r - below } else { r };
            }
            steps[k] = i64::try_from(&d).ok()?;
        }
        if power != 0 {
            self.relabel(Change::Loop { power, before });
            self.measures.looped((fractal.factor as f64).powi(power as i32));
        }
        if steps != [0; 3] {
            self.relabel(Change::Recenter(steps));
        }
        let (scale, step) = ((fractal.factor as f64).powi(power as i32), fractal.step_value);
        Some(([0, 1, 2].map(|k| remainder[k] - steps[k] as f64 * step), scale))
    }

    /// Everything built let go (a follower's jump: its world not placed from the last, or placed wrong): the levels
    /// held hidden and their nodes kept for others, the builds asked forgotten (landing, they're dropped: land()) and
    /// those still waiting taken off the queue, the world's changes with them, and the last distance found
    fn forget_built(&mut self) {
        for (_, mut held) in std::mem::take(&mut self.levels) {
            for node in held.nodes.iter_mut() {
                node.set_visible(false);
            }
            self.free.push(held.nodes);
        }
        self.asked.clear();
        self.changes_dropped += self.changes.len();
        self.changes.clear();
        if let Some(builder) = self.builder.as_ref() {
            builder.forget();
        }
        self.measures = Measures::default();
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let Some(fractal) = self.fractal.clone() else { return Err("no map loaded".into()) };
        let state = crate::drone::read_state(text, "fractal", &self.name)?;
        let world = state.get("world").ok_or("no world")?;
        let anchor = world.get("anchor").and_then(Value::as_str).ok_or("no anchor's text")?;
        let loops = world.get("loops").and_then(Value::as_i64).ok_or("no loops")?;
        // Where the last state had the drone, in the world of this one
        let mut was = self.following.then(|| self.drone.shown().position);
        if anchor != self.anchor_text || loops != self.loops() {
            let parsed = engine::parse_anchor(anchor).ok_or_else(|| format!("an anchor {anchor} unread"))?;
            let placing = self.enter_world(&fractal, parsed, loops, self.following);
            was = was.zip(placing).map(|(p, (offset, scale))| [0, 1, 2].map(|k| offset[k] + scale * p[k]));
        }
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        // A jump (the first state followed, one from a standing start, states lost or late, or a world that couldn't
        // be placed from the last: the drone more than JUMP_STEPS from where the last state had it): everything built
        // let go, built again round the pilot's drone. Placed wrong, what was built would be drawn where it isn't.
        let shown = self.drone.shown().position;
        if !was.is_some_and(|p| engine::norm([0, 1, 2].map(|k| shown[k] - p[k])) <= JUMP_STEPS * fractal.step_value) {
            self.forget_built();
        }
        self.following = true;
        self.selected.follow(&mut self.live, &state);
        Ok(())
    }
}

/// A cell's shape as a mesh, in cell units: its faces, each fanned into triangles with its own normal, its tint as its
/// vertices' color, its accent and which shape it is (0 the closed shape, 1 the middle) as their UV
fn cell_mesh(shape: &Value, which: usize) -> Result<Gd<ArrayMesh>, String> {
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let positions = floats(shape, "positions")?;
    let faces = field(shape, "faces")?.as_array().ok_or("a shape's faces: not a list")?;
    let tints = field(shape, "tints")?.as_array().ok_or("a shape's tints: not a list")?;
    let parts = shape.get("parts").and_then(Value::as_array);
    for (f, face) in faces.iter().enumerate() {
        let corners: Vec<V3> = face
            .as_array()
            .ok_or("a face: not a list")?
            .iter()
            .map(|i| {
                let i = i.as_u64().ok_or("a face's corner: not an index")? as usize;
                positions.get(3 * i..3 * i + 3).map(|p| [p[0], p[1], p[2]]).ok_or("a face's corner: no such vertex")
            })
            .collect::<Result<_, _>>()?;
        if corners.len() < 3 {
            continue;
        }
        let normal = crate::polygon_normal(&corners);
        let t = tints.get(f).and_then(Value::as_array).ok_or("a face without a tint")?;
        let tint = |k: usize| t.get(k).and_then(Value::as_f64).unwrap_or(1.0) as f32;
        let color = Color::from_rgba(tint(0), tint(1), tint(2), 1.0);
        let part = parts.and_then(|p| p.get(f)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let first = vertices.len() as i32;
        for c in &corners {
            vertices.push(Vector3::new(c[0] as f32, c[1] as f32, c[2] as f32));
            normals.push(normal);
            colors.push(color);
            uvs.push(Vector2::new(part, which as f32));
        }
        for k in 1..corners.len() as i32 - 1 {
            indices.extend_from_slice(&[first, first + k, first + k + 1]);
        }
    }
    let mut arrays = VarArray::new();
    use godot::classes::mesh::{ArrayType, PrimitiveType};
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &PackedVector3Array::from(vertices.as_slice()).to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &PackedVector3Array::from(normals.as_slice()).to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &PackedColorArray::from(colors.as_slice()).to_variant());
    arrays.set(ArrayType::TEX_UV.ord() as usize, &PackedVector2Array::from(uvs.as_slice()).to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &PackedInt32Array::from(indices.as_slice()).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    Ok(mesh)
}

#[godot_api]
impl ErFractal {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (ErSurfaceMap.fly_controls())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        if !self.frozen && !self.following {
            self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
        }
    }

    /// Free flight: the camera moved by delta (Godot's axes, map units), then a frame of dt with the controls at rest
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if !self.frozen && !self.following {
            self.drone.moved(map_axes(delta));
            self.fly_frame(&[], &BTreeMap::new(), dt);
        }
    }

    /// The flight as drawn now, for a follower (the spectator view): one line of JSON (drone::flight_state()), its
    /// selection the map's name while the fractal is selected, its world the anchor's exact text and the loops so far.
    /// The anchor is all the cells
    /// drawn are: where the map's origin is in the lattice, with every digit the flight has made up climbing
    /// (fractal.choose_digit(): random, so a follower making its own would draw another fractal), at the places from
    /// the random settings' "from" to their "to" (and a background's above) of the world as it's labeled now. A climb
    /// drops a digit at the bottom for each it makes up there, so climbing never grows it; a dive adds one a loop, the
    /// drone's place in the fractal to that depth, as a sphere's anchor grows. The loops say how its levels are
    /// labeled, which the anchor alone doesn't (an anchor of 0 is the same through any loop): a follower relabels what
    /// it built by them. Left out: the horizon, which says only where digits are made up next, which a follower never
    /// does, and the levels held, which a follower picks itself from the drone's pose and clip as the pilot does.
    #[func]
    fn flight_state(&self) -> GString {
        if self.lat.is_none() {
            return GString::new();
        }
        let world = serde_json::json!({"anchor": self.anchor_text, "loops": self.loops()});
        let selected = self.selected.name(&self.name);
        GString::from(crate::drone::flight_state("fractal", &self.name, &self.drone, world, selected).as_str())
    }

    /// The map made to follow a pilot's flight state (flight_state()'s, the pilot's each frame): "" if it's taken,
    /// else what's wrong with it. In the pilot's world (the levels held and asked relabeled into it as the pilot's loops
    /// and recenters relabel its own: enter_world()), the drone held at the pilot's pose (drone::Drone::follow()), the
    /// fractal selected as the pilot's is (its scaling config applied as a click applies it); from then on nothing
    /// flies the drone here, and the world changes only by the pilot's. A jump lets go of what was built. The levels
    /// are refreshed as ever round the drone.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// Right before a frame is drawn (the rendering server's frame_pre_draw), once every node has moved the view's
    /// camera: the cells' uniforms (the levels' nodes are placed in process(): see there)
    #[func]
    fn sync_view(&mut self) {
        let began = Instant::now();
        self.place();
        let spent = began.elapsed().as_secs_f64();
        self.cost.place = spent;
        self.spent += spent;
    }

    /// A test's: the drone held where it is (true), so every frame draws the same view
    #[func]
    fn set_frozen(&mut self, on: bool) {
        self.frozen = on;
    }

    /// A test's: the drone made 2^octaves times its size where it stands (zooming out, or in for a negative count),
    /// the world's loops at once. Auto scale, if it's on, takes it back toward its own size at the next step.
    #[func]
    fn grow(&mut self, octaves: f64) {
        self.drone.rescale_about_camera(2f64.powf(octaves.clamp(-24.0, 24.0)));
        self.keep_world();
    }

    /// The click pressed (the add-on's click()): the fractal selected if the view points at it (a ray from the camera,
    /// sphere traced by the distance to what the camera draws, search_seen(), meets it within the clip end and the
    /// fog's reach, past which nothing's drawn), its scaling config applied again; at the sky, nothing selected. A
    /// follower's selection is its pilot's (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let (Ok(flight), Some(lat)) = (self.live.flight.as_ref(), self.lat.as_ref()) else { return };
        if self.following {
            return;
        }
        let shown = self.drone.shown();
        let (from, way) = (shown.position, self.drone.view(Some(flight)));
        let reach = self.drone.features.clip_end.min(self.reach * shown.scale);
        // (each point's search near the distance the last one found)
        let mut guess = None;
        let hit = ray_meets(from, way, reach, |p| {
            let distance = search_seen_near(lat, from, p, guess).1;
            guess = Some(distance);
            Some(distance)
        });
        self.selected.click(&mut self.live, hit);
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, the fractal let go and the scene's
    /// default config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        if !self.following {
            self.selected.release(&mut self.live);
        }
    }

    /// The selected object's name: the map's while the fractal is selected, else ""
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

    /// How far the camera is from what's drawn (map units; 0 with nothing drawn within the window)
    #[func]
    fn height(&self) -> f64 {
        self.closest.map_or(0.0, |c| c.1)
    }

    /// The drone's size: map units a drone meter (its shown pose's scale)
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

    /// The way up from the camera (Godot's axes): away from the closest point on what's drawn; zero with nothing drawn
    /// within the window
    #[func]
    fn up(&self) -> Vector3 {
        let Some((point, d)) = self.closest.filter(|c| c.1 > 0.0) else { return Vector3::ZERO };
        let c = self.drone.shown().position;
        godot_axes([0, 1, 2].map(|k| (c[k] - point[k]) / d))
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

    /// The background's color without a sky of the scene's: the sky's color (sRGB), else a plain one
    #[func]
    fn background(&self) -> Color {
        let [r, g, b] = self.sky.as_ref().map_or([0.114, 0.352, 0.913], |s| s.color).map(|c| c as f32);
        Color::from_rgba(r, g, b, 1.0).linear_to_srgb()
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
        }
    }

    #[func]
    fn set_setting(&mut self, group: GString, prop: GString, value: GString) -> GString {
        let result = serde_json::from_str(&value.to_string())
            .map_err(|e| e.to_string())
            .and_then(|v| self.live.set(&group.to_string(), &prop.to_string(), v));
        GString::from(result.err().unwrap_or_default().as_str())
    }

    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the closest point on what's drawn, else
    /// with the fractal let go the drone's gravity
    #[func]
    fn horizon_down(&self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The horizon's down from the camera moved by eyes (map units, Godot's axes: the headset's eyes off the drone's
    /// camera): toward the closest point on what's drawn (searched again from there, near the camera's), or with
    /// Horizon's Mesh off the map's origin
    #[func]
    fn horizon_down_from(&self, eyes: Vector3) -> Vector3 {
        let (Ok(flight), Some(lat)) = (self.live.flight.as_ref(), self.lat.as_ref()) else { return Vector3::ZERO };
        let e = map_axes(eyes);
        let c = self.drone.shown().position;
        let target = self.selected.on.then(|| {
            let nearest = if e == [0.0; 3] {
                self.closest.map(|c| c.0)
            } else {
                let at = [0, 1, 2].map(|k| c[k] + e[k]);
                engine::search_near(lat, at, self.closest.map(|c| c.1)).0
            };
            ([0.0; 3], nearest)
        });
        self.drone.horizon_down(flight, &flight.features, target, e).map_or(Vector3::ZERO, godot_axes)
    }

    /// The drone's velocity (Godot's axes, drone meters a second): the HUD's velocity marker
    #[func]
    fn velocity(&self) -> Vector3 {
        godot_axes(self.drone.velocity())
    }

    /// The scene's sky (main.gd's sky and fog: crate::sky_dictionary()); empty without one
    #[func]
    fn sky(&self) -> VarDictionary {
        self.sky.as_ref().map(crate::sky_dictionary).unwrap_or_default()
    }

    /// How far you see at the drone's size (map units), 0 without the scene's fog
    #[func]
    fn fog_distance(&self) -> f64 {
        let fog = self.sky.as_ref().and_then(|s| s.fog.as_ref());
        fog.map_or(0.0, |f| self.drone.fog_distance(f.distance))
    }

    #[func]
    fn readouts(&self) -> GString {
        GString::from(self.live.flight.as_ref().map(|f| self.drone.readouts(f)).unwrap_or_default().as_str())
    }

    /// Whether the view has all it needs: no level's build waiting or under way (main.gd takes a map's picture once
    /// it has)
    #[func]
    fn settled(&self) -> bool {
        self.asked.is_empty()
    }

    /// The last tick's cost (ms; tests/fractal_flight.gd): its total (the drone's frame of flight with it) and parts
    /// (fly: the drone's frame, its searches; world: loops and recenter; landed: the builds written into the levels'
    /// MultiMeshes; refresh: the levels' decisions; place: the levels placed before the frame is drawn), and the
    /// builds' (how many landed, their mean and longest, waiting and under way)
    #[func]
    fn tick_cost(&self) -> VarDictionary {
        let c = &self.cost;
        let mut out = VarDictionary::new();
        out.set("total", 1000.0 * (c.fly + c.world + c.landed + c.refresh + c.place));
        for (name, value) in [("fly", c.fly), ("world", c.world), ("landed", c.landed), ("refresh", c.refresh), ("place", c.place)] {
            out.set(name, 1000.0 * value);
        }
        out.set("builds", self.builds as i64);
        out.set("build_mean", if self.builds > 0 { self.build_ms / self.builds as f64 } else { 0.0 });
        out.set("build_most", self.build_most_ms);
        let (waiting, running) = self.builder.as_ref().map_or((0, 0), |b| b.load());
        out.set("waiting", waiting as i64);
        out.set("running", running as i64);
        out
    }

    /// The levels held now, as JSON (tests/fractal_flight.gd): each level with its cells, the cells in all, and the
    /// builds asked and not back
    #[func]
    fn levels_drawn(&self) -> GString {
        let levels: Vec<Value> = self
            .levels
            .iter()
            .map(|(level, held)| serde_json::json!({"level": level, "cells": held.cells, "frame": held.frame_f}))
            .collect();
        let cells: usize = self.levels.values().map(|h| h.cells).sum();
        GString::from(serde_json::json!({"levels": levels, "cells": cells, "asked": self.asked.len()}).to_string().as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let cells: usize = self.levels.values().map(|h| h.cells).sum();
        let range = match (self.levels.keys().next(), self.levels.keys().next_back()) {
            (Some(a), Some(b)) => format!("{a}..{b}"),
            _ => "none".into(),
        };
        let digits = self.lat.as_ref().map_or(0, |lat| lat.anchor.iter().map(|a| a.bit_len()).max().unwrap_or(0));
        let mean = if self.builds > 0 { self.build_ms / self.builds as f64 } else { 0.0 };
        GString::from(
            format!(
                "{} levels ({range}), {cells} cells, {} builds waiting, {} landed (mean {mean:.2} ms, most {:.1}), {} loops \
                 ({} dives, {} climbs), {} recenters, anchor {digits} bits, horizon {:?}, distance {:.3e}, drone x{:.3e}, \
                 tick {ms:.2} ms (most {:.1})",
                self.levels.len(),
                self.asked.len(),
                self.builds,
                self.build_most_ms,
                self.loops(),
                self.dives,
                self.climbs,
                self.recenters,
                self.horizon,
                self.height(),
                self.drone.pose.scale,
                1000.0 * self.tick_most,
            )
            .as_str(),
        )
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        GString::from(
            format!("camera ({:.6e}, {:.6e}, {:.6e}) x{:.4e}, {} loops", c[0], c[1], c[2], self.drone.pose.scale, self.loops())
                .as_str(),
        )
    }

    /// A test's: the loops so far, dives less climbs (each a power of the lattice's factor)
    #[func]
    fn loops(&self) -> i64 {
        self.dives as i64 - self.climbs as i64
    }

    /// The drone's true distance from what's drawn (log10 of level 0's map units): the distance less the loops, which
    /// relabel the world, not move the drone; jumps at a loop would show here
    #[func]
    fn zoom(&self) -> f64 {
        let factor = self.fractal.as_ref().map_or(2.0, |f| f.factor as f64);
        self.height().log10() - self.loops() as f64 * factor.log10()
    }
}
