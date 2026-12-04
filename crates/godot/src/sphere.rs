//! A sphere map flown in Godot: the node ErSphere draws an endless sphere floor, the add-on's sphere.py with either of
//! its layouts' charts and star motifs, the cube's or the icosahedron's (sphere_ico.py), per pixel on the GPU
//! (sphere.gdshader or sphere_ico.gdshader on a quad over the whole view), and flies the engine's drone over it
//! (drone::Drone: the core's physics and flight features), the same calls for the scripts as the other maps' nodes. The
//! world and the plan of each frame are the engine's (sphere_world and sphere_plan for the cube, sphere_ico for the
//! icosahedron), the add-on's function for function. The map's world's text says which layout (the icosahedron's starts
//! with its name, as the add-on's World.from_text() reads it); everything the node does with a world or a plan goes
//! through Globe and Planned, which call the layout's own, so both fly and draw alike.
//!
//! The world is N = 2^n and an anchor A, a lattice point of the cube's surface (sphere_world::World) or of the
//! icosahedron's faces (sphere_ico::IcoWorld). Map coordinates are the layout's axes in map units from the anchor's point
//! on the sphere, whose radius is rho N, so the numbers near the drone stay small however big the sphere grows; the
//! drone's pose is float64 in them. The world keeps the drone near them as the add-on's flight does (its sphere.loop(),
//! loop_factor() and recenter_move()):
//! - a loop when the drone's height leaves LOW..LOW L^2 units, L the scene's loop factor made a power of 2: a dive (the
//!   unit halves, N and A double: everything in map units L times bigger about the anchor's point) or a climb (the
//!   anchor first onto the L times coarser lattice under the drone, then the unit doubles), none past the globe
//!   (N = 1), from where the drone flies away freely
//! - a recenter once the drone is a few units or heights from the anchor's point: the anchor onto the lattice point
//!   below it, the map's origin with it
//!
//! each moving the drone with the world, exactly, so the picture doesn't jump. The loops' window is the host's own (its
//! height, as the surface maps' and the Mandelbrot floor's), not the add-on's (the drone's scale against the scene's
//! Min and Max Scale): the numbers stay near 1 however the drone flies, auto scale on or off.
//!
//! Right before each frame is drawn, the plan for the camera drawing (sphere_plan::Plan: which levels, their data, the
//! chart's references scaled for the view) is made, kept while the camera stays within PLAN_MOVE of its height of where
//! it was made (the add-on's plan_for()), and its rows go to the shader's uniforms (sphere_head.gdshaderinc lists them).
//!
//! The tile pass (the add-on's, sphere_tile_pass.gdshaderinc) is drawn before the view, into a SubViewport of its own
//! (TilePass): a texel for each tile of TILE x TILE of the view's pixels, which levels can show anything there, so the
//! main pass walks only those. The levels it leaves out are the ones every pixel of a tile would leave at its first
//! test, so what it saves is those tests: a tenth to a fifth of a deep view's frame at a Quest eye's size on an M1
//! (sphere_tiles_check.gd), less on the icosahedron's, whose tiles keep more levels. Its tiles are worked out
//! for each eye the view has (the screen's camera, a headset's two eyes) in the eye's view as it stands right before
//! the frame is drawn (tile_views()), and the main pass finds a pixel's tile by where the point it sees is in that view:
//! its own tile on a screen; in a headset whose head turned a little since, the one that holds its point, or none
//! (every level walked). On unless the map's "tile_pass" is false or the run's --tile-pass=0.
//!
//! Left out, all in the add-on: the lower resolution pass (the map's resolution is kept, not drawn by), the Sierpinski
//! motifs (the carpet and the gasket), a planet's image under the motif, 3D tiles and 3D parts. The fog is the screen's
//! (fog.gdshader, from the sphere's depth) and the headset's (fog.gdshaderinc), the add-on's fog rows unset.

