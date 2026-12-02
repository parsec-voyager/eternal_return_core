//! A surface map's 3D frames in Godot (the add-on's parts.py on a flat-faced map): posts on a level's lattice points
//! and beams or arches on the edges between them, a level of them for each scale the drone sees, from the finest
//! (cells "fine" times under the drone's height) to those whose cells are exact_from drone heights. Each level is built
//! round the lattice point below the drone out to "build" of its cells (the coarsest kept whole when it's small), on
//! the main thread within the add-on's budget a tick as Blender builds a flat map's, rated by the core's
//! frames::due(), and drawn as instances of its pieces' solids (one MultiMesh for its posts, one for its beams) placed
//! by one transform, exact from the anchor at any depth. With no fade (every one of the exported maps) every piece
//! stands, as in Blender.
//!
//! Not yet: the giant levels (cells past exact_from drone heights, drawn in Blender as one exact window mesh round the
//! camera: parts.settle_exact()), a fade's sinking, and the view's reach (Blender's needs a map's builds on workers).

use crate::map::{field, number};
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::frames as due;
use eternal_return_engine::layout::Solids;
use eternal_return_engine::mesh::{Mesh, Whole};
use eternal_return_engine::mesh_pieces::{self, Pieces};
use eternal_return_engine::motion::Motion;
use eternal_return_engine::settle;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{ArrayMesh, MultiMesh, MultiMeshInstance3D, Node3D, Shader, ShaderMaterial};
use godot::prelude::*;
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

/// A level's instances in GRID x GRID chunks of each kind across the surface (write())
const GRID: usize = 3;

/// The pieces' material: their colors (linear, as the add-on's), lit, both sides (a solid's open caps)
const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
void fragment() {
    ALBEDO = COLOR.rgb;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
}
";

/// A piece's solid (the add-on's parts.Prism, tiling.solid_faces()): a polygon in two of its axes (a, b) extruded
/// along the third (k) from low to high, its caps unless open ("+z", "-y", ...)
struct Prism {
    a: usize,
    b: usize,
    k: usize,
    polygon: Vec<[f64; 2]>,
    low: f64,
    high: f64,
    open: Vec<String>,
}

impl Prism {
    /// Its corners: the polygon at low, then at high
    fn corners(&self) -> Vec<V3> {
        [self.low, self.high]
            .iter()
            .flat_map(|&w| {
                self.polygon.iter().map(move |p| {
                    let mut c = [0.0; 3];
                    (c[self.a], c[self.b], c[self.k]) = (p[0], p[1], w);
                    c
                })
            })
            .collect()
    }

