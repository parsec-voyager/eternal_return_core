//! A surface map's 3D frames in Godot (the add-on's parts.py on a flat-faced map): posts on a level's lattice points
//! and beams or arches on the edges between them, a level of them for each scale the drone sees, from the finest
//! (cells "fine" times under the drone's height) to those whose cells are exact_from drone heights. Each level is built
//! round the lattice point below the drone out to "build" of its cells (the coarsest kept whole when it's small), on
//! the main thread within the add-on's budget a tick as Blender builds a flat map's, rated by the core's
//! frames::due(), and drawn as instances of its pieces' solids (its posts' and its beams' MultiMeshes, in chunks the
//! view culls) placed by one transform, exact from the anchor at any depth. With no fade (every one of the exported maps) every piece
//! stands, as in Blender.
//!
//! The giant levels (cells past exact_from drone heights) are each the faces of its pieces that reach a window round
//! the camera, worked out exactly and cut to it on a thread of their own (mesh_giants, as parts.settle_exact() asks
//! for them: a level's window built again before the view outgrows it), drawn as one mesh placed by its build's
//! transform; a level handed over to them stays instanced until its window lands (sinking).
//!
//! A substitution rule's map (Penrose, Darb-i Imam: the add-on's parts_substitution.py) the same way, with the
//! engine's calls for a rule: its frames stand on the corners and edges of a level's tiles (sub_pieces::build, round
//! the corner nearest the drone's foot), on every level_step-th level only (Penrose's every other one, phi^2 apart:
//! on every level they were dense), a level's cells its tiles' edge there (sub_pieces::cell_size). Its levels' tiles
//! come from the map's kept levels, which the floor's workers cut and share, so every build is on the level builder's
//! thread (never on the frame's: a level's tiles may wait for a cut), and its giant levels' windows are
//! sub_giants::build on theirs. The pieces come out as a cells map's, and are instanced and placed the same way.
//!
//! Not yet: a fade's sinking, and the view's reach (Blender's needs a map's builds on workers).

use crate::map::Map;
use crate::map::{field, number};
use crate::mesh_data::{MeshBuilder, MeshData};
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::chart::{Chart, V3};
use eternal_return_engine::frames as due;
use eternal_return_engine::layout::Solids;
use eternal_return_engine::levels::{self, Levels};
use eternal_return_engine::mesh::{Mesh, Whole};
use eternal_return_engine::mesh_giants::{self, GiantShape};
use eternal_return_engine::mesh_pieces::{self, Pieces};
use eternal_return_engine::motion::Motion;
use eternal_return_engine::settle;
use eternal_return_engine::smooth::Stop;
use eternal_return_engine::solids::{Measures, Piece};
use eternal_return_engine::{sub_giants, sub_pieces};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{ArrayMesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, Shader, ShaderMaterial};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, mpsc};
use std::time::Instant;

/// A level's instances in GRID x GRID chunks of each kind across the surface (write())
const GRID: usize = 3;

/// The pieces' material: their colors (linear, as the add-on's), lit, both sides (a solid's open caps); the headset's
/// fog in it (the Godot project's fog.gdshaderinc)
const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
#include \"res://fog.gdshaderinc\"
void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = COLOR.rgb * fog.tint;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
    FOG = fog.fog;
}
";

/// A flat polygon's unit normal by Newell's sums (right at any corner of a polygon that isn't convex, where the first
/// three corners' cross product can point the other way)
fn newell(p: &[V3]) -> Vector3 {
    let mut n = [0.0f64; 3];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        Vector3::new((n[0] / length) as f32, (n[1] / length) as f32, (n[2] / length) as f32)
    } else {
        Vector3::UP
    }
}

/// A level color's pieces of a kind as a mesh: each face's corners once (its normal: flat; its piece's color), and
/// its triangles as indices into them (a vertex a corner of a face, not of a triangle: half the vertices)
#[derive(Default)]
pub struct Solid {
    pub corners: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub colors: Vec<Color>,
    pub indices: Vec<i32>,
}

/// The map's frames as exported (tools/export_map.py's frames_of()): the settings, the pieces' solids by level color
/// (phase) and kind, what the lay-out needs of them, and parts.py's constants the tick uses
pub struct FramesMap {
    pub first: i64,
    pub build: f64,
    pub ahead: f64,
    pub margin: f64,
    pub fine: f64,
    pub exact_from: f64,
    pub window: f64,
    pub count: usize,
    pub fade: Option<[f64; 2]>,
    pub phases: usize,
    pub solids: Solids,
    /// How far any piece's corner reaches from where its distance is measured (parts.Shape.reach's most)
    pub reach: f64,
    pub posts: bool,
    pub beams: bool,
    /// Each level color's posts, then its beams (phase * 2 + kind)
    pub refs: Vec<Solid>,
    /// The giant levels' shape, and each piece's colors (a level's phase picks one)
    pub giant: GiantShape,
    pub colors: Vec<Vec<[f32; 4]>>,
    pub budget: f64,
    pub loops_stale: i64,
    pub ink: f64,
    pub lead_most: f64,
    pub cost_first: f64,
    pub rising_late: f64,
    pub global_points: f64,
    pub first_reach: f64,
    /// The giant levels' windows (parts.py's LEVEL_CELLS, CLIMB_LEAD, VIEWS_LEAST, VIEWS_MOST, SHELL_STEP;
    /// schedule.OVERBUILT)
    pub level_cells: f64,
    pub climb_lead: f64,
    pub views_least: f64,
    pub views_most: f64,
    pub shell_step: f64,
    pub overbuilt: f64,
    /// Frames are on every step-th level from the first: a substitution rule's level_step (Penrose's 2), else 1 (set
    /// by the map's loading, which knows the rule)
    pub step: i64,
}

impl FramesMap {
    /// Whether a level has frames (parts.drawn()): every step-th from the first, so the same levels have them wherever
    /// the drone is and however it has looped
    pub fn drawn(&self, level: i64) -> bool {
        (level - self.first).rem_euclid(self.step) == 0
    }

    /// A level's colors (parts.level_phase()): each level with frames takes the next of its pieces' colors, so all of
    /// them still come round in turn
    pub fn phase(&self, level: i64) -> usize {
        level.div_euclid(self.step).rem_euclid(self.phases as i64) as usize
    }
}

