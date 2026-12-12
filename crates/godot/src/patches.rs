//! A cells map's floor levels drawn with no builds (the engine's ground.rs): a patch of the cells' motif, made once
//! in the cells' own units, placed as each level every frame by that level's lattice under the drone.
//!
//! A patch is the motif's bars on the cells within so many of a lattice point (a square face's cells, or a
//! triangle's two halves a cell), outlined on the cells near it as a built level's are near the camera, and the
//! cores alone further out. Its faces carry their bar's code where a built level's carry a color: every level draws
//! the same patch, each with its own colors (its material's table). One mesh a radius serves every level there is,
//! and a level is where the drone is the frame it's wanted, however fast the drone goes: nothing is asked of the
//! builders and nothing lands late.
//!
//! A level whose cells are bigger than the sight is its bars near the drone instead, cut on the spot to a box
//! round the foot (near(): a few hundred polygons, kept while the drone stays by them, loops and all). And near a
//! side of the drone's face a level is drawn on each face there (the engine's grounds()): a patch cut at its
//! face's sides by its material (clipped()), a cut level's bars by the cut itself.

use crate::map::Map;
use crate::mesh_data::MeshBuilder;
use godot::classes::{ArrayMesh, MeshInstance3D, Node3D, Shader, ShaderMaterial};
use godot::prelude::*;
use std::collections::BTreeMap;

/// A coarse level's bars are cut finest within this many of the drone's heights of the foot (ground::near()'s
/// `fine`; a level's own share of it, by its number, down to an eighth) ...
const NEAR_FINE: f64 = 0.125;
/// ... and cut again once the drone is this many heights from that foot, or has dived till that finest part is as
/// many across: a part under the drone is then some thousand heights across, and its depth there a float's
/// digits of that, a sixth of what the levels are pushed apart by
pub const NEAR_COARSE: f64 = 512.0;
/// ... and ahead of that, this share of the way there (or of the way to the end of its reach), in a tick no other
/// level is cut in
const NEAR_SOON: f64 = 0.25;
/// A coarse level's bars are cut this many sights round the foot: the sight, and a quarter more to fly before the
/// next cut
pub const NEAR_REACH: f64 = 1.25;

/// How many codes a level's table of colors has room for: three a paint (a core's, a strip's, their mean)
const TABLE: usize = 24;

/// The patches' material: a face's color its level's for its bar's code (`table`), the rest as the built levels'
/// (lib.rs's SHADER: the share of its colors a level shows, the layers' push, the fog)
pub const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
#include \"res://fog.gdshaderinc\"
uniform float shown = 1.0;
uniform vec4 floor_color : source_color;
uniform vec3 table[24];
uniform float push = 0.0;
void vertex() {
    POSITION = PROJECTION_MATRIX * MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
    POSITION.z /= 1.0 + push;
}
void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = mix(floor_color.rgb, table[int(COLOR.r * 255.0 + 0.5)], shown) * fog.tint;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
    FOG = fog.fog;
}
";

/// A level drawn as a patch this frame: which patch (its face's sides, its radius in cells), where (the patch's own
/// units to the map's, from the camera), its push and the share of its colors it shows
pub struct Placed {
    pub d: i64,
    pub sides: usize,
    pub radius: i64,
    /// Its bars in parts no more than 2^-split of a cell across
    pub split: u32,
    /// The face's sides from the patch's point, in cells (the engine's Lattice::sides), where the patch reaches
    /// past one: it's drawn up to them and no further (the faces across them have patches of their own)
    pub clip: Option<[f64; 4]>,
    pub transform: Transform3D,
    pub push: f64,
    pub shown: f64,
}

/// What a slot last drew, so only what changed is set again
#[derive(Default, PartialEq, Clone, Copy)]
struct Drawn {
    d: Option<i64>,
    patch: (usize, i64, u32, u8),
    push: f64,
    shown: f64,
}

/// A coarse level drawn from the bars near the drone (the engine's ground::near()): its mesh, each corner from the
/// foot it was cut round; the world it was cut in and where that foot is (map units from the anchor's point); how far
/// from that foot the cut reaches (map units); whether a bar of it holds the whole box; and its node, once placed
struct Near {
    mesh: Gd<ArrayMesh>,
    triangles: usize,
    world: std::sync::Arc<eternal_return_engine::below::World>,
    levels: i64,
    foot: [f64; 3],
    reach: f64,
    /// How far from the foot its bars are cut finest (map units of its world)
    fine: f64,
    cover: bool,
    node: Option<Gd<MeshInstance3D>>,
    fresh: bool,
    /// Where its foot is in today's map, and how much bigger its world's units are there (this frame's)
    placed: ([f64; 3], f64),
}