use crate::drone::{DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use crate::earth::HEADSET_HALF_HEIGHT;
use crate::map::{Configs, Live, Sky, configs, field, floats};
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::numbers::ldexp;
use eternal_return_engine::sphere_ico::{self as ico, IcoPlan, IcoWorld};
use eternal_return_engine::sphere_plan::{Frame, MAX_LEVELS, Plan, level_buffer, sphere_rows};
use eternal_return_engine::sphere_sierpinski::LEVEL_ROWS;
use eternal_return_engine::sphere_world::{self as sphere, World};
use godot::classes::camera_3d::KeepAspect;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{
    Camera3D, ColorRect, INode3D, MeshInstance3D, Node3D, QuadMesh, RenderingServer, ResourceLoader, Shader,
    ShaderMaterial, SubViewport, Viewport, XrInterface, XrServer,
};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Instant;

/// The floor's shaders, the cube's and the icosahedron's (their includes, sphere.gdshaderinc and
/// sphere_ico.gdshaderinc, are the add-on's sphere shader for each layout)
const CUBE_SHADER: &str = "res://sphere.gdshader";
const ICO_SHADER: &str = "res://sphere_ico.gdshader";
/// Each layout's tile pass (sphere_tile_pass.gdshaderinc says how it's drawn)
const CUBE_TILES: &str = "res://sphere_tiles.gdshader";
const ICO_TILES: &str = "res://sphere_ico_tiles.gdshader";
/// The tile pass's tiles, TILE x TILE of the main pass's pixels (sphere_head.gdshaderinc's TILE); its rows for each
/// view (er_tile_rows), at most TILE_VIEWS views (a headset's eyes); and uTiles's row in the sphere's rows
const TILE: f32 = 8.0;
const TILE_ROWS: usize = 6;
const TILE_VIEWS: usize = 2;
const TILES_ROW: usize = 22;
/// The drone's height is kept between LOW and LOW L^2 units (L the loop's factor) by loops
const LOW: f64 = 1.0;
/// The loop's factor without the scene's, and the most loops a frame: a dive that left the drone far under LOW (a jump)
/// loops again until it's over it
const DEFAULT_LOOP_FACTOR: f64 = 8.0;
const MOST_LOOPS: usize = 64;
const MOST_LOOP_POWER: usize = 30;
/// A recenter once the drone is further from the anchor's point than so many units, or heights (the add-on's
/// RECENTER_UNITS and RECENTER_HEIGHTS): every move makes the frame's plan again
const RECENTER_UNITS: f64 = 4.0;
const RECENTER_HEIGHTS: f64 = 2.0;
/// A frame's plan is kept while the camera stays within this share of its height of where it was made, at the same
/// height to this share (the add-on's PLAN_MOVE): the shader gets the camera's place every frame, the plan only says
/// which levels to draw and how to scale them
const PLAN_MOVE: f64 = 0.05;
/// How far the lens clip reaches over its clip start (its corners' distance, about): the drone is kept that far over
/// the sphere, so the near plane never cuts it
const CLIP_CORNER: f64 = 2.3;
/// The sun without the scene's (the add-on's, map axes)
const DEFAULT_SUN: V3 = [0.35, -0.45, 0.82];

/// A sphere map's world of either layout: the cube's (sphere_world) or the icosahedron's (sphere_ico), the same
/// functions of each, as the add-on calls its World's and IcoWorld's alike
enum Globe {
    Cube(World),
    Ico(IcoWorld),
}

impl Globe {
    /// The world a map's text holds: the icosahedron's if the text starts with its layout's name, else the cube's (the
    /// add-on's World.from_text())
    fn from_text(text: &str, rho: f64) -> Option<Globe> {
        if text.split_whitespace().next() == Some(ico::LAYOUT) {
            IcoWorld::from_text(text, rho).map(Globe::Ico)
        } else {
            World::from_text(text, rho).map(Globe::Cube)
        }
    }

    /// The layout's name (the add-on's World.layout)
    fn layout(&self) -> &'static str {
        match self {
            Globe::Cube(_) => "cube",
            Globe::Ico(_) => ico::LAYOUT,
        }
    }

    /// The layout's shader
    fn shader(&self) -> &'static str {
        match self {
            Globe::Cube(_) => CUBE_SHADER,
            Globe::Ico(_) => ICO_SHADER,
        }
    }

    /// The layout's tile pass's shader
    fn tile_shader(&self) -> &'static str {
        match self {
            Globe::Cube(_) => CUBE_TILES,
            Globe::Ico(_) => ICO_TILES,
        }
    }

    /// n: N = 2^n units (a cube face's half, an icosahedron's edge), the sphere's radius rho N
    fn n(&self) -> i64 {
        match self {
            Globe::Cube(w) => w.n,
            Globe::Ico(w) => w.n,
        }
    }

    /// The map units a unit
    fn rho(&self) -> f64 {
        match self {
            Globe::Cube(w) => w.rho,
            Globe::Ico(w) => w.rho,
        }
    }

    /// n(A), the anchor's normal in map axes
    fn normal(&self) -> V3 {
        match self {
            Globe::Cube(w) => w.normal(),
            Globe::Ico(w) => w.normal(),
        }
    }

    fn text(&self) -> String {
        match self {
            Globe::Cube(w) => w.text(),
            Globe::Ico(w) => w.text(),
        }
    }

    /// How far map point p is over the sphere (negative inside)
    fn height(&self, p: V3) -> f64 {
        match self {
            Globe::Cube(w) => sphere::height(w, p),
            Globe::Ico(w) => ico::height(w, p),
        }
    }

    /// The unit direction from map point p toward the sphere's center
    fn down(&self, p: V3) -> V3 {
        match self {
            Globe::Cube(w) => sphere::down(w, p),
            Globe::Ico(w) => ico::down(w, p),
        }
    }

    /// A dive loop by 2^k (the world as it was if it can't)
    fn dive(&mut self, k: usize) {
        match self {
            Globe::Cube(w) => sphere::dive(w, k),
            Globe::Ico(w) => ico::dive(w, k),
        }
    }

    fn can_climb(&self, k: usize) -> bool {
        match self {
            Globe::Cube(w) => sphere::can_climb(w, k),
            Globe::Ico(w) => ico::can_climb(w, k),
        }
    }

    /// A climb loop by 2^k under map point p: the move of the map's origin before the loop (map units, at the old
    /// scale), or None
    fn climb(&mut self, k: usize, p: V3) -> Option<V3> {
        match self {
            Globe::Cube(w) => sphere::climb(w, k, p),
            Globe::Ico(w) => ico::climb(w, k, p),
        }
    }

    /// The anchor onto the lattice point below map point p once it's more than reach units from it: the move of the
    /// map's origin, or None
    fn recenter(&mut self, p: V3, reach: f64) -> Option<V3> {
        match self {
            Globe::Cube(w) => sphere::recenter(w, p, reach),
            Globe::Ico(w) => ico::recenter(w, p, reach),
        }
    }

    /// The plan for a camera at map point camera (Plan::new(), IcoPlan::new()) and its level rows (level_buffer()), or
    /// None where the add-on raises
    fn plan(&mut self, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<(Planned, Vec<[f32; 4]>)> {
        match self {
            Globe::Cube(w) => {
                let plan = Plan::new(w, camera, pixel_angle, clip_end)?;
                let rows = level_buffer(&plan)?;
                Some((Planned::Cube(plan), rows))
            }
            Globe::Ico(w) => {
                let plan = IcoPlan::new(w, camera, pixel_angle, clip_end)?;
                let rows = ico::level_buffer(&plan)?;
                Some((Planned::Ico(plan), rows))
            }
        }
    }
}

/// A frame's plan of either layout (sphere_plan::Plan, sphere_ico::IcoPlan)
enum Planned {
    Cube(Plan),
    Ico(IcoPlan),
}