/// The map's frames, or None if it has none
pub fn load(data: &Value) -> Result<Option<FramesMap>, String> {
    let Some(frames) = data.get("frames").filter(|v| !v.is_null()) else { return Ok(None) };
    let s = field(frames, "settings")?;
    let c = field(frames, "constants")?;
    let fade = match s.get("fade").and_then(|f| f.as_array()) {
        Some(f) if f.len() >= 2 => Some([f[0].as_f64().unwrap_or(4.0), f[1].as_f64().unwrap_or(8.0)]),
        _ => None,
    };
    let (mut pieces, mut colors): (Vec<Piece>, Vec<Vec<[f32; 4]>>) = (Vec::new(), Vec::new());
    for piece in field(frames, "pieces")?.as_array().ok_or("frames' pieces: not a list")? {
        let axes = piece.get("axes").and_then(|a| a.as_str()).unwrap_or("xy");
        let axis = |ch: Option<char>| "xyz".find(ch.unwrap_or('x')).unwrap_or(0);
        let (a, b) = (axis(axes.chars().next()), axis(axes.chars().nth(1)));
        let polygon: Vec<[f64; 2]> = field(piece, "polygon")?
            .as_array()
            .ok_or("a piece's polygon: not a list")?
            .iter()
            .map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)])
            .collect();
        if polygon.len() < 3 || a == b {
            return Err("a piece's polygon: under three corners, or one axis twice".into());
        }
        colors.push(
            piece
                .get("colors")
                .and_then(|c| c.as_array())
                .map(|list| list.iter().map(|c| [0, 1, 2, 3].map(|i| c[i].as_f64().unwrap_or(1.0) as f32)).collect())
                .filter(|list: &Vec<[f32; 4]>| !list.is_empty())
                .unwrap_or_else(|| vec![[0.8, 0.8, 0.8, 1.0]]),
        );
        pieces.push(Piece {
            kind: usize::from(piece.get("on").and_then(|o| o.as_str()) == Some("edge")),
            a,
            b,
            polygon,
            low: piece.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0),
            high: piece.get("high").and_then(|v| v.as_f64()).unwrap_or(1.0),
            open: piece
                .get("open")
                .and_then(|o| o.as_array())
                .map(|o| o.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default(),
        });
    }
    let phases = colors.iter().map(|c| c.len()).max().unwrap_or(1).max(1);
    let measures = Measures::of(&pieces);
    // Each level color's posts, then its beams: every piece of the kind in its color at that phase
    let mut refs = Vec::new();
    for phase in 0..phases {
        for kind in 0..2 {
            let mut solid = Solid::default();
            for (piece, piece_colors) in pieces.iter().zip(&colors).filter(|(p, _)| p.kind == kind) {
                let c = piece_colors[phase % piece_colors.len()];
                let color = Color::from_rgba(c[0], c[1], c[2], c[3]);
                for (face, triangles) in piece.faces() {
                    let normal = newell(&face);
                    let base = solid.corners.len() as i32;
                    for p in &face {
                        solid.corners.push(Vector3::new(p[0] as f32, p[1] as f32, p[2] as f32));
                        solid.normals.push(normal);
                        solid.colors.push(color);
                    }
                    solid.indices.extend(triangles.iter().flatten().map(|&i| base + i as i32));
                }
            }
            refs.push(solid);
        }
    }
    Ok(Some(FramesMap {
        first: number(s, "first_level")? as i64,
        build: number(s, "build")?,
        ahead: number(s, "ahead")?,
        margin: number(s, "margin")?,
        fine: number(s, "fine")?,
        exact_from: number(s, "exact_from")?,
        window: number(s, "window")?,
        count: number(s, "count")?.max(1.0) as usize,
        fade,
        phases,
        solids: measures.solids(),
        reach: measures.reach[0].max(measures.reach[1]),
        posts: pieces.iter().any(|p| p.kind == 0),
        beams: pieces.iter().any(|p| p.kind == 1),
        giant: GiantShape::of(&pieces),
        colors,
        refs,
        budget: number(c, "build_budget")?,
        loops_stale: number(c, "loops_stale")? as i64,
        ink: number(c, "ink")?,
        lead_most: number(c, "lead_most")?,
        cost_first: number(c, "cost_first")?,
        rising_late: number(c, "rising_late")?,
        global_points: number(c, "global_points")?,
        first_reach: number(c, "first_reach")?,
        level_cells: number(c, "level_cells")?,
        climb_lead: number(c, "climb_lead")?,
        views_least: number(c, "views_least")?,
        views_most: number(c, "views_most")?,
        shell_step: number(c, "shell_step")?,
        overbuilt: number(c, "overbuilt")?,
        step: 1,
    }))
}

/// A level's last build: the pieces (in their own units from the point built round), the world it was built in (and
/// its levels) and where that world's map is in today's (for today's text: offset, scale)
struct Built {
    pieces: Pieces,
    world: Arc<World>,
    levels: i64,
    placed: Option<(String, V3, f64)>,
    /// What it was built from (drawn()): its world's text, and on a substitution map the drone's foot it was built
    /// round (map units of that world) and the corner nearest it (its face and ring offset from the face's root)
    text: String,
    foot: Option<V3>,
    corner: Option<(i64, [i64; 4])>,
}

/// A level object (the add-on's pool of them, "count"): the level it holds, its posts' and beams' instances, its build
struct Slot {
    level: Option<i64>,
    /// The level's node (its transform: where it is about the camera), and under it its posts' then its beams'
    /// instances, a MultiMesh each of the GRID x GRID chunks of the level round the point it was built round
    node: Gd<Node3D>,
    chunks: Vec<Gd<MultiMeshInstance3D>>,
    built: Option<Built>,
    /// The world (text) its last build failed in: not asked again there
    failed: Option<String>,
}

/// The map's frames as drawn: the level objects, the boundary between the giant levels and the instanced ones, and the
/// last tick's numbers (stats())
pub struct Frames {
    slots: Vec<Slot>,
    meshes: Vec<Gd<ArrayMesh>>,
    /// The levels kept whole: their whole lattices, made once (surface.Topology.level_lattice())
    wholes: std::collections::BTreeMap<i64, Whole>,
    boundary: Option<i64>,
    giants: Giants,
    /// A smooth map's instanced levels, and a substitution map's, are built on a thread of their own (made the first
    /// time one's asked)
    builder: Option<LevelBuilder>,
    pub shown: usize,
    pub pieces: usize,
    pub built: usize,
    /// A substitution map's builds that found no corner near the drone (asked again, as the add-on's are)
    pub again: u64,
    /// The ticks' time (ms): all of them, the most a tick took and the most a build took
    pub ticks: u64,
    pub total_ms: f64,
    pub most_ms: f64,
    pub most_build_ms: f64,
    /// The last tick's writes of its instanced levels (ms)
    pub write_ms: f64,
}

impl Frames {
    /// The last tick's writes (ms): its instanced levels' and its giant levels' meshes
    pub fn writes_ms(&self) -> (f64, f64) {
        (self.write_ms, self.giants.write_ms)
    }
}

/// What the tick needs of the map this frame: its mesh and chart, the world now (its text and levels) and the point
/// below the camera, the camera (map units), the drone's height over the surface and the clip end (map units)
pub struct Here<'a> {
    pub map: &'a Arc<Map>,
    pub mesh: &'a Mesh,
    pub world: &'a Arc<World>,
    pub text: &'a str,
    pub levels: i64,
    pub k: i64,
    pub below: &'a Below,
    pub camera: V3,
    pub h: f64,
    pub clip_end: f64,
    /// The host's Detail (a share of 1): each level built out to that share of its cells
    pub detail: f64,
    /// A substitution map's kept levels (the floor's: its workers', the tick's and the frames' builds' alike), and the
    /// tick's clock they're told the time by
    pub kept: &'a Arc<Levels>,
    pub clock: Instant,
}

impl Here<'_> {
    /// The world as the kept levels are asked in
    fn levels_here(&self) -> levels::Here<'_> {
        levels::Here { text: self.text, world: self.world, levels: self.levels }
    }
}

impl Frames {
    /// The giant levels drawn (those with faces), their window builds taken in and the longest one (ms)
    pub fn giant_stats(&self) -> (usize, u64, f64) {
        (self.giants.nodes.len(), self.giants.built, self.giants.most_ms)
    }