/// The world a coarse level's bars are cut in, and how to place another world's map in it (the engine's
/// World::place_of(): where its origin is, and how much bigger its units are; None if the chart can't say now)
pub struct Today<'a> {
    pub world: &'a std::sync::Arc<eternal_return_engine::below::World>,
    pub levels: i64,
    pub place: &'a dyn Fn(&std::sync::Arc<eternal_return_engine::below::World>, i64) -> Option<([f64; 3], f64)>,
}

/// A coarse level placed this frame, on one of the faces near the drone: its push
pub struct PlacedNear {
    pub d: i64,
    pub face: usize,
    pub push: f64,
}

/// The patches' material cut at a face's sides: the same code with each fragment's place in the patch's cells
/// held against them (`face_sides`, `triangle_face`). A material of its own, so the patches inside a face, nearly
/// all of them, keep one whose fragments are never thrown away (a renderer sorts and culls those ahead).
fn clipped(code: &str) -> String {
    let uniforms = "uniform vec4 face_sides = vec4(1e30);\nuniform bool triangle_face = false;\nvarying vec2 cell;\nvoid vertex() {\n    cell = VERTEX.xy;\n";
    let cut = "void fragment() {\n    if (triangle_face ? (cell.y < -face_sides.x || cell.x + cell.y > face_sides.y || cell.x < -face_sides.z) : (cell.y < -face_sides.x || cell.x > face_sides.y || cell.y > face_sides.z || cell.x < -face_sides.w)) {\n        discard;\n    }\n";
    let out = code.replacen("void vertex() {\n", uniforms, 1).replacen("void fragment() {\n", cut, 1);
    if !(out.contains("cell = VERTEX.xy") && out.contains("discard")) {
        godot_warn!("patches: the material's code has no vertex() or fragment() to cut at a face's sides in");
    }
    out
}

#[derive(Default)]
pub struct Patches {
    /// How many coarse levels were cut this tick (near())
    cuts: usize,
    /// Every cut so far: how many, the time they took (s), the polygons they made
    pub cut: (usize, f64, usize),
    meshes: BTreeMap<(usize, i64, u32, u8), (Gd<ArrayMesh>, usize)>,
    /// The patches' nodes: those inside their face, and those cut at its sides (each kind its own material)
    slots: [Vec<(Gd<MeshInstance3D>, Drawn)>; 2],
    /// The coarse levels cut, by level and face
    near: BTreeMap<(i64, usize), Near>,
    shader_code: String,
    shaders: [Option<Gd<Shader>>; 2],
    /// How many triangles the patches placed last have
    pub triangles: usize,
}

impl Patches {
    /// With the patches' material's code as the host draws it (lib.rs's material_code() of [`SHADER`])
    pub fn new(shader_code: String) -> Patches {
        Patches { shader_code, ..Default::default() }
    }

    /// How far from the patch's point its cells are outlined, in cells: where a strip is the engine's OUTLINE_PX wide
    /// seen from a cell's distance (tick.rs's outline_within(), in the level's own cells: the same at every level)
    pub fn outlined_within(map: &Map) -> f64 {
        let s = &map.settings;
        s.focal * s.outline * 2.0 * s.half_width / eternal_return_engine::tick::OUTLINE_PX
    }