    /// Its faces, each its corners in turn, wound to face out (tiling.solid_faces()), with its triangles (corners'
    /// indices): its sides (quads), then its caps (ear clipped: an arch's outline isn't convex)
    fn faces(&self) -> Vec<(Vec<V3>, Vec<[usize; 3]>)> {
        let count = self.polygon.len();
        let area: f64 = (0..count)
            .map(|i| {
                let (p, q) = (self.polygon[i], self.polygon[(i + 1) % count]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum();
        let cyclic = matches!((self.a, self.b, self.k), (0, 1, 2) | (1, 2, 0) | (2, 0, 1));
        let mut polygon = self.polygon.clone();
        if (area < 0.0) == cyclic {
            polygon.reverse();
        }
        let ring = |w: f64| -> Vec<V3> {
            polygon
                .iter()
                .map(|p| {
                    let mut c = [0.0; 3];
                    (c[self.a], c[self.b], c[self.k]) = (p[0], p[1], w);
                    c
                })
                .collect()
        };
        let (bottom, top) = (ring(self.low), ring(self.high));
        let mut faces: Vec<(Vec<V3>, Vec<[usize; 3]>)> = (0..count)
            .map(|i| {
                (vec![bottom[i], bottom[(i + 1) % count], top[(i + 1) % count], top[i]], vec![[0, 1, 2], [0, 2, 3]])
            })
            .collect();
        let axis = ["x", "y", "z"][self.k];
        let mut caps = Vec::new();
        if !self.open.iter().any(|o| *o == format!("+{axis}")) {
            caps.push(top.clone());
        }
        if !self.open.iter().any(|o| *o == format!("-{axis}")) {
            caps.push(bottom.iter().rev().copied().collect());
        }
        for cap in caps {
            let plan: Vec<[f64; 2]> = cap.iter().map(|c| [c[self.a], c[self.b]]).collect();
            let triangles = ear_triangles(&plan);
            faces.push((cap, triangles));
        }
        faces
    }
}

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

/// A simple polygon in triangles, each three of its corners' indices, wound as it is (the add-on's
/// parts.ear_triangles()); a degenerate rest goes as a fan
fn ear_triangles(points: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let n = points.len();
    let area: f64 = (0..n).map(|i| points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1]).sum();
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut left: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::new();
    'clip: while left.len() > 3 {
        let m = left.len();
        for k in 0..m {
            let (i0, i1, i2) = (left[(k + m - 1) % m], left[k], left[(k + 1) % m]);
            let (p0, p1, p2) = (points[i0], points[i1], points[i2]);
            if cross(p0, p1, p2) * sign <= 0.0 {
                continue;
            }
            let inside = left.iter().filter(|&&j| j != i0 && j != i1 && j != i2).any(|&j| {
                cross(p0, p1, points[j]) * sign > 0.0
                    && cross(p1, p2, points[j]) * sign > 0.0
                    && cross(p2, p0, points[j]) * sign > 0.0
            });
            if inside {
                continue;
            }
            triangles.push([i0, i1, i2]);
            left.remove(k);
            continue 'clip;
        }
        break;
    }
    for k in 1..left.len().saturating_sub(1) {
        triangles.push([left[0], left[k], left[k + 1]]);
    }
    triangles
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
    pub budget: f64,
    pub loops_stale: i64,
    pub ink: f64,
    pub lead_most: f64,
    pub cost_first: f64,
    pub rising_late: f64,
    pub global_points: f64,
    pub first_reach: f64,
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
    let mut prisms: [Vec<(Prism, Vec<[f32; 4]>)>; 2] = [Vec::new(), Vec::new()];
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
        let colors: Vec<[f32; 4]> = piece
            .get("colors")
            .and_then(|c| c.as_array())
            .map(|list| list.iter().map(|c| [0, 1, 2, 3].map(|i| c[i].as_f64().unwrap_or(1.0) as f32)).collect())
            .filter(|list: &Vec<[f32; 4]>| !list.is_empty())
            .unwrap_or_else(|| vec![[0.8, 0.8, 0.8, 1.0]]);
        let open = piece
            .get("open")
            .and_then(|o| o.as_array())
            .map(|o| o.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let kind = usize::from(piece.get("on").and_then(|o| o.as_str()) == Some("edge"));
        let prism = Prism {
            a,
            b,
            k: 3 - a - b,
            polygon,
            low: piece.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0),
            high: piece.get("high").and_then(|v| v.as_f64()).unwrap_or(1.0),
            open,
        };
        prisms[kind].push((prism, colors));
    }
    let phases = prisms.iter().flatten().map(|(_, c)| c.len()).max().unwrap_or(1).max(1);
    // The shape's measures (parts.Shape): each kind's top, lowest point, reach from where its distance is measured
    // (a post's vertex, a beam's middle) and reach in plan; the height beams meet their posts at
    let (mut heights, mut floors, mut reach, mut plan) = ([0.0; 2], [0.0; 2], [0.0f64; 2], [0.0f64; 2]);
    let mut meet = 0.0;
    for kind in 0..2 {
        let mut corners: Vec<V3> = prisms[kind].iter().flat_map(|(p, _)| p.corners()).collect();
        if corners.is_empty() {
            corners.push([0.0; 3]);
        }
        let from = if kind == 0 { [0.0; 3] } else { [0.5, 0.0, 0.0] };
        if !prisms[kind].is_empty() {
            heights[kind] = corners.iter().map(|c| c[2]).fold(f64::NEG_INFINITY, f64::max);
        }
        floors[kind] = corners.iter().map(|c| c[2]).fold(f64::INFINITY, f64::min);
        reach[kind] = corners
            .iter()
            .map(|c| ((c[0] - from[0]).powi(2) + (c[1] - from[1]).powi(2) + (c[2] - from[2]).powi(2)).sqrt())
            .fold(0.0, f64::max);
        plan[kind] = corners.iter().map(|c| if kind == 0 { c[0].hypot(c[1]) } else { c[1].abs() }).fold(0.0, f64::max);
        if kind == 1 && !prisms[1].is_empty() {
            let post = if prisms[0].is_empty() { 0.0 } else { plan[0] };
            let ends: Vec<f64> = corners.iter().filter(|c| c[0] <= post || c[0] >= 1.0 - post).map(|c| c[2]).collect();
            meet = if ends.is_empty() { 0.0 } else { ends.iter().sum::<f64>() / ends.len() as f64 };
        }
    }
    let mut refs = Vec::new();
    for phase in 0..phases {
        for kind_prisms in &prisms {
            let mut solid = Solid::default();
            for (prism, colors) in kind_prisms {
                let c = colors[phase % colors.len()];
                let color = Color::from_rgba(c[0], c[1], c[2], c[3]);
                for (face, triangles) in prism.faces() {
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
        solids: Solids {
            vertex_top: heights[0],
            vertex_low: floors[0],
            vertex_plan: plan[0],
            edge_top: heights[1],
            meet,
        },
        reach: reach[0].max(reach[1]),
        posts: !prisms[0].is_empty(),
        beams: !prisms[1].is_empty(),
        refs,
        budget: number(c, "build_budget")?,
        loops_stale: number(c, "loops_stale")? as i64,
        ink: number(c, "ink")?,
        lead_most: number(c, "lead_most")?,
        cost_first: number(c, "cost_first")?,
        rising_late: number(c, "rising_late")?,
        global_points: number(c, "global_points")?,
        first_reach: number(c, "first_reach")?,
    }))
}

/// A level's last build: the pieces (in their own units from the point built round), the world it was built in (and
/// its levels) and where that world's map is in today's (for today's text: offset, scale)
struct Built {
    pieces: Pieces,
    world: Arc<World>,
    levels: i64,
    placed: Option<(String, V3, f64)>,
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
    pub shown: usize,
    pub pieces: usize,
    pub built: usize,
    /// The ticks' time (ms): all of them, the most a tick took and the most a build took
    pub ticks: u64,
    pub total_ms: f64,
    pub most_ms: f64,
    pub most_build_ms: f64,
}

/// What the tick needs of the map this frame: its mesh and chart, the world now (its text and levels) and the point
/// below the camera, the camera (map units), the drone's height over the surface and the clip end (map units)
pub struct Here<'a> {
    pub mesh: &'a Mesh,
    pub chart: &'a Bilinear,
    pub world: &'a Arc<World>,
    pub text: &'a str,
    pub levels: i64,
    pub k: i64,
    pub below: &'a Below,
    pub camera: V3,
    pub h: f64,
    pub clip_end: f64,
}