    /// What's drawn now (ErSurfaceMap.frames_drawn()): each instanced level shown with its posts and beams, each giant
    /// level drawn with its faces, the boundary between them, and the builds' numbers
    pub fn drawn(&self) -> serde_json::Value {
        let shown: Vec<serde_json::Value> = self
            .slots
            .iter()
            .filter(|s| s.node.is_visible())
            .filter_map(|s| {
                let (level, built) = (s.level?, s.built.as_ref()?);
                let p = &built.pieces;
                let posts = p.kinds.iter().filter(|&&k| k == 0).count();
                let radius = if p.radius.is_finite() { p.radius.into() } else { serde_json::Value::Null };
                // (floats as their 64 bits: the add-on's Python builds the same level again from them)
                let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<u64>>();
                Some(serde_json::json!({
                    "level": level, "posts": posts, "beams": p.kinds.len() - posts, "radius": radius,
                    "world": built.text, "levels": built.levels, "foot": built.foot.map(|f| bits(&f)),
                    "corner": built.corner, "origin": bits(&p.origin), "scale": p.scale.to_bits(),
                }))
            })
            .collect();
        let giants: Vec<serde_json::Value> = self
            .giants
            .nodes
            .iter()
            .filter(|(_, node)| node.is_visible())
            .map(|(&level, _)| {
                let faces = self.giants.exact.get(&level).and_then(|b| b.built[&level].faces.as_ref()).map_or(0, |f| f.1.len());
                serde_json::json!({"level": level, "faces": faces})
            })
            .collect();
        serde_json::json!({
            "shown": shown, "pieces": self.pieces, "giants": giants, "boundary": self.boundary,
            "windows": self.giants.built, "window_most_ms": self.giants.most_ms, "again": self.again,
            "build_most_ms": self.most_build_ms, "tick_most_ms": self.most_ms,
        })
    }

    /// The level objects, made under parent (the map's node: Blender's axes), and the pieces' meshes
    pub fn new(map: &FramesMap, parent: &mut Gd<Node3D>) -> Frames {
        let mut shader = Shader::new_gd();
        shader.set_code(&crate::material_code(SHADER));
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let meshes: Vec<Gd<ArrayMesh>> = map
            .refs
            .iter()
            .map(|solid| {
                crate::array_mesh(
                    solid.corners.clone(),
                    solid.normals.clone(),
                    solid.colors.clone(),
                    solid.indices.clone(),
                )
            })
            .collect();
        let slots = (0..map.count)
            .map(|_| {
                let mut node = Node3D::new_alloc();
                node.set_visible(false);
                parent.add_child(&node);
                let chunks = (0..2 * GRID * GRID)
                    .map(|_| {
                        let mut chunk = MultiMeshInstance3D::new_alloc();
                        let mut multimesh = MultiMesh::new_gd();
                        multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
                        chunk.set_multimesh(&multimesh);
                        chunk.set_material_override(&material);
                        node.add_child(&chunk);
                        chunk
                    })
                    .collect();
                Slot { level: None, node, chunks, built: None, failed: None }
            })
            .collect();
        let mut container = Node3D::new_alloc();
        parent.add_child(&container);
        container.set_name("giant levels");
        let (jobs, asked) = mpsc::channel::<GiantJob>();
        let (finished, done) = mpsc::channel::<GiantDone>();
        std::thread::Builder::new()
            .name("giant levels".into())
            .spawn(move || giant_worker(asked, finished))
            .expect("a thread for the giant levels");
        let giants = Giants {
            jobs,
            done,
            pending: false,
            failures: 0,
            exact: BTreeMap::new(),
            nodes: BTreeMap::new(),
            free: Vec::new(),
            container,
            material: material.clone(),
            places: BTreeMap::new(),
            numbers: 0,
            built: 0,
            most_ms: 0.0,
            landed: BTreeMap::new(),
            write_ms: 0.0,
        };
        Frames {
            slots,
            meshes,
            wholes: Default::default(),
            boundary: None,
            giants,
            builder: None,
            shown: 0,
            pieces: 0,
            built: 0,
            again: 0,
            ticks: 0,
            total_ms: 0.0,
            most_ms: 0.0,
            most_build_ms: 0.0,
            write_ms: 0.0,
        }
    }