    /// The patch of `radius` cells round a lattice point of a face of so many sides, its bars in parts no more
    /// than 2^-split of a cell across (the engine's ground::split(): whole if 0): made once.
    ///
    /// `keep`: a bit for each of the face's sides (the mesh's order) that runs within a cell of the point: only
    /// the cells that reach the face's side of it are in the mesh. A drone over an edge or a corner has its point
    /// on it at every level, and each face there got the whole patch to throw most of away: round a corner of
    /// six triangles 17 million triangles a frame (the triangles' monkey from its start, 11 December 2026).
    fn mesh(&mut self, map: &Map, sides: usize, radius: i64, split: u32, keep: u8) -> (Gd<ArrayMesh>, usize) {
        if let Some(found) = self.meshes.get(&(sides, radius, split, keep)) {
            return found.clone();
        }
        // (a side a cell from the point at most: the cells two short of the point and beyond are past it)
        let kept = |i: i64, j: i64| {
            let bit = |s: u8| keep & (1 << s) != 0;
            if sides == 3 {
                !(bit(0) && j < -2) && !(bit(1) && i + j > 0) && !(bit(2) && i < -2)
            } else {
                !(bit(0) && j < -2) && !(bit(1) && i > 1) && !(bit(2) && j > 1) && !(bit(3) && i < -2)
            }
        };
        let kinds: &[i64] = if sides == 3 { &[1, 2] } else { &[0] };
        let near = Self::outlined_within(map);
        let away = |x: f64, y: f64| eternal_return_engine::ground::away(x, y, sides == 3);
        let mut mesh = MeshBuilder::default();
        for i in -radius - 2..=radius + 1 {
            for j in -radius - 2..=radius + 1 {
                let far = away(i as f64 + 0.5, j as f64 + 0.5);
                // (every cell that comes within the radius: its middle up to its half diagonal further)
                if far > radius as f64 + 0.75 || !kept(i, j) {
                    continue;
                }
                let motif = match map.cores.as_ref() {
                    Some(cores) if far > near => cores,
                    _ => &map.outlined,
                };
                for bars in motif.iter().filter(|bars| kinds.contains(&bars.kind)) {
                    for (p, &count) in bars.counts.iter().enumerate() {
                        let corners = (0..count.max(0) as usize).map(|c| {
                            let at = 2 * (p * bars.width + c);
                            [bars.polygons[at] + i as f64, bars.polygons[at + 1] + j as f64]
                        });
                        // (the bar's code as the face's color: a byte, read back whole by the shader)
                        let code = (bars.codes[p].max(0) as f32 + 0.5) / 255.0;
                        let mut add = |part: &mut dyn Iterator<Item = [f64; 2]>| {
                            mesh.polygon(part.map(|c| [c[0] as f32, c[1] as f32, 0.0]), Vector3::new(0.0, 0.0, 1.0), Color::from_rgba(code, 0.0, 0.0, 1.0));
                        };
                        if split == 0 {
                            add(&mut { corners });
                        } else {
                            let whole: Vec<[f64; 2]> = corners.collect();
                            for part in eternal_return_engine::ground::split(&whole, 0.5f64.powi(split as i32)) {
                                add(&mut part.into_iter());
                            }
                        }
                    }
                }
            }
        }
        let data = mesh.finish();
        let made = (data.mesh(), data.triangles());
        self.meshes.insert((sides, radius, split, keep), made.clone());
        made
    }