impl Planned {
    /// The shader's sphere rows for a frame (sphere_rows())
    fn rows(&self, frame: &Frame) -> Vec<[f32; 4]> {
        match self {
            Planned::Cube(plan) => sphere_rows(plan, frame),
            Planned::Ico(plan) => ico::sphere_rows(plan, frame),
        }
    }

    /// The anchor's fold G by rows (the cube's a signed permutation, the icosahedron's in floats)
    fn fold(&self) -> [[f32; 3]; 3] {
        match self {
            Planned::Cube(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
            Planned::Ico(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
        }
    }

    /// The levels drawn, the finest level and the Newton steps of the anchor's and the corner's inverses
    fn summary(&self) -> (usize, i64, (usize, usize)) {
        match self {
            Planned::Cube(plan) => (plan.levels.len(), plan.finest, plan.newton),
            Planned::Ico(plan) => (plan.levels.len(), plan.finest, plan.newton),
        }
    }
}

/// A frame's plan and its level rows (the shader's whole array, zero-padded), and what it was made for: the world (its
/// text), the camera's height and place in steps of PLAN_MOVE, the pixel's angle and the clip end in eighths of an
/// octave
struct Drawn {
    key: (String, i64, [i64; 3], i64, i64),
    plan: Planned,
    levels: PackedVector4Array,
}

/// The headset, while the view is a headset's
fn headset() -> Option<Gd<XrInterface>> {
    XrServer::singleton().find_interface("OpenXR").filter(|xr| xr.is_initialized())
}

/// The headset's render target's size (an eye's pixels), while the view is a headset's
fn headset_size() -> Option<Vector2> {
    headset().map(|xr| xr.get_render_target_size())
}

/// The main pass's size in pixels (its VIEWPORT_SIZE, which the tile pass's tiles divide): a headset's eye's, else the
/// view's, at the viewport's 3D scale as Godot sizes its 3D buffers (the main pass walks every level if it's another)
fn main_size(viewport: &Gd<Viewport>) -> Vector2 {
    let size = headset_size().unwrap_or_else(|| viewport.get_visible_rect().size);
    let scale = viewport.get_scaling_3d_scale();
    if scale == 1.0 { size } else { Vector2::new((size.x * scale).floor().max(1.0), (size.y * scale).floor().max(1.0)) }
}

/// A view the tile pass works its tiles out in, one of the main pass's eyes as it stands right before the frame is
/// drawn: its rays in map coordinates by columns (a pixel at the view's clip coordinates (x, y), y up, looks along them
/// times (x, y, 1)) and its eye's place from the camera's (map units)
struct TileView {
    rays: [[f64; 3]; 3],
    eye: V3,
}

/// The rows of a Basis, in float64
fn basis_rows(b: &Basis) -> [[f64; 3]; 3] {
    b.rows.map(|r| [r.x as f64, r.y as f64, r.z as f64])
}

fn times(m: &[[f64; 3]; 3], v: V3) -> V3 {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

/// A 3 x 3 matrix's inverse, both by columns (or both by rows), or None if it has none
fn inverse3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let cross = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let [a, b, c] = *m;
    let (bc, ca, ab) = (cross(b, c), cross(c, a), cross(a, b));
    let det = a[0] * bc[0] + a[1] * bc[1] + a[2] * bc[2];
    if !(det.abs() > 0.0 && det.is_finite()) {
        return None;
    }
    // (the rows of the inverse of the matrix whose rows are a, b, c are bc, ca and ab over det, by columns)
    let inv = [0, 1, 2].map(|i| [bc[i] / det, ca[i] / det, ab[i] / det]);
    inv.iter().flatten().all(|x| x.is_finite()).then_some(inv)
}

/// A perspective projection's rays in its view's space by columns: a pixel at clip coordinates (x, y) looks along them
/// times (x, y, 1). Only its x and y rows' scales and offsets say where a pixel looks (its depth's rows don't), as
/// Projection's set_perspective() and set_frustum() make them: x_clip = sx x + ox z, y_clip = sy y + oy z, w = -z.
fn projection_rays(p: &Projection) -> Option<[[f64; 3]; 3]> {
    let (sx, sy, ox, oy) = (p.cols[0].x as f64, p.cols[1].y as f64, p.cols[2].x as f64, p.cols[2].y as f64);
    let rays = [[1.0 / sx, 0.0, 0.0], [0.0, 1.0 / sy, 0.0], [ox / sx, oy / sy, -1.0]];
    rays.iter().flatten().all(|x| x.is_finite()).then_some(rays)
}

/// The views the tile pass works its tiles out in, one for each of the main pass's (VIEW_INDEX): a headset's eyes (the
/// headset's own transforms and projections for them, as Godot draws them with), else the screen's camera; map_from
/// takes world directions to map directions (by rows), the eyes' places measured from the camera's, which is
/// uCamera's. The headset's are as its head was last tracked: if it's tracked again before the frame is drawn, the
/// main pass finds each pixel's tile by its point all the same (tileOf()).
fn tile_views(camera: &Gd<Camera3D>, map_from: &[[f64; 3]; 3], size: Vector2) -> Option<Vec<TileView>> {
    let place = camera.get_global_position();
    let view = |transform: Transform3D, projection: Projection| -> Option<TileView> {
        let local = projection_rays(&projection)?;
        let to_world = basis_rows(&transform.basis);
        let rays = local.map(|column| times(map_from, times(&to_world, column)));
        let from = transform.origin - place;
        let eye = times(map_from, [from.x as f64, from.y as f64, from.z as f64]);
        rays.iter().flatten().chain(&eye).all(|x| x.is_finite()).then_some(TileView { rays, eye })
    };
    let Some(xr) = headset() else {
        return Some(vec![view(camera.get_global_transform(), camera.get_camera_projection())?]);
    };
    let count = xr.get_view_count() as usize;
    if count == 0 || count > TILE_VIEWS || !(size.x >= 1.0 && size.y >= 1.0) {
        return None;
    }
    let origin = XrServer::singleton().get_world_origin();
    let (aspect, near, far) = ((size.x / size.y) as f64, camera.get_near() as f64, camera.get_far() as f64);
    (0..count as u32)
        .map(|e| view(xr.get_transform_for_view(e, origin), xr.get_projection_for_view(e, aspect, near, far)))
        .collect()
}

/// The tile views' rows (er_tile_rows: sphere_head.gdshaderinc), TILE_ROWS a view, zero-padded to TILE_VIEWS views
fn tile_rows(views: &[TileView]) -> Option<PackedVector4Array> {
    let mut rows = vec![Vector4::ZERO; TILE_ROWS * TILE_VIEWS];
    for (view, rows) in views.iter().zip(rows.chunks_mut(TILE_ROWS)) {
        let back = inverse3(&view.rays)?;
        for j in 0..3 {
            let (c, b) = (view.rays[j], back[j]);
            rows[j] = Vector4::new(c[0] as f32, c[1] as f32, c[2] as f32, view.eye[j] as f32);
            rows[3 + j] = Vector4::new(b[0] as f32, b[1] as f32, b[2] as f32, 0.0);
        }
    }
    Some(PackedVector4Array::from(rows.as_slice()))
}

/// The tile pass (sphere_tile_pass.gdshaderinc): a SubViewport of its own, 2D only, its picture half floats (HDR 2D),
/// a canvas item over all of it with the layout's tile shader; its picture is the main pass's tileMask
struct TilePass {
    viewport: Gd<SubViewport>,
    material: Gd<ShaderMaterial>,
    /// The picture's size when the last frame was drawn with the pass on (None: off then). The main pass reads the
    /// picture only when it's the same size this frame: a picture just made or resized is drawn this frame, but where
    /// Godot defers that, the main pass would read last frame's, or none.
    drawn: Option<Vector2i>,
}

impl TilePass {
    /// The pass drawn this frame, across x up tiles for each of the views (eyes): whether the main pass can read its
    /// picture (drawn at that size last frame too)
    fn run(&mut self, views: usize, across: f32, up: f32) -> bool {
        let size = Vector2i::new(views as i32 * across as i32, up as i32);
        let ready = self.drawn == Some(size);
        if !ready {
            if self.viewport.get_size() != size {
                self.viewport.set_size(size);
            }
            self.viewport.set_update_mode(UpdateMode::ALWAYS);
        }
        self.drawn = Some(size);
        ready
    }

    /// The pass not drawn this frame
    fn stop(&mut self) {
        if self.drawn.take().is_some() {
            self.viewport.set_update_mode(UpdateMode::DISABLED);
        }
    }
}

/// The radians a pixel spans in the middle of the view: a headset's eye's (its pixels counted over the tangents of
/// HEADSET_HALF_HEIGHT, as the Earth's view() counts them), or the camera's on the screen
fn pixel_angle(viewport: &Gd<Viewport>, camera: &Gd<Camera3D>) -> Option<f64> {
    if let Some(size) = headset_size() {
        return (size.y >= 1.0).then(|| 2.0 * HEADSET_HALF_HEIGHT / size.y as f64);
    }
    let size = viewport.get_visible_rect().size;
    if !(size.x >= 1.0 && size.y >= 1.0) {
        return None;
    }
    let (half, aspect) = ((0.5 * camera.get_fov() as f64).to_radians().tan(), (size.x / size.y) as f64);
    // (fly.gd keeps the lens's width: the field of view is across)
    let up = if camera.get_keep_aspect_mode() == KeepAspect::WIDTH { half / aspect } else { half };
    Some(2.0 * up / size.y as f64)
}

/// The point of the sphere straight below map point p (the add-on's surface_vector() from p), with no cancellation
fn point_below(world: &Globe, p: V3) -> Option<V3> {
    let (h, d) = (world.height(p), world.down(p));
    let q = [0, 1, 2].map(|i| p[i] + h * d[i]);
    q.iter().all(|x| x.is_finite()).then_some(q)
}

/// The sphere's center, -R n(A) in map coordinates (the add-on's center_vector()), what zoom and orbit scale and turn
/// the drone about; None past float32's range (2^128 units deep), where Blender's drone couldn't be turned about it
/// either
fn center(world: &Globe) -> Option<V3> {
    let radius = if world.n() < 1100 { ldexp(world.rho(), world.n()) } else { f64::INFINITY };
    let c = world.normal().map(|x| -radius * x);
    c.iter().all(|x| x.abs() <= f32::MAX as f64).then_some(c)
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErSphere {
    /// The map's file (its .sphere.json)
    #[export]
    map_path: GString,
    name: String,
    world: Option<Globe>,
    /// The scene's sky (None: the host's own) and the sun's direction (map axes, unit) the globe is shaded by
    sky: Option<Sky>,
    sun: V3,
    quad: Option<Gd<MeshInstance3D>>,
    material: Option<Gd<ShaderMaterial>>,
    drawn: Option<Drawn>,
    /// The tile pass, and whether it's on (the map's "tile_pass", the run's --tile-pass=0 or 1, a test's
    /// set_tile_pass())
    tiles: Option<TilePass>,
    tile_pass: bool,
    /// The world text a plan last couldn't be made for (said once)
    failed: Option<String>,
    /// The map's resolution and auto resolution, kept for the panel: the lower resolution pass is left out
    resolution: f64,
    auto_resolution: bool,
    /// A test's: the drone held where it is, so the same view is drawn every frame
    frozen: bool,
    config: Option<Value>,
    config_frame: Configs,
    live: Live,
    host_clip_start: Option<f64>,
    drone: Drone,
    zoom_log10: f64,
    dives: u64,
    climbs: u64,
    recenters: u64,
    plans: u64,
    plan_ms: f64,
    spent: f64,
    ticks: u64,
    base: Base<Node3D>,
}

/// What the drone flies over, for the core's features: the sphere
struct Around<'a> {
    world: &'a Globe,
    /// How near the sphere the drone may come (map units)
    keep: f64,
}

impl Surroundings for Around<'_> {
    /// The sphere from p: its point straight below, which auto scale measures to (surface_only), and its center, which
    /// zoom and orbit scale and turn about, as the add-on's surface_vector() and center_vector() (the point below past
    /// float32's range)
    fn measure(&mut self, p: V3) -> Option<Target> {
        let below = point_below(self.world, p)?;
        Some(Target {
            origin: center(self.world).unwrap_or(below),
            nearest: Some(below),
            surface_only: true,
            rotation: [1.0, 0.0, 0.0, 0.0],
            selection: 1,
        })
    }

    /// A step down through the sphere (the add-on's crossing()): the heights of its ends, the first over it and the
    /// last not
    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        let (s, e) = (self.world.height(a), self.world.height(b));
        (s > 0.0 && e <= 0.0).then_some((s, e))
    }