    /// A tick (parts.settle() for a flat map, its builds here): the levels the drone's height wants, the boundary
    /// between the giant levels and the instanced ones, the builds due within the budget, and every built level placed
    /// in today's map about the camera
    pub fn tick(&mut self, map: &FramesMap, here: &Here, motion: &mut Motion, tunables: &settle::Tunables) {
        let start = Instant::now();
        self.write_ms = 0.0;
        // The giant levels' window builds finished on their thread, taken in first: a level they hand over to the
        // giant levels is hidden in this same tick (sinking)
        let landed = self.giants.land();
        let (h, k) = (here.h, here.k);
        let chart = here.map.chart();
        let window = map.window * here.clip_end;
        let exact_from = exact_ratio(map, window / h);
        // A substitution map's rule: its frames stand on its levels' tiles
        let rule = here.map.rule_floor.as_ref().map(|floor| floor.rule);
        // Each level's cells where the drone is (surface.cell_sizes()): at the anchor where the face folds flat there.
        // A rule's level's, its tiles' edge on the face below (parts_substitution's cell_sizes()), measured from the
        // level whose tiles are about a map unit at the anchor (its unit_level()), a level the rule's loop factor finer
        // than the next coarser.
        let (b, w) = (here.below, here.world);
        let (unit, from, ratio) = match rule {
            Some(rule) => {
                let edge = here.map.chart.edge_size(w.face);
                let level = ((w.rho * edge).ln() + here.levels as f64 * std::f64::consts::LN_2) / rule.log_loop;
                (here.map.chart.edge_size(b.face), (level.floor() as i64).max(0), rule.loop_factor)
            }
            None => {
                let mut unit = level_cell(here, b.face, &b.base.0, &b.base.1);
                if !(unit > 0.0 && unit.is_finite()) {
                    unit = level_cell(here, w.face, &w.u, &w.v);
                }
                (unit, here.levels, k as f64)
            }
        };
        let size = |level: i64| match rule {
            Some(rule) => sub_pieces::cell_size(rule, w.rho, unit, here.levels, level),
            None => unit * (k as f64).powf((here.levels - level) as f64),
        };
        let wanted = wanted_levels(map, &size, from, ratio, h, 2.0 * exact_from * h);
        let (first, kept_low) = (map.first, exact_from * h);
        // The boundary (parts.settle()): a level is giant once its cells are 2 exact_from drone heights, instanced again
        // under exact_from, handed over from the boundary down once built
        let mut boundary = self.boundary.unwrap_or(i64::MIN);
        if let (Some(&low), Some(&high)) = (wanted.first(), wanted.last()) {
            if self.boundary.is_none() || !(low <= boundary && boundary <= high + 1) {
                boundary = wanted.iter().copied().find(|&l| size(l) < kept_low).unwrap_or(high + 1);
            }
            while boundary <= high && size(boundary) >= 2.0 * kept_low {
                boundary += 1;
            }
        }
        let low = wanted.first().map_or(boundary, |&w| first.max(w));
        let mut rising = Vec::new();
        while !wanted.is_empty()
            && boundary - 1 - rising.len() as i64 >= low
            && size(boundary - 1 - rising.len() as i64) < kept_low
        {
            rising.push(boundary - 1 - rising.len() as i64);
        }
        // A level with no frames has nothing to build before it's handed over
        rising.retain(|&level| map.drawn(level));
        // Diving, a level past the boundary whose pieces the giant levels' window doesn't have yet stays instanced until
        // they're written (sinking), the way a rising level waits for its instances
        let sinking: Vec<i64> = self
            .slots
            .iter()
            .filter_map(|s| {
                s.level
                    .filter(|&l| s.built.is_some() && l >= first && l < boundary && !self.giants.exact.contains_key(&l))
            })
            .collect();
        let mut instanced = rising.clone();
        instanced.extend(&sinking);
        instanced.extend(wanted.iter().copied().filter(|&l| l >= boundary && map.drawn(l)));
        // Level objects let go of the levels no longer instanced; each instanced level its object
        for slot in &mut self.slots {
            let gone = slot.level.is_some_and(|l| !instanced.contains(&l));
            if gone {
                clear(slot);
            }
        }
        for &level in &instanced {
            if self.slots.iter().any(|s| s.level == Some(level)) {
                continue;
            }
            if let Some(slot) = self.slots.iter_mut().find(|s| s.level.is_none()) {
                slot.level = Some(level);
            }
        }
        // The level builder's builds finished since the last tick, taken in (a smooth map's, a substitution map's):
        // placed in today's map just below, as any build made in an earlier world
        if let Some(mut builder) = self.builder.take() {
            while let Ok(done) = builder.done.try_recv() {
                builder.asked.remove(&done.level);
                self.most_build_ms = self.most_build_ms.max(1000.0 * done.ran);
                let Some(slot) = self.slots.iter_mut().find(|s| s.level == Some(done.level)) else { continue };
                match done.built {
                    // (a substitution map's level with no corner near the drone: built again, as the add-on's is)
                    Err(error) if error.starts_with(sub_pieces::NO_CORNERS) => self.again += 1,
                    Ok((pieces, corner, buffers)) => {
                        let (kind, units) =
                            if done.radius.is_infinite() { ("parts whole", 1.0) } else { ("parts", done.radius * done.radius) };
                        motion.costs.took(kind, Some(done.ran), units);
                        let writing = Instant::now();
                        write(slot, &self.meshes, &buffers, map.phase(done.level) * 2);
                        self.write_ms += 1000.0 * writing.elapsed().as_secs_f64();
                        slot.built = Some(Built {
                            pieces,
                            world: done.world,
                            levels: done.levels,
                            placed: None,
                            text: done.text,
                            foot: done.foot,
                            corner,
                        });
                        slot.failed = None;
                        self.built += 1;
                    }
                    Err(error) => {
                        godot_warn!("ErSurfaceMap: frames level {} failed: {error}", done.level);
                        slot.failed = Some(done.text);
                    }
                }
            }
            self.builder = Some(builder);
        }
        // What each level's last build is, placed in today's map
        for slot in &mut self.slots {
            if let Some(built) = slot.built.as_mut()
                && built.placed.as_ref().is_none_or(|(text, ..)| text != here.text)
            {
                match here.map.asked(|| here.world.place_of(&chart, &built.world, k, here.levels, built.levels)) {
                    Ok((offset, scale)) => built.placed = Some((here.text.to_string(), offset, scale)),
                    Err(_) => {
                        slot.built = None;
                    }
                }
            }
        }
        let velocity = motion
            .last
            .as_ref()
            .filter(|last| last.world == here.text)
            .map_or([0.0; 3], |last| last.relative.map(|v| v * h));
        let speed = (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt();
        let ground = here.below.foot.map(|x| x * here.world.rho);
        let tick = due::Tick {
            h,
            q: here.camera,
            soon: ground,
            velocity,
            speed,
            facing: 0.0,
            descent: motion.descent,
            n: here.levels,
            margin: map.margin,
            build: map.build * here.detail,
            ahead: map.ahead * here.detail,
            first,
            in_view: false,
            wait: 0.0,
            cost_cells: motion.costs.guess("parts", 1.0, map.cost_first),
            cost_whole: motion.costs.guess("parts whole", 1.0, map.cost_first),
        };
        let due_tunables = due::Tunables {
            ink: map.ink,
            refresh: tunables.refresh,
            view_reach: tunables.view_reach,
            urgency_time: tunables.urgency_time,
            lead_most: map.lead_most,
            loops_stale: map.loops_stale,
        };
        let levels: Vec<due::Level> = instanced
            .iter()
            .filter(|level| !sinking.contains(level))
            .filter_map(|&level| {
                let slot = self.slots.iter().find(|s| s.level == Some(level))?;
                let built = slot.built.as_ref().and_then(|b| {
                    let (_, offset, scale) = b.placed.as_ref()?;
                    let p = &b.pieces;
                    let center = [0, 1, 2].map(|i| p.origin[i] + p.scale * p.center.0[i]);
                    Some(due::Built {
                        level: p.level,
                        n: b.levels,
                        radius: p.radius,
                        center,
                        up: p.center.1,
                        cell: p.scale * p.center.2,
                        offset: *offset,
                        scale: *scale,
                    })
                });
                // (the first level's reach: the cells the view needs of it)
                let cells = window / size(level) + map.margin;
                let first_radius = match rule {
                    _ if level != first => 0.0,
                    Some(rule) => sub_pieces::first_radius(
                        rule,
                        here.levels,
                        here.mesh.len(),
                        level,
                        map.build,
                        cells,
                        map.first_reach,
                    ),
                    None => self.first_radius(map, here, level, cells),
                };
                Some(due::Level { level, size: size(level), early: None, first_radius, built })
            })
            .collect();
        self.built = 0;
        for asked in due::due(&tick, &due_tunables, &levels) {
            if start.elapsed().as_secs_f64() > map.budget {
                break;
            }
            let Some(slot) = self.slots.iter_mut().find(|s| s.level == Some(asked.level)) else { continue };
            if slot.failed.as_deref() == Some(here.text) {
                continue;
            }
            // A substitution map's level is built round the drone's foot (its cells the tiles' edge at the anchor's
            // face, which the tiles' window is measured by), a cells map's round its lattice point below
            let round = match rule {
                Some(rule) => Round::Foot {
                    foot: here.below.foot.map(|x| x * w.rho),
                    cell: sub_pieces::cell_size(rule, w.rho, here.map.chart.edge_size(w.face), here.levels, asked.level),
                    kept: here.kept.clone(),
                    clock: here.clock,
                },
                None => {
                    let Some(point) = mesh_pieces::lattice_point(here.mesh, here.below, here.levels, k, asked.level)
                    else {
                        continue;
                    };
                    Round::Point(point)
                }
            };
            if here.map.smooth.is_some() || rule.is_some() {
                // On a smooth map or a substitution map, asked of the level builder's thread (one ask a level at a time)
                let builder = self.builder.get_or_insert_with(LevelBuilder::new);
                if builder.asked.insert(asked.level) {
                    // (a substitution map's need of the level's tiles told the kept levels before the build is queued,
                    // as the add-on's pieces_job() does: a cut of the level is as wide as the builds lately asking want)
                    if let Round::Foot { foot, cell, kept, clock } = &round {
                        let now = clock.elapsed().as_secs_f64();
                        sub_pieces::want(kept, &here.levels_here(), asked.level, *foot, asked.radius, *cell, now);
                    }
                    let job = LevelJob {
                        map: here.map.clone(),
                        world: here.world.clone(),
                        levels: here.levels,
                        text: here.text.to_string(),
                        level: asked.level,
                        radius: asked.radius,
                        round,
                    };
                    if builder.jobs.send(job).is_err() {
                        builder.asked.remove(&asked.level);
                    }
                }
                continue;
            }
            let Round::Point(center) = round else { continue };
            let began = Instant::now();
            if mesh_pieces::is_whole(here.mesh, &center.3, map.global_points) && !self.wholes.contains_key(&asked.level)
            {
                match here.map.asked(|| here.mesh.whole(&chart, &center.3)) {
                    Ok(whole) => {
                        self.wholes.insert(asked.level, whole);
                    }
                    Err(error) => godot_warn!("ErSurfaceMap: frames level {}'s whole lattice: {error:?}", asked.level),
                }
            }
            let built = here.map.asked(|| {
                mesh_pieces::build(
                    here.mesh,
                    &chart,
                    here.world,
                    here.levels,
                    k,
                    asked.level,
                    &center,
                    asked.radius,
                    &map.solids,
                    map.posts,
                    map.beams,
                    self.wholes.get(&asked.level),
                )
            });
            let ran = began.elapsed().as_secs_f64();
            self.most_build_ms = self.most_build_ms.max(1000.0 * ran);
            match built {
                Ok(pieces) => {
                    let (kind, units) = if asked.radius.is_infinite() {
                        ("parts whole", 1.0)
                    } else {
                        ("parts", asked.radius * asked.radius)
                    };
                    motion.costs.took(kind, Some(ran), units);
                    let writing = Instant::now();
                    write(slot, &self.meshes, &instances(&pieces), map.phase(asked.level) * 2);
                    self.write_ms += 1000.0 * writing.elapsed().as_secs_f64();
                    slot.built = Some(Built {
                        pieces,
                        world: here.world.clone(),
                        levels: here.levels,
                        placed: Some((here.text.to_string(), [0.0; 3], 1.0)),
                        text: here.text.to_string(),
                        foot: None,
                        corner: None,
                    });
                    slot.failed = None;
                    self.built += 1;
                }
                Err(error) => {
                    godot_warn!("ErSurfaceMap: frames level {} failed: {error:?}", asked.level);
                    slot.failed = Some(here.text.to_string());
                }
            }
        }
        // Handed over from the boundary down: each rising level once it's built (or RISING_LATE behind)
        let built_level =
            |slots: &[Slot], level: i64| slots.iter().any(|s| s.level == Some(level) && s.built.is_some());
        while !wanted.is_empty()
            && boundary > low
            && size(boundary - 1) < kept_low
            && (!rising.contains(&(boundary - 1))
                || size(boundary - 1) * map.rising_late < kept_low
                || built_level(&self.slots, boundary - 1))
        {
            boundary -= 1;
        }
        self.boundary = (!wanted.is_empty()).then_some(boundary);
        // Every built instanced level placed about the camera; a rising one not handed over yet stays hidden
        let (mut shown, mut pieces) = (0, 0);
        for slot in &mut self.slots {
            let visible = match (slot.level, slot.built.as_ref()) {
                (Some(level), Some(built))
                    if (level >= boundary || sinking.contains(&level)) && instanced.contains(&level) =>
                {
                    let (_, offset, scale) = built.placed.as_ref().expect("placed above");
                    let p = &built.pieces;
                    let at = [0, 1, 2].map(|i| offset[i] + scale * p.origin[i] - here.camera[i]);
                    let size = (scale * p.scale) as f32;
                    slot.node.set_position(Vector3::new(at[0] as f32, at[1] as f32, at[2] as f32));
                    slot.node.set_scale(Vector3::splat(size));
                    shown += 1;
                    pieces += p.kinds.len();
                    true
                }
                _ => false,
            };
            if slot.node.is_visible() != visible {
                slot.node.set_visible(visible);
            }
        }
        (self.shown, self.pieces) = (shown, pieces);
        let giant = if wanted.is_empty() { 0..0 } else { first..boundary };
        self.giants.tick(map, here, giant, &size, window, exact_from, motion.descent, landed);
        let took = 1000.0 * start.elapsed().as_secs_f64();
        self.ticks += 1;
        self.total_ms += took;
        self.most_ms = self.most_ms.max(took);
    }

    /// How far the coarsest level is built, in its cells (surface.MeshLattice.first_radius()): whole if it's small,
    /// else out to what reaches the window (wanted cells), a power of 2 of them, at most FIRST_REACH
    fn first_radius(&self, map: &FramesMap, here: &Here, level: i64, wanted: f64) -> f64 {
        let m = dashu::integer::IBig::from(here.k).pow(level.max(0) as usize);
        if mesh_pieces::is_whole(here.mesh, &m, map.global_points) {
            return f64::INFINITY;
        }
        if wanted <= map.build || wanted.is_nan() {
            return map.build;
        }
        2f64.powf(wanted.min(2f64.powi(30)).log2().ceil()).min(map.first_reach.max(map.build))
    }
}

/// A slot's level let go: its instances emptied and hidden
fn clear(slot: &mut Slot) {
    slot.level = None;
    slot.built = None;
    slot.failed = None;
    for chunk in &mut slot.chunks {
        if let Some(mut multimesh) = chunk.get_multimesh() {
            multimesh.set_instance_count(0);
        }
    }
    slot.node.set_visible(false);
}

/// A level's pieces as its slot's instances (parts.write_level()): its posts' and its beams', each its place and its
/// frame times its size, in the level's own units, a 3 x 4 transform each. Each kind in GRID x GRID chunks across the
/// surface round the point built round (along two ways square to its up), so that the camera's view culls those it
/// doesn't see: a MultiMesh is culled whole, and with a lens as wide as the drone's, most of a coarse level is outside
/// it. Made on the level builder's thread for a smooth map (a level is tens of thousands of pieces: worked out on the
/// frame's thread, a few ms of it).
fn instances(pieces: &Pieces) -> Vec<Vec<f32>> {
    let (from, up) = (pieces.center.0, pieces.center.1);
    let helper = if up[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let cross = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |a: V3| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-300);
        a.map(|x| x / l)
    };
    let across = unit(cross(up, helper));
    let along = cross(up, across);
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let plan: Vec<(f64, f64)> = pieces
        .places
        .iter()
        .map(|p| {
            let d = [p[0] - from[0], p[1] - from[1], p[2] - from[2]];
            (dot(d, across), dot(d, along))
        })
        .collect();
    let extent = plan.iter().map(|(u, v)| u.abs().max(v.abs())).fold(1e-300, f64::max);
    let bin = |x: f64| (((x / extent + 1.0) * GRID as f64 / 2.0).floor() as i64).clamp(0, GRID as i64 - 1) as usize;
    let mut buffers: Vec<Vec<f32>> = vec![Vec::new(); 2 * GRID * GRID];
    for (n, &kind) in pieces.kinds.iter().enumerate() {
        let (f, s, p) = (pieces.frames[n], pieces.sizes[n], pieces.places[n]);
        let buffer = &mut buffers[kind as usize * GRID * GRID + bin(plan[n].0) * GRID + bin(plan[n].1)];
        // A 3 x 4 transform row by row: the frame's row times the size, then the place's coordinate
        for r in 0..3 {
            buffer.extend([(f[3 * r] * s) as f32, (f[3 * r + 1] * s) as f32, (f[3 * r + 2] * s) as f32, p[r] as f32]);
        }
    }
    buffers
}