impl Frames {
    /// The level objects, made under parent (the map's node: Blender's axes), and the pieces' meshes
    pub fn new(map: &FramesMap, parent: &mut Gd<Node3D>) -> Frames {
        let mut shader = Shader::new_gd();
        shader.set_code(SHADER);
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
        Frames {
            slots,
            meshes,
            wholes: Default::default(),
            boundary: None,
            shown: 0,
            pieces: 0,
            built: 0,
            ticks: 0,
            total_ms: 0.0,
            most_ms: 0.0,
            most_build_ms: 0.0,
        }
    }

    /// A tick (parts.settle() for a flat map, its builds here): the levels the drone's height wants, the boundary
    /// between the giant levels and the instanced ones, the builds due within the budget, and every built level placed
    /// in today's map about the camera
    pub fn tick(&mut self, map: &FramesMap, here: &Here, motion: &mut Motion, tunables: &settle::Tunables) {
        let start = Instant::now();
        let (h, k) = (here.h, here.k);
        let chart = Chart::Flat(here.chart);
        let window = map.window * here.clip_end;
        let exact_from = exact_ratio(map, window / h);
        // Each level's cells where the drone is (surface.cell_sizes()): at the anchor where the face folds flat there
        let (b, w) = (here.below, here.world);
        let mut unit = mesh_pieces::level_cell(here.chart, w, b.face, &b.base.0, &b.base.1);
        if !(unit > 0.0 && unit.is_finite()) {
            unit = mesh_pieces::level_cell(here.chart, w, w.face, &w.u, &w.v);
        }
        let size = |level: i64| unit * (k as f64).powf((here.levels - level) as f64);
        let wanted = wanted_levels(map, &size, here.levels, k as f64, h, 2.0 * exact_from * h);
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
        let mut instanced = rising.clone();
        instanced.extend(wanted.iter().copied().filter(|&l| l >= boundary));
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
        // What each level's last build is, placed in today's map
        for slot in &mut self.slots {
            if let Some(built) = slot.built.as_mut()
                && built.placed.as_ref().is_none_or(|(text, ..)| text != here.text)
            {
                match here.world.place_of(&chart, &built.world, k, here.levels, built.levels) {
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
            build: map.build,
            ahead: map.ahead,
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
                let first_radius = if level == first {
                    self.first_radius(map, here, level, window / size(level) + map.margin)
                } else {
                    0.0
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
            let Some(center) = mesh_pieces::lattice_point(here.mesh, here.below, here.levels, k, asked.level) else {
                continue;
            };
            let began = Instant::now();
            if mesh_pieces::is_whole(here.mesh, &center.3, map.global_points) && !self.wholes.contains_key(&asked.level)
            {
                match here.mesh.whole(&chart, &center.3) {
                    Ok(whole) => {
                        self.wholes.insert(asked.level, whole);
                    }
                    Err(error) => godot_warn!("ErSurfaceMap: frames level {}'s whole lattice: {error:?}", asked.level),
                }
            }
            let built = mesh_pieces::build(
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
            );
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
                    write(slot, &self.meshes, &pieces, (asked.level.rem_euclid(map.phases as i64) as usize) * 2);
                    slot.built = Some(Built {
                        pieces,
                        world: here.world.clone(),
                        levels: here.levels,
                        placed: Some((here.text.to_string(), [0.0; 3], 1.0)),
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
                (Some(level), Some(built)) if level >= boundary && instanced.contains(&level) => {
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

/// A level's pieces written into its slot's instances (parts.write_level()): its posts' and its beams', each its
/// place and its frame times its size, in the level's own units; ref the level color's posts' mesh (its beams' next).
/// Each kind in GRID x GRID chunks across the surface round the point built round (along two ways square to its up),
/// so that the camera's view culls those it doesn't see: a MultiMesh is culled whole, and with a lens as wide as the
/// drone's, most of a coarse level is outside it.
fn write(slot: &mut Slot, meshes: &[Gd<ArrayMesh>], pieces: &Pieces, ref_index: usize) {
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
    for (c, (chunk, buffer)) in slot.chunks.iter_mut().zip(&buffers).enumerate() {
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

/// The levels with cells from 1 / fade[1] (or 1 / fine) of the drone's height to high, one more either way, no coarser
/// than the first (parts.wanted_levels()); size(level) its cells where the drone is, levels the world's, ratio how many
/// times a level's cells are the next finer's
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
        (Some(c), Some(f)) => (map.first.max(c - 1)..f + 2).collect(),
        _ => Vec::new(),
    }
}