    /// The drone no lower than keep over the sphere: kept off a point straight under it, as far under the sphere as
    /// twice its height and keep, by that much and keep (the sphere flat there, at the drone's size)
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        let (h, d) = (self.world.height(p), self.world.down(p));
        let under = 2.0 * h.abs() + self.keep;
        let point = [0, 1, 2].map(|i| p[i] + (h + under) * d[i]);
        point.iter().all(|x| x.is_finite()).then_some((point, under + self.keep))
    }
}

#[godot_api]
impl INode3D for ErSphere {
    fn init(base: Base<Node3D>) -> Self {
        ErSphere {
            map_path: GString::new(),
            name: String::new(),
            world: None,
            sky: None,
            sun: DEFAULT_SUN,
            quad: None,
            material: None,
            drawn: None,
            tiles: None,
            tile_pass: true,
            failed: None,
            resolution: 1.0,
            auto_resolution: true,
            frozen: false,
            config: None,
            config_frame: configs(None),
            live: Live::none(),
            host_clip_start: None,
            drone: Drone::default(),
            zoom_log10: 0.0,
            dives: 0,
            climbs: 0,
            recenters: 0,
            plans: 0,
            plan_ms: 0.0,
            spent: 0.0,
            ticks: 0,
            base,
        }
    }