/// A level's instances (instances()) written into its slot; ref the level color's posts' mesh (its beams' next)
fn write(slot: &mut Slot, meshes: &[Gd<ArrayMesh>], buffers: &[Vec<f32>], ref_index: usize) {
    for (c, (chunk, buffer)) in slot.chunks.iter_mut().zip(buffers).enumerate() {
        let Some(mut multimesh) = chunk.get_multimesh() else { continue };
        multimesh.set_instance_count(0);
        if let Some(mesh) = meshes.get(ref_index + c / (GRID * GRID)) {
            multimesh.set_mesh(mesh);
        }
        multimesh.set_instance_count((buffer.len() / 12) as i32);
        if !buffer.is_empty() {
            multimesh.set_buffer(&PackedFloat32Array::from(buffer.as_slice()));
        }
    }
}

/// exact_from, or more if the window (drone heights) is so wide next to it that a giant level's pieces in it
/// wouldn't all be standing (parts.exact_ratio())
fn exact_ratio(map: &FramesMap, window: f64) -> f64 {
    let standing = map.fade.map_or(map.build - map.margin, |f| f[0]);
    let room = (standing - map.reach - 0.5).max(0.5);
    map.exact_from.max(window / room)
}

/// The levels with cells from 1 / fade[1] (or 1 / fine) of the drone's height to high, one more either way (the next
/// with frames: FramesMap::drawn()), no coarser than the first (parts.wanted_levels()); size(level) its cells where the
/// drone is, levels the one they're measured from (the world's; a rule's map's level of tiles about a map unit), ratio
/// how many times a level's cells are the next finer's
fn wanted_levels(map: &FramesMap, size: &dyn Fn(i64) -> f64, levels: i64, ratio: f64, h: f64, high: f64) -> Vec<i64> {
    let low = h / map.fade.map_or(map.fine, |f| f[1]);
    let unit = size(levels);
    let steps = if ratio == 2.0 { (high / unit).log2() } else { (high / unit).ln() / ratio.ln() };
    if !steps.is_finite() || !low.is_finite() {
        return Vec::new();
    }
    let start = map.first.max(levels - steps.floor() as i64);
    // Measured from start, finer until a level's cells are under low (and the world's own level)
    let mut measured: Vec<i64> = Vec::new();
    let mut level = start;
    while measured.len() < 100_000 {
        measured.push(level);
        if size(level) < low {
            break;
        }
        level += 1;
    }
    if levels >= map.first && !measured.contains(&levels) {
        measured.push(levels);
        measured.sort();
    }
    let coarse = measured.iter().copied().find(|&l| size(l) <= high);
    let fine = measured.iter().copied().rev().find(|&l| size(l) >= low);
    match (coarse, fine) {
        (Some(c), Some(f)) => (map.first.max(c - map.step)..f + 1 + map.step).collect(),
        _ => Vec::new(),
    }
}