    /// A coarse level's bars near the drone, cut again if the ones kept no longer reach the sight from where the foot
    /// is now, or the drone has left where they were cut finest (gone NEAR_COARSE of its heights from that foot, or
    /// dived until that is as many of them across): whether a bar of it holds the view (a level under such a one
    /// isn't seen). The ones kept are another world's after a loop: the same bars, placed in today's (a dive loops
    /// several times a second, and cutting them all again at every loop was most of a tick). A level is cut again
    /// ahead of need, NEAR_SOON of the way there, if no other was this tick: a dive wears them all out at once, and
    /// twenty cut in one tick was a frame lost every few levels.
    /// `foot`: the foot's place (map units from the anchor's point); `half`: how far the cut goes each way, in cells.
    #[allow(clippy::too_many_arguments)]
    pub fn near(
        &mut self, map: &Map, today: &Today, d: i64, face: usize, sides: usize, lattice: &eternal_return_engine::ground::Lattice,
        foot: [f64; 3], half: f64, sight: f64, height: f64,
    ) -> Option<bool> {
        let cuts = self.cuts;
        if let Some(kept) = self.near.get_mut(&(d, face)) {
            let placed = if std::sync::Arc::ptr_eq(&kept.world, today.world) { Some(([0.0; 3], 1.0)) } else { (today.place)(&kept.world, kept.levels) };
            if let Some((origin, scale)) = placed {
                let at = [0, 1, 2].map(|a| origin[a] + scale * kept.foot[a]);
                let apart = (0..3).map(|a| (at[a] - foot[a]).powi(2)).sum::<f64>().sqrt();
                // (how much of what they're good for is used: of their reach, and of how coarse they may be under
                // the drone)
                let used = ((apart + sight) / (scale * kept.reach)).max((scale * kept.fine).max(apart) / (NEAR_COARSE * height));
                if used <= 1.0 && (used <= NEAR_SOON || cuts > 0) {
                    kept.placed = (at, scale);
                    return Some(kept.cover);
                }
            }
        }
        let kinds: &[i64] = if sides == 3 { &[1, 2] } else { &[0] };
        fn of<'a>(motif: &'a [crate::map::OwnedBars], kinds: &[i64]) -> Vec<eternal_return_engine::bars::Bars<'a>> {
            motif.iter().filter(|bars| kinds.contains(&bars.kind)).map(|bars| bars.borrowed()).collect()
        }
        let began = std::time::Instant::now();
        let (bars, cores) = (of(&map.outlined, kinds), map.cores.as_deref().map(|cores| of(cores, kinds)));
        // (the cells past the outlines' reach from the lattice point drawn with the cores alone, as a patch's)
        let far = cores.as_deref().map(|cores| (cores, Self::outlined_within(map)));
        let side = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        // (finer by the level's number, so levels cut in one tick, the first, don't wear out in one)
        let fine_units = NEAR_FINE * height / (1u32 << d.rem_euclid(4)) as f64;
        let fine = fine_units / side(lattice.eu).max(side(lattice.ev)).max(1e-300);
        self.cuts += 1;
        // (cut to the face where the box reaches a side of it)
        let reaches = lattice.foot_sides.iter().any(|&side| side < 2.0 * half);
        let found = eternal_return_engine::ground::near(lattice.foot, half, fine, &bars, far, sides == 3, reaches.then_some(&lattice.foot_sides));
        if !(found.inside > 0.0) {
            // (none of the face in the box: nothing of this level is drawn on it)
            if let Some(mut node) = self.near.remove(&(d, face)).and_then(|kept| kept.node) {
                node.queue_free();
            }
            return None;
        }
        let table = map.level_colors(d);
        let mut mesh = MeshBuilder::default();
        let mut at = 0;
        for (&size, &code) in found.sizes.iter().zip(&found.codes) {
            let corners = found.corners[at..at + size].iter().map(|c| {
                [0, 1, 2].map(|a| (c[0] * lattice.eu[a] + c[1] * lattice.ev[a]) as f32)
            });
            at += size;
            let c = table.get(code.max(0) as usize).copied().unwrap_or(map.colors.outline);
            let (eu, ev) = (lattice.eu, lattice.ev);
            let normal = Vector3::new(
                (eu[1] * ev[2] - eu[2] * ev[1]) as f32,
                (eu[2] * ev[0] - eu[0] * ev[2]) as f32,
                (eu[0] * ev[1] - eu[1] * ev[0]) as f32,
            )
            .normalized();
            mesh.polygon(corners, normal, Color::from_rgba(c[0], c[1], c[2], 1.0));
        }
        let data = mesh.finish();
        let made = data.mesh();
        self.cut = (self.cut.0 + 1, self.cut.1 + began.elapsed().as_secs_f64(), self.cut.2 + found.sizes.len());
        let node = self.near.remove(&(d, face)).and_then(|kept| kept.node);
        self.near.insert(
            (d, face),
            Near {
                mesh: made,
                triangles: data.triangles(),
                world: today.world.clone(),
                levels: today.levels,
                foot,
                reach: half * side(lattice.eu).min(side(lattice.ev)),
                fine: fine_units,
                cover: found.cover,
                node,
                fresh: true,
                placed: (foot, 1.0),
            },
        );
        Some(found.cover)
    }

    /// The coarse levels drawn this frame placed, each in a node of its own (made when first wanted, with the built
    /// levels' material: `material` makes one), and the ones no longer drawn let go.
    pub fn place_near(&mut self, parent: &mut Node3D, camera: [f64; 3], placed: &[PlacedNear], material: &dyn Fn() -> Gd<ShaderMaterial>) {
        let wanted: std::collections::BTreeSet<(i64, usize)> = placed.iter().map(|level| (level.d, level.face)).collect();
        self.near.retain(|key, kept| {
            if wanted.contains(key) {
                return true;
            }
            if let Some(mut node) = kept.node.take() {
                node.queue_free();
            }
            false
        });
        for level in placed {
            let Some(kept) = self.near.get_mut(&(level.d, level.face)) else { continue };
            let node = kept.node.get_or_insert_with(|| {
                let mut node = MeshInstance3D::new_alloc();
                node.set_material_override(&material());
                parent.add_child(&node);
                node
            });
            if kept.fresh {
                node.set_mesh(&kept.mesh);
                kept.fresh = false;
            }
            if let Some(material) = node.get_material_override() {
                material.cast::<ShaderMaterial>().set_shader_parameter("push", &level.push.to_variant());
            }
            let (foot, scale) = kept.placed;
            let at = [0, 1, 2].map(|a| (foot[a] - camera[a]) as f32);
            node.set_position(Vector3::new(at[0], at[1], at[2]));
            node.set_scale(Vector3::splat(scale as f32));
            node.set_visible(true);
            self.triangles += kept.triangles;
        }
    }

    /// Each level drawn this frame as its node has it: its number, its material's push and the node's size (a
    /// patch's cell, or how many times bigger a cut level's units are now): what the host's floor_pushes() adds to
    /// the built levels' for a test (tests/floor_order.gd)
    pub fn pushes(&self) -> Vec<(i64, f64, f64)> {
        let push = |node: &Gd<MeshInstance3D>| {
            node.get_material_override()
                .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
                .map_or(f64::NAN, |m| m.get_shader_parameter("push").try_to::<f64>().unwrap_or(f64::NAN))
        };
        let mut out = Vec::new();
        for (node, drawn) in self.slots.iter().flatten() {
            if let (true, Some(d)) = (node.is_visible(), drawn.d) {
                out.push((d, push(node), node.get_transform().basis.col_a().length() as f64));
            }
        }
        for ((d, _), kept) in &self.near {
            if let Some(node) = kept.node.as_ref().filter(|node| node.is_visible()) {
                out.push((*d, push(node), node.get_scale().x as f64));
            }
        }
        out
    }

    /// The levels drawn as patches this frame, each in a slot (a node of the map's, made when first wanted); the
    /// slots left over hidden. A patch cut at its face's sides takes a slot of the other kind (clipped()).
    pub fn place(&mut self, parent: &mut Node3D, map: &Map, placed: &[Placed]) {
        self.triangles = 0;
        self.cuts = 0;
        let mut used = [0usize; 2];
        for level in placed {
            // (the sides within a cell of the point: the engine's Lattice::sides)
            let keep = level.clip.map_or(0, |from| (0..4).filter(|&s| from[s] <= 1.0).fold(0u8, |bits, s| bits | 1 << s));
            let (mesh, triangles) = self.mesh(map, level.sides, level.radius, level.split, keep);
            self.triangles += triangles;
            let kind = level.clip.is_some() as usize;
            let slot = used[kind];
            used[kind] += 1;
            if slot == self.slots[kind].len() {
                let code = &self.shader_code;
                let shader = self.shaders[kind].get_or_insert_with(|| {
                    let mut shader = Shader::new_gd();
                    shader.set_code(&if kind == 1 { clipped(code) } else { code.clone() });
                    shader
                });
                let mut material = ShaderMaterial::new_gd();
                material.set_shader(&*shader);
                let floor = map.colors.floor;
                material.set_shader_parameter("floor_color", &Color::from_rgba(floor[0], floor[1], floor[2], floor[3]).to_variant());
                let mut node = MeshInstance3D::new_alloc();
                node.set_material_override(&material);
                parent.add_child(&node);
                self.slots[kind].push((node, Drawn::default()));
            }
            let (node, drawn) = &mut self.slots[kind][slot];
            let Some(material) = node.get_material_override() else { continue };
            let mut material = material.cast::<ShaderMaterial>();
            let now = Drawn { d: Some(level.d), patch: (level.sides, level.radius, level.split, keep), push: level.push, shown: level.shown };
            if drawn.patch != now.patch || drawn.d.is_none() {
                node.set_mesh(&mesh);
            }
            if drawn.d != now.d {
                // The level's colors by bar code (the map's table for it: each paint's core, strip and mean)
                let mut table = PackedVector3Array::new();
                for color in map.level_colors(level.d).iter().take(TABLE) {
                    table.push(Vector3::new(color[0], color[1], color[2]));
                }
                table.resize(TABLE);
                material.set_shader_parameter("table", &table.to_variant());
            }
            if drawn.push != now.push || drawn.d.is_none() {
                material.set_shader_parameter("push", &level.push.to_variant());
            }
            if drawn.shown != now.shown || drawn.d.is_none() {
                material.set_shader_parameter("shown", &level.shown.to_variant());
            }
            if let Some(sides) = level.clip {
                // (a side too far to matter as far as a float goes)
                let side = |x: f64| x.clamp(-1e30, 1e30) as f32;
                material.set_shader_parameter("face_sides", &Vector4::new(side(sides[0]), side(sides[1]), side(sides[2]), side(sides[3])).to_variant());
                material.set_shader_parameter("triangle_face", &(level.sides == 3).to_variant());
            }
            *drawn = now;
            node.set_transform(level.transform);
            node.set_visible(true);
        }
        for kind in 0..2 {
            for (node, _) in self.slots[kind].iter_mut().skip(used[kind]) {
                node.set_visible(false);
            }
        }
    }

}