    fn ready(&mut self) {
        if let Err(error) = self.load() {
            godot_error!("ErSphere: {error}");
        }
    }

    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        self.keep_world();
        if let Some(world) = self.world.as_ref() {
            let h = world.height(self.drone.shown().position);
            self.zoom_log10 = world.n() as f64 * std::f64::consts::LOG10_2 + (world.rho() / h).log10();
        }
        self.spent += began.elapsed().as_secs_f64();
        self.ticks += 1;
    }
}

impl ErSphere {
    fn load(&mut self) -> Result<(), String> {
        let path = self.map_path.to_string();
        let text = String::from_utf8(crate::read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        self.name = data.get("name").and_then(|x| x.as_str()).unwrap_or("sphere").to_string();
        let rho =
            field(&data, "rho")?.as_f64().filter(|r| *r > 0.0 && r.is_finite()).ok_or("rho: the map units a unit")?;
        let state = field(&data, "world")?.as_str().ok_or("the world: not a world's text")?;
        let world = Globe::from_text(state, rho)
            .ok_or_else(|| format!("the world {state:?} is neither a cube sphere's nor an icosahedron's"))?;
        let camera: V3 = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        let over = world.height(camera);
        if !(over > 0.0 && over.is_finite()) {
            return Err("the camera isn't over the sphere".into());
        }
        self.sky = data.get("sky").and_then(crate::map::sky);
        let sun = self.sky.as_ref().and_then(|s| s.sun.as_ref()).map_or(DEFAULT_SUN, |s| s.direction);
        let length = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
        self.sun = if length > 0.0 { sun.map(|x| x / length) } else { [0.0, 0.0, 1.0] };
        self.resolution = data.get("resolution").and_then(|x| x.as_f64()).unwrap_or(1.0);
        self.auto_resolution = data.get("auto_resolution").and_then(|x| x.as_bool()).unwrap_or(true);
        // The tile pass: the map's say, then a test's --tile-pass=0 (or 1)
        self.tile_pass = data.get("tile_pass").and_then(|x| x.as_bool()).unwrap_or(true);
        for argument in crate::user_args() {
            if let Some(on) = argument.strip_prefix("--tile-pass=") {
                self.tile_pass = on != "0";
            }
        }
        self.config = data.get("config").filter(|c| c.is_object()).cloned();
        self.config_frame = configs(data.get("configs"));
        let scene = data.get("scene").filter(|s| s.is_object()).cloned();
        // (the sphere's loops are its world's: the scene's loop stays off)
        self.live =
            Live::new(scene, data.get("rig").cloned().unwrap_or(Value::Null), configs(data.get("configs")), true);
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErSphere: no drone to fly ({problem}): free flight only");
        }
        // The drone sized for its height: DRONE_HEIGHT of its meters over the sphere (auto scale keeps it there)
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, over / DRONE_HEIGHT);
        self.drone.set_host_clip_start(self.host_clip_start);
        let shader_path = world.shader();
        let shader = ResourceLoader::singleton()
            .load(shader_path)
            .and_then(|resource| resource.try_cast::<Shader>().ok())
            .ok_or_else(|| format!("no shader at {shader_path}"))?;
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        // The quad over the whole view (the shader puts its corners on the view's), never culled
        let mut mesh = QuadMesh::new_gd();
        mesh.set_size(Vector2::new(2.0, 2.0));
        let mut quad = MeshInstance3D::new_alloc();
        quad.set_mesh(&mesh);
        quad.set_material_override(&material);
        quad.set_custom_aabb(Aabb::new(Vector3::splat(-1.0e9), Vector3::splat(2.0e9)));
        quad.set_extra_cull_margin(16384.0);
        quad.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        quad.set_visible(false);
        quad.set_name("sphere");
        self.base_mut().add_child(&quad);
        // The tile pass: a canvas item far bigger than its picture can be, so it covers all of it at any size from
        // the frame the picture is resized on (a Control's own resize would only be drawn a frame later)
        let tile_path = world.tile_shader();
        let tile_shader = ResourceLoader::singleton()
            .load(tile_path)
            .and_then(|resource| resource.try_cast::<Shader>().ok())
            .ok_or_else(|| format!("no shader at {tile_path}"))?;
        let mut tile_material = ShaderMaterial::new_gd();
        tile_material.set_shader(&tile_shader);
        let mut viewport = SubViewport::new_alloc();
        viewport.set_name("tiles");
        viewport.set_disable_3d(true);
        viewport.set_use_hdr_2d(true);
        viewport.set_transparent_background(true);
        viewport.set_size(Vector2i::new(1, 1));
        viewport.set_update_mode(UpdateMode::DISABLED);
        let mut cover = ColorRect::new_alloc();
        cover.set_material(&tile_material);
        cover.set_size(Vector2::splat(65536.0));
        viewport.add_child(&cover);
        self.base_mut().add_child(&viewport);
        if let Some(picture) = viewport.get_texture() {
            material.set_shader_parameter("tileMask", &picture.to_variant());
        }
        self.tiles = Some(TilePass { viewport, material: tile_material, drawn: None });
        // The view's uniforms set once every node has moved the view's camera (a headset's head too), right before
        // the frame is drawn
        let draw = self.base().callable("sync_view");
        RenderingServer::singleton().connect("frame_pre_draw", &draw);
        godot_print!(
            "ErSphere: {} ({}, world {state}, rho {rho}, drone {over:.3} map units over the sphere, tile pass {})",
            self.name,
            world.layout(),
            if self.tile_pass { "on" } else { "off" }
        );
        (self.world, self.quad, self.material) = (Some(world), Some(quad), Some(material));
        Ok(())
    }

    /// The loop's factor as a power of 2 (the add-on's loop_factor(): the nearest one to the scene's loop factor), at
    /// least 2
    fn loop_power(&self) -> usize {
        let factor = self.live.flight.as_ref().map_or(DEFAULT_LOOP_FACTOR, |f| f.features.loop_factor);
        let power = factor.log2().round();
        if power >= 1.0 { (power as usize).min(MOST_LOOP_POWER) } else { 1 }
    }

    /// The world kept about the drone (the add-on's loop() and recenter_move()): a dive under LOW units, a climb over
    /// LOW L^2 (no higher than the globe), then a recenter if the drone has left the anchor's point; each time the
    /// drone moved and scaled with the world, so the view is the same
    fn keep_world(&mut self) {
        let power = self.loop_power();
        let Some(world) = self.world.as_mut() else { return };
        let factor = ldexp(1.0, power as i64);
        let high = LOW * factor * factor;
        for _ in 0..MOST_LOOPS {
            let p = self.drone.pose.position;
            let units = world.height(p) / world.rho();
            if units > 0.0 && units < LOW {
                // A dive by 2^power about the map's origin, the anchor's point: everything in map units that many
                // times bigger
                let n = world.n();
                world.dive(power);
                if world.n() == n {
                    break;
                }
                self.drone.rescale(factor, [0.0; 3]);
                self.dives += 1;
            } else if units > high && world.n() > 0 && world.can_climb(power.min(world.n() as usize)) {
                // A climb, as far as the globe: the anchor onto the coarser lattice under the drone first (the map's
                // origin moves by offset, at the old scale), then everything in map units 2^k times smaller
                let k = power.min(world.n() as usize);
                let Some(offset) = world.climb(k, p) else { break };
                let s = ldexp(1.0, -(k as i64));
                self.drone.rescale(s, offset.map(|o| -s * o));
                self.climbs += 1;
            } else {
                break;
            }
        }
        let p = self.drone.pose.position;
        let h = world.height(p);
        let reach = RECENTER_UNITS.max(h.abs() / world.rho() * RECENTER_HEIGHTS);
        if let Some(offset) = world.recenter(p, reach) {
            self.drone.rescale(1.0, offset.map(|o| -o));
            self.recenters += 1;
        }
    }

    /// The view drawn: the plan for the camera drawing (the view's middle, between a headset's eyes) and the shader's
    /// uniforms for it, and the tile pass's for its views
    fn draw(&mut self) {
        let Some(viewport) = self.base().get_viewport() else { return };
        let Some(camera) = viewport.get_camera_3d() else { return };
        let Some(pixel_angle) = pixel_angle(&viewport, &camera) else { return };
        let size = main_size(&viewport);
        // The map's units and axes from the world's: the node is drawn about the drone's camera, at the headset's scale
        let to_map = self.base().get_global_transform().affine_inverse();
        // (world directions to map directions by rows, map_axes() of to_map's: for the tile pass's views)
        let b = basis_rows(&to_map.basis);
        let views = if self.tile_pass { tile_views(&camera, &[b[0], b[2].map(|x| -x), b[1]], size) } else { None };
        let tile_rows = views.as_deref().and_then(tile_rows);
        let column = |v: Vector3| {
            let m = map_axes(v);
            Vector3::new(m[0] as f32, m[1] as f32, m[2] as f32)
        };
        let map_from_world =
            Basis::from_cols(column(to_map.basis.col_a()), column(to_map.basis.col_b()), column(to_map.basis.col_c()));
        let offset = map_axes(to_map * camera.get_global_position());
        let shown = self.drone.shown().position;
        let at = [0, 1, 2].map(|i| shown[i] + offset[i]);
        let clip_end = self.drone.shown_clip().1;
        let sun = self.sun;
        let (Some(world), Some(quad), Some(material)) =
            (self.world.as_mut(), self.quad.as_mut(), self.material.as_mut())
        else {
            return;
        };
        let h = world.height(at).abs().max(1e-300);
        let step = h * PLAN_MOVE;
        let octaves = |x: f64| (x.max(1e-300).log2() * 8.0).round() as i64;
        let key = (
            world.text(),
            (h.log2() / PLAN_MOVE).round() as i64,
            at.map(|c| (c / step).round() as i64),
            octaves(pixel_angle),
            octaves(clip_end),
        );
        if self.drawn.as_ref().is_none_or(|drawn| drawn.key != key) {
            let began = Instant::now();
            let made = world.plan(at, pixel_angle, clip_end);
            self.plan_ms = 1000.0 * began.elapsed().as_secs_f64();
            self.drawn = match made {
                Some((plan, rows)) => {
                    let mut levels: Vec<Vector4> = rows.iter().map(|r| Vector4::new(r[0], r[1], r[2], r[3])).collect();
                    levels.resize(LEVEL_ROWS * MAX_LEVELS, Vector4::ZERO);
                    self.plans += 1;
                    Some(Drawn { key, plan, levels: PackedVector4Array::from(levels.as_slice()) })
                }
                None => {
                    let text = world.text();
                    if self.failed.as_ref() != Some(&text) {
                        godot_warn!("ErSphere: no plan for the camera at {at:?} in the world {text}");
                        self.failed = Some(text);
                    }
                    None
                }
            };
        }
        let Some(drawn) = self.drawn.as_ref() else {
            quad.set_visible(false);
            if let Some(pass) = self.tiles.as_mut() {
                pass.stop();
            }
            return;
        };
        let (width, tall) = (size.x as f64, size.y as f64);
        // The tile pass's tiles for each view (uTiles.zw), if it's on and its views could be worked out, and whether the
        // main pass reads its picture this frame (TilePass.drawn)
        let (across, up) = ((size.x / TILE).ceil(), (size.y / TILE).ceil());
        let mut tiles = [width, tall, 0.0, 0.0];
        let mut ready = false;
        match (self.tiles.as_mut(), views.as_ref(), tile_rows.as_ref()) {
            (Some(pass), Some(views), Some(_)) => {
                tiles = [width, tall, across as f64, up as f64];
                ready = pass.run(views.len(), across, up);
            }
            (Some(pass), ..) => pass.stop(),
            _ => {}
        }
        let frame = Frame {
            camera: at,
            pixel_size: [2.0 / width.max(1.0), 2.0 / tall.max(1.0)],
            fog: [[0.0; 4]; 5],
            sun_direction: sun,
            tiles,
            behind: false,
        };
        let rows: Vec<Vector4> = drawn.plan.rows(&frame).iter().map(|r| Vector4::new(r[0], r[1], r[2], r[3])).collect();
        let g = drawn.plan.fold();
        // (by rows in the plan, a Basis is made of its columns)
        let fold = Basis::from_cols(
            Vector3::new(g[0][0], g[1][0], g[2][0]),
            Vector3::new(g[0][1], g[1][1], g[2][1]),
            Vector3::new(g[0][2], g[1][2], g[2][2]),
        );
        // The main pass's rows say there's no tile pass until its picture is drawn at its size
        let mut main_rows = rows.clone();
        if let Some(row) = main_rows.get_mut(TILES_ROW).filter(|_| !ready) {
            (row.z, row.w) = (0.0, 0.0);
        }
        material.set_shader_parameter("er_sphere_rows", &PackedVector4Array::from(main_rows.as_slice()).to_variant());
        material.set_shader_parameter("er_level_rows", &drawn.levels.to_variant());
        material.set_shader_parameter("uFold", &fold.to_variant());
        material.set_shader_parameter("uMapFromWorld", &map_from_world.to_variant());
        if let (Some(pass), Some(tile_rows)) = (self.tiles.as_mut().filter(|pass| pass.drawn.is_some()), tile_rows) {
            let tile_rows = tile_rows.to_variant();
            material.set_shader_parameter("er_tile_rows", &tile_rows);
            let tiles = &mut pass.material;
            tiles.set_shader_parameter("er_sphere_rows", &PackedVector4Array::from(rows.as_slice()).to_variant());
            tiles.set_shader_parameter("er_level_rows", &drawn.levels.to_variant());
            tiles.set_shader_parameter("uFold", &fold.to_variant());
            tiles.set_shader_parameter("er_tile_rows", &tile_rows);
        }
        quad.set_visible(true);
    }

    /// A frame of dt: the drone flown by the raw axes and the keyboard's overrides (Drone::frame()) over the sphere
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        let (Ok(flight), Some(world)) = (self.live.flight.as_ref(), self.world.as_ref()) else { return };
        let mut around = Around { world, keep: self.drone.features.clip_start * CLIP_CORNER };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }
}