/// A giant levels' window build asked of their thread: the map, the world it's for (and its levels and text), a
/// substitution map's kept levels, the point below and the camera (map units) then, the drone's height, the view's
/// window and each level's (level, window, its cells' size: map units)
struct GiantJob {
    map: Arc<Map>,
    world: Arc<World>,
    levels: i64,
    text: String,
    kept: Arc<Levels>,
    below: Below,
    camera: V3,
    h: f64,
    view: f64,
    windows: Vec<(i64, f64, f64)>,
}

/// A window build finished: what it was asked for, and its levels (or why it failed), each level's faces laid out as
/// its mesh's surface (on the thread: a giant level is tens of thousands of faces, and laid out on the frame's thread
/// it was a dive's worst frame), and how long it ran (s)
struct GiantDone {
    world: Arc<World>,
    levels: i64,
    camera: V3,
    view: f64,
    built: Result<(Vec<mesh_giants::Level>, BTreeMap<i64, MeshData>), String>,
    ran: f64,
}

/// A window build taken in (the add-on's parts.Exact): the world it was built in (and its levels), the camera it
/// was for (map units then: every face is from it), the view's window then, and each level it built; numbered, for
/// what its levels' nodes are placed for
struct GiantBuild {
    world: Arc<World>,
    levels: i64,
    center: V3,
    view: f64,
    built: BTreeMap<i64, mesh_giants::Level>,
    number: u64,
}

/// The giant levels as drawn (parts.settle_exact()): their builds' thread (asked one build at a time), each level's
/// build, a node for each level with faces (under their container, made free when a level has none), where each build
/// is in today's map, and the builds' numbers
struct Giants {
    jobs: mpsc::Sender<GiantJob>,
    done: mpsc::Receiver<GiantDone>,
    pending: bool,
    failures: u32,
    exact: BTreeMap<i64, Arc<GiantBuild>>,
    nodes: BTreeMap<i64, Gd<MeshInstance3D>>,
    free: Vec<Gd<MeshInstance3D>>,
    container: Gd<Node3D>,
    material: Gd<ShaderMaterial>,
    places: BTreeMap<u64, (String, V3, f64)>,
    numbers: u64,
    built: u64,
    most_ms: f64,
    /// The levels taken in and not yet written: their meshes' surfaces, laid out on the thread
    landed: BTreeMap<i64, MeshData>,
    /// The last tick's writes of their meshes (ms)
    pub write_ms: f64,
}

/// The giant levels' builds stop being asked for once this many in a row have failed (parts.EXACT_FAILURES)
const GIANT_FAILURES: u32 = 3;

/// A substitution map's window build (sub_giants::build()): the kept levels cut round the foot first (the add-on's
/// tick does that before it queues the job: here it's off the frame's thread too), then each level's pieces in its
/// window worked out for the camera, as a cells map's levels come out
fn rule_giants(job: &GiantJob, frames: &FramesMap) -> Result<Vec<mesh_giants::Level>, String> {
    let floor = job.map.rule_floor.as_ref().ok_or("not a substitution map")?;
    let lattice = floor.lattice.as_ref().ok_or("a substitution map's frames with no lattice")?;
    let chart = job.map.chart();
    let of = job.map.levels_map(&chart).ok_or("not a substitution map")?;
    let here = levels::Here { text: &job.text, world: &job.world, levels: job.levels };
    let ask = sub_giants::Ask { windows: &job.windows, camera: job.camera, h: job.h, view: job.view };
    let giants = job
        .map
        .asked(|| sub_giants::build(&of, lattice, &job.kept, &here, &job.below, &frames.giant, &ask))
        .map_err(|e| format!("{e:?}"))?;
    Ok(giants.into_iter().map(|giant| giant.level).collect())
}

/// The giant levels' thread: each window build asked for (mesh_giants::build(), or a substitution map's
/// rule_giants()), the levels kept whole given their whole lattices (made once here)
fn giant_worker(jobs: mpsc::Receiver<GiantJob>, done: mpsc::Sender<GiantDone>) {
    let mut wholes: BTreeMap<i64, Arc<Whole>> = BTreeMap::new();
    while let Ok(job) = jobs.recv() {
        let began = Instant::now();
        let built = (|| {
            let frames = job.map.frames.as_ref().ok_or("a map with no frames")?;
            let meshes = |levels: &[mesh_giants::Level]| -> BTreeMap<i64, MeshData> {
                levels
                    .iter()
                    .filter_map(|l| {
                        let (corners, sizes, index) = l.faces.as_ref()?;
                        Some((l.level, giant_mesh(frames, corners, sizes, index, frames.phase(l.level))))
                    })
                    .collect()
            };
            if job.map.rule_floor.is_some() {
                let levels = rule_giants(&job, frames)?;
                let laid = meshes(&levels);
                return Ok((levels, laid));
            }
            let chart = job.map.chart();
            for &(level, ..) in &job.windows {
                let m = dashu::integer::IBig::from(job.map.k).pow(level.max(0) as usize);
                if !wholes.contains_key(&level) && mesh_pieces::is_whole(&job.map.mesh, &m, frames.global_points) {
                    let whole = job
                        .map
                        .asked(|| job.map.mesh.whole(&chart, &m))
                        .map_err(|e| format!("level {level}'s whole lattice: {e:?}"))?;
                    wholes.insert(level, Arc::new(whole));
                }
            }
            let here = mesh_giants::Here {
                mesh: &job.map.mesh,
                chart: &chart,
                world: &job.world,
                levels: job.levels,
                k: job.map.k,
                below: &job.below,
                camera: job.camera,
                h: job.h,
                view: job.view,
            };
            let levels = job
                .map
                .asked(|| mesh_giants::build(&here, &frames.giant, &job.windows, &|level| wholes.get(&level).cloned()))
                .map_err(|e| format!("{e:?}"))?;
            let laid = meshes(&levels);
            Ok((levels, laid))
        })();
        let ran = began.elapsed().as_secs_f64();
        let answer = GiantDone { world: job.world, levels: job.levels, camera: job.camera, view: job.view, built, ran };
        if done.send(answer).is_err() {
            return;
        }
    }
}

