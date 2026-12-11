//! A sphere map flown in Godot: the node ErSphere draws an endless sphere floor, the add-on's sphere.py with either of
//! its layouts' charts, the cube's or the icosahedron's (sphere_ico.py), and either of its motifs on it, the Sierpinski
//! motifs (sphere_sierpinski.py: the cube's binary carpet, the icosahedron's Sierpinski globe) or the stars, per pixel on
//! the GPU (a shader for each layout and motif on a quad over the whole view: sphere_head.gdshaderinc lists them), and
//! flies the engine's drone over it (drone::Drone: the core's physics and flight features), the same calls for the
//! scripts as the other maps' nodes. The world and the plan of each frame are the engine's (sphere_world and sphere_plan
//! for the cube, sphere_ico for the icosahedron, each plan walking either motif's levels), the add-on's function for
//! function. The map's world's text says which layout (the icosahedron's starts with its name, as the add-on's
//! World.from_text() reads it) and its "motif" which motif ("sierpinski" or "stars", as the add-on's map object's
//! setting; a map that says none is the stars', as the host's maps were before the Sierpinski motifs, though the
//! add-on's own default is Sierpinski's); everything the node does with a world or a plan goes through Globe and Planned,
//! which call the layout's and motif's own, so all fly and draw alike.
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
//! The lower resolution pass (the Mandelbrot floor's; the add-on's COMPOSITE): while the share of the view's pixels to
//! draw at is under 1, the floor is drawn at that share in a SubViewport with a world of its own ("low"), by the same
//! shader on a quad of its own, seen by a camera put where the view's is right before the frame is drawn (a headset's:
//! its head, through a lens wide enough for both eyes: low_pass::lens()). The main pass still meets the sphere at every
//! pixel, so its depth and the headset's fog are its own, and takes the color from where that camera saw the same point
//! (sphere_pass.gdshaderinc's lowColor()), so one pass serves both eyes; where the pass's picture has nothing for the
//! point (outside it, next to the sphere's limb) it draws the pixel itself. The pass's pixels are bigger, but it draws
//! the view's levels and fades their thin lines as the view's pixels would (er_low_fine: sphere_head.gdshaderinc), so
//! its picture scaled up has the view's levels and light, only softer. The tile pass is off meanwhile: its tiles would
//! have to be worked out for the pass's view and drawn before the pass, a chain of two SubViewports whose order Godot
//! doesn't promise, for a saving the headset didn't show at full resolution, and less with the pass's bigger pixels (a
//! tile of them spans more of the floor, so fewer levels are clear of it).
//! The share: the map's "resolution", else 1 on a screen and HEADSET_RESOLUTION in a headset (the OpenXR interface
//! initialized, as the Mandelbrot floor tells them apart), lowered while frames miss the display's refresh
//! (low_pass::AutoResolution) if the map's "auto_resolution" says so, else in a headset only, so a screen draws every
//! pixel unless asked; the run's --resolution=<share> holds it at that share, a test's set_resolution() too.
//!
//! The 3D frames of either layout (the add-on's parts_sphere.py, with parts_ico.py on the icosahedron), if the map has
//! them (its "frames", as a surface map's export writes them: tools/sphere_map.py carries them over): frames.rs's
//! machinery on its sphere lattice, which tells the layout by the world's text, the level objects and giant levels
//! under a node of the map's axes (Blender's, as a surface map's node is), ticked once the world is kept (process())
//! about the drone's camera, and that node moved right before the frame is drawn by how far the camera has moved since
//! (sync_view()), so the frames stand where the floor's shader draws the floor's lattice.
//!
//! A planet under the motif (the add-on's planet.py), if the map names a tile pyramid's folder ("planet": a path, "~/"
//! for the home folder's, else from the map file's folder): the planet's image drawn as the sphere's surface where it
//! has detail (sphere_planet.gdshaderinc's planetColor(), from floorColor() in every pass that paints), the motif's
//! levels starting where its finest texels are "planet_handoff" (2) of a cell across (the engine's plans'
//! with_planet()), so from far away the planet is all there is and diving gives way to the motif level by level. Its
//! tiles: planet.rs's, the view's found by the engine's planet::view_tiles() for each eye the tile pass works out
//! (tile_views()), at the level whose texels are a pixel, "planet_level_bias" (0.5) levels coarser, as the add-on's
//! settings; read and decoded on workers, put in the atlas within a small budget a frame. Its credit is the node's
//! attribution().
//!
//! Left out, in the add-on: 3D tiles. The fog is the screen's (fog.gdshader, from the sphere's depth) and the
//! headset's (fog.gdshaderinc), the add-on's fog rows unset.
//!
//! The sphere is selected as a surface map's floor is (map::Selection): a click whose ray meets the sphere within the
//! clip end selects it, one at the sky lets go of it, and so does letting go of the click with Auto Deselect; let go,
//! nothing is measured (no auto scale, tidal lock, gravity toward it or horizon level with it) and the drone flies free
//! at its size, still held over the sphere (Around's floor). The world's loops and recenters go on either way: they're
//! by the drone's height, not its scale, and relabel the world without moving the drone, so a drone let go that flies
//! down to the sphere, or is shrunk there by the scale control, still keeps its numbers near 1.
//!
//! A follower (the spectator view: flight_state(), follow()) is in its pilot's world, the world's exact text, with the
//! drone at the pilot's pose and the sphere selected as the pilot's is; it neither loops nor recenters on its own, and
//! draws the floor and builds the frames round that drone at this host's own resolution and Detail.