#[godot_api]
impl ErSphere {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (ErSurfaceMap.fly_controls())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        if !self.frozen {
            self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
        }
    }

    /// Free flight: the camera moved by delta (Godot's axes, map units), then a frame of dt with the controls at rest
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if !self.frozen {
            self.drone.moved(map_axes(delta));
            self.fly_frame(&[], &BTreeMap::new(), dt);
        }
    }

    /// Right before a frame is drawn (the rendering server's frame_pre_draw), once every node has moved the view's
    /// camera: the plan and the shader's uniforms for it
    #[func]
    fn sync_view(&mut self) {
        let began = Instant::now();
        self.draw();
        self.spent += began.elapsed().as_secs_f64();
    }

    /// The map's resolution and auto resolution (kept: the lower resolution pass is left out, every pixel is drawn)
    #[func]
    fn set_resolution(&mut self, share: f64, auto: bool) {
        (self.resolution, self.auto_resolution) = (share, auto);
    }

    /// The Mandelbrot floor's: nothing to skip here
    #[func]
    fn set_skip_ahead(&mut self, _on: bool) {}

    /// The Mandelbrot floor's lower resolution pass's lens: no such pass here
    #[func]
    fn set_low_lens(&mut self, _across: f64, _up: f64, _aside: Vector3) {}

    /// A test's: the drone held where it is (true), so every frame draws the same view
    #[func]
    fn set_frozen(&mut self, on: bool) {
        self.frozen = on;
    }

    /// The tile pass on or off (on: the main pass reads its picture from the frame after next, once it's drawn)
    #[func]
    fn set_tile_pass(&mut self, on: bool) {
        self.tile_pass = on;
    }

    #[func]
    fn tile_pass(&self) -> bool {
        self.tile_pass
    }

    /// A test's: the drone straight down toward the sphere, 2^octaves times nearer it and as many times smaller
    /// (scaled about the point below it: the view the same but for the sphere's curve and the levels), the world's
    /// loops and recenter at once; at most 24 octaves a call, so through the loops the drone's place stays well within
    /// a float64 of the anchor's point
    #[func]
    fn descend(&mut self, octaves: f64) {
        let Some(below) = self.world.as_ref().and_then(|world| point_below(world, self.drone.pose.position)) else {
            return;
        };
        let s = 2f64.powf(-octaves.clamp(0.0, 24.0));
        self.drone.rescale(s, below.map(|b| (1.0 - s) * b));
        self.keep_world();
    }

    /// The click pressed: the sphere is all there is to select, its scaling config applied again
    #[func]
    fn select_center(&mut self) {
        if let Some(config) = self.config.clone() {
            self.live.apply_config(&config);
        }
    }

    /// The click let go: the sphere stays selected
    #[func]
    fn click_released(&mut self) {}

    #[func]
    fn selected_name(&self) -> GString {
        GString::from(self.name.as_str())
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

    /// How far the camera is over the sphere (map units; 0 without a world)
    #[func]
    fn height(&self) -> f64 {
        self.world.as_ref().map_or(0.0, |world| world.height(self.drone.shown().position))
    }

    /// The drone's size: map units a drone meter (its shown pose's scale)
    #[func]
    fn drone_scale(&self) -> f64 {
        self.drone.shown().scale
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

    /// The way up from the camera (Godot's axes): away from the sphere's center; zero without a world
    #[func]
    fn up(&self) -> Vector3 {
        self.world
            .as_ref()
            .map_or(Vector3::ZERO, |world| godot_axes(world.down(self.drone.shown().position).map(|x| -x)))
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
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the point below
    #[func]
    fn horizon_down(&self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The horizon's down from the camera moved by eyes (map units, Godot's axes: the headset's eyes off the drone's
    /// camera): toward the sphere's point below the eyes, or with Horizon's Mesh off its center
    #[func]
    fn horizon_down_from(&self, eyes: Vector3) -> Vector3 {
        let (Ok(flight), Some(world)) = (self.live.flight.as_ref(), self.world.as_ref()) else { return Vector3::ZERO };
        let e = map_axes(eyes);
        let c = self.drone.shown().position;
        let Some(below) = point_below(world, [c[0] + e[0], c[1] + e[1], c[2] + e[2]]) else { return Vector3::ZERO };
        let origin = center(world).unwrap_or(below);
        self.drone
            .horizon_down(flight, &flight.features, Some((origin, Some(below))), e)
            .map_or(Vector3::ZERO, godot_axes)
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
        fog.map_or(0.0, |f| f.distance * self.drone.shown().scale)
    }

    #[func]
    fn readouts(&self) -> GString {
        GString::from(self.live.flight.as_ref().map(|f| self.drone.readouts(f)).unwrap_or_default().as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let (n, units) = self.world.as_ref().map_or((-1, f64::NAN), |w| (w.n(), self.height() / w.rho()));
        let levels = self.drawn.as_ref().map_or(String::from("no plan"), |d| {
            let (levels, finest, newton) = d.plan.summary();
            format!("{levels} levels to {finest} (newton {}/{})", newton.0, newton.1)
        });
        GString::from(
            format!(
                "depth 2^{n} (zoom 1e{:.1}), {} loops ({} dives, {} climbs), {} recenters, {levels}, {} plans (last {:.2} ms), tile pass {}, height {units:.3e} units, drone x{:.3e}, tick {ms:.2} ms",
                self.zoom_log10,
                self.dives as i64 - self.climbs as i64,
                self.dives,
                self.climbs,
                self.recenters,
                self.plans,
                self.plan_ms,
                match (self.tile_pass, self.tiles.as_ref().is_some_and(|pass| pass.drawn.is_some())) {
                    (true, true) => "on",
                    (true, false) => "on (not drawn)",
                    _ => "off",
                },
                self.drone.pose.scale,
            )
            .as_str(),
        )
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        let n = self.world.as_ref().map_or(-1, |w| w.n());
        GString::from(
            format!("camera ({:.6e}, {:.6e}, {:.6e}) x{:.4e} at 2^{n}", c[0], c[1], c[2], self.drone.pose.scale)
                .as_str(),
        )
    }

    /// The zoom (log10): how many times smaller than the globe's radius the drone's height is
    #[func]
    fn zoom(&self) -> f64 {
        self.zoom_log10
    }

    /// A test's: the world's depth, n (N = 2^n units: a cube face's half, an icosahedron's edge; 0 the globe), -1
    /// without a world
    #[func]
    fn depth(&self) -> i64 {
        self.world.as_ref().map_or(-1, |w| w.n())
    }

    /// The world's layout: "cube" or "ico" (empty without a world)
    #[func]
    fn layout(&self) -> GString {
        GString::from(self.world.as_ref().map_or("", |w| w.layout()))
    }

    /// A test's: the loops so far, dives less climbs
    #[func]
    fn loops(&self) -> i64 {
        self.dives as i64 - self.climbs as i64
    }
}