/// What a level is built round: a cells map's lattice point below the drone (its face, I, J and M), or on a
/// substitution map the drone's foot (map units) with the level's cells' size at the anchor's face (what its tiles'
/// window is measured by), the kept levels its tiles come from and the clock they're told the time by
enum Round {
    Point((usize, dashu::integer::IBig, dashu::integer::IBig, dashu::integer::IBig)),
    Foot { foot: V3, cell: f64, kept: Arc<Levels>, clock: Instant },
}

/// An instanced level's build asked of the level builder's thread (a smooth map's: its chart's cost, a few
/// milliseconds a level and half a second a first whole one, off the frame; a substitution map's: its tiles from the
/// kept levels, which may wait for a cut): the map, the world asked in (its text and levels), the level, how far out
/// and what it's built round
struct LevelJob {
    map: Arc<Map>,
    world: Arc<World>,
    levels: i64,
    text: String,
    level: i64,
    radius: f64,
    round: Round,
}

impl LevelJob {
    /// The level's pieces: a cells map's (mesh_pieces::build(), a level kept whole given its whole lattice, made once in
    /// wholes), a substitution map's (sub_pieces::build(): round the corner nearest the foot; with no corner near, an
    /// error beginning sub_pieces::NO_CORNERS), with the corner it's round (its face and ring offset)
    fn build(&self, wholes: &mut BTreeMap<i64, Whole>) -> Result<(Pieces, Option<(i64, [i64; 4])>), String> {
        let map = &self.map;
        let frames = map.frames.as_ref().ok_or("a map with no frames")?;
        let chart = map.chart();
        match &self.round {
            Round::Foot { foot, cell, kept, clock } => {
                let floor = map.rule_floor.as_ref().ok_or("not a substitution map")?;
                let lattice = floor.lattice.as_ref().ok_or("a substitution map's frames with no lattice")?;
                let of = map.levels_map(&chart).ok_or("not a substitution map")?;
                let here = levels::Here { text: &self.text, world: &self.world, levels: self.levels };
                map.asked(|| {
                    let now = clock.elapsed().as_secs_f64();
                    sub_pieces::build(&of, lattice, kept, &here, &frames.solids, frames.posts, frames.beams, self.level, *foot, self.radius, *cell, now)
                })
                .map(|built| (built.pieces, Some(built.corner)))
                .map_err(|e| match e {
                    Stop::Bad(why) => why,
                    other => format!("{other:?}"),
                })
            }
            Round::Point(center) => {
                if mesh_pieces::is_whole(&map.mesh, &center.3, frames.global_points) && !wholes.contains_key(&self.level) {
                    let whole = map
                        .asked(|| map.mesh.whole(&chart, &center.3))
                        .map_err(|e| format!("level {}'s whole lattice: {e:?}", self.level))?;
                    wholes.insert(self.level, whole);
                }
                map.asked(|| {
                    mesh_pieces::build(
                        &map.mesh,
                        &chart,
                        &self.world,
                        self.levels,
                        map.k,
                        self.level,
                        center,
                        self.radius,
                        &frames.solids,
                        frames.posts,
                        frames.beams,
                        wholes.get(&self.level),
                    )
                })
                .map(|pieces| (pieces, None))
                .map_err(|e| format!("{e:?}"))
            }
        }
    }
}

/// A level's build come back: the world it was built in, the pieces and their instances (or why not), and how long
/// it ran (s)
struct LevelDone {
    world: Arc<World>,
    levels: i64,
    text: String,
    level: i64,
    radius: f64,
    /// A substitution map's: the foot it was built round
    foot: Option<V3>,
    /// The pieces, a substitution map's corner they're round, and their instances
    built: Result<(Pieces, Option<(i64, [i64; 4])>, Vec<Vec<f32>>), String>,
    ran: f64,
}

/// The level builder: its thread's jobs and answers, and the levels asked and not yet back
struct LevelBuilder {
    jobs: std::sync::mpsc::Sender<LevelJob>,
    done: std::sync::mpsc::Receiver<LevelDone>,
    asked: std::collections::BTreeSet<i64>,
}

impl LevelBuilder {
    fn new() -> LevelBuilder {
        let (jobs, taken) = std::sync::mpsc::channel::<LevelJob>();
        let (answers, done) = std::sync::mpsc::channel::<LevelDone>();
        std::thread::spawn(move || {
            // The levels kept whole: their whole lattices, made once
            let mut wholes: std::collections::BTreeMap<i64, Whole> = std::collections::BTreeMap::new();
            while let Ok(job) = taken.recv() {
                let began = Instant::now();
                let built = job.build(&mut wholes);
                // (the build's own time, what the frames' scheduling rates builds by; the instances made after it)
                let ran = began.elapsed().as_secs_f64();
                let built = built.map(|(pieces, corner)| {
                    let buffers = instances(&pieces);
                    (pieces, corner, buffers)
                });
                let foot = match &job.round {
                    Round::Foot { foot, .. } => Some(*foot),
                    Round::Point(_) => None,
                };
                let answer = LevelDone { world: job.world, levels: job.levels, text: job.text, level: job.level, radius: job.radius, foot, built, ran };
                if answers.send(answer).is_err() {
                    return;
                }
            }
        });
        LevelBuilder { jobs, done, asked: std::collections::BTreeSet::new() }
    }
}

/// A level-n cell's size at face f's point (I, J) of the world's level, in map units (mesh_pieces::level_cell()): on a
/// smooth map from the chart's frame there (Smooth::frame(): right at an extraordinary corner, where the drone is as
/// often as not and the surface's own derivatives pinch, the leaf's beside it; taken from the derivatives there, a
/// smooth Suzanne's cells came out a tenth of their size and no level of frames was wanted at all)
fn level_cell(here: &Here, f: usize, i: &dashu::integer::IBig, j: &dashu::integer::IBig) -> f64 {
    match here.map.chart() {
        Chart::Flat(flat) => mesh_pieces::level_cell(flat, here.world, f, i, j),
        Chart::Smooth(smooth) => {
            let Ok((a, b, _twist)) = here.map.asked(|| smooth.frame(f, i, j, &here.world.n)) else { return f64::NAN };
            let norm = |d: [f64; 3]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            here.world.rho * (norm(a) * norm(b)).sqrt()
        }
    }
}