use crate::drone::GodotDrone;
use crate::drone::{DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use crate::frames::{self, Frames, FramesMap, Lattice, SphereKept};
use crate::low_pass::{self, AutoResolution};
use crate::map::{Live, Selection, Sky, configs, field, floats, ray_meets};
use crate::planet::{self, Planet};
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::motion::Motion;
use eternal_return_engine::numbers::ldexp;
use eternal_return_engine::planet::{GRID, Handoff, Key, planet_rows, view_tiles};
use eternal_return_engine::settle::Tunables;
use eternal_return_engine::sphere_ico::{self as ico, IcoPlan, IcoStars, IcoWorld};
use eternal_return_engine::sphere_plan::{CubeStars, Frame, MAX_LEVELS, Plan, clamp32, level_buffer, sphere_rows};
use eternal_return_engine::sphere_sierpinski::{self as sierpinski, Carpet, Gasket, LEVEL_ROWS};
use eternal_return_engine::sphere_world::{self as sphere, World};
use godot::classes::camera_3d::KeepAspect;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{
    Camera3D, ColorRect, Environment, INode3D, Mesh, MeshInstance3D, Node3D, QuadMesh, RenderingServer, ResourceLoader,
    Shader, ShaderMaterial, SubViewport, Viewport, XrInterface, XrServer,
};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

/// The floor's shaders, one for each layout and motif (the cube's stars and carpet, the icosahedron's stars and
/// gasket: the add-on's sphere shader for each, its layout's chart and its motif's includes, as sphere_head.gdshaderinc
/// says)
const CUBE_SHADER: &str = "res://sphere.gdshader";
const CARPET_SHADER: &str = "res://sphere_carpet.gdshader";
const ICO_SHADER: &str = "res://sphere_ico.gdshader";
const GASKET_SHADER: &str = "res://sphere_gasket.gdshader";
/// Each one's tile pass (sphere_tile_pass.gdshaderinc says how it's drawn)
const CUBE_TILES: &str = "res://sphere_tiles.gdshader";
const CARPET_TILES: &str = "res://sphere_carpet_tiles.gdshader";
const ICO_TILES: &str = "res://sphere_ico_tiles.gdshader";
const GASKET_TILES: &str = "res://sphere_gasket_tiles.gdshader";
/// The stars' name among a map's motifs (the Sierpinski motifs' is sphere_sierpinski::MOTIF)
const STARS: &str = "stars";

/// A sphere map's motif (the add-on's map object's "motif" setting): the layout's Sierpinski motif (the cube's binary
/// carpet, the icosahedron's Sierpinski globe) or its stars
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motif {
    Sierpinski,
    Stars,
}

impl Motif {
    /// The motif a map's "motif" names: the stars where it names none (the host's maps from before the Sierpinski
    /// motifs), the add-on's default (Sierpinski's) where it names one there's none of, with a warning
    fn of_map(name: Option<&str>) -> Motif {
        match name {
            None | Some(STARS) => Motif::Stars,
            Some(sierpinski::MOTIF) => Motif::Sierpinski,
            Some(other) => {
                godot_warn!(
                    "ErSphere: no motif {other:?} (\"{}\" or \"{STARS}\"): the Sierpinski motif",
                    sierpinski::MOTIF
                );
                Motif::Sierpinski
            }
        }
    }

    fn name(self) -> &'static str {
        match self {
            Motif::Sierpinski => sierpinski::MOTIF,
            Motif::Stars => STARS,
        }
    }
}
/// The tile pass's tiles, TILE x TILE of the main pass's pixels (sphere_head.gdshaderinc's TILE); its rows for each
/// view (er_tile_rows), at most TILE_VIEWS views (a headset's eyes); and uTiles's row in the sphere's rows
const TILE: f32 = 8.0;
const TILE_ROWS: usize = 6;
const TILE_VIEWS: usize = 2;
const TILES_ROW: usize = 22;
/// uPlanet's row in the sphere's rows (uPlanetGrid's the next), and the planet's settings without the map's (the
/// add-on's DEFAULTS' planet_handoff and planet_level_bias)
const PLANET_ROW: usize = 24;
const PLANET_HANDOFF: f64 = 2.0;
const PLANET_LEVEL_BIAS: f64 = 0.5;
/// The lower resolution pass's share of the view's pixels in a headset without the map's (the Mandelbrot floor's, at
/// which a Quest 3 holds its 72 fps there); a screen's is 1, every pixel
const HEADSET_RESOLUTION: f64 = 0.5;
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

    /// The layout's shader for a motif
    fn shader(&self, motif: Motif) -> &'static str {
        match (self, motif) {
            (Globe::Cube(_), Motif::Stars) => CUBE_SHADER,
            (Globe::Cube(_), Motif::Sierpinski) => CARPET_SHADER,
            (Globe::Ico(_), Motif::Stars) => ICO_SHADER,
            (Globe::Ico(_), Motif::Sierpinski) => GASKET_SHADER,
        }
    }

    /// The layout's tile pass's shader for a motif
    fn tile_shader(&self, motif: Motif) -> &'static str {
        match (self, motif) {
            (Globe::Cube(_), Motif::Stars) => CUBE_TILES,
            (Globe::Cube(_), Motif::Sierpinski) => CARPET_TILES,
            (Globe::Ico(_), Motif::Stars) => ICO_TILES,
            (Globe::Ico(_), Motif::Sierpinski) => GASKET_TILES,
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

    /// 1 / R in map units (0 once below any float)
    fn kappa(&self) -> f64 {
        match self {
            Globe::Cube(w) => w.kappa(),
            Globe::Ico(w) => w.kappa(),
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

    /// The plan of a motif for a camera at map point camera, over a planet if there's one (Plan::with_planet() of the
    /// stars or the carpet, IcoPlan::with_planet() of the stars or the gasket: without a planet, Plan::new() and
    /// Plan::<Carpet>::with_motif(), IcoPlan::new() and IcoPlan::<Gasket>::with_motif()) and its level rows
    /// (level_buffer()), or None where the add-on raises
    fn plan(
        &mut self,
        motif: Motif,
        camera: V3,
        pixel_angle: f64,
        clip_end: f64,
        planet: Option<&Handoff>,
    ) -> Option<(Planned, Vec<[f32; 4]>)> {
        match (self, motif) {
            (Globe::Cube(w), Motif::Stars) => {
                let plan = Plan::<CubeStars>::with_planet(w, camera, pixel_angle, clip_end, planet)?;
                let rows = level_buffer(&plan)?;
                Some((Planned::Cube(plan), rows))
            }
            (Globe::Cube(w), Motif::Sierpinski) => {
                let plan = Plan::<Carpet>::with_planet(w, camera, pixel_angle, clip_end, planet)?;
                let rows = level_buffer(&plan)?;
                Some((Planned::Carpet(plan), rows))
            }
            (Globe::Ico(w), Motif::Stars) => {
                let plan = IcoPlan::<IcoStars>::with_planet(w, camera, pixel_angle, clip_end, planet)?;
                let rows = ico::level_buffer(&plan)?;
                Some((Planned::Ico(plan), rows))
            }
            (Globe::Ico(w), Motif::Sierpinski) => {
                let plan = IcoPlan::<Gasket>::with_planet(w, camera, pixel_angle, clip_end, planet)?;
                let rows = ico::level_buffer(&plan)?;
                Some((Planned::Gasket(plan), rows))
            }
        }
    }
}

/// A frame's plan of either layout and either motif (sphere_plan::Plan, sphere_ico::IcoPlan, of the stars or of the
/// layout's Sierpinski motif)
enum Planned {
    Cube(Plan),
    Carpet(Plan<Carpet>),
    Ico(IcoPlan),
    Gasket(IcoPlan<Gasket>),
}

impl Planned {
    /// The shader's sphere rows for a frame (sphere_rows())
    fn rows(&self, frame: &Frame) -> Vec<[f32; 4]> {
        match self {
            Planned::Cube(plan) => sphere_rows(plan, frame),
            Planned::Carpet(plan) => sphere_rows(plan, frame),
            Planned::Ico(plan) => ico::sphere_rows(plan, frame),
            Planned::Gasket(plan) => ico::sphere_rows(plan, frame),
        }
    }

    /// The anchor's fold G by rows (the cube's a signed permutation, the icosahedron's in floats)
    fn fold(&self) -> [[f32; 3]; 3] {
        match self {
            Planned::Cube(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
            Planned::Carpet(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
            Planned::Ico(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
            Planned::Gasket(plan) => plan.fold.map(|row| row.map(|x| x as f32)),
        }
    }

    /// Whether the planet is under the levels drawn (none of the motif's covers the view), and the first level walked
    /// (the motif's first, or the planet's handoff)
    fn planet(&self) -> (bool, i64) {
        match self {
            Planned::Cube(plan) => (plan.on_planet, plan.first),
            Planned::Carpet(plan) => (plan.on_planet, plan.first),
            Planned::Ico(plan) => (plan.on_planet, plan.first),
            Planned::Gasket(plan) => (plan.on_planet, plan.first),
        }
    }

    /// The levels drawn, the finest level and the Newton steps of the anchor's and the corner's inverses
    fn summary(&self) -> (usize, i64, (usize, usize)) {
        match self {
            Planned::Cube(plan) => (plan.levels.len(), plan.finest, plan.newton),
            Planned::Carpet(plan) => (plan.levels.len(), plan.finest, plan.newton),
            Planned::Ico(plan) => (plan.levels.len(), plan.finest, plan.newton),
            Planned::Gasket(plan) => (plan.levels.len(), plan.finest, plan.newton),
        }
    }
}

/// A frame's plan and its level rows (the shader's whole array, zero-padded), and what it was made for: the world (its
/// text), the camera's height and place in steps of PLAN_MOVE, the pixel's angle and the clip end in eighths of an
/// octave, and whether over the planet
struct Drawn {
    key: (String, i64, [i64; 3], i64, i64, bool),
    plan: Planned,
    levels: PackedVector4Array,
}

/// The headset, while the view is a headset's
fn headset() -> Option<Gd<XrInterface>> {
    XrServer::singleton().find_interface("OpenXR").filter(|xr| xr.is_initialized())
}

/// How many times a second the headset's display refreshes (72 where it doesn't say)
fn headset_refresh() -> f64 {
    let rate = XrServer::singleton()
        .find_interface("OpenXR")
        .and_then(|xr| xr.try_cast::<godot::classes::OpenXrInterface>().ok())
        .map_or(0.0, |openxr| openxr.get_display_refresh_rate() as f64);
    if rate > 1.0 { rate } else { 72.0 }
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

/// The planet's tiles the view needs (the add-on's Floor.planet_tiles()): the engine's view_tiles() for each of the
/// view's eyes (the tile pass's views: the screen's camera, a headset's eyes), coarse levels first, each tile once.
/// Kept while the world, the pixel's size and the bias are the same, the camera within VIEW_MOVE of its height h of
/// where they were found and each eye's rays within VIEW_TURN of theirs (about that many radians).
#[allow(clippy::too_many_arguments)]
fn planet_tiles(
    planet: &mut Planet,
    world: &Globe,
    eyes: &[TileView],
    camera: V3,
    h: f64,
    pixel_size: [f64; 2],
    bias: f64,
) -> Vec<Key> {
    let text = world.text();
    let rays: Vec<[[f64; 3]; 3]> = eyes.iter().map(|eye| eye.rays).collect();
    if let Some(view) = planet.view.as_ref() {
        let largest = rays.iter().flatten().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
        let turned = view.rays.len() == rays.len()
            && view.rays.iter().zip(&rays).all(|(a, b)| {
                a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() < planet::VIEW_TURN * largest)
            });
        let moved = (0..3).all(|i| (view.camera[i] - camera[i]).abs() < planet::VIEW_MOVE * h.max(1e-300));
        if view.text == text && view.pixel_size == pixel_size && view.bias == bias && turned && moved {
            return view.tiles.clone();
        }
    }
    let grid = planet.pyramid.grid;
    let (normal, kappa, rho, n) = (world.normal(), world.kappa(), world.rho(), world.n());
    let mut tiles: Vec<Key> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for eye in eyes {
        let from = [0, 1, 2].map(|i| camera[i] + eye.eye[i]);
        for key in view_tiles(&grid, from, normal, kappa, rho, n, &eye.rays, pixel_size, bias, GRID) {
            if seen.insert(key) {
                tiles.push(key);
            }
        }
    }
    // (every eye's coarse levels first: the sort keeps each level's order)
    tiles.sort_by_key(|key| key.0);
    planet.view = Some(planet::View { text, camera, rays, pixel_size, bias, tiles: tiles.clone() });
    tiles
}

/// A planet's folder as a map names it ("planet"): "~/" the home folder's, res:// and user:// the project's and the
/// user's data, an absolute path as it is, anything else from the map file's folder. Where that isn't there (a headset
/// has no home folder to share with the map's maker), the folder of its name among the user's data's planets
/// (user://planets/<name>: tools/quest_planet.sh puts a pyramid there), so one map file flies on both.
fn planet_folder(named: &str, map_path: &str) -> std::path::PathBuf {
    use godot::classes::ProjectSettings;
    let globalize = |path: &str| ProjectSettings::singleton().globalize_path(path).to_string();
    let path = std::path::PathBuf::from(named);
    let folder = if let Some(rest) = named.strip_prefix("~/") {
        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
    } else if named.starts_with("res://") || named.starts_with("user://") {
        std::path::PathBuf::from(globalize(named))
    } else if path.is_absolute() {
        path.clone()
    } else {
        let map = std::path::PathBuf::from(globalize(map_path));
        map.parent().map_or(path.clone(), |folder| folder.join(&path))
    };
    if !folder.is_dir()
        && let Some(name) = path.file_name().and_then(|name| name.to_str())
    {
        let kept = std::path::PathBuf::from(globalize(&format!("user://planets/{name}")));
        if kept.is_dir() {
            return kept;
        }
    }
    folder
}

/// A pass drawn before the view into a SubViewport of its own, whose picture the main pass reads, and the material it's
/// drawn with: the tile pass (sphere_tile_pass.gdshaderinc: 2D only, its picture half floats (HDR 2D), a canvas item
/// over all of it with the layout's tile shader; the main pass's tileMask) and the lower resolution pass (its own
/// world, the floor's shader on a quad of its own; the main pass's er_low)
struct PassViewport {
    viewport: Gd<SubViewport>,
    material: Gd<ShaderMaterial>,
    /// The picture's size when the last frame was drawn with the pass on (None: off then). The main pass reads the
    /// picture only when it's the same size this frame: a picture just made or resized is drawn this frame, but where
    /// Godot defers that, the main pass would read last frame's, or none.
    drawn: Option<Vector2i>,
}

impl PassViewport {
    /// The pass drawn this frame at size: whether the main pass can read its picture (drawn at that size last frame
    /// too)
    fn run(&mut self, size: Vector2i) -> bool {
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

/// The lower resolution pass's picture for a frame: its pixels, and the tangent of the half angle it spans upward
/// (its shape gives the one across)
struct LowView {
    size: Vector2i,
    up: f64,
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

/// The sphere's 3D frames, of either layout (frames.rs's sphere lattice): their settings, the level objects and giant
/// levels (under root, a node of the map's axes), what the frame's thread keeps of the worlds, the drone's motion over
/// the sphere (which the builds are scheduled by), the map's builds' tunables, and the world (its text) and camera (map
/// units) the last tick placed them about
struct SphereFrames {
    map: Arc<FramesMap>,
    frames: Frames,
    kept: SphereKept,
    motion: Motion,
    tunables: Tunables,
    root: Gd<Node3D>,
    placed: Option<(String, V3)>,
}

/// A quad over the whole view drawn with material (the floor's shader puts its corners on the view's), never culled
fn view_quad(mesh: &Gd<Mesh>, material: &Gd<ShaderMaterial>) -> Gd<MeshInstance3D> {
    let mut quad = MeshInstance3D::new_alloc();
    quad.set_mesh(mesh);
    quad.set_material_override(material);
    quad.set_custom_aabb(Aabb::new(Vector3::splat(-1.0e9), Vector3::splat(2.0e9)));
    quad.set_extra_cull_margin(16384.0);
    quad.set_cast_shadows_setting(ShadowCastingSetting::OFF);
    quad
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErSphere {
    /// The map's file (its .sphere.json)
    #[export]
    map_path: GString,
    name: String,
    world: Option<Globe>,
    /// The world's text (Globe::text()), kept as the world changes (its loops, its recenters, a follower's pilot's):
    /// flight_state()'s world, and what follow() tells the pilot's world from
    text: String,
    /// Whether the map follows a pilot's flight (follow(): the spectator view): its worlds and the drone's pose are the
    /// pilot's, nothing flies the drone here, and the world neither loops nor recenters on its own
    following: bool,
    /// The motif drawn (the map's "motif")
    motif: Motif,
    /// The scene's sky (None: the host's own) and the sun's direction (map axes, unit) the globe is shaded by
    sky: Option<Sky>,
    sun: V3,
    quad: Option<Gd<MeshInstance3D>>,
    material: Option<Gd<ShaderMaterial>>,
    drawn: Option<Drawn>,
    /// The tile pass, and whether it's on (the map's "tile_pass", the run's --tile-pass=0 or 1, a test's
    /// set_tile_pass())
    tiles: Option<PassViewport>,
    tile_pass: bool,
    /// The world text a plan last couldn't be made for (said once)
    failed: Option<String>,
    /// The share of the view's pixels, across and down, the floor is worked out at and scaled up from (the map's
    /// "resolution"; None: 1 on a screen, HEADSET_RESOLUTION in a headset), and whether it's lowered while frames miss
    /// the display's refresh (the map's "auto_resolution"; None: in a headset, not on a screen)
    resolution: Option<f64>,
    auto_resolution: Option<bool>,
    auto: AutoResolution,
    /// The share the last frame was drawn at
    drawn_resolution: f64,
    /// The lower resolution pass (its viewport, a world of its own with the floor's shader on a quad, and the camera
    /// there kept where the view's is) and whether the main pass reads its picture this frame
    low: Option<PassViewport>,
    low_camera: Option<Gd<Camera3D>>,
    low_read: bool,
    /// A test's: the pass taken through a lens of these tangents (across, up) from a camera this far off the view's
    /// (camera heights over the sphere, the camera's axes), as a headset's pass is off its eyes
    low_lens: Option<(f64, f64, Vector3)>,
    /// A test's: the drone held where it is, so the same view is drawn every frame
    frozen: bool,
    /// The 3D frames (None: a map without them), and the host's Detail (a share of 1: each level of them built out to
    /// that share of its cells)
    frames: Option<SphereFrames>,
    detail: f64,
    /// The host's Pieces Most (thousands of pieces at Detail 100%, 0 none): the frames' budget; and the pixels a coarser
    /// solid of theirs may be off by (Plainer Far Arches, a test's --frames-lod; 0: in full)
    pieces_most: f64,
    frames_lod: f64,
    /// The planet under the motif (None: a map without one, or one that couldn't be read), whether it's shown (a test's
    /// set_planet()), its handoff and level bias (the map's "planet_handoff" and "planet_level_bias"), and the frame's
    /// plan's say: whether it's under the levels drawn, and the first level walked
    planet: Option<Planet>,
    planet_shown: bool,
    planet_handoff: f64,
    planet_bias: f64,
    planet_under: (bool, i64),
    /// The view the planet was last drawn for: the world's text, the camera (map units) and the first eye's rays (map
    /// axes, by columns)
    planet_drawn: Option<(String, V3, [[f64; 3]; 3])>,
    /// Whether the sphere is selected, and the configs a click and letting go of it apply
    selected: Selection,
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

/// What the drone flies over, for the core's features: the sphere, and whether it's selected
struct Around<'a> {
    world: &'a Globe,
    /// How near the sphere the drone may come (map units)
    keep: f64,
    selected: bool,
}

impl Surroundings for Around<'_> {
    /// The sphere from p, while it's selected (let go, nothing): its point straight below, which auto scale measures
    /// to (surface_only), and its center, which zoom and orbit scale and turn about, as the add-on's surface_vector()
    /// and center_vector() (the point below past float32's range)
    fn measure(&mut self, p: V3) -> Option<Target> {
        if !self.selected {
            return None;
        }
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

    /// The drone no lower than keep over the sphere while it's selected (let go, the drone flies through it, as
    /// through a surface map's floor): kept off a point straight under it, as far under the sphere as twice its
    /// height and keep, by that much and keep (the sphere flat there, at the drone's size)
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        if !self.selected {
            return None;
        }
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
            text: String::new(),
            following: false,
            motif: Motif::Stars,
            sky: None,
            sun: DEFAULT_SUN,
            quad: None,
            material: None,
            drawn: None,
            tiles: None,
            tile_pass: true,
            failed: None,
            resolution: None,
            auto_resolution: None,
            auto: AutoResolution::new(),
            drawn_resolution: 1.0,
            low: None,
            low_camera: None,
            low_read: false,
            low_lens: None,
            frozen: false,
            frames: None,
            detail: 1.0,
            pieces_most: 0.0,
            frames_lod: 0.0,
            planet: None,
            planet_shown: true,
            planet_handoff: PLANET_HANDOFF,
            planet_bias: PLANET_LEVEL_BIAS,
            planet_under: (false, 0),
            planet_drawn: None,
            selected: Selection::new(&Value::Null),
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
        self.tick_frames();
        // The frames' node placed here, in the frame's processing, not at frame_pre_draw: a node moved there reaches
        // the renderer a frame late, so the frames stood a frame's flight behind the floor (the shader's, told at
        // once), and a frame in the world before at every loop and recenter
        self.follow_frames();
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
        let motif = Motif::of_map(data.get("motif").and_then(|x| x.as_str()));
        self.sky = data.get("sky").and_then(crate::map::sky);
        let sun = self.sky.as_ref().and_then(|s| s.sun.as_ref()).map_or(DEFAULT_SUN, |s| s.direction);
        let length = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
        self.sun = if length > 0.0 { sun.map(|x| x / length) } else { [0.0, 0.0, 1.0] };
        // The lower resolution pass's share and auto resolution: the map's, else the device's (draw())
        self.resolution = data.get("resolution").and_then(|x| x.as_f64()).filter(|x| *x > 0.0);
        self.auto_resolution = data.get("auto_resolution").and_then(|x| x.as_bool());
        // The tile pass: the map's say, then a test's --tile-pass=0 (or 1)
        self.tile_pass = data.get("tile_pass").and_then(|x| x.as_bool()).unwrap_or(true);
        for argument in crate::user_args() {
            if let Some(on) = argument.strip_prefix("--tile-pass=") {
                self.tile_pass = on != "0";
            }
            // A test's --resolution=<share>: held at that share (not adjusted)
            if let Some(share) = argument.strip_prefix("--resolution=").and_then(|x| x.parse::<f64>().ok()) {
                (self.resolution, self.auto_resolution) = (Some(share), Some(false));
            }
        }
        // (selected, as its flight was exported)
        self.selected = Selection::new(&data);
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
        let shader_path = world.shader(motif);
        let shader = ResourceLoader::singleton()
            .load(shader_path)
            .and_then(|resource| resource.try_cast::<Shader>().ok())
            .ok_or_else(|| format!("no shader at {shader_path}"))?;
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        // The quad over the whole view (the shader puts its corners on the view's)
        let mut mesh = QuadMesh::new_gd();
        mesh.set_size(Vector2::new(2.0, 2.0));
        let mut quad = view_quad(&mesh.clone().upcast(), &material);
        quad.set_visible(false);
        quad.set_name("sphere");
        self.base_mut().add_child(&quad);
        // The lower resolution pass: the floor alone in a world of its own, on a clear background (where its rays miss
        // the sphere, its alpha 0), linear light (HDR 2D, the environment's linear tone map), seen by a camera kept
        // where the view's is (draw()), drawn only while the pass is on
        let mut low_material = ShaderMaterial::new_gd();
        low_material.set_shader(&shader);
        low_material.set_shader_parameter("er_low_mode", &2.to_variant());
        let mut low = SubViewport::new_alloc();
        low.set_name("low");
        low.set_use_own_world_3d(true);
        low.set_use_hdr_2d(true);
        low.set_transparent_background(true);
        low.set_size(Vector2i::new(1, 1));
        low.set_update_mode(UpdateMode::DISABLED);
        let mut eye = Camera3D::new_alloc();
        eye.set_environment(&Environment::new_gd());
        low.add_child(&eye);
        low.add_child(&view_quad(&mesh.upcast(), &low_material));
        self.base_mut().add_child(&low);
        eye.set_current(true);
        if let Some(picture) = low.get_texture() {
            material.set_shader_parameter("er_low", &picture.to_variant());
        }
        self.low = Some(PassViewport { viewport: low, material: low_material, drawn: None });
        self.low_camera = Some(eye);
        // The tile pass: a canvas item far bigger than its picture can be, so it covers all of it at any size from
        // the frame the picture is resized on (a Control's own resize would only be drawn a frame later)
        let tile_path = world.tile_shader(motif);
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
        self.tiles = Some(PassViewport { viewport, material: tile_material, drawn: None });
        // The planet, if the map names one (a map whose planet can't be read is flown without it, as the add-on's)
        self.planet_handoff = data
            .get("planet_handoff")
            .and_then(Value::as_f64)
            .filter(|x| *x > 0.0 && x.is_finite())
            .unwrap_or(PLANET_HANDOFF);
        self.planet_bias = data
            .get("planet_level_bias")
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite())
            .unwrap_or(PLANET_LEVEL_BIAS);
        if let Some(named) = data.get("planet").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            let folder = planet_folder(named, &path);
            let began = Instant::now();
            match Planet::open(&folder) {
                Ok(planet) => {
                    // (the main pass's and the lower resolution pass's: the tile pass paints nothing)
                    let low = self.low.as_ref().map(|low| low.material.clone());
                    for mut pass in std::iter::once(material.clone()).chain(low) {
                        pass.set_shader_parameter("planetAtlas", &planet.atlas.to_variant());
                        pass.set_shader_parameter("planetPages", &planet.pages.to_variant());
                    }
                    godot_print!(
                        "ErSphere: the planet {} ({}: {} levels of {}-texel tiles, level 0 in {:.0} ms)",
                        planet.pyramid.name,
                        folder.display(),
                        planet.pyramid.grid.levels,
                        planet.pyramid.grid.tile,
                        1000.0 * began.elapsed().as_secs_f64()
                    );
                    self.planet = Some(planet);
                }
                Err(error) => godot_warn!("ErSphere: no planet from {} ({error}): the motif alone", folder.display()),
            }
        }
        // The 3D frames, if the map has them
        if let Some(mut frames_map) = frames::load(&data)? {
            // (level 0, the cube's corners alone or the icosahedron's 12, isn't a lattice the chart's domain allows: the
            // coarsest is 1)
            frames_map.first = frames_map.first.max(1);
            // (a giant level's beams bent as the instanced levels' are: map.rs's)
            frames_map.giant.shape.bend = Some(eternal_return_engine::pieces::Bend::Curve);
            let tunables = crate::map::tunables(field(&data, "constants")?)?;
            let mut root = Node3D::new_alloc();
            root.set_name("frames");
            // (the map's axes are Blender's, z up: turned to Godot's, y up)
            root.set_rotation_degrees(Vector3::new(-90.0, 0.0, 0.0));
            self.base_mut().add_child(&root);
            let made = Frames::new(&frames_map, &mut root, "ErSphere");
            self.frames = Some(SphereFrames {
                map: Arc::new(frames_map),
                frames: made,
                kept: SphereKept::default(),
                motion: Motion::default(),
                tunables,
                root,
                placed: None,
            });
        }
        // The view's uniforms set once every node has moved the view's camera (a headset's head too), right before
        // the frame is drawn
        let draw = self.base().callable("sync_view");
        RenderingServer::singleton().connect("frame_pre_draw", &draw);
        godot_print!(
            "ErSphere: {} ({}, {}, world {state}, rho {rho}, drone {over:.3} map units over the sphere, tile pass {}, {})",
            self.name,
            world.layout(),
            motif.name(),
            if self.tile_pass { "on" } else { "off" },
            if self.frames.is_some() { "frames" } else { "no frames" }
        );
        self.text = world.text();
        (self.world, self.motif, self.quad, self.material) = (Some(world), motif, Some(quad), Some(material));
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
    /// drone moved and scaled with the world, so the view is the same. A follower's world is its pilot's alone: it
    /// neither loops nor recenters on its own.
    fn keep_world(&mut self) {
        if self.following {
            return;
        }
        let power = self.loop_power();
        let high = LOW * ldexp(1.0, 2 * power as i64);
        for _ in 0..MOST_LOOPS {
            let Some(world) = self.world.as_ref() else { return };
            let units = world.height(self.drone.pose.position) / world.rho();
            let looped = if units > 0.0 && units < LOW {
                self.dive_loop(power)
            } else {
                units > high && self.climb_loop(power)
            };
            if !looped {
                break;
            }
        }
        let Some(world) = self.world.as_ref() else { return };
        let h = world.height(self.drone.pose.position);
        self.recenter(RECENTER_UNITS.max(h.abs() / world.rho() * RECENTER_HEIGHTS));
    }

    /// A dive loop by 2^power about the map's origin, the anchor's point: everything in map units that many times
    /// bigger, the drone with it. Whether the world could.
    fn dive_loop(&mut self, power: usize) -> bool {
        let Some(world) = self.world.as_mut() else { return false };
        let n = world.n();
        world.dive(power);
        if world.n() == n {
            return false;
        }
        self.text = world.text();
        self.drone.rescale(ldexp(1.0, power as i64), [0.0; 3]);
        self.dives += 1;
        true
    }

    /// A climb loop, as far as the globe: the anchor onto the coarser lattice under the drone first (the map's origin
    /// moves by offset, at the old scale), then everything in map units 2^k times smaller, the drone with it. Whether
    /// the world could.
    fn climb_loop(&mut self, power: usize) -> bool {
        let Some(world) = self.world.as_mut() else { return false };
        if world.n() <= 0 || !world.can_climb(power.min(world.n() as usize)) {
            return false;
        }
        let k = power.min(world.n() as usize);
        let Some(offset) = world.climb(k, self.drone.pose.position) else { return false };
        self.text = world.text();
        let s = ldexp(1.0, -(k as i64));
        self.drone.rescale(s, offset.map(|o| -s * o));
        self.climbs += 1;
        true
    }

    /// The anchor onto the lattice point below the drone if it's more than reach units from it, the map's origin and
    /// the drone with it. Whether it moved.
    fn recenter(&mut self, reach: f64) -> bool {
        let Some(world) = self.world.as_mut() else { return false };
        let Some(offset) = world.recenter(self.drone.pose.position, reach) else { return false };
        self.text = world.text();
        self.drone.rescale(1.0, offset.map(|o| -o));
        self.recenters += 1;
        true
    }

    /// The frames ticked about the drone's camera (frames.rs's sphere lattice), once the world is kept: their node at
    /// the camera, which follow_frames() moves by how far the camera goes before the frame is drawn
    fn tick_frames(&mut self) {
        let (Some(world), Some(frames)) = (self.world.as_ref(), self.frames.as_mut()) else { return };
        let camera = self.drone.shown().position;
        let Some(below) = point_below(world, camera) else { return };
        let text = world.text();
        let here = frames::Here {
            on: Lattice::Sphere(frames::Sphere { frames: &frames.map, rho: world.rho(), kept: &frames.kept, below }),
            text: &text,
            levels: world.n(),
            camera,
            forward: self.drone.view(self.live.flight.as_ref().ok()),
            h: world.height(camera).abs().max(1e-300),
            clip_end: self.drone.features.clip_end,
            detail: self.detail,
            reach: false,
            most: self.pieces_most,
            lod: self.frames_lod,
            whole: 1,
        };
        frames.frames.tick(&frames.map, &here, &mut frames.motion, &frames.tunables);
        frames.placed = Some((text, camera));
    }

    /// The frames' node where the camera the last tick placed them about is now (the fly script may move the drone after
    /// the node's tick, and a test may loop the world): from the camera now, in the world now, so the frames stand where
    /// the floor's shader draws the floor this frame
    fn follow_frames(&mut self) {
        let (Some(world), Some(frames)) = (self.world.as_ref(), self.frames.as_mut()) else { return };
        let Some((text, camera)) = frames.placed.as_ref() else { return };
        let now = world.text();
        let moved = if *text == now { Some(([0.0; 3], 1.0)) } else { frames.kept.transform(&now, world.rho(), text) };
        let Some((offset, scale)) = moved else {
            frames.root.set_visible(false);
            return;
        };
        let shown = self.drone.shown().position;
        let at = [0, 1, 2].map(|i| offset[i] + scale * camera[i] - shown[i]);
        frames.root.set_position(godot_axes(at));
        frames.root.set_scale(Vector3::splat(scale as f32));
        frames.root.set_visible(true);
    }

    /// The view drawn: the plan for the camera drawing (the view's middle, between a headset's eyes) and the shader's
    /// uniforms for it, and the tile pass's for its views or the lower resolution pass's for its camera
    fn draw(&mut self) {
        let Some(viewport) = self.base().get_viewport() else { return };
        let Some(camera) = viewport.get_camera_3d() else { return };
        let eye_size = headset_size();
        let Some(lens) = low_pass::lens(&viewport, &camera, eye_size) else { return };
        // The radians a pixel spans in the middle of the view (a headset's eye's, its pixels counted as the Earth's
        // view() counts them)
        let pixel_angle = 1.0 / lens.pixels;
        let size = main_size(&viewport);
        // The share of the view's pixels the floor is drawn at (the map's, else the device's), and the lower resolution
        // pass's picture at it, through the view's lens (or a test's)
        let top = self.resolution.unwrap_or(if eye_size.is_some() { HEADSET_RESOLUTION } else { 1.0 });
        let auto = self.auto_resolution.unwrap_or(eye_size.is_some());
        self.auto.headset(eye_size.map(|_| headset_refresh()));
        let resolution = self.auto.current(top, auto);
        self.auto.drawn(top, auto);
        self.drawn_resolution = resolution;
        let low_view = (resolution < 1.0).then(|| {
            let (across, up) = self.low_lens.map_or((lens.across, lens.up), |(across, up, _)| (across, up));
            let pixels = |tangent: f64| ((2.0 * tangent * lens.pixels * resolution).round() as i32).clamp(1, 8192);
            LowView { size: Vector2i::new(pixels(across), pixels(up)), up }
        });
        // The map's units and axes from the world's: the node is drawn about the drone's camera, at the headset's scale
        let to_map = self.base().get_global_transform().affine_inverse();
        // (world directions to map directions by rows, map_axes() of to_map's: for the tile pass's views, which are
        // left out under the lower resolution pass, and the planet's tiles, which are found for the same eyes)
        let b = basis_rows(&to_map.basis);
        let tile_pass = self.tile_pass && low_view.is_none();
        let planet_on = self.planet_shown && self.planet.is_some();
        let eyes =
            if tile_pass || planet_on { tile_views(&camera, &[b[0], b[2].map(|x| -x), b[1]], size) } else { None };
        let views = eyes.as_ref().filter(|_| tile_pass);
        let tile_rows = views.and_then(|views| tile_rows(views));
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
        let (sun, motif) = (self.sun, self.motif);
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
            planet_on,
        );
        // The plan over the planet hands the motif over at its finest texels
        let handoff = self
            .planet
            .as_ref()
            .filter(|_| planet_on)
            .map(|p| Handoff { finest_texel: p.pyramid.grid.finest_texel(), handoff: self.planet_handoff });
        if self.drawn.as_ref().is_none_or(|drawn| drawn.key != key) {
            let began = Instant::now();
            let made = world.plan(motif, at, pixel_angle, clip_end, handoff.as_ref());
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
            for pass in [self.tiles.as_mut(), self.low.as_mut()].into_iter().flatten() {
                pass.stop();
            }
            return;
        };
        let (width, tall) = (size.x as f64, size.y as f64);
        // The tile pass's tiles for each view (uTiles.zw), if it's on and its views could be worked out, and whether the
        // main pass reads its picture this frame (PassViewport.drawn)
        let (across, up) = ((size.x / TILE).ceil(), (size.y / TILE).ceil());
        let mut tiles = [width, tall, 0.0, 0.0];
        let mut ready = false;
        match (self.tiles.as_mut(), views, tile_rows.as_ref()) {
            (Some(pass), Some(views), Some(_)) => {
                tiles = [width, tall, across as f64, up as f64];
                ready = pass.run(Vector2i::new(views.len() as i32 * across as i32, up as i32));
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
        // The planet: the tiles the view needs loaded as far as this frame's budget goes (none while a coarser level of
        // the motif covers the view), and its rows (uPlanet, uPlanetGrid) in place of the rows without one
        self.planet_under = drawn.plan.planet();
        let planet_rows = match self.planet.as_mut().filter(|_| planet_on) {
            Some(planet) => {
                let under = self.planet_under.0;
                let needed = match (under, eyes.as_deref()) {
                    (true, Some(eyes)) => planet_tiles(planet, world, eyes, at, h, frame.pixel_size, self.planet_bias),
                    _ => Vec::new(),
                };
                planet.update(&needed);
                // (what the tests draw the same view with in the add-on from: the world, the camera, the eye's rays)
                self.planet_drawn =
                    eyes.as_deref().and_then(|eyes| eyes.first()).map(|eye| (world.text(), at, eye.rays));
                let grid = planet.pyramid.grid;
                let rows = planet_rows(&grid, under, world.n(), self.planet_bias, planet::SLOTS);
                Some(rows.map(|r| {
                    Vector4::new(clamp32(r[0]) as f32, clamp32(r[1]) as f32, clamp32(r[2]) as f32, clamp32(r[3]) as f32)
                }))
            }
            None => None,
        };
        let with_planet = |mut rows: Vec<Vector4>| {
            if let Some(planet) = planet_rows {
                rows[PLANET_ROW..PLANET_ROW + 2].copy_from_slice(&planet);
            }
            rows
        };
        let rows: Vec<Vector4> =
            with_planet(drawn.plan.rows(&frame).iter().map(|r| Vector4::new(r[0], r[1], r[2], r[3])).collect());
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
        let main_rows = PackedVector4Array::from(main_rows.as_slice()).to_variant();
        material.set_shader_parameter("er_sphere_rows", &main_rows);
        material.set_shader_parameter("er_level_rows", &drawn.levels.to_variant());
        material.set_shader_parameter("uFold", &fold.to_variant());
        material.set_shader_parameter("uMapFromWorld", &map_from_world.to_variant());
        // The lower resolution pass, if it's on: its camera where the view's is (a test's off it), through its lens,
        // put straight to the rendering server (the node's own transform would only reach it a frame late from here),
        // the same rows as the main pass's (no tile pass), and the main pass told where that camera sees each point and
        // to read the pass's picture once it's drawn at its size
        let mut low_read = false;
        match (self.low.as_mut(), self.low_camera.as_mut(), low_view.as_ref()) {
            (Some(low), Some(eye), Some(view)) => {
                low_read = low.run(view.size);
                // (the viewport's shape gives the lens its width)
                eye.set_keep_aspect_mode(KeepAspect::HEIGHT);
                eye.set_fov((2.0 * view.up.atan()).to_degrees() as f32);
                eye.set_near(camera.get_near());
                eye.set_far(camera.get_far());
                let mut from = camera.get_global_transform();
                if let Some((.., aside)) = self.low_lens {
                    // (camera heights to world units: to_map takes a world unit to its basis's columns' length)
                    from.origin += from.basis * aside * (h / to_map.basis.col_a().length() as f64) as f32;
                }
                RenderingServer::singleton().camera_set_transform(eye.get_camera_rid(), from);
                let turn = Transform3D::new(from.basis, Vector3::ZERO).affine_inverse();
                let low_from_eye = eye.get_camera_projection() * Projection::from(turn);
                material.set_shader_parameter("er_low_from_eye", &low_from_eye.to_variant());
                material.set_shader_parameter("er_low_eye", &from.origin.to_variant());
                // The pass's rows: the main pass's (no tile pass) but for uCamera, the pass's camera's place (a test's
                // aside of the view's: the plan made for the view's is good for so near it)
                let aside = map_axes(to_map.basis * (from.origin - camera.get_global_position()));
                let low_rows = if aside == [0.0; 3] {
                    main_rows.clone()
                } else {
                    let frame = Frame { camera: [0, 1, 2].map(|i| at[i] + aside[i]), ..frame };
                    let rows: Vec<Vector4> = with_planet(
                        drawn.plan.rows(&frame).iter().map(|r| Vector4::new(r[0], r[1], r[2], r[3])).collect(),
                    );
                    PackedVector4Array::from(rows.as_slice()).to_variant()
                };
                let pass = &mut low.material;
                // (the view's pixel over the pass's, both in the middle of the view)
                let fine = pixel_angle * view.size.y as f64 / (2.0 * view.up);
                pass.set_shader_parameter("er_low_fine", &(fine as f32).to_variant());
                pass.set_shader_parameter("er_sphere_rows", &low_rows);
                pass.set_shader_parameter("er_level_rows", &drawn.levels.to_variant());
                pass.set_shader_parameter("uFold", &fold.to_variant());
                pass.set_shader_parameter("uMapFromWorld", &map_from_world.to_variant());
            }
            (Some(low), ..) => low.stop(),
            _ => {}
        }
        if low_read != self.low_read {
            material.set_shader_parameter("er_low_mode", &(low_read as i32).to_variant());
            self.low_read = low_read;
        }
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

    /// A frame of dt: Select Nearest's selection, then the drone flown by the raw axes and the keyboard's overrides
    /// (Drone::frame()) over the sphere
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        if self.world.is_none() {
            return;
        }
        self.selected.nearest(&mut self.live);
        let (Ok(flight), Some(world)) = (self.live.flight.as_ref(), self.world.as_ref()) else { return };
        let keep = self.drone.features.clip_start * CLIP_CORNER;
        let mut around = Around { world, keep, selected: self.selected.on };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }

    /// Into a pilot's world of that text (a follower's), the pilot's drone in it already: the world, its text and its
    /// loops and recenters counted as its own loops and recenters change them (a change of depth by so many of the
    /// loop's powers, at the globe fewer). What's built carries through it as through a loop or a recenter: the floor's
    /// plan is made for each world (Drawn's key), and the frames place what they built in another world themselves,
    /// exactly, by the worlds' texts (SphereKept::transform()). The placing: where the world before is in this one (its
    /// origin, how many times bigger its units are here), for the frames' motion; None without frames, where nothing
    /// needs it, or if it can't be placed.
    fn enter_world(&mut self, new: Globe, text: String) -> Option<(V3, f64)> {
        let placing = self.frames.as_ref().and_then(|frames| frames.kept.transform(&text, new.rho(), &self.text));
        let (was, now, power) = (self.world.as_ref().map_or(0, Globe::n), new.n(), self.loop_power() as i64);
        match now.cmp(&was) {
            std::cmp::Ordering::Greater => self.dives += ((now - was + power - 1) / power) as u64,
            std::cmp::Ordering::Less => self.climbs += ((was - now + power - 1) / power) as u64,
            std::cmp::Ordering::Equal => self.recenters += 1,
        }
        (self.world, self.text) = (Some(new), text);
        placing
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let Some(rho) = self.world.as_ref().map(Globe::rho) else { return Err("no map loaded".into()) };
        let state = crate::drone::read_state(text, "sphere", &self.name)?;
        let world = state.get("world").and_then(|w| w.as_str()).ok_or("no world's text")?;
        // Where the last state had the drone, in the world of this one
        let mut was = self.following.then(|| self.drone.shown().position);
        if world != self.text {
            let new = Globe::from_text(world, rho).ok_or_else(|| format!("a world {world} unread"))?;
            if self.world.as_ref().is_some_and(|w| w.layout() != new.layout()) {
                return Err(format!("a world {world} of another layout"));
            }
            let placing = self.enter_world(new, world.to_string());
            was = was.zip(placing).map(|(p, (offset, scale))| [0, 1, 2].map(|a| offset[a] + scale * p[a]));
        }
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        // A jump (the first state followed, one from a standing start, or states lost or late: the drone more than
        // DRONE_HEIGHT of its meters from where the last state had it): the drone's motion over the sphere forgotten,
        // which the frames build ahead by, as a surface map's follower forgets it (ErSurfaceMap's follow_state():
        // measured across a jump, the motion was a flight of thousands of heights a second, every level was built round
        // a point that far ahead, and those builds stood)
        if let Some(frames) = self.frames.as_mut() {
            let shown = self.drone.shown();
            let apart = |p: V3| (0..3).map(|a| (shown.position[a] - p[a]).powi(2)).sum::<f64>().sqrt();
            if !was.is_some_and(|p| apart(p) <= DRONE_HEIGHT * shown.scale) {
                (frames.motion.last, frames.motion.descent) = (None, 0.0);
            }
        }
        self.following = true;
        self.selected.follow(&mut self.live, &state);
        Ok(())
    }
}

#[godot_api]
impl ErSphere {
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
    /// world the world's text (exact: Globe::from_text() reads it back: N and the anchor, the icosahedron's with its
    /// layout's name), its selection the map's name while the sphere is selected. Besides the pose and the world, what
    /// the frame draws differently by is the clip end (the floor's plan, the frames' reach), which the drone's state
    /// has; the resolution, the tile pass, the planet shown and the frames' Detail are each host's own.
    #[func]
    fn flight_state(&self) -> GString {
        if self.world.is_none() {
            return GString::new();
        }
        let (name, world) = (self.name.as_str(), self.text.as_str().into());
        let selected = self.selected.name(name);
        GString::from(crate::drone::flight_state("sphere", name, &self.drone, world, selected).as_str())
    }

    /// The map made to follow a pilot's flight state (flight_state()'s, the pilot's each frame): "" if it's taken,
    /// else what's wrong with it. In the pilot's world (entered as a loop or recenter enters one, everything built
    /// carried through it: enter_world()), the drone held at the pilot's pose (drone::Drone::follow()), the sphere
    /// selected as the pilot's is (its scaling config applied as a click applies it); from then on nothing flies the
    /// drone here and the world changes only by the pilot's. The floor's plan and the frames' tick carry on as ever
    /// round it, at this host's own resolution and Detail.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// Right before a frame is drawn (the rendering server's frame_pre_draw), once every node has moved the view's
    /// camera: the plan and the shader's uniforms for it (the frames' node is placed in process(): see there)
    #[func]
    fn sync_view(&mut self) {
        let began = Instant::now();
        self.draw();
        self.spent += began.elapsed().as_secs_f64();
    }

    /// The share of the view's pixels the floor is worked out at (1: every pixel, no lower resolution pass), and
    /// whether it adjusts itself to the frame rate under that
    #[func]
    fn set_resolution(&mut self, share: f64, auto: bool) {
        (self.resolution, self.auto_resolution) = (Some(share), Some(auto));
    }

    /// The Mandelbrot floor's: nothing to skip here
    #[func]
    fn set_skip_ahead(&mut self, _on: bool) {}

    /// The host's Detail (a share of 1, main.gd's: the panel's): each level of the frames built out to that share of its
    /// cells (the floor's shader draws every level it sees)
    #[func]
    fn set_detail(&mut self, share: f64) {
        self.detail = if share.is_finite() { share.clamp(0.05, 1.0) } else { 1.0 };
    }

    /// The host's Pieces Most, in thousands: the frames' instanced pieces drawn at most at Detail 100%
    /// (ErSurfaceMap.set_pieces_most()'s). 0: no limit.
    #[func]
    fn set_pieces_most(&mut self, thousands: f64) {
        self.pieces_most = if thousands > 0.0 { 1000.0 * thousands } else { 0.0 };
    }

    /// The host's Plainer Far Arches (ErSurfaceMap.set_far_arches()'s)
    #[func]
    fn set_far_arches(&mut self, on: bool) {
        self.frames_lod = if on { frames::FAR_PIXELS } else { 0.0 };
    }

    /// The frames' level of detail in pixels (a test's --frames-lod: ErSurfaceMap.set_frames_lod()'s)
    #[func]
    fn set_frames_lod(&mut self, pixels: f64) {
        self.frames_lod = pixels.max(0.0);
    }

    /// The 3D frames drawn now, as JSON (tests/sphere_frames_flight.gd): ErSurfaceMap.frames_drawn()'s, each instanced
    /// level with the camera it was built for and the lattice point it's round (its key as the add-on writes keys), and
    /// the level and window builds asked and not back; null for a map without frames
    /// How the frames' beams follow the sphere, by level (tests/frames_bend.gd, the surface maps' frames_bend()): for
    /// each level shown, [level, beams measured, the worst of (the middle's height over the sphere less its ends'
    /// mean) over the beam's length, straight, then bent as drawn], within reach drone heights of the camera; the
    /// sphere's own height, exact
    #[func]
    fn frames_bend(&self, reach: f64) -> PackedFloat64Array {
        let mut out = Vec::new();
        let (Some(frames), Some(world)) = (self.frames.as_ref(), self.world.as_ref()) else {
            return PackedFloat64Array::from(out.as_slice());
        };
        let camera = self.drone.shown().position;
        let within = reach * world.height(camera).abs();
        let mut worst: std::collections::BTreeMap<i64, (usize, f64, f64)> = std::collections::BTreeMap::new();
        for (level, length, [start, straight, bent, end]) in frames.frames.beam_grounds() {
            let off = ((straight[0] - camera[0]).powi(2) + (straight[1] - camera[1]).powi(2) + (straight[2] - camera[2]).powi(2)).sqrt();
            if !(off <= within) || !(length > 0.0) {
                continue;
            }
            let ends = 0.5 * (world.height(start) + world.height(end));
            let e = worst.entry(level).or_insert((0, 0.0, 0.0));
            e.0 += 1;
            e.1 = e.1.max((world.height(straight) - ends).abs() / length);
            e.2 = e.2.max((world.height(bent) - ends).abs() / length);
        }
        for (level, (count, straight, bent)) in worst {
            out.extend([level as f64, count as f64, straight, bent]);
        }
        PackedFloat64Array::from(out.as_slice())
    }

    #[func]
    fn frames_drawn(&self) -> GString {
        let drawn = self.frames.as_ref().map_or(Value::Null, |f| f.frames.drawn());
        GString::from(drawn.to_string().as_str())
    }

    /// The frames' last tick (ms), 0 for a map without frames
    #[func]
    fn frames_tick(&self) -> f64 {
        self.frames.as_ref().map_or(0.0, |f| f.frames.last_ms)
    }

    /// Whose the planet's image is (its pyramid's credit, else its name), while it's shown; empty without one (main.gd
    /// shows it at the bottom left)
    #[func]
    fn attribution(&self) -> GString {
        let Some(planet) = self.planet.as_ref().filter(|_| self.planet_shown) else { return GString::new() };
        let p = &planet.pyramid;
        GString::from(if p.credit.is_empty() { p.name.as_str() } else { p.credit.as_str() })
    }

    /// Whether the view has all it needs: the planet's tiles in view all in (always, without a planet shown); main.gd
    /// takes a map's picture once it has
    #[func]
    fn settled(&self) -> bool {
        self.planet.as_ref().filter(|_| self.planet_shown).is_none_or(|p| p.missing == 0 && p.in_flight() == 0)
    }

    /// The planet shown or not (a test's: the same map's frames with it and without, back to back); without one,
    /// nothing
    #[func]
    fn set_planet(&mut self, on: bool) {
        self.planet_shown = on;
    }

    /// The planet's loading, for the tests (empty without a planet): whether it's shown and under the levels drawn, the
    /// first level the plan walks, the tiles in view, in, still to load and asked of the workers, how many were loaded
    /// and couldn't be read (and the first one's error), and the last frame's update (ms); and the view it was last
    /// drawn for (the world's text, the camera's place in map units and the first eye's rays by columns, nine numbers),
    /// as the add-on would be given it (tools/sphere_planet_reference.py)
    #[func]
    fn planet_state(&self) -> VarDictionary {
        let mut state = VarDictionary::new();
        let Some(planet) = self.planet.as_ref() else { return state };
        if let Some((text, camera, rays)) = self.planet_drawn.as_ref() {
            state.set("text", text.as_str());
            state.set("camera", &PackedFloat64Array::from(camera.as_slice()));
            state.set(
                "rays",
                &PackedFloat64Array::from(rays.iter().flatten().copied().collect::<Vec<f64>>().as_slice()),
            );
        }
        state.set("shown", self.planet_shown);
        state.set("under", self.planet_under.0);
        state.set("first", self.planet_under.1);
        state.set("needed", planet.view.as_ref().filter(|_| self.planet_under.0).map_or(0, |v| v.tiles.len()) as i64);
        state.set("in", planet.slots.count() as i64);
        state.set("missing", planet.missing as i64);
        state.set("in_flight", planet.in_flight() as i64);
        state.set("loads", planet.slots.loads as i64);
        state.set("failures", planet.failures as i64);
        state.set("error", planet.error.clone().unwrap_or_default().as_str());
        state.set("update_ms", planet.update_ms);
        state.set("levels", planet.pyramid.grid.levels);
        state
    }

    /// A test's: the world relabelled where the drone is, the view the same, as a loop or a recenter in flight would
    /// (none of them undone by the next keep: the drone stays in the loops' window, near the anchor): "loop" a dive by
    /// the loop's factor L if the drone is under L units over the sphere (then under L^2), else a climb (then from 1 to
    /// L); "recenter" the anchor onto the lattice point below the drone. Whether the world changed.
    #[func]
    fn relabel(&mut self, kind: GString) -> bool {
        let power = self.loop_power();
        let Some(world) = self.world.as_ref() else { return false };
        let units = world.height(self.drone.pose.position) / world.rho();
        match kind.to_string().as_str() {
            "loop" if units > 0.0 && units < ldexp(LOW, power as i64) => self.dive_loop(power),
            "loop" => self.climb_loop(power),
            "recenter" => self.recenter(0.0),
            _ => false,
        }
    }

    /// A test's: the lower resolution pass taken through a lens of its own (the tangents of its half angles across and
    /// up) from a camera aside of the view's (camera heights over the sphere, along the camera's axes), as a headset's
    /// pass is taken from between its eyes; tangents of 0 for the view's own lens again
    #[func]
    fn set_low_lens(&mut self, across: f64, up: f64, aside: Vector3) {
        self.low_lens = (across > 0.0 && up > 0.0).then_some((across, up, aside));
    }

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
    /// a float64 of the anchor's point. Negative octaves take it straight up, as many times further and bigger.
    #[func]
    fn descend(&mut self, octaves: f64) {
        let Some(below) = self.world.as_ref().and_then(|world| point_below(world, self.drone.pose.position)) else {
            return;
        };
        let s = 2f64.powf(-octaves.clamp(-24.0, 24.0));
        self.drone.rescale(s, below.map(|b| (1.0 - s) * b));
        self.keep_world();
    }

    /// The click pressed (the add-on's click()): the sphere selected if the view points at it (a ray from the camera,
    /// sphere traced by the height over it, meets it within the clip end), its scaling config applied again; at the
    /// sky, nothing selected. A follower's selection is its pilot's (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let (Ok(flight), Some(world)) = (self.live.flight.as_ref(), self.world.as_ref()) else { return };
        if self.following {
            return;
        }
        let (from, way) = (self.drone.shown().position, self.drone.view(Some(flight)));
        let hit = ray_meets(from, way, self.drone.features.clip_end, |p| Some(world.height(p)));
        self.selected.click(&mut self.live, hit);
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, the sphere let go and the scene's default
    /// config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        if !self.following {
            self.selected.release(&mut self.live);
        }
    }

    /// The selected object's name: the map's while the sphere is selected, else ""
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
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the point below, else with the sphere let
    /// go the drone's gravity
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
        let target = self.selected.on.then(|| (center(world).unwrap_or(below), Some(below)));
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

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let frames = self.frames.as_ref().map_or(String::new(), |f| {
            let f = &f.frames;
            let mean = if f.ticks > 0 { f.total_ms / f.ticks as f64 } else { 0.0 };
            let (giants, pieces) = (f.giant_stats(), f.pieces_text());
            format!(
                ", frames {} levels {pieces}, frames tick {mean:.2} ms (most {:.1}), build most {:.1} ms, giant levels {} \
                 ({} windows, most {:.1} ms)",
                f.shown, f.most_ms, f.most_build_ms, giants.0, giants.1, giants.2
            )
        });
        let (n, units) = self.world.as_ref().map_or((-1, f64::NAN), |w| (w.n(), self.height() / w.rho()));
        let levels = self.drawn.as_ref().map_or(String::from("no plan"), |d| {
            let (levels, finest, newton) = d.plan.summary();
            format!("{levels} levels to {finest} (newton {}/{})", newton.0, newton.1)
        });
        let planet = self.planet.as_ref().filter(|_| self.planet_shown).map_or(String::new(), |p| {
            let (under, first) = self.planet_under;
            format!(
                ", planet {} (motif from {first}), {} tiles in, {} to load",
                if under { "under" } else { "covered" },
                p.slots.count(),
                p.missing
            )
        });
        GString::from(
            format!(
                "depth 2^{n} (zoom 1e{:.1}), {} loops ({} dives, {} climbs), {} recenters, {levels}{planet}, {} plans (last {:.2} ms), resolution {:.2}{}{}, tile pass {}, height {units:.3e} units, drone x{:.3e}, tick {ms:.2} ms{frames}",
                self.zoom_log10,
                self.dives as i64 - self.climbs as i64,
                self.dives,
                self.climbs,
                self.recenters,
                self.plans,
                self.plan_ms,
                self.drawn_resolution,
                if self.auto_resolution.unwrap_or(headset().is_some()) { " auto" } else { "" },
                if self.drawn_resolution < 1.0 && !self.low_read { " (its pass not read yet)" } else { "" },
                match (self.tile_pass, self.tiles.as_ref().is_some_and(|pass| pass.drawn.is_some())) {
                    (true, true) => "on",
                    (true, false) if self.drawn_resolution < 1.0 => "on (off under the lower resolution pass)",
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

    /// The motif drawn: "sierpinski" or "stars" (empty without a world)
    #[func]
    fn motif(&self) -> GString {
        GString::from(if self.world.is_some() { self.motif.name() } else { "" })
    }

    /// A test's: the loops so far, dives less climbs
    #[func]
    fn loops(&self) -> i64 {
        self.dives as i64 - self.climbs as i64
    }
}