impl Giants {
    /// The window builds finished since the last tick, taken in (parts.land_exact()): the levels they built
    fn land(&mut self) -> Vec<i64> {
        let mut landed = Vec::new();
        while let Ok(done) = self.done.try_recv() {
            self.pending = false;
            match done.built {
                Ok((levels, meshes)) => {
                    self.landed.extend(meshes);
                    self.failures = 0;
                    self.built += 1;
                    self.most_ms = self.most_ms.max(1000.0 * done.ran);
                    self.numbers += 1;
                    let build = Arc::new(GiantBuild {
                        world: done.world,
                        levels: done.levels,
                        center: done.camera,
                        view: done.view,
                        built: levels.into_iter().map(|l| (l.level, l)).collect(),
                        number: self.numbers,
                    });
                    for &level in build.built.keys() {
                        self.exact.insert(level, build.clone());
                        landed.push(level);
                    }
                }
                Err(error) => {
                    self.failures += 1;
                    godot_warn!("ErSurfaceMap: the giant levels' windows ({} failed): {error}", self.failures);
                }
            }
        }
        landed
    }

    /// Where a build's map is in today's (cached by today's text)
    fn place(&mut self, here: &Here, build: &GiantBuild) -> Option<(V3, f64)> {
        if let Some((text, offset, scale)) = self.places.get(&build.number)
            && text == here.text
        {
            return Some((*offset, *scale));
        }
        let chart = here.map.chart();
        let (offset, scale) =
            here.map.asked(|| here.world.place_of(&chart, &build.world, here.k, here.levels, build.levels)).ok()?;
        self.places.insert(build.number, (here.text.to_string(), offset, scale));
        Some((offset, scale))
    }

    /// The giant levels this tick (parts.settle_exact()): those no longer giant let go; those due (never built, a
    /// window the view will outgrow CLIMB_LEAD s from now while it stays giant, or faces too far from their build's
    /// camera for their float32 corners) asked for in one build, if none is under way; the landed levels' faces written;
    /// each level with faces placed about the camera. The levels with frames (FramesMap::drawn()) from first up to
    /// boundary are giant; size is a level's cells where the drone is, window the view's (map units), landed the levels
    /// taken in this tick.
    #[allow(clippy::too_many_arguments)]
    fn tick(
        &mut self,
        map: &FramesMap,
        here: &Here,
        giant: std::ops::Range<i64>,
        size: &dyn Fn(i64) -> f64,
        window: f64,
        exact_from: f64,
        descent: f64,
        landed: Vec<i64>,
    ) {
        let mut changed: Vec<i64> = landed;
        let gone: Vec<i64> = self.exact.keys().copied().filter(|&l| !giant.contains(&l) || !map.drawn(l)).collect();
        for level in gone {
            self.exact.remove(&level);
            changed.push(level);
        }
        let growth = (descent.max(0.0) * map.climb_lead).min(30.0).exp();
        let mut due = Vec::new();
        for level in giant.clone().filter(|&l| map.drawn(l)) {
            let Some(build) = self.exact.get(&level).cloned() else {
                due.push(level);
                continue;
            };
            let Some((offset, scale)) = self.place(here, &build) else {
                due.push(level);
                continue;
            };
            let c = here.camera;
            let own = [0, 1, 2].map(|i| (c[i] - offset[i]) / scale - build.center[i]);
            let distance = (own[0] * own[0] + own[1] * own[1] + own[2] * own[2]).sqrt();
            let entry = &build.built[&level];
            // (The view while it stays giant: until its cells are exact_from drone heights)
            let grown = growth.min((entry.size * scale / (exact_from * here.h)).max(1.0));
            // (Not ">": a NaN distance is due, as the add-on's "not <=")
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            let outgrown = !(distance + grown * here.clip_end / scale <= entry.reach);
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            let far =
                entry.faces.is_some() && !(build.view.max(map.shell_step * distance) <= map.overbuilt * window / scale);
            if outgrown || far {
                due.push(level);
            }
        }
        if !due.is_empty() && !self.pending && self.failures < GIANT_FAILURES {
            // Each level's window: LEVEL_CELLS of its cells or the view's window times views, whichever is less, never
            // less than the view's (parts.level_windows())
            let views = (growth * growth).max(map.views_least).min(map.views_most);
            let windows: Vec<(i64, f64, f64)> = due
                .iter()
                .map(|&level| {
                    let cells = size(level);
                    (level, window.max((map.level_cells * cells).min(views * window)), cells)
                })
                .collect();
            let job = GiantJob {
                map: here.map.clone(),
                world: here.world.clone(),
                levels: here.levels,
                text: here.text.to_string(),
                kept: here.kept.clone(),
                below: here.below.clone(),
                camera: here.camera,
                h: here.h,
                view: window,
                windows,
            };
            self.pending = self.jobs.send(job).is_ok();
        }
        // The levels taken in or let go: their faces written (laid out on the thread), or their nodes made free
        let writing = Instant::now();
        for level in changed {
            let faces = self.exact.get(&level).and_then(|b| b.built[&level].faces.as_ref());
            let laid = self.landed.remove(&level);
            let Some((corners, sizes, index)) = faces else {
                if let Some(mut node) = self.nodes.remove(&level) {
                    node.set_visible(false);
                    self.free.push(node);
                }
                continue;
            };
            let mesh = laid.unwrap_or_else(|| giant_mesh(map, corners, sizes, index, map.phase(level))).mesh();
            let mut node = match self.nodes.remove(&level).or_else(|| self.free.pop()) {
                Some(node) => node,
                None => {
                    let mut node = MeshInstance3D::new_alloc();
                    node.set_material_override(&self.material);
                    self.container.add_child(&node);
                    node
                }
            };
            node.set_mesh(&mesh);
            self.nodes.insert(level, node);
        }
        self.write_ms = 1000.0 * writing.elapsed().as_secs_f64();
        // Each placed where its build is in today's map, about the camera
        let levels: Vec<i64> = self.nodes.keys().copied().collect();
        for level in levels {
            let Some(build) = self.exact.get(&level).cloned() else { continue };
            let placed = self.place(here, &build);
            let Some(node) = self.nodes.get_mut(&level) else { continue };
            match placed {
                Some((offset, scale)) => {
                    let at = [0, 1, 2].map(|i| offset[i] + scale * build.center[i] - here.camera[i]);
                    node.set_position(Vector3::new(at[0] as f32, at[1] as f32, at[2] as f32));
                    node.set_scale(Vector3::splat(scale as f32));
                    node.set_visible(true);
                }
                None => node.set_visible(false),
            }
        }
        self.places.retain(|number, _| self.exact.values().any(|b| b.number == *number));
    }
}

/// A giant level's faces as a mesh's surface: each face (convex: a solid's side or cap triangle, cut to cubes) fanned
/// from its first corner, its normal flat, its piece's color at the level's phase
fn giant_mesh(map: &FramesMap, corners: &[f64], sizes: &[i64], index: &[i64], phase: usize) -> MeshData {
    let mut mesh = MeshBuilder::default();
    let mut at = 0usize;
    for (face, &count) in sizes.iter().enumerate() {
        let count = count as usize;
        let points: Vec<V3> =
            (at..at + count).map(|c| [corners[3 * c], corners[3 * c + 1], corners[3 * c + 2]]).collect();
        at += count;
        let normal = newell(&points);
        let c =
            map.colors.get(index[face].max(0) as usize).map_or([0.8, 0.8, 0.8, 1.0], |list| list[phase % list.len()]);
        let color = Color::from_rgba(c[0], c[1], c[2], c[3]);
        mesh.polygon(points.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]), normal, color);
    }
    mesh.finish()
}
