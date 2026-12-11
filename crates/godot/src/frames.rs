//! A surface map's 3D frames in Godot (the add-on's parts.py on a flat-faced map): posts on a level's lattice points
//! and beams or arches on the edges between them, a level of them for each scale the drone sees, from the finest
//! (cells "fine" times under the drone's height) to those whose cells are exact_from drone heights. Each level is built
//! round the lattice point below the drone out to "build" of its cells (the coarsest kept whole when it's small; the
//! host's Detail times that, and every level alike less far when they'd draw more pieces than the host's budget), on
//! the main thread within the add-on's budget a tick as Blender builds a flat map's, rated by the core's
//! frames::due(), and drawn as instances of its pieces' solids (its posts' and its beams' MultiMeshes, in chunks the
//! view culls; each piece in the coarsest of its solid's levels of detail the host's limit allows from wherever the
//! drone comes before the level's built again) placed by one transform, exact from the anchor at any depth. With no
//! fade (every one of the exported maps) every piece stands, as in Blender.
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
//! A sphere map's (ErSphere: the add-on's parts_sphere.py on the cube, with parts_ico.py on the icosahedron) the same
//! way again, with the engine's calls for its layout (the third lattice kind, [`Lattice::Sphere`]; the two layouts'
//! calls differ only in their chart's, so [`SphereWorld`] matches on the world once for each and the scheduling is the
//! same): a level's cells measured at the anchor in batches and kept by world text (cell_sizes, [`SphereKept`]), its
//! pieces built round the lattice point nearest the point below the camera (sphere_pieces::build,
//! sphere_ico_pieces::build) on the level builder's thread, its giant levels' windows (sphere_giants::build,
//! sphere_ico_giants::build) on theirs, each thread with a world of its own made from the text and its placers (the
//! decimal places a coarse level's point is put at), and a build of another world placed by its layout's transform:
//! exact from the two anchors, so a loop or a recenter doesn't move a piece. The pieces come out as a cells map's too.
//!
//! A worker's builds (a substitution map's, a smooth map's: the add-on's too) are led as the add-on's: round where the
//! drone will be when the build lands (its wait, measured asked to taken) and on along its flight as far as the camera
//! looks that way; and with the host's View Reach on, built out to the map's "ahead" cells in place of "build" (the
//! add-on's view reach, there always on: its aim() shows of them what the camera sees, here the view culls the
//! level's chunks).
//!
//! A level's build still waiting for the builder's thread is asked again round the newer point once the drone has gone a
//! share of its reach (map::FRESH) from where it was asked, in place in the queue (the add-on's replace).
//!
//! Not yet: a fade's sinking.

use crate::map::Map;
use crate::map::{field, number};
use crate::mesh_data::{MeshBuilder, MeshData};
use eternal_return_engine::below::{Below, World, below};
use eternal_return_engine::chart::{Chart, V3};
use eternal_return_engine::frames as due;
use eternal_return_engine::layout::Solids;
use eternal_return_engine::levels::{self, Levels};
use eternal_return_engine::mesh::{Key, Mesh, Whole};
use eternal_return_engine::mesh_giants::{self, GiantShape};
use eternal_return_engine::mesh_pieces::{self, Pieces};
use eternal_return_engine::motion::Motion;
use eternal_return_engine::settle;
use eternal_return_engine::smooth::Stop;
use eternal_return_engine::solids::{Measures, Piece};
use eternal_return_engine::sphere_ico::{self, IcoWorld};
use eternal_return_engine::sphere_ico_pieces::{self, IcoLazyPlacer, Icosahedron};
use eternal_return_engine::sphere_pieces::{self, Cube, LazyPlacer};
use eternal_return_engine::sphere_plan::Below as CubeBelow;
use eternal_return_engine::sphere_world::{self as cube_world, World as CubeWorld};
use eternal_return_engine::{sphere_giants, sphere_ico_giants, sub_giants, sub_pieces};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, ImporterMesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, Shader, ShaderMaterial,
};
use godot::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Instant;

/// A level's instances in grid() x grid() chunks of each kind across the surface (write()): the more of them, the
/// fewer pieces drawn that the camera doesn't see (a chunk is culled whole or not at all), in more draw calls. Set
/// before a map is loaded (a test's --frames-grid: the slots made then keep their count).
static GRID: AtomicUsize = AtomicUsize::new(3);

fn grid() -> usize {
    GRID.load(Ordering::Relaxed)
}

/// The chunks a side from now on (1 to 16): for the maps loaded after
pub fn set_grid(chunks: usize) {
    GRID.store(chunks.clamp(1, 16), Ordering::Relaxed);
}

/// A headset eye's pixels a radian (20 a degree), which the level of detail's error is told in
const PIXELS_A_RADIAN: f64 = 1146.0;

/// The host's Plainer Far Arches: the pixels of a headset's eye a coarser solid's surface may be off from the full
/// one's (Here::lod). A headset's GPU goes with the triangles sent (some 4 ms a million, 2026-12-04), and a plane map's
/// are mostly its pieces a little way off, 128 to 256 pixels across: at 14 the beam's 56 triangles of its 112 stand
/// from some 4.5 of its lengths away, under some 256 pixels across ("visibly more angular there").
pub const FAR_PIXELS: f64 = 14.0;

/// The angle (radians) a coarser solid's error may fill on the screen at so many pixels; 0: full detail everywhere
fn detail_angle(pixels: f64) -> f64 {
    if pixels > 0.0 { pixels / PIXELS_A_RADIAN } else { 0.0 }
}

/// Vertices whose normals are within this angle count as one surface when a solid's levels of detail are made (the
/// importer's own, as the scenes' meshes: scene.rs)
const DETAIL_MERGE_ANGLE: f32 = 60.0;

/// An instance's floats in a MultiMesh's buffer: its 3 x 4 transform, then its custom data (its bend: instances())
const INSTANCE_FLOATS: usize = 16;
/// A beam's mesh is cut into this many lengths so the shader can bend it to follow the floor: two, its middle on the
/// floor, each half a chord of the bend's parabola, off it by an eighth of the bend at most (a smooth knot's coarsest
/// beams bend some 8% of their length: 1% off). Four cut every beam into some three times its triangles and took a
/// dive on the knot from 50 frames a second to 38 on the Mac; two meshes a beam, cut and not (the cut only where its
/// bend would show), doubled its draws and saved nothing
const BEAM_LENGTHS: usize = 2;

/// mesh (a beam's, its x from post to post 0 to 1) cut at x = 1 / BEAM_LENGTHS, 2 / BEAM_LENGTHS, ...: each triangle
/// across a cut split at it, its corners' normals and colors carried along, so the shader's bend (a parabola along
/// x) bends the whole beam and not only its ends
fn sliced(mesh: &Gd<ArrayMesh>) -> Gd<ArrayMesh> {
    if mesh.get_surface_count() == 0 {
        return mesh.clone();
    }
    let arrays = mesh.surface_get_arrays(0);
    let corners: PackedVector3Array = arrays.at(ArrayType::VERTEX.ord() as usize).to();
    let normals: PackedVector3Array = arrays.at(ArrayType::NORMAL.ord() as usize).to();
    let colors: PackedColorArray = arrays.at(ArrayType::COLOR.ord() as usize).to();
    let index: PackedInt32Array = arrays.at(ArrayType::INDEX.ord() as usize).to();
    let (c, n, k, ix) = (corners.as_slice(), normals.as_slice(), colors.as_slice(), index.as_slice());
    let cuts: Vec<f32> = (1..BEAM_LENGTHS).map(|i| i as f32 / BEAM_LENGTHS as f32).collect();
    let (mut oc, mut on, mut ok, mut oi): (Vec<Vector3>, Vec<Vector3>, Vec<Color>, Vec<i32>) = (vec![], vec![], vec![], vec![]);
    type Corner = (Vector3, Vector3, Color);
    let lerp = |a: &Corner, b: &Corner, t: f32| -> Corner {
        (a.0 + (b.0 - a.0) * t, (a.1 + (b.1 - a.1) * t).normalized(), a.2.lerp(b.2, t as f64))
    };
    // A polygon's part on one side of x = at (keep: the side x >= at if above, else x <= at)
    let clip = |poly: &[Corner], at: f32, above: bool| -> Vec<Corner> {
        let inside = |p: &Corner| if above { p.0.x >= at } else { p.0.x <= at };
        let mut out = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (&poly[i], &poly[(i + 1) % poly.len()]);
            if inside(a) {
                out.push(*a);
            }
            if inside(a) != inside(b) {
                out.push(lerp(a, b, (at - a.0.x) / (b.0.x - a.0.x)));
            }
        }
        out
    };
    for t in ix.chunks_exact(3) {
        let tri: Vec<Corner> = t.iter().map(|&i| (c[i as usize], n[i as usize], k[i as usize])).collect();
        let (lo, hi) = tri.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0.x), hi.max(p.0.x)));
        // (each slab between two cuts, the first and the last open-ended; a triangle within one kept whole)
        let mut edges: Vec<f32> = vec![f32::NEG_INFINITY];
        edges.extend(cuts.iter().copied());
        edges.push(f32::INFINITY);
        for slab in edges.windows(2) {
            if hi <= slab[0] || lo >= slab[1] {
                continue;
            }
            let mut poly = tri.clone();
            if lo < slab[0] {
                poly = clip(&poly, slab[0], true);
            }
            if hi > slab[1] {
                poly = clip(&poly, slab[1], false);
            }
            if poly.len() < 3 {
                continue;
            }
            let base = oc.len() as i32;
            for p in &poly {
                oc.push(p.0);
                on.push(p.1);
                ok.push(p.2);
            }
            for i in 1..poly.len() as i32 - 1 {
                oi.extend([base, base + i, base + i + 1]);
            }
        }
    }
    crate::array_mesh(oc, on, ok, oi)
}

/// One of a solid's levels of detail: its mesh (the full solid's vertices, fewer triangles over them) and how far its
/// surface is from the full one's at most (the solid's own units; 0 for the full one)
struct Detail {
    error: f64,
    mesh: Gd<ArrayMesh>,
}

/// A solid's levels of detail, the full one first, each coarser after: Godot's importer's (meshoptimizer's, as the
/// scenes' meshes get), kept apart as meshes of their own, since a MultiMesh's pieces are the frames' to choose for:
/// Godot would pick one for a whole chunk by its box, not by its pieces' size.
fn details(solid: &Solid) -> Vec<Detail> {
    let full = crate::array_mesh(
        solid.corners.clone(),
        solid.normals.clone(),
        solid.colors.clone(),
        solid.indices.clone(),
    );
    let mut made = vec![Detail { error: 0.0, mesh: full.clone() }];
    if solid.indices.len() < 3 {
        return made;
    }
    let mut importer = ImporterMesh::new_gd();
    importer.add_surface(PrimitiveType::TRIANGLES, &full.surface_get_arrays(0));
    importer.generate_lods(DETAIL_MERGE_ANGLE, 0.0, &VarArray::new());
    let arrays = importer.get_surface_arrays(0);
    let mut fewest = solid.indices.len();
    for k in 0..importer.get_surface_lod_count(0) {
        let indices = importer.get_surface_lod_indices(0, k);
        let error = importer.get_surface_lod_size(0, k) as f64;
        // (each must save something over the one before to be worth a change of mesh)
        if indices.len() < 3 || indices.len() * 4 > fewest * 3 || !(error > 0.0) {
            continue;
        }
        fewest = indices.len();
        let mut with = arrays.clone();
        with.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
        let mut mesh = ArrayMesh::new_gd();
        mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &with);
        made.push(Detail { error, mesh });
    }
    made
}

/// The pieces' material: their colors (linear, as the add-on's), lit, both sides (a solid's open caps); the headset's
/// fog in it (the Godot project's fog.gdshaderinc)
const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
#include \"res://fog.gdshaderinc\"
void vertex() {
    // An instanced piece (alpha 1) bent to follow the floor between its posts: its middle lifted by its bend (the
    // instance's custom x, its own z units), the parabola 4 x (1 - x) along its x from post to post
    float bend = INSTANCE_CUSTOM.x;
    if (COLOR.a > 0.75 && bend != 0.0) {
        float x = VERTEX.x;
        VERTEX.z += bend * 4.0 * x * (1.0 - x);
        float slope = bend * 4.0 * (1.0 - 2.0 * x);
        NORMAL = normalize(vec3(NORMAL.x - slope * NORMAL.z, NORMAL.y, NORMAL.z));
    }
    // UNDER
}
void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = COLOR.rgb * fog.tint;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
    FOG = fog.fog;
}
";

/// The frames seen from under the surface they stand on (the camera inside the body, Frames::set_under()): each
/// piece drawn up to its own ground, the height 0 of its own units, and no further. What stands over the ground is on
/// the floor's far side from there and what's sunk under it reaches through: where a frame is cut is the frame's own,
/// the same from any distance (the floor's depth, the map's surface as it's drawn, is off the true one by a share of
/// the distance: it cut the frames at a line that moved as the drone came near). Done in what's drawn, not in the
/// pixels: an instanced piece's mesh is its solid's part under the ground alone (under_mesh(), in place of its levels
/// of detail: a ring, a sill, a few triangles), and a giant level's faces, cut at the ground as the map loads
/// (cut_at_ground()) and told apart by their colors' alpha, have those over it drawn to a point by this shader. (A
/// discard on each pixel's height did the same and cost the headset 2.3 ms of GPU a frame from inside the knot, 67
/// frames a second down to 63: with a discard its GPU tests no depth before the shader, and every pixel of every
/// frame behind the floor ran it. 7 December 2026.)
fn under_shader() -> String {
    SHADER.replacen("    // UNDER", "    if (COLOR.a > 0.25 && COLOR.a < 0.75) { VERTEX = vec3(0.0); }", 1)
}

/// A solid's part under its ground (z <= 0 of its own units) as a mesh, none if it has none: its triangles cut at the
/// ground, each part with its face's normal and color (a face lying in the ground itself left out: a lid on the
/// floor)
fn under_mesh(solid: &Solid) -> Option<Gd<ArrayMesh>> {
    let mut part = Solid::default();
    for t in solid.indices.chunks_exact(3) {
        let corners = [0, 1, 2].map(|k| solid.corners[t[k] as usize]);
        let mut polygon: Vec<Vector3> = Vec::new();
        for i in 0..3 {
            let (a, b) = (corners[i], corners[(i + 1) % 3]);
            if a.z <= 0.0 {
                polygon.push(a);
            }
            if (a.z < 0.0 && b.z > 0.0) || (a.z > 0.0 && b.z < 0.0) {
                let share = a.z / (a.z - b.z);
                polygon.push(Vector3::new(a.x + share * (b.x - a.x), a.y + share * (b.y - a.y), 0.0));
            }
        }
        if polygon.len() < 3 || polygon.iter().all(|p| p.z == 0.0) {
            continue;
        }
        let base = part.corners.len() as i32;
        for p in &polygon {
            part.corners.push(*p);
            part.normals.push(solid.normals[t[0] as usize]);
            part.colors.push(solid.colors[t[0] as usize]);
        }
        for k in 1..polygon.len() as i32 - 1 {
            part.indices.extend([base, base + k, base + k + 1]);
        }
    }
    (!part.indices.is_empty()).then(|| crate::array_mesh(part.corners, part.normals, part.colors, part.indices))
}

/// A giant level's face's colors' alpha: under its piece's ground, over it (under_shader())
const UNDER_ALPHA: f32 = 0.0;
const OVER_ALPHA: f32 = 0.5;

/// The giant levels' faces cut at their pieces' ground (z = 0 of a piece's own units): a face that crosses it is two,
/// the part under it and the part over, the second's piece told by its index past the pieces' count (giant_mesh()
/// reads it back), so that a giant level, one mesh of faces in the map's units, can be drawn up to the ground from
/// under the surface as its instanced pieces are (under_shader()). The faces are convex (a side's quad, a cap's
/// triangle) and so are their parts; two faces that share an edge are cut at the same point of it.
fn cut_at_ground(shape: &mut eternal_return_engine::pieces::Shape, pieces: usize) {
    for kind in &mut shape.kinds {
        let (faces, index) = (std::mem::take(&mut kind.faces), std::mem::take(&mut kind.index));
        for (face, piece) in faces.into_iter().zip(index) {
            let low = face.iter().map(|c| c[2]).fold(f64::INFINITY, f64::min);
            let high = face.iter().map(|c| c[2]).fold(f64::NEG_INFINITY, f64::max);
            let over = if piece < 0 { piece } else { piece + pieces as i64 };
            if high <= 0.0 || low >= 0.0 {
                kind.index.push(if high <= 0.0 { piece } else { over });
                kind.faces.push(face);
                continue;
            }
            for (side, piece) in [(-1.0, piece), (1.0, over)] {
                // (the corners on this side of the ground, and where each edge that crosses it does)
                let mut part = Vec::new();
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    if side * a[2] >= 0.0 {
                        part.push(a);
                    }
                    if (a[2] < 0.0 && b[2] > 0.0) || (a[2] > 0.0 && b[2] < 0.0) {
                        let t = a[2] / (a[2] - b[2]);
                        part.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), 0.0]);
                    }
                }
                if part.len() >= 3 {
                    kind.faces.push(part);
                    kind.index.push(piece);
                }
            }
        }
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
    /// How far any piece's corner reaches from where its distance is measured (parts.Shape.reach's most), and each
    /// kind's (its sizes)
    pub reach: f64,
    pub reaches: [f64; 2],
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
                // (alpha 1: an instanced piece, not a giant level's face: under_shader())
                let color = Color::from_rgba(c[0], c[1], c[2], 1.0);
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
        reaches: measures.reach,
        posts: pieces.iter().any(|p| p.kind == 0),
        beams: pieces.iter().any(|p| p.kind == 1),
        giant: {
            let mut giant = GiantShape::of(&pieces);
            cut_at_ground(&mut giant.shape, pieces.len());
            giant
        },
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

/// Diving, the levels wanted within this long are built before they are (parts.EARLY_TIME), this many at most
/// (parts.EARLY_MOST)
const EARLY_TIME: f64 = 0.4;
const EARLY_MOST: usize = 2;
/// The furthest ahead of a dive a level is built early (s), and how many builds' times a build asked now takes to
/// land (the builder is partway through one when it's asked)
const EARLY_HORIZON: f64 = 4.0;
const LANDING_BUILDS: f64 = 1.5;

/// The level builder's threads (LevelBuilder::new())
const BUILDERS: usize = 1;

fn builders() -> usize {
    static ASKED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| {
        crate::user_args()
            .iter()
            .find_map(|a| a.strip_prefix("--builders=").and_then(|n| n.parse().ok()))
            .filter(|&n: &usize| (1..=8).contains(&n))
            .unwrap_or(BUILDERS)
    })
}

/// How far ahead of a dive the levels are built early at least (s): the add-on's EARLY_TIME
fn early_time() -> f64 {
    // (a test's: --no-early among the run's arguments builds none early, for a flight flown both ways)
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| crate::user_args().iter().any(|a| a == "--no-early")) { 0.0 } else { EARLY_TIME }
}

/// A level's build longer than this (s) is said in the log (the builder's thread: "SLOW BUILD")
const SLOW_BUILD: f64 = 0.3;
/// Levels whose cells are measured at a time going finer (parts.LEVEL_BATCH): a level's size is the same to the last
/// bits only in the same batch, so the batches are the add-on's
const LEVEL_BATCH: i64 = 8;
/// A sphere's level whose cells are more than this many powers of 2 of a unit has no size in floats (the add-on's
/// cell_sizes() raises): never measured, its cells taken as infinite
const FLOAT_LEVELS: i64 = 1000;
/// A sphere's giant level whose window is more than this many of its cells (by the add-on's measure in add_levels(),
/// from the finest level's cells) isn't asked of its layout's giants: next to a cube corner the chart pinches the
/// finest level's cells and a coarse level's window came to 1e13 of its cells, a lattice no walk finishes (the add-on's
/// MemoryError). Its window is taken in with no faces. (The icosahedron's corners pinch too, less: the same guard.)
const GIANT_CELLS_MOST: f64 = 64.0;

/// How much further than asked an icosahedron's level is walked (its cells): the flat icosahedron's places are
/// irrational floats, so a lattice point exactly a whole radius from the point a level is built round (on an edge
/// through it, or at a corner) is in or out by the rounding of the walk's sums, which the add-on makes in another
/// order. Half a cell further no point is at the radius, and a level's pieces are the add-on's walked as far
/// (tools/sphere_frames_compare.py walks them so). The pieces keep the radius asked: frames::due builds a level again
/// whose radius isn't the one it wants, and told the walk's, it asked for every level again every tick.
const ICO_TIE: f64 = 0.5;

/// The cube a cube sphere map's frames stand on, one for the process (it keeps the whole lattices of its coarse levels)
fn cube() -> &'static Cube {
    static CUBE: OnceLock<Cube> = OnceLock::new();
    CUBE.get_or_init(Cube::new)
}

/// The icosahedron an icosahedron sphere map's frames stand on, one for the process (as the cube)
fn ico() -> &'static Icosahedron {
    static ICO: OnceLock<Icosahedron> = OnceLock::new();
    ICO.get_or_init(Icosahedron::new)
}

/// A sphere map's layout, told by its world's text (the icosahedron's starts with its name, as the add-on's): what the
/// frames' tick asks of it that needs no world
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Cube,
    Ico,
}

impl Layout {
    fn of(text: &str) -> Layout {
        if text.split_whitespace().next() == Some(sphere_ico::LAYOUT) { Layout::Ico } else { Layout::Cube }
    }

    /// The level whose cells are about a unit at the anchor of a world of n (SphereLattice.unit_level(): the cube's
    /// cells are 2N / 2^level units, the icosahedron's N / 2^level)
    fn unit_level(self, n: i64) -> i64 {
        n + match self {
            Layout::Cube => cube_world::LEVEL_SHIFT,
            Layout::Ico => sphere_ico::LEVEL_SHIFT,
        }
    }

    /// The first level's radius in cells (SphereLattice.first_radius()): every point if it's kept whole, else build
    fn first_radius(self, level: i64, build: f64) -> f64 {
        match self {
            Layout::Cube => cube().first_radius(level, build),
            Layout::Ico => ico().first_radius(level, build),
        }
    }
}

/// The engine's error as the frames' warnings say it
fn stop_text(stop: Stop) -> String {
    match stop {
        Stop::Bad(why) => why,
        other => format!("{other:?}"),
    }
}

/// A sphere map's world of either layout, made from its text: the cube's (sphere_world) or the icosahedron's
/// (sphere_ico), and the engine's calls the frames make in it, each layout's function of the same name (sphere_pieces
/// and sphere_giants on the cube, sphere_ico_pieces and sphere_ico_giants on the icosahedron), as the add-on's
/// SphereLattice calls its chart's
enum SphereWorld {
    Cube(CubeWorld),
    Ico(IcoWorld),
}

/// A world's decimal placer, of its layout (made the first time a point is put with it). A thread keeps a few, one for
/// each digits asked: their size doesn't matter.
#[allow(clippy::large_enum_variant)]
enum Placer {
    Cube(LazyPlacer),
    Ico(IcoLazyPlacer),
}

impl Placer {
    fn digits(&self) -> usize {
        match self {
            Placer::Cube(placer) => placer.digits,
            Placer::Ico(placer) => placer.digits,
        }
    }
}

impl SphereWorld {
    /// The world a text holds, or None if it isn't a sphere's world
    fn from_text(text: &str, rho: f64) -> Option<SphereWorld> {
        match Layout::of(text) {
            Layout::Cube => CubeWorld::from_text(text, rho).map(SphereWorld::Cube),
            Layout::Ico => IcoWorld::from_text(text, rho).map(SphereWorld::Ico),
        }
    }

    /// Levels' cells at the anchor (map units), measured together (cell_sizes()), or None where they can't be placed
    fn cell_sizes(&mut self, levels: &[i64]) -> Option<Vec<f64>> {
        match self {
            SphereWorld::Cube(world) => sphere_pieces::cell_sizes(world, levels),
            SphereWorld::Ico(world) => sphere_ico_pieces::cell_sizes(world, levels),
        }
    }

    /// Where the map of the world of text `then` is in this one's: its origin and how much bigger map units are now
    /// (transform())
    fn transform(&mut self, then: &str) -> Option<(V3, f64)> {
        match self {
            SphereWorld::Cube(world) => sphere_pieces::transform(world, then),
            SphereWorld::Ico(world) => sphere_ico_pieces::transform(world, then),
        }
    }

    /// A placer for the drone h map units over the sphere (its digits for the world's depth and that height)
    fn placer(&self, h: f64) -> Placer {
        match self {
            SphereWorld::Cube(world) => Placer::Cube(LazyPlacer::new(world.n, world.rho, h)),
            SphereWorld::Ico(world) => Placer::Ico(IcoLazyPlacer::new(world.n, world.rho, h)),
        }
    }

    /// A level's pieces round the lattice point nearest the point below the camera q (map units), out to radius of its
    /// cells (the icosahedron's walked ICO_TIE further), and that point's key (center() then build())
    fn build(
        &mut self,
        placer: &mut Placer,
        frames: &FramesMap,
        q: V3,
        level: i64,
        radius: f64,
    ) -> Result<(Pieces, Key), String> {
        let (solids, posts, beams) = (&frames.solids, frames.posts, frames.beams);
        match (self, placer) {
            (SphereWorld::Cube(world), Placer::Cube(placer)) => {
                let below = CubeBelow::new(world, q).ok_or("no point below the drone")?;
                let center = cube().center(world, &below, level).ok_or("no lattice point below the drone")?;
                let pieces = sphere_pieces::build(cube(), world, level, &center, radius, solids, posts, beams, placer)
                    .map_err(stop_text)?;
                Ok((pieces.built, center))
            }
            (SphereWorld::Ico(world), Placer::Ico(placer)) => {
                let below = sphere_ico_pieces::Below::new(world, q).ok_or("no point below the drone")?;
                let center = ico().center(world, &below, level).ok_or("no lattice point below the drone")?;
                let reach = radius + ICO_TIE;
                let mut built =
                    sphere_ico_pieces::build(ico(), world, level, &center, reach, solids, posts, beams, placer)
                        .map_err(stop_text)?
                        .built;
                built.radius = radius;
                Ok((built, center))
            }
            _ => Err("a placer of the other layout".into()),
        }
    }

    /// The giant levels' faces in their windows round the camera (map units; levels: (level, window, its cells' size),
    /// coarsest first), as the add-on's add_levels() and exact_build() work them out
    fn giants(
        &mut self,
        placer: &mut Placer,
        giant: &GiantShape,
        camera: V3,
        h: f64,
        view: f64,
        levels: &[(i64, f64, f64)],
    ) -> Result<Vec<mesh_giants::Level>, String> {
        match (self, placer) {
            (SphereWorld::Cube(world), Placer::Cube(placer)) => {
                sphere_giants::build(cube(), world, camera, camera, h, view, levels, giant, placer)
            }
            (SphereWorld::Ico(world), Placer::Ico(placer)) => {
                sphere_ico_giants::build(ico(), world, camera, camera, h, view, levels, giant, placer)
            }
            _ => return Err("a placer of the other layout".into()),
        }
        .map_err(stop_text)
    }
}

/// A lattice point's key as the add-on's recorders write it: its kind (0 a mesh corner, 1 on an edge, 2 inside a
/// face) and its numbers
fn key_text(key: &Key) -> Vec<String> {
    match key {
        Key::Vertex(v) => vec!["0".into(), v.to_string(), "0".into(), "0".into()],
        Key::Edge(e, t) => vec!["1".into(), e.to_string(), t.to_string(), "0".into()],
        Key::Face(f, i, j) => vec!["2".into(), f.to_string(), i.to_string(), j.to_string()],
    }
}

/// What a sphere map's frames keep on the frame's thread between ticks (the add-on's module-level caches): the world of
/// the last text asked in (made from the text; its charts filled as they're asked), each level's cells measured in it
/// (kept as measured: measured again in another batch, a size differs in the last bits), and the clock the drone's
/// motion over the sphere is timed by. Its own world, not the sphere node's: what it fills is the frames' only.
pub struct SphereKept {
    world: RefCell<Option<(String, SphereWorld)>>,
    sizes: RefCell<(String, BTreeMap<i64, f64>)>,
    clock: Instant,
}

impl Default for SphereKept {
    fn default() -> SphereKept {
        SphereKept {
            world: RefCell::new(None),
            sizes: RefCell::new((String::new(), BTreeMap::new())),
            clock: Instant::now(),
        }
    }
}

impl SphereKept {
    /// f of the world of text (made if it's another's than the last), or None if the text isn't a sphere's world
    fn with_world<T>(&self, text: &str, rho: f64, f: impl FnOnce(&mut SphereWorld) -> T) -> Option<T> {
        let mut kept = self.world.borrow_mut();
        if kept.as_ref().is_none_or(|(t, _)| t != text) {
            *kept = Some((text.to_string(), SphereWorld::from_text(text, rho)?));
        }
        kept.as_mut().map(|(_, world)| f(world))
    }

    /// Levels' cells in the world of text measured together, those not yet (cell_sizes(); a level past a float's range
    /// infinite, unmeasured; a batch that can't be placed, each level again alone, NaN if it can't be)
    fn measure(&self, text: &str, rho: f64, n: i64, levels: &[i64]) {
        let mut sizes = self.sizes.borrow_mut();
        if sizes.0 != text {
            *sizes = (text.to_string(), BTreeMap::new());
        }
        let mut batch: Vec<i64> = levels.iter().copied().filter(|l| !sizes.1.contains_key(l)).collect();
        batch.sort();
        batch.dedup();
        for &level in &batch {
            if n - level > FLOAT_LEVELS || level < 0 {
                sizes.1.insert(level, f64::INFINITY);
            }
        }
        batch.retain(|l| !sizes.1.contains_key(l));
        if batch.is_empty() {
            return;
        }
        match self.with_world(text, rho, |world| world.cell_sizes(&batch)).flatten() {
            Some(measured) => sizes.1.extend(batch.iter().copied().zip(measured)),
            None => {
                for level in batch {
                    let alone = self.with_world(text, rho, |world| world.cell_sizes(&[level])).flatten();
                    sizes.1.insert(level, alone.and_then(|s| s.first().copied()).unwrap_or(f64::NAN));
                }
            }
        }
    }

    /// A level's cells where the drone is (map units), measured if it isn't yet with the LEVEL_BATCH levels from it
    /// (parts.wanted_levels()'s batches, going finer)
    fn size(&self, text: &str, rho: f64, n: i64, level: i64) -> f64 {
        let known = {
            let sizes = self.sizes.borrow();
            if sizes.0 == text { sizes.1.get(&level).copied() } else { None }
        };
        known.unwrap_or_else(|| {
            self.measure(text, rho, n, &(level..level + LEVEL_BATCH).collect::<Vec<_>>());
            self.sizes.borrow().1.get(&level).copied().unwrap_or(f64::NAN)
        })
    }

    /// Where the map of the world of text `then` is in today's (text): its origin then and how much bigger map units are
    /// now (its layout's transform())
    pub fn transform(&self, text: &str, rho: f64, then: &str) -> Option<(V3, f64)> {
        self.with_world(text, rho, |world| world.transform(then)).flatten()
    }
}

/// A builder thread's sphere world and its placers: the world of the last text asked in (made from it, its charts
/// filled as they're asked: a thread's own) and its placers by digits (a placer works its directions out once, so
/// one made for every build would work them out again)
#[derive(Default)]
struct SphereWorlds {
    world: Option<(String, SphereWorld)>,
    placers: Vec<(usize, Placer)>,
}

impl SphereWorlds {
    /// The world of text and its placer for the drone h map units over the sphere
    fn get(&mut self, text: &str, rho: f64, h: f64) -> Result<(&mut SphereWorld, &mut Placer), String> {
        let SphereWorlds { world, placers } = self;
        if world.as_ref().is_none_or(|(t, _)| t != text) {
            let made = SphereWorld::from_text(text, rho).ok_or_else(|| format!("no sphere's world in {text:?}"))?;
            *world = Some((text.to_string(), made));
            placers.clear();
        }
        let (_, world) = world.as_mut().expect("made above");
        let placer = world.placer(h);
        let at = match placers.iter().position(|(digits, _)| *digits == placer.digits()) {
            Some(at) => at,
            None => {
                placers.push((placer.digits(), placer));
                placers.len() - 1
            }
        };
        Ok((world, &mut placers[at].1))
    }
}

/// A level's last build: the pieces (in their own units from the point built round), the world it was built in (a
/// surface map's, and its levels: a sphere's is its text) and where that world's map is in today's (for today's text:
/// offset, scale)
struct Built {
    pieces: Pieces,
    world: Option<Arc<World>>,
    levels: i64,
    placed: Option<(String, V3, f64)>,
    /// What it was built from (drawn()): its world's text, and on a substitution map the drone's foot it was built
    /// round (map units of that world) and the corner nearest it (its face and ring offset from the face's root), on a
    /// sphere the camera it was asked for (map units of that world) and the lattice point nearest the point below it
    text: String,
    foot: Option<V3>,
    corner: Option<(i64, [i64; 4])>,
    camera: Option<V3>,
    key: Option<Vec<String>>,
}

/// A level object's MultiMeshes (Slot.chunks): its posts' levels of detail, then its beams', each in grid() x grid()
/// chunks; a kind has as many levels of detail as the most any level color's solid of it has (details()), none for
/// a kind the map hasn't
#[derive(Clone, Copy)]
struct Bins {
    details: [usize; 2],
    grid: usize,
}

impl Bins {
    fn len(&self) -> usize {
        (self.details[0] + self.details[1]) * self.grid * self.grid
    }

    /// The bin of a kind's level of detail's chunk
    fn at(&self, kind: usize, detail: usize, chunk: usize) -> usize {
        (kind * self.details[0] + detail) * self.grid * self.grid + chunk
    }

    /// A bin's kind and level of detail
    fn of(&self, bin: usize) -> (usize, usize) {
        let detail = bin / (self.grid * self.grid);
        if detail < self.details[0] { (0, detail) } else { (1, detail - self.details[0]) }
    }
}

/// What a level's pieces' levels of detail are chosen by (instances()): each kind's levels of detail's errors (its
/// level color's solid's, the full one's 0 first), how far a piece's corners reach from where its distance is measured
/// (its sizes), the angle an error may fill (radians, 0: every piece in full), and how far from the point the level is
/// built round the camera may come before the level is built again (roam(): its cells)
#[derive(Clone)]
struct Choice {
    errors: [Vec<f64>; 2],
    reach: [f64; 2],
    limit: f64,
    roam: f64,
    bins: Bins,
}

/// A level object (the add-on's pool of them, "count"): the level it holds, its posts' and beams' instances, its build
struct Slot {
    level: Option<i64>,
    /// The level's node (its transform: where it is about the camera), and under it its instances: a MultiMesh for
    /// each of its bins (Bins: each kind's levels of detail, in grid() x grid() chunks of the level round the point it
    /// was built round)
    node: Gd<Node3D>,
    chunks: Vec<Gd<MultiMeshInstance3D>>,
    /// The pieces written in each bin (write())
    counts: Vec<usize>,
    /// The angle the instances were laid out for (Choice.limit): laid out again when it's changed
    limit: f64,
    /// Its level color's posts' solid among the meshes (its beams' next)
    solids: usize,
    /// The point its pieces' levels of detail were last chosen about, if not the one built round (a level kept
    /// whole, laid out again as the drone moves: its own units), and how far the drone's foot is from it (cells)
    laid: Option<V3>,
    laid_off: f64,
    built: Option<Built>,
    /// The world (text) its last build failed in: not asked again there
    failed: Option<String>,
}

/// The map's frames as drawn: the level objects, the boundary between the giant levels and the instanced ones, and the
/// last tick's numbers (stats())
pub struct Frames {
    /// The node's class, which its warnings name
    host: &'static str,
    /// The pieces' shader seen from over the surface and from under it (under_shader()); whether the camera is
    /// under it, and whether the frames are cut at their ground then (not for a test that shows what the cut is
    /// for: set_cut())
    shaders: [Gd<Shader>; 2],
    under: bool,
    grounded: bool,
    slots: Vec<Slot>,
    /// Each solid's levels of detail (details()), the full one first, and the level objects' bins for them
    meshes: Vec<Vec<Detail>>,
    /// Each solid's part under its ground (under_mesh()), drawn in place of every level of detail from under the
    /// surface
    under_meshes: Vec<Option<Gd<ArrayMesh>>>,
    bins: Bins,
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
    /// The instanced levels wanted this tick with nothing built yet (pieces_text()'s "unbuilt")
    pub unbuilt: usize,
    /// How many levels finer the finest wanted level is than the finest with something built (pieces_text()'s
    /// "behind": 0, the frames are with the drone)
    pub behind: i64,
    /// A level's build's time lately (s, the builder's thread's own: smoothed), what a dive's early levels are led by
    ran_mean: f64,
    /// How long the frames have been behind the drone since the map began (s: the ticks with behind over 0), and
    /// the sum of behind over that time (levels times s): pieces_text()'s, for a flight's log
    pub behind_time: f64,
    pub behind_sum: f64,
    behind_at: Option<Instant>,
    pub again: u64,
    /// Built levels hidden for a tick because their place about the camera isn't a number in Godot's floats (one built
    /// so many levels away that today's map can't say where it is), summed over the ticks: drawn()'s "unplaced". None
    /// met in any flight so far (sphere_frames_flight.gd fails on one): exact places would be owed if one were.
    pub unplaced: u64,
    /// The ticks' time (ms): all of them, the most a tick took, the most a build took and the last tick's
    pub ticks: u64,
    pub total_ms: f64,
    pub most_ms: f64,
    pub most_build_ms: f64,
    pub last_ms: f64,
    /// The last tick's writes of its instanced levels (ms)
    pub write_ms: f64,
    /// The budget's cut (budget_cut()): every instanced level built out to CUT_STEP^-cut of what Detail asks; the
    /// pieces the levels built would draw built as far as Detail asks (the last tick's estimate); and how many times
    /// the cut has changed
    cut: i32,
    pub unbudgeted: f64,
    pub cuts: u64,
}

impl Frames {
    /// The last tick's writes (ms): its instanced levels' and its giant levels' meshes
    pub fn writes_ms(&self) -> (f64, f64) {
        (self.write_ms, self.giants.write_ms)
    }

    /// The share of what Detail asks every instanced level is built out to (the budget's: 1 under it)
    pub fn reach_share(&self) -> f64 {
        CUT_STEP.powi(-self.cut)
    }

    /// The instanced pieces drawn, as the stats say them: with the budget's cut, how far the levels reach and what
    /// they'd draw without it
    pub fn pieces_text(&self) -> String {
        let pieces = if self.cut == 0 {
            format!("{} pieces", self.pieces)
        } else {
            format!(
                "{} pieces (reach x{:.2}, {:.0} without the budget, {} changes)",
                self.pieces,
                self.reach_share(),
                self.unbudgeted,
                self.cuts
            )
        };
        // (the levels wanted now with nothing built to show yet: the frames behind the drone, a flight's log's count)
        let pieces = if self.unbuilt > 0 { format!("{pieces}, {} unbuilt {} behind", self.unbuilt, self.behind) } else { pieces };
        // (and since the map began: how long behind, and levels times seconds)
        if self.behind_time > 0.0 {
            format!("{pieces}, behind for {:.1} s ({:.1} level s)", self.behind_time, self.behind_sum)
        } else {
            pieces
        }
    }
}

/// The budget's steps (Here::most): a level's reach this many times the next one's, the eighth root of 2 (its pieces
/// some 19% more). A changed reach builds every instanced level again (frames::due builds a level whose radius isn't
/// the one it asks for), so the reach moves only by whole steps, never with every tick's count; and finer than the
/// fourth root, the pieces drawn come nearer the budget (on average some 92% of it for 85%).
const CUT_STEP: f64 = 1.090_507_732_665_257_7;
/// A cut grows back a step only with this much of a step to spare (some 9% of the pieces), so a count at the edge of
/// a step (a level built round another point, a level more or less in a dive) doesn't move it back and forth
const CUT_ROOM: f64 = 0.5;
/// The most steps cut: a sixteenth of the reach
const CUT_MOST: i32 = 32;

/// The budget's cut (steps of CUT_STEP less reach) from cut, for most pieces drawn at most (0: no budget), when the
/// levels built as far as Detail asks would draw fixed pieces whatever their reach (those kept whole) and growing
/// pieces more that go with its square: the fewest steps that keep under most if it's over, and back toward none only
/// with CUT_ROOM of a step to spare
fn budget_cut(cut: i32, most: f64, fixed: f64, growing: f64) -> i32 {
    if !(most > 0.0 && growing > 0.0) {
        return 0;
    }
    // (the reach that would draw most, in steps; under none if it's over 1, infinite if the whole levels are over)
    let share = ((most - fixed).max(0.0) / growing).sqrt();
    let steps = -share.ln() / CUT_STEP.ln();
    let over = steps.ceil().clamp(0.0, CUT_MOST as f64) as i32;
    let room = (steps + CUT_ROOM).ceil().clamp(0.0, CUT_MOST as f64) as i32;
    cut.clamp(over, room)
}

/// What the tick needs of the map this frame: what the frames stand on, the world now (its text, and its level: a
/// surface map's levels, a sphere's n), the camera (map units), the drone's height over the surface and the clip end
/// (map units)
pub struct Here<'a> {
    pub on: Lattice<'a>,
    pub text: &'a str,
    pub levels: i64,
    pub camera: V3,
    /// The way the camera looks (a unit vector, the map's axes): what a build's lead along the flight goes by
    pub forward: V3,
    pub h: f64,
    pub clip_end: f64,
    /// The host's Detail (a share of 1): each level built out to that share of its cells
    pub detail: f64,
    /// The host's View Reach: whether a worker's levels are built out to the map's "ahead" (the add-on's view reach)
    pub reach: bool,
    /// The host's Pieces Most: the instanced pieces drawn at most at Detail 100% (at another Detail, times its square);
    /// 0: no limit
    pub most: f64,
    /// The pieces' level of detail: the pixels of a headset's eye a coarser solid's surface may be off from the full
    /// one's (the host's Plainer Far Arches: FAR_PIXELS; a test's --frames-lod); 0: every piece in full
    pub lod: f64,
    /// How many of a cells map's coarsest levels are kept whole, where they're small enough (the map's
    /// global_points): 1 is the coarsest alone, as the add-on keeps it
    pub whole: i64,
}

/// What a map's frames stand on: a surface map's mesh (its cells' lattice, or a substitution rule's tiles) or a
/// sphere's polyhedron, the cube or the icosahedron (the add-on's surface.MeshLattice and parts_sphere.SphereLattice)
pub enum Lattice<'a> {
    Surface(Surface<'a>),
    Sphere(Sphere<'a>),
}

/// A surface map's: its mesh and chart, the world now (k x k cells a level) and the point below the camera, a
/// substitution map's kept levels (the floor's: its workers', the tick's and the frames' builds' alike) and the tick's
/// clock they're told the time by
pub struct Surface<'a> {
    pub map: &'a Arc<Map>,
    pub mesh: &'a Mesh,
    pub world: &'a Arc<World>,
    pub k: i64,
    pub below: &'a Below,
    pub kept: &'a Arc<Levels>,
    pub clock: Instant,
}

/// A sphere map's (either layout: its world's text says which): its frames, the map units a unit, what the frame's
/// thread keeps of its worlds, and the point of the sphere straight below the camera (map units)
pub struct Sphere<'a> {
    pub frames: &'a Arc<FramesMap>,
    pub rho: f64,
    pub kept: &'a SphereKept,
    pub below: V3,
}

impl Here<'_> {
    /// The world as a surface map's kept levels are asked in
    fn levels_here<'b>(&'b self, surface: &'b Surface) -> levels::Here<'b> {
        levels::Here { text: self.text, world: surface.world, levels: self.levels }
    }

    /// Where a build's map is in today's ((offset, scale): its origin here, how much bigger its units are): a surface
    /// map's from the world it was built in (its levels), a sphere's from its world's text, exactly from the anchors
    fn place(&self, world: Option<&Arc<World>>, levels: i64, text: &str) -> Option<(V3, f64)> {
        match &self.on {
            Lattice::Surface(s) => {
                let (world, chart) = (world?, s.map.chart());
                s.map.asked(|| s.world.place_of(&chart, world, s.k, self.levels, levels)).ok()
            }
            Lattice::Sphere(s) => s.kept.transform(self.text, s.rho, text),
        }
    }
}

impl Frames {
    /// The giant levels drawn (those with faces), their window builds taken in and the longest one (ms)
    pub fn giant_stats(&self) -> (usize, u64, f64) {
        (self.giants.nodes.len(), self.giants.built, self.giants.most_ms)
    }

    /// What's drawn now (ErSurfaceMap.frames_drawn()): each instanced level shown with its posts and beams (and each
    /// kind's at each of its levels of detail, the full one first), each giant level drawn with its faces, the boundary
    /// between them, the builds' numbers, and the budget's share of the reach with the pieces there'd be without it
    /// Each beam drawn now of the instanced levels: its level, its length, and (map units) its ground's points at
    /// its first end, its middle straight, its middle bent as the shader bends it, its second end: a test of how
    /// it follows the floor
    pub fn beam_grounds(&self) -> Vec<(i64, f64, [V3; 4])> {
        let mut out = Vec::new();
        for s in self.slots.iter().filter(|s| s.node.is_visible()) {
            let (Some(level), Some(built)) = (s.level, s.built.as_ref()) else { continue };
            let Some((_, offset, scale)) = built.placed.as_ref() else { continue };
            let p = &built.pieces;
            for n in (0..p.kinds.len()).filter(|&n| p.kinds[n] == 1) {
                let (f, size, at) = (p.frames[n], p.sizes[n], p.places[n]);
                let bend = p.bends.get(n).copied().unwrap_or(0.0);
                let point = |x: f64, z: f64| -> V3 {
                    [0, 1, 2].map(|r| {
                        let local = at[r] + size * (f[3 * r] * x + f[3 * r + 2] * z);
                        offset[r] + scale * (p.origin[r] + p.scale * local)
                    })
                };
                out.push((level, scale * p.scale * size, [point(0.0, 0.0), point(0.5, 0.0), point(0.5, bend), point(1.0, 0.0)]));
            }
        }
        out
    }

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
                let mut details: [Vec<usize>; 2] = self.bins.details.map(|d| vec![0; d]);
                for (bin, count) in s.counts.iter().enumerate() {
                    let (kind, detail) = self.bins.of(bin);
                    details[kind][detail] += count;
                }
                Some(serde_json::json!({
                    "level": level, "posts": posts, "beams": p.kinds.len() - posts, "radius": radius, "details": details,
                    "laid_off": s.laid_off,
                    "world": built.text, "levels": built.levels, "foot": built.foot.map(|f| bits(&f)),
                    "corner": built.corner, "camera": built.camera.map(|c| bits(&c)), "key": built.key,
                    "origin": bits(&p.origin), "scale": p.scale.to_bits(),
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
            "shown": shown, "pieces": self.pieces, "reach_share": self.reach_share(), "unbudgeted": self.unbudgeted,
            "giants": giants, "boundary": self.boundary, "unplaced": self.unplaced + self.giants.unplaced,
            "windows": self.giants.built, "window_most_ms": self.giants.most_ms, "again": self.again,
            "build_most_ms": self.most_build_ms, "tick_most_ms": self.most_ms,
            "asked": self.builder.as_ref().map_or(0, |b| b.asked.len()), "window_asked": self.giants.pending,
        })
    }

    /// The level objects, made under parent (the map's node: Blender's axes), and the pieces' meshes; host the node's
    /// class, which the frames' warnings name
    pub fn new(map: &FramesMap, parent: &mut Gd<Node3D>, host: &'static str) -> Frames {
        let shaders = [SHADER.to_string(), under_shader()].map(|code| {
            let mut shader = Shader::new_gd();
            shader.set_code(&crate::material_code(&crate::looked(&code)));
            shader
        });
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shaders[0]);
        // (a beam's levels of detail cut across its length so the shader can bend it: refs are each level color's
        // posts then beams. A test's --uncut-beams: uncut, what the cut costs)
        let cut = !godot::classes::Os::singleton().get_cmdline_user_args().as_slice().iter().any(|a| a.to_string() == "--uncut-beams");
        let meshes: Vec<Vec<Detail>> = map
            .refs
            .iter()
            .enumerate()
            .map(|(r, solid)| {
                let made = details(solid);
                if r % 2 == 0 || !cut { made } else { made.into_iter().map(|d| Detail { error: d.error, mesh: sliced(&d.mesh) }).collect() }
            })
            .collect();
        let under_meshes: Vec<Option<Gd<ArrayMesh>>> = map
            .refs
            .iter()
            .enumerate()
            .map(|(r, solid)| under_mesh(solid).map(|m| if r % 2 == 0 { m } else { sliced(&m) }))
            .collect();
        // (a kind's levels of detail: the most of any level color's solid of it)
        let most = |kind: usize| meshes.iter().skip(kind).step_by(2).map(|d| d.len()).max().unwrap_or(0);
        let has = [map.posts, map.beams];
        let bins = Bins { details: [0, 1].map(|kind| if has[kind] { most(kind) } else { 0 }), grid: grid() };
        let slots = (0..map.count)
            .map(|_| {
                let mut node = Node3D::new_alloc();
                node.set_visible(false);
                parent.add_child(&node);
                let chunks = (0..bins.len())
                    .map(|_| {
                        let mut chunk = MultiMeshInstance3D::new_alloc();
                        chunk.set_visible(false);
                        let mut multimesh = MultiMesh::new_gd();
                        multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
                        // (each instance's bend to follow the floor: instances(), the shader's INSTANCE_CUSTOM)
                        multimesh.set_use_custom_data(true);
                        chunk.set_multimesh(&multimesh);
                        chunk.set_material_override(&material);
                        node.add_child(&chunk);
                        chunk
                    })
                    .collect();
                let counts = vec![0; bins.len()];
                Slot { level: None, node, chunks, counts, limit: 0.0, built: None, failed: None, solids: 0, laid: None, laid_off: 0.0 }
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
            host,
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
            unplaced: 0,
            landed: BTreeMap::new(),
            write_ms: 0.0,
        };
        Frames {
            host,
            shaders,
            under: false,
            grounded: true,
            slots,
            meshes,
            under_meshes,
            bins,
            wholes: Default::default(),
            boundary: None,
            giants,
            builder: None,
            shown: 0,
            pieces: 0,
            built: 0,
            unbuilt: 0,
            behind: 0,
            ran_mean: 0.05,
            behind_time: 0.0,
            behind_sum: 0.0,
            behind_at: None,
            again: 0,
            unplaced: 0,
            ticks: 0,
            total_ms: 0.0,
            most_ms: 0.0,
            most_build_ms: 0.0,
            last_ms: 0.0,
            write_ms: 0.0,
            cut: 0,
            unbudgeted: 0.0,
            cuts: 0,
        }
    }

    /// Whether the camera is under the surface the frames stand on (inside the body): they're drawn up to their own
    /// ground from there (under_shader())
    pub fn set_under(&mut self, under: bool) {
        if under != self.under {
            self.under = under;
            self.dress();
        }
    }

    /// Whether the frames are cut at their ground from under the surface (a test's: off, they're drawn whole from
    /// there too, behind the floor as far as its depth pushes leave them, as they were before)
    pub fn set_cut(&mut self, cut: bool) {
        if cut != self.grounded {
            self.grounded = cut;
            self.dress();
        }
    }

    /// The written levels' meshes and the giant levels' shader as the camera's side of the surface has them
    fn dress(&mut self) {
        let on = self.under && self.grounded;
        self.giants.material.set_shader(&self.shaders[on as usize]);
        for slot in &mut self.slots {
            for (b, chunk) in slot.chunks.iter_mut().enumerate() {
                if slot.counts[b] == 0 {
                    continue;
                }
                let (kind, detail) = self.bins.of(b);
                let Some(mut multimesh) = chunk.get_multimesh() else { continue };
                let over = self.meshes.get(slot.solids + kind).and_then(|d| d.get(detail));
                let under = self.under_meshes.get(slot.solids + kind).and_then(|m| m.as_ref());
                match (on, under, over) {
                    (true, Some(mesh), _) => {
                        multimesh.set_mesh(mesh);
                        chunk.set_visible(true);
                    }
                    (true, None, _) => chunk.set_visible(false),
                    (false, _, Some(solid)) => {
                        multimesh.set_mesh(&solid.mesh);
                        chunk.set_visible(true);
                    }
                    _ => {}
                }
            }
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
        let h = here.h;
        let window = map.window * here.clip_end;
        let exact_from = exact_ratio(map, window / h);
        // A substitution map's rule: its frames stand on its levels' tiles
        let rule = match &here.on {
            Lattice::Surface(s) => s.map.rule_floor.as_ref().map(|floor| floor.rule),
            Lattice::Sphere(_) => None,
        };
        // Each level's cells where the drone is (surface.cell_sizes()): at the anchor where the face folds flat there.
        // A rule's level's, its tiles' edge on the face below (parts_substitution's cell_sizes()), measured from the
        // level whose tiles are about a map unit at the anchor (its unit_level()), a level the rule's loop factor finer
        // than the next coarser. A sphere's measured at the anchor (parts_sphere's cell_sizes(): the chart changes
        // them smoothly and little between the anchor and the drone, which the anchor follows), from the level whose
        // cells are about a unit there (its layout's), measured alone as the add-on's are, 2 times the next finer's.
        let (from, ratio, size): (i64, f64, Box<dyn Fn(i64) -> f64 + '_>) = match (&here.on, rule) {
            (Lattice::Surface(s), Some(rule)) => {
                let (b, w) = (s.below, s.world);
                let edge = face_size(s.map, w.face);
                let level = ((w.rho * edge).ln() + here.levels as f64 * std::f64::consts::LN_2) / rule.log_loop;
                let unit = face_size(s.map, b.face);
                let (rho, levels) = (w.rho, here.levels);
                let size = move |level: i64| sub_pieces::cell_size(rule, rho, unit, levels, level);
                ((level.floor() as i64).max(0), rule.loop_factor, Box::new(size))
            }
            (Lattice::Surface(s), None) => {
                let (b, w) = (s.below, s.world);
                let mut unit = level_cell(s, b.face, &b.base.0, &b.base.1);
                if !(unit > 0.0 && unit.is_finite()) {
                    unit = level_cell(s, w.face, &w.u, &w.v);
                }
                let (k, levels) = (s.k as f64, here.levels);
                (here.levels, k, Box::new(move |level: i64| unit * k.powf((levels - level) as f64)))
            }
            (Lattice::Sphere(s), _) => {
                let unit = Layout::of(here.text).unit_level(here.levels);
                s.kept.measure(here.text, s.rho, here.levels, &[unit]);
                let (kept, text, rho, n) = (s.kept, here.text, s.rho, here.levels);
                (unit, 2.0, Box::new(move |level: i64| kept.size(text, rho, n, level)))
            }
        };
        let size = &*size;
        let mut wanted = wanted_levels(map, size, from, ratio, h, 2.0 * exact_from * h);
        let (first, kept_low) = (map.first, exact_from * h);
        // The levels kept whole stand however far off the drone is. By its height alone a level is wanted only
        // while its cells are 1 / fade[1] of the height or more (wanted_levels()), so past a few of the coarsest
        // cells' lengths every frame was gone at once, a whole map's, and the bare floor left (the user's, 7 December
        // 2026: "they disappear when the drone gets a certain distance away. i want them to always be visible").
        // They are built once and all of them stand already: from afar they are what the map looks like. So with the
        // drone above every level they are the levels wanted, and where the coarsest is wanted, so are the rest of
        // them. (Whole: the coarsest by its lattice's own rule, a cells map's next here.whole - 1 if small enough.)
        let kept_whole = |level: i64| -> bool {
            match (&here.on, rule) {
                (Lattice::Surface(s), None) => {
                    level - first < here.whole.max(1)
                        && mesh_pieces::is_whole(s.mesh, &dashu::integer::IBig::from(s.k).pow(level.max(0) as usize), map.global_points)
                }
                (Lattice::Surface(s), Some(rule)) => {
                    let cells = window / size(level) + map.margin;
                    level == first
                        && sub_pieces::first_radius(rule, here.levels, s.mesh.len(), level, map.build, cells, map.first_reach)
                            .is_infinite()
                }
                (Lattice::Sphere(_), _) => {
                    level == first && Layout::of(here.text).first_radius(level, map.build * here.detail).is_infinite()
                }
            }
        };
        let whole: Vec<i64> = (first..first + here.whole.max(1)).take_while(|&level| kept_whole(level)).collect();
        if let Some(&finest) = whole.last() {
            let above = wanted.is_empty() && h.is_finite() && size(first).is_finite() && size(first) < h;
            if above {
                wanted = whole;
            } else if wanted.first() == Some(&first) && wanted.last().is_some_and(|&last| last < finest) {
                wanted = (first..finest + 1).collect();
            }
        }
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
        // Diving, the next finer levels built before they're wanted (parts.settle()'s early levels: the host built none,
        // so in a dive every level was asked for only once the drone was down at it, and stood a build's time late,
        // 0.3 to 2 s on an M1 on the smooth Darb torus and several times that in the headset: the user's "frames are
        // not keeping up with the drone", 10 December 2026). Those wanted at the height the dive reaches within the
        // horizon, EARLY_MOST of them, each with how long until it is, from the dive's rate: a level is wanted once
        // the one a step coarser has cells of the height over "fine". Built round where the drone will be then
        // (due()), hidden until wanted.
        // The horizon is the add-on's EARLY_TIME where a build lands well within it; where it doesn't (the headset's
        // builds, or a dive of several levels a second), twice the time a build asked now takes to land (landing:
        // from the builds' own times), and the levels built early are those wanted nearest that moment: the ones the
        // drone is at as they land. The next two by turn were passed before they stood.
        let mut early: BTreeMap<i64, f64> = BTreeMap::new();
        let rate = motion.descent;
        let on_worker = match &here.on {
            Lattice::Surface(s) => s.map.smooth.is_some() || rule.is_some(),
            Lattice::Sphere(_) => false,
        };
        let landing = LANDING_BUILDS * self.ran_mean;
        let fine = map.fade.map_or(map.fine, |f| f[1]);
        // (how long until a level is wanted, s; under 0: it has been that long)
        let until = |k: i64| -> f64 {
            let cell = size(k - map.step);
            let t = if cell > 0.0 && rate < 0.0 { (fine * cell / h).ln() / rate } else { 0.0 };
            if t.is_finite() { t } else { 0.0 }
        };
        let diving = on_worker && rate < 0.0 && early_time() > 0.0;
        if let (true, Some(&finest)) = (diving, wanted.last()) {
            let horizon = (2.0 * landing).clamp(early_time(), EARLY_HORIZON);
            let soon_h = h * (rate * horizon).exp();
            let mut ahead: Vec<i64> = wanted_levels(map, size, from, ratio, soon_h, 2.0 * exact_from * soon_h)
                .into_iter()
                .filter(|&k| k > finest && map.drawn(k))
                .collect();
            ahead.sort_by(|&a, &b| (until(a) - landing).abs().total_cmp(&(until(b) - landing).abs()));
            for k in ahead.into_iter().take(EARLY_MOST) {
                early.insert(k, until(k).max(0.0));
            }
        }
        // (the frames behind the drone, for the stats: the wanted levels with nothing built, and how many levels
        // finer the finest wanted is than the finest built)
        let stands = |level: i64| self.slots.iter().any(|s| s.level == Some(level) && s.built.is_some());
        let shown: Vec<i64> = instanced.iter().copied().filter(|&l| l >= boundary).collect();
        self.unbuilt = shown.iter().filter(|&&l| !stands(l)).count();
        self.behind = match (shown.iter().max(), shown.iter().filter(|&&l| stands(l)).max()) {
            (Some(&finest), Some(&built)) => (finest - built).max(0),
            (Some(&finest), None) => finest - shown.iter().min().copied().unwrap_or(finest) + 1,
            _ => 0,
        };
        let since = self.behind_at.replace(Instant::now()).map_or(0.0, |at| at.elapsed().as_secs_f64().min(0.25));
        if self.behind > 0 {
            self.behind_time += since;
            self.behind_sum += since * self.behind as f64;
        }
        // Level objects let go of the levels no longer instanced or early; each instanced level its object, then the
        // early ones, soonest wanted first, should the objects run out
        for slot in &mut self.slots {
            let gone = slot.level.is_some_and(|l| !instanced.contains(&l) && !early.contains_key(&l));
            if gone {
                clear(slot);
            }
        }
        let mut soonest: Vec<i64> = early.keys().copied().collect();
        soonest.sort_by(|a, b| early[a].total_cmp(&early[b]));
        for &level in instanced.iter().chain(&soonest) {
            if self.slots.iter().any(|s| s.level == Some(level)) {
                continue;
            }
            if let Some(slot) = self.slots.iter_mut().find(|s| s.level.is_none()) {
                slot.level = Some(level);
            }
        }
        // The level builder's builds finished since the last tick, taken in (a smooth map's, a substitution map's, a
        // sphere's): placed in today's map just below, as any build made in an earlier world
        if let Some(mut builder) = self.builder.take() {
            while let Ok(done) = builder.done.try_recv() {
                builder.asked.remove(&done.level);
                if let Some(since) = builder.since.remove(&done.level) {
                    motion.took("parts", since.elapsed().as_secs_f64());
                }
                self.most_build_ms = self.most_build_ms.max(1000.0 * done.ran);
                self.ran_mean += 0.3 * (done.ran - self.ran_mean);
                let Some(slot) = self.slots.iter_mut().find(|s| s.level == Some(done.level)) else { continue };
                match done.built {
                    // (a substitution map's level with no corner near the drone: built again, as the add-on's is)
                    Err(error) if error.starts_with(sub_pieces::NO_CORNERS) => self.again += 1,
                    Ok((made, buffers)) => {
                        let (kind, units) =
                            if done.radius.is_infinite() { ("parts whole", 1.0) } else { ("parts", done.radius * done.radius) };
                        motion.costs.took(kind, Some(done.ran), units);
                        let writing = Instant::now();
                        write(slot, &self.meshes, self.bins, &buffers, map.phase(done.level) * 2, done.limit, if self.under && self.grounded { Some(&self.under_meshes[..]) } else { None });
                        self.write_ms += 1000.0 * writing.elapsed().as_secs_f64();
                        slot.built = Some(Built {
                            pieces: made.pieces,
                            world: done.world,
                            levels: done.levels,
                            placed: None,
                            text: done.text,
                            foot: done.foot,
                            corner: made.corner,
                            camera: done.camera,
                            key: made.key,
                        });
                        slot.failed = None;
                        self.built += 1;
                    }
                    Err(error) => {
                        godot_warn!("{}: frames level {} failed: {error}", self.host, done.level);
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
                match here.place(built.world.as_ref(), built.levels, &built.text) {
                    Some((offset, scale)) => built.placed = Some((here.text.to_string(), offset, scale)),
                    None => {
                        slot.built = None;
                    }
                }
            }
        }
        // The drone's motion over the surface, by the point below it: a surface map's floor measures it each tick; a
        // sphere's frames do. (The add-on's sphere measures the camera, whose offset along the surface is the point
        // below's while the drone is low; over the globe, radii up, a level's centre half a cell off the point below put
        // the camera cells off it, and the level was built again every tick.)
        let ground = match &here.on {
            Lattice::Surface(s) => s.below.foot.map(|x| x * s.world.rho),
            Lattice::Sphere(s) => {
                let now = s.kept.clock.elapsed().as_secs_f64();
                let placed = |last: &eternal_return_engine::motion::Last| {
                    s.kept.transform(here.text, s.rho, &last.world).unwrap_or(([f64::NAN; 3], f64::NAN))
                };
                motion.velocity(here.text, s.below, h, now, true, placed);
                s.below
            }
        };
        let velocity = motion
            .last
            .as_ref()
            .filter(|last| last.world == here.text)
            .map_or([0.0; 3], |last| last.relative.map(|v| v * h));
        let speed = (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt();
        // Whether the levels' builds are asked of the level builder's thread, and whether they are the add-on's worker
        // builds (a substitution map's, a smooth map's: a sphere's levels the add-on builds in its tick). A worker's
        // build lands a wait after it's asked: built round where the drone will be then (gone), and further along its
        // flight as far as the view looks that way (facing: drifting backward or sideways, or looking straight down,
        // the drone sees round itself)
        let threaded = match &here.on {
            Lattice::Surface(s) => s.map.smooth.is_some() || rule.is_some(),
            Lattice::Sphere(_) => true,
        };
        let worker = threaded && matches!(here.on, Lattice::Surface(_));
        let wait = if worker { motion.wait("parts") } else { 0.0 };
        let gone = velocity.map(|v| v * motion.travel(wait));
        let facing = if worker && speed > 0.0 {
            ((here.forward[0] * velocity[0] + here.forward[1] * velocity[1] + here.forward[2] * velocity[2]) / speed).max(0.0)
        } else {
            0.0
        };
        // The view's reach: with no fade, a worker's level (but the coarsest, which has its own reach) is built out to
        // "ahead" of its cells; what of it the camera doesn't see, the view culls by the level's chunks (the add-on's
        // aim() shows a piece or hides it). The host's to switch (here.reach): a Penrose sphere's dive drew 177,000
        // pieces for 14,000, at 37 frames a second for 54 on an M1
        let in_view = here.reach && worker && map.fade.is_none() && map.ahead > map.build;
        // How far each level reaches as Detail asks (cells): "build", "ahead" with the view's reach, and the coarsest
        // its own (lattice.first_radius(): the cells the view needs of it, or whole if it's kept whole; a sphere's
        // whole if it's kept whole, else out to "build", as the add-on's SphereLattice.first_radius())
        let (build, ahead) = (map.build * here.detail, map.ahead * here.detail);
        let full_radius = |level: i64| -> f64 {
            if level != first {
                // (one of the first here.whole levels, small enough to be kept whole as the coarsest is: all of it)
                if let (Lattice::Surface(s), None) = (&here.on, rule)
                    && level - first < here.whole
                    && mesh_pieces::is_whole(s.mesh, &dashu::integer::IBig::from(s.k).pow(level.max(0) as usize), map.global_points)
                {
                    return f64::INFINITY;
                }
                return if in_view { ahead } else { build };
            }
            let cells = window / size(level) + map.margin;
            match (&here.on, rule) {
                (Lattice::Surface(s), Some(rule)) => {
                    sub_pieces::first_radius(rule, here.levels, s.mesh.len(), level, map.build, cells, map.first_reach)
                }
                (Lattice::Surface(s), None) => first_radius(map, s, level, cells),
                (Lattice::Sphere(_), _) => Layout::of(here.text).first_radius(level, build),
            }
        };
        // The budget (here.most, times Detail squared): what the levels would draw built as far as Detail asks, from
        // what each has built (its pieces, times the square of the reach asked over the reach built: a level's
        // pieces go with its area; a level kept whole, capped by the map's own size, as it is), and every level built
        // that much less far as keeps them under it: by steps (budget_cut()), so a count that wavers doesn't build
        // them all again and again. Under it every level is as Detail asks, to the piece.
        let (mut fixed, mut growing) = (0.0, 0.0);
        for &level in instanced.iter().filter(|level| !sinking.contains(level)) {
            let Some(built) = self.slots.iter().find(|s| s.level == Some(level)).and_then(|s| s.built.as_ref()) else {
                continue;
            };
            let (pieces, radius, full) = (built.pieces.kinds.len() as f64, built.pieces.radius, full_radius(level));
            if radius.is_finite() && full.is_finite() && radius > 0.0 {
                growing += pieces * (full / radius).powi(2);
            } else if level == first {
                fixed += pieces;
            }
            // (a level past the first kept whole, the host's Whole Frame Levels, is outside the budget: counted in
            // it, its 8,640 pieces of a torus left the levels round the drone a third of their reach, 3 cells for
            // 10, and flying along the surface the frames stood only close by: "frames now load pretty slowly when
            // moving horizontally after a deep dive", 7 December 2026)
        }
        self.unbudgeted = fixed + growing;
        let cut = budget_cut(self.cut, here.most * here.detail * here.detail, fixed, growing);
        self.cuts += u64::from(cut != self.cut);
        self.cut = cut;
        let share = self.reach_share();
        let tick = due::Tick {
            h,
            q: here.camera,
            soon: [0, 1, 2].map(|i| ground[i] + gone[i]),
            velocity,
            speed,
            facing,
            descent: motion.descent,
            n: here.levels,
            margin: map.margin,
            build: build * share,
            ahead: ahead * share,
            first,
            in_view,
            wait,
            cost_cells: motion.costs.guess("parts", 1.0, map.cost_first),
            cost_whole: motion.costs.guess("parts whole", 1.0, map.cost_first),
        };
        // The pieces' level of detail: a level laid out for another (the host's Plainer Far Arches switched, or a
        // build asked before) laid out again, as it would be built now
        let limit = detail_angle(here.lod);
        // ... and a level kept whole, never built again, laid out again about the drone once it's flown half of what
        // the lay-out allows it from the point the last was about (one level a tick: thousands of pieces, a few ms)
        let mut again = false;
        for slot in &mut self.slots {
            let (Some(level), Some(built)) = (slot.level, slot.built.as_ref()) else { continue };
            let roams = roam(&tick, worker, level);
            let mut about = None;
            if built.pieces.radius.is_infinite()
                && limit > 0.0
                && !again
                && let Some((_, offset, scale)) = built.placed.as_ref()
            {
                let p = &built.pieces;
                let foot = [0, 1, 2].map(|i| ((ground[i] - offset[i]) / scale - p.origin[i]) / p.scale);
                let laid = slot.laid.unwrap_or(p.center.0);
                let moved = (0..3).map(|i| (foot[i] - laid[i]).powi(2)).sum::<f64>().sqrt();
                slot.laid_off = moved / p.center.2.max(1e-300);
                if moved > 0.5 * roams * p.center.2 {
                    about = Some(foot);
                }
            }
            if slot.limit != limit || about.is_some() {
                let writing = Instant::now();
                let choice = choice(&self.meshes, self.bins, map, level, limit, roams);
                let about = about.or(slot.laid.filter(|_| built.pieces.radius.is_infinite()));
                let buffers = instances(&built.pieces, &choice, about);
                write(slot, &self.meshes, self.bins, &buffers, map.phase(level) * 2, limit, if self.under && self.grounded { Some(&self.under_meshes[..]) } else { None });
                slot.laid = about;
                slot.laid_off = 0.0;
                again = true;
                self.write_ms += 1000.0 * writing.elapsed().as_secs_f64();
            }
        }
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
            .chain(&soonest)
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
                // (the first level's reach, the budget's share of it: none of whole)
                let full = full_radius(level);
                let first_radius = if level == first || full.is_infinite() { full * share } else { 0.0 };
                Some(due::Level { level, size: size(level), early: early.get(&level).copied(), first_radius, built })
            })
            .collect();
        self.built = 0;
        // The builds due, the most worth first (the engine's rule, the add-on's). In a dive, the levels with nothing
        // built come before the rest, the one wanted nearest the moment a build asked now lands first: by the
        // engine's rule a level's worth is its share of the view now, so the coarsest wanted one came first, and in a
        // dive faster than the builds the builder went on building levels the drone had passed, each landing as it
        // turned giant, never the ones the drone was coming to.
        let mut asks = due::due(&tick, &due_tunables, &levels);
        if diving {
            let rank = |level: i64| -> (bool, f64) {
                let built = self.slots.iter().any(|s| s.level == Some(level) && s.built.is_some());
                (built, if built { 0.0 } else { (until(level) - landing).abs() })
            };
            asks.sort_by(|a, b| {
                let (ra, rb) = (rank(a.level), rank(b.level));
                ra.0.cmp(&rb.0).then(ra.1.total_cmp(&rb.1))
            });
        }
        // The builder's waiting jobs in that order (it takes the first), those of levels no longer wanted let go
        if let Some(builder) = self.builder.as_mut() {
            let order: Vec<i64> = asks.iter().map(|a| a.level).collect();
            builder.arrange(&order, &|level| instanced.contains(&level) || early.contains_key(&level));
        }
        for asked in asks {
            if start.elapsed().as_secs_f64() > map.budget {
                break;
            }
            let Some(slot) = self.slots.iter_mut().find(|s| s.level == Some(asked.level)) else { continue };
            if slot.failed.as_deref() == Some(here.text) {
                continue;
            }
            // (one ask a level at a time of the level builder's thread; one still waiting, not yet taken, asked again round
            // the newer point once the drone has gone FRESH of its reach from where it was asked, or the world's
            // another: after a fast stretch a queued level was built round where the drone had been, and shown late)
            let mut replace = false;
            if threaded && let Some(b) = self.builder.as_ref() && b.asked.contains(&asked.level) {
                let reach = asked.radius * size(asked.level);
                let gone = b.asked_at.get(&asked.level).is_none_or(|(text, at)| {
                    let d = (0..3).map(|i| (here.camera[i] - at[i]).powi(2)).sum::<f64>().sqrt();
                    text != here.text || !(d <= crate::map::FRESH * reach)
                });
                if !(gone && b.waiting(asked.level)) {
                    continue;
                }
                replace = true;
            }
            // (what its pieces' levels of detail are chosen by, wherever it's built)
            let choice = choice(&self.meshes, self.bins, map, asked.level, limit, roam(&tick, worker, asked.level));
            // A worker's build is round where the drone will be when it lands, two leads on along its flight (the
            // add-on's LEAD_MOST): the point below there, found here as the add-on finds it (once a build asked)
            let ahead = if wait > 0.0 || facing > 0.0 {
                let k = if facing > 0.0 {
                    facing * (asked.led * size(asked.level)).min(speed * map.lead_most) / speed
                } else {
                    0.0
                };
                [0, 1, 2].map(|i| gone[i] + 2.0 * velocity[i] * k)
            } else {
                [0.0; 3]
            };
            // The point below there is found on the builder's thread, with the build (Lead): found here, in the frame,
            // it was a walk over the chart from the last foot to a point as far off as the flight is fast, on faces
            // the chart hadn't been asked about yet, each node it lacked given and the walk made again: 100 to 460 ms
            // of a tick on an M1 as a fast climb reached a smooth Darb torus's top, 189 and 501 ms in the headset, the
            // frame rate 27 to 54 for four seconds each time (the user's flight of 10 December 2026, followed again
            // from its log). A substitution map's kept levels are told of the need round the foot moved that way
            // meanwhile (want(): a cut's width)
            let lead: Option<Lead> = match &here.on {
                Lattice::Surface(s) if ahead.iter().any(|&x| x != 0.0) => Some(Lead {
                    p: [0, 1, 2].map(|i| here.camera[i] + ahead[i]),
                    start: (s.below.face, s.below.base.0.clone(), s.below.base.1.clone()),
                }),
                _ => None,
            };
            // A substitution map's level is built round the drone's foot (its cells the tiles' edge at the anchor's
            // face, which the tiles' window is measured by), a cells map's round its lattice point below, a sphere's
            // round the lattice point nearest the point below the camera (found on the builder's thread)
            let on = match (&here.on, rule) {
                (Lattice::Surface(s), Some(rule)) => On::Surface {
                    map: s.map.clone(),
                    world: s.world.clone(),
                    round: Round::Foot {
                        foot: [0, 1, 2].map(|i| s.below.foot[i] * s.world.rho + ahead[i]),
                        cell: sub_pieces::cell_size(
                            rule,
                            s.world.rho,
                            face_size(s.map, s.world.face),
                            here.levels,
                            asked.level,
                        ),
                        kept: s.kept.clone(),
                        clock: s.clock,
                    },
                    lead,
                },
                (Lattice::Surface(s), None) => {
                    let Some(point) = mesh_pieces::lattice_point(s.mesh, s.below, here.levels, s.k, asked.level)
                    else {
                        continue;
                    };
                    On::Surface { map: s.map.clone(), world: s.world.clone(), round: Round::Point(point), lead }
                }
                (Lattice::Sphere(s), _) => On::Sphere { frames: s.frames.clone(), rho: s.rho, q: here.camera, h },
            };
            if threaded {
                // On a smooth map, a substitution map or a sphere, asked of the level builder's thread (one ask a level
                // at a time)
                let builder = self.builder.get_or_insert_with(LevelBuilder::new);
                if replace {
                    if let (Lattice::Surface(s), On::Surface { round: Round::Foot { foot, cell, kept, clock }, .. }) =
                        (&here.on, &on)
                    {
                        let now = clock.elapsed().as_secs_f64();
                        sub_pieces::want(kept, &here.levels_here(s), asked.level, *foot, asked.radius, *cell, now);
                    }
                    let job = LevelJob {
                        on,
                        levels: here.levels,
                        text: here.text.to_string(),
                        level: asked.level,
                        radius: asked.radius,
                        choice,
                    };
                    if builder.replace(job) {
                        builder.asked_at.insert(asked.level, (here.text.to_string(), here.camera));
                    }
                    continue;
                }
                if builder.asked.insert(asked.level) {
                    // (a substitution map's need of the level's tiles told the kept levels before the build is queued,
                    // as the add-on's pieces_job() does: a cut of the level is as wide as the builds lately asking want)
                    if let (Lattice::Surface(s), On::Surface { round: Round::Foot { foot, cell, kept, clock }, .. }) =
                        (&here.on, &on)
                    {
                        let now = clock.elapsed().as_secs_f64();
                        sub_pieces::want(kept, &here.levels_here(s), asked.level, *foot, asked.radius, *cell, now);
                    }
                    let job = LevelJob {
                        on,
                        levels: here.levels,
                        text: here.text.to_string(),
                        level: asked.level,
                        radius: asked.radius,
                        choice,
                    };
                    builder.send(job);
                    builder.since.insert(asked.level, Instant::now());
                    builder.asked_at.insert(asked.level, (here.text.to_string(), here.camera));
                }
                continue;
            }
            let (Lattice::Surface(s), On::Surface { round: Round::Point(center), .. }) = (&here.on, &on) else {
                continue;
            };
            let chart = s.map.chart();
            let began = Instant::now();
            if mesh_pieces::is_whole(s.mesh, &center.3, map.global_points) && !self.wholes.contains_key(&asked.level) {
                match s.map.asked(|| s.mesh.whole(&chart, &center.3)) {
                    Ok(whole) => {
                        self.wholes.insert(asked.level, whole);
                    }
                    Err(error) => {
                        godot_warn!("{}: frames level {}'s whole lattice: {error:?}", self.host, asked.level)
                    }
                }
            }
            let built = s.map.asked(|| {
                mesh_pieces::build(
                    s.mesh,
                    &chart,
                    s.world,
                    here.levels,
                    s.k,
                    asked.level,
                    center,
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
                    let buffers = instances(&pieces, &choice, None);
                    write(slot, &self.meshes, self.bins, &buffers, map.phase(asked.level) * 2, limit, if self.under && self.grounded { Some(&self.under_meshes[..]) } else { None });
                    self.write_ms += 1000.0 * writing.elapsed().as_secs_f64();
                    slot.built = Some(Built {
                        pieces,
                        world: Some(s.world.clone()),
                        levels: here.levels,
                        placed: Some((here.text.to_string(), [0.0; 3], 1.0)),
                        text: here.text.to_string(),
                        foot: None,
                        corner: None,
                        camera: None,
                        key: None,
                    });
                    slot.failed = None;
                    self.built += 1;
                }
                Err(error) => {
                    godot_warn!("{}: frames level {} failed: {error:?}", self.host, asked.level);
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
        // Every built instanced level placed about the camera; a rising one not handed over yet stays hidden, as does
        // one whose point isn't a number here (a sphere's past a float's range)
        let (mut shown, mut pieces) = (0, 0);
        for slot in &mut self.slots {
            let visible = match (slot.level, slot.built.as_ref()) {
                (Some(level), Some(built))
                    if (level >= boundary || sinking.contains(&level)) && instanced.contains(&level) =>
                {
                    let (_, offset, scale) = built.placed.as_ref().expect("placed above");
                    let p = &built.pieces;
                    let at = [0, 1, 2].map(|i| (offset[i] + scale * p.origin[i] - here.camera[i]) as f32);
                    let size = (scale * p.scale) as f32;
                    // (as Godot's floats: a level built many levels up, in a dive faster than its builds, is past their
                    // range here)
                    let finite = at.iter().all(|x| x.is_finite()) && size.is_finite() && size > 0.0;
                    if finite {
                        slot.node.set_position(Vector3::new(at[0], at[1], at[2]));
                        slot.node.set_scale(Vector3::splat(size));
                        shown += 1;
                        pieces += p.kinds.len();
                    } else {
                        self.unplaced += 1;
                    }
                    finite
                }
                _ => false,
            };
            if slot.node.is_visible() != visible {
                slot.node.set_visible(visible);
            }
        }
        (self.shown, self.pieces) = (shown, pieces);
        let giant = if wanted.is_empty() { 0..0 } else { first..boundary };
        self.giants.tick(map, here, giant, size, window, exact_from, motion.descent, landed);
        let took = 1000.0 * start.elapsed().as_secs_f64();
        self.ticks += 1;
        self.total_ms += took;
        self.most_ms = self.most_ms.max(took);
        self.last_ms = took;
    }
}

/// How far a cells map's coarsest level is built, in its cells (surface.MeshLattice.first_radius()): whole if it's
/// small, else out to what reaches the window (wanted cells), a power of 2 of them, at most FIRST_REACH
fn first_radius(map: &FramesMap, surface: &Surface, level: i64, wanted: f64) -> f64 {
    let m = dashu::integer::IBig::from(surface.k).pow(level.max(0) as usize);
    if mesh_pieces::is_whole(surface.mesh, &m, map.global_points) {
        return f64::INFINITY;
    }
    if wanted <= map.build || wanted.is_nan() {
        return map.build;
    }
    2f64.powf(wanted.min(2f64.powi(30)).log2().ceil()).min(map.first_reach.max(map.build))
}

/// A slot's level let go: its instances emptied and hidden
fn clear(slot: &mut Slot) {
    slot.level = None;
    slot.built = None;
    slot.failed = None;
    for (chunk, count) in slot.chunks.iter_mut().zip(&mut slot.counts) {
        if let Some(mut multimesh) = chunk.get_multimesh() {
            multimesh.set_instance_count(0);
        }
        chunk.set_visible(false);
        *count = 0;
    }
    slot.node.set_visible(false);
}

/// How far from the point a level is built round the drone's foot may come before frames::due() builds the level
/// again, in its cells: its step (moved past "margin", or with the view's reach "margin" as much a share of "ahead"
/// and its lead), and on a worker's build, led along the flight, its lead more: the drone stays within the step of the
/// point a lead behind the center (due()'s moved is the point a lead ahead of it), and a lead is "led" at most. (A build
/// that lands later than it's due lets the drone a little further: on the frame's thread, a tick or two behind others.)
fn roam(tick: &due::Tick, worker: bool, level: i64) -> f64 {
    let viewed = tick.in_view && level != tick.first;
    let led = if viewed { (tick.ahead - tick.build) / 2.0 } else { tick.margin };
    let step = if viewed { tick.margin * tick.ahead / tick.build + led } else { tick.margin };
    step + if worker { led } else { 0.0 }
}

/// What a level's pieces' levels of detail are chosen by (instances()): its level color's solids' errors (meshes:
/// each solid's levels of detail), each kind's reach, the angle an error may fill and how far the drone may roam
/// (cells)
fn choice(meshes: &[Vec<Detail>], bins: Bins, map: &FramesMap, level: i64, limit: f64, roam: f64) -> Choice {
    let solids = map.phase(level) * 2;
    let errors =
        [0, 1].map(|kind| meshes.get(solids + kind).map_or(Vec::new(), |d| d.iter().map(|d| d.error).collect()));
    Choice { errors, reach: map.reaches, limit, roam, bins }
}

/// A level's pieces as its slot's instances (parts.write_level()): its posts' and its beams', each its place and its
/// frame times its size, in the level's own units, a 3 x 4 transform each. Each kind in grid() x grid() chunks across the
/// surface round the point built round (along two ways square to its up), so that the camera's view culls those it
/// doesn't see: a MultiMesh is culled whole, and with a lens as wide as the drone's, most of a coarse level is outside
/// it. And each piece in the coarsest of its solid's levels of detail whose error stays under the choice's limit from
/// wherever the camera is until the level is built again: the error times the piece's size, over how far the piece is
/// from the point built round less how far the drone may roam from it and the piece's own reach. Chosen once a
/// build, for its pieces one by one: chosen a chunk at a time each tick, the chunk the drone is in, most of what's on
/// screen, never changed. Made on the level builder's thread for a smooth map (a level is tens of thousands of pieces:
/// worked out on the frame's thread, a few ms of it).
///
/// about: the point the levels of detail are chosen about, if not the one built round (the level's own units): a
/// level kept whole is never built again, so its pieces are laid out again about the drone as it moves
/// (Frames::tick(): chosen once, about where the drone was when the map loaded, a whole level's arches stood in
/// their plainest solids wherever else the drone flew up to them: the user's screenshot, 7 December 2026).
fn instances(pieces: &Pieces, choice: &Choice, about: Option<V3>) -> Vec<Vec<f32>> {
    let (from, up) = (pieces.center.0, pieces.center.1);
    let near = about.unwrap_or(from);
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
    let (bins, grid) = (choice.bins, choice.bins.grid);
    let bin = |x: f64| (((x / extent + 1.0) * grid as f64 / 2.0).floor() as i64).clamp(0, grid as i64 - 1) as usize;
    let roam = choice.roam * pieces.center.2;
    let mut buffers: Vec<Vec<f32>> = vec![Vec::new(); bins.len()];
    for (n, &kind) in pieces.kinds.iter().enumerate() {
        let (f, s, p, kind) = (pieces.frames[n], pieces.sizes[n], pieces.places[n], kind as usize);
        let detail = if choice.limit > 0.0 {
            let d = pieces.distance_points.get(n).unwrap_or(&p);
            let away = ((d[0] - near[0]).powi(2) + (d[1] - near[1]).powi(2) + (d[2] - near[2]).powi(2)).sqrt()
                - roam
                - choice.reach[kind] * s;
            // (the full solid's error is 0: in full wherever the camera may come nearer than that)
            choice.errors[kind].iter().rposition(|&error| error * s <= choice.limit * away).unwrap_or(0)
        } else {
            0
        };
        let buffer = &mut buffers[bins.at(kind, detail, bin(plan[n].0) * grid + bin(plan[n].1))];
        // A 3 x 4 transform row by row: the frame's row times the size, then the place's coordinate; then its custom
        // data, its bend to follow the floor (the shader's)
        for r in 0..3 {
            buffer.extend([(f[3 * r] * s) as f32, (f[3 * r + 1] * s) as f32, (f[3 * r + 2] * s) as f32, p[r] as f32]);
        }
        buffer.extend([pieces.bends.get(n).copied().unwrap_or(0.0) as f32, 0.0, 0.0, 0.0]);
    }
    buffers
}

/// A level's instances (instances()) written into its slot, each bin's in its kind's level of detail's mesh, an empty
/// one hidden (a MultiMesh of no instances with a mesh is still drawn, an object and a draw call each: with the levels
/// of detail on, a plane's empty bins were some 30 more); solids the level color's posts' among meshes (its beams'
/// next), limit the angle they were laid out for; under the solids' parts under the ground, from under the surface
fn write(
    slot: &mut Slot,
    meshes: &[Vec<Detail>],
    bins: Bins,
    buffers: &[Vec<f32>],
    solids: usize,
    limit: f64,
    under: Option<&[Option<Gd<ArrayMesh>>]>,
) {
    slot.solids = solids;
    slot.limit = limit;
    // (laid out about the point built round, unless the caller says otherwise after)
    slot.laid = None;
    slot.laid_off = 0.0;
    for (b, (chunk, buffer)) in slot.chunks.iter_mut().zip(buffers).enumerate() {
        let count = buffer.len() / INSTANCE_FLOATS;
        if count == 0 && slot.counts[b] == 0 {
            continue;
        }
        slot.counts[b] = count;
        chunk.set_visible(count > 0);
        let Some(mut multimesh) = chunk.get_multimesh() else { continue };
        multimesh.set_instance_count(0);
        let (kind, detail) = bins.of(b);
        let Some(solid) = meshes.get(solids + kind).and_then(|d| d.get(detail)).filter(|_| count > 0) else {
            continue;
        };
        // (from under the surface: the solid's part under its ground, if it has one, in every level of detail's place)
        match under.map(|list| list.get(solids + kind).and_then(|m| m.as_ref())) {
            None => multimesh.set_mesh(&solid.mesh),
            Some(Some(mesh)) => multimesh.set_mesh(mesh),
            Some(None) => {
                multimesh.set_mesh(&solid.mesh);
                chunk.set_visible(false);
            }
        }
        multimesh.set_instance_count(count as i32);
        multimesh.set_buffer(&PackedFloat32Array::from(buffer.as_slice()));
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
    // Measured from start, finer until a level's cells are under low (and the world's own level; a level that can't
    // be measured, a sphere's whose batch couldn't be placed, ends it too)
    let mut measured: Vec<i64> = Vec::new();
    let mut level = start;
    while measured.len() < 100_000 {
        measured.push(level);
        if !(size(level) >= low) {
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

/// A giant levels' window build asked of their thread: what the frames stand on, the world it's for (its levels and
/// text), the camera (map units) then, the drone's height, the view's window and each level's (level, window, its
/// cells' size: map units)
struct GiantJob {
    on: GiantOn,
    levels: i64,
    text: String,
    camera: V3,
    h: f64,
    view: f64,
    windows: Vec<(i64, f64, f64)>,
}

/// What a window build's levels stand on: a surface map (its map, the world it's for, a substitution map's kept levels
/// and the point below then), or a sphere of either layout (its frames and the map units a unit)
enum GiantOn {
    Surface { map: Arc<Map>, world: Arc<World>, kept: Arc<Levels>, below: Below },
    Sphere { frames: Arc<FramesMap>, rho: f64 },
}

/// A window build finished: what it was asked for (a surface map's world, its levels and text), and its levels (or
/// why it failed), each level's faces laid out as its mesh's surface (on the thread: a giant level is tens of
/// thousands of faces, and laid out on the frame's thread it was a dive's worst frame), and how long it ran (s)
struct GiantDone {
    world: Option<Arc<World>>,
    levels: i64,
    text: String,
    camera: V3,
    view: f64,
    built: Result<(Vec<mesh_giants::Level>, BTreeMap<i64, MeshData>), String>,
    ran: f64,
}

/// A window build taken in (the add-on's parts.Exact): the world it was built in (a surface map's, its levels and its
/// text), the camera it was for (map units then: every face is from it), the view's window then, and each level it
/// built; numbered, for what its levels' nodes are placed for
struct GiantBuild {
    world: Option<Arc<World>>,
    levels: i64,
    text: String,
    center: V3,
    view: f64,
    built: BTreeMap<i64, mesh_giants::Level>,
    number: u64,
}

/// The giant levels as drawn (parts.settle_exact()): their builds' thread (asked one build at a time), each level's
/// build, a node for each level with faces (under their container, made free when a level has none), where each build
/// is in today's map, and the builds' numbers
struct Giants {
    host: &'static str,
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
    /// Giant levels hidden for a tick because their place isn't a number in Godot's floats (Frames::unplaced's)
    unplaced: u64,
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
fn rule_giants(
    job: &GiantJob,
    map: &Arc<Map>,
    world: &Arc<World>,
    kept: &Arc<Levels>,
    below: &Below,
) -> Result<Vec<mesh_giants::Level>, String> {
    let frames = map.frames.as_ref().ok_or("a map with no frames")?;
    let floor = map.rule_floor.as_ref().ok_or("not a substitution map")?;
    let lattice = floor.lattice.as_ref().ok_or("a substitution map's frames with no lattice")?;
    let chart = map.chart();
    let of = map.levels_map(&chart).ok_or("not a substitution map")?;
    let here = levels::Here { text: &job.text, world, levels: job.levels };
    let ask = sub_giants::Ask { windows: &job.windows, camera: job.camera, h: job.h, view: job.view };
    let giants = map
        .asked(|| sub_giants::build(&of, lattice, kept, &here, below, &frames.giant, &ask))
        .map_err(|e| format!("{e:?}"))?;
    Ok(giants.into_iter().map(|giant| giant.level).collect())
}

/// A sphere's window build (its layout's giants build(), in the thread's own world of the job's text with its placer):
/// a level whose window would be more than GIANT_CELLS_MOST of its cells, by the measure add_levels() takes (the finest
/// level's cells, twice as big each level up: both layouts'), is taken in with no faces
fn sphere_giants(
    job: &GiantJob,
    frames: &FramesMap,
    rho: f64,
    worlds: &mut SphereWorlds,
) -> Result<Vec<mesh_giants::Level>, String> {
    let (world, placer) = worlds.get(&job.text, rho, job.h)?;
    let Some(&(finest, _, finest_size)) = job.windows.last() else { return Ok(Vec::new()) };
    let (mut asked, mut empty) = (Vec::new(), Vec::new());
    for &(level, window, size) in &job.windows {
        let cells = window / (finest_size * 2f64.powi((finest - level).clamp(0, 1100) as i32));
        if cells > GIANT_CELLS_MOST {
            empty.push(mesh_giants::Level { level, reach: window, faces: None, size });
        } else {
            asked.push((level, window, size));
        }
    }
    let mut levels = world.giants(placer, &frames.giant, job.camera, job.h, job.view, &asked)?;
    levels.extend(empty);
    Ok(levels)
}

/// The giant levels' thread: each window build asked for (mesh_giants::build(), a substitution map's rule_giants(), a
/// sphere's sphere_giants()), the levels kept whole given their whole lattices (made once here), a sphere's world and
/// placers kept by text
fn giant_worker(jobs: mpsc::Receiver<GiantJob>, done: mpsc::Sender<GiantDone>) {
    let mut wholes: BTreeMap<i64, Arc<Whole>> = BTreeMap::new();
    let mut worlds = SphereWorlds::default();
    while let Ok(job) = jobs.recv() {
        let began = Instant::now();
        let built = (|| {
            let frames: &FramesMap = match &job.on {
                GiantOn::Surface { map, .. } => map.frames.as_ref().ok_or("a map with no frames")?,
                GiantOn::Sphere { frames, .. } => frames,
            };
            let meshes = |levels: &[mesh_giants::Level]| -> BTreeMap<i64, MeshData> {
                levels
                    .iter()
                    .filter_map(|l| {
                        let (corners, sizes, index) = l.faces.as_ref()?;
                        Some((l.level, giant_mesh(frames, corners, sizes, index, frames.phase(l.level))))
                    })
                    .collect()
            };
            let (map, world, kept, below) = match &job.on {
                GiantOn::Sphere { rho, .. } => {
                    let levels = sphere_giants(&job, frames, *rho, &mut worlds)?;
                    let laid = meshes(&levels);
                    return Ok((levels, laid));
                }
                GiantOn::Surface { map, world, kept, below } => (map, world, kept, below),
            };
            if map.rule_floor.is_some() {
                let levels = rule_giants(&job, map, world, kept, below)?;
                let laid = meshes(&levels);
                return Ok((levels, laid));
            }
            let chart = map.chart();
            for &(level, ..) in &job.windows {
                let m = dashu::integer::IBig::from(map.k).pow(level.max(0) as usize);
                if !wholes.contains_key(&level) && mesh_pieces::is_whole(&map.mesh, &m, frames.global_points) {
                    let whole = map
                        .asked(|| map.mesh.whole(&chart, &m))
                        .map_err(|e| format!("level {level}'s whole lattice: {e:?}"))?;
                    wholes.insert(level, Arc::new(whole));
                }
            }
            let here = mesh_giants::Here {
                mesh: &map.mesh,
                chart: &chart,
                world,
                levels: job.levels,
                k: map.k,
                below,
                camera: job.camera,
                h: job.h,
                view: job.view,
            };
            let levels = map
                .asked(|| mesh_giants::build(&here, &frames.giant, &job.windows, &|level| wholes.get(&level).cloned()))
                .map_err(|e| format!("{e:?}"))?;
            let laid = meshes(&levels);
            Ok((levels, laid))
        })();
        let ran = began.elapsed().as_secs_f64();
        let world = match &job.on {
            GiantOn::Surface { world, .. } => Some(world.clone()),
            GiantOn::Sphere { .. } => None,
        };
        let answer = GiantDone {
            world,
            levels: job.levels,
            text: job.text,
            camera: job.camera,
            view: job.view,
            built,
            ran,
        };
        if done.send(answer).is_err() {
            return;
        }
    }
}

/// What a cells map's or a substitution map's level is built round: a cells map's lattice point below the drone (its
/// face, I, J and M), or on a substitution map the drone's foot (map units) with the level's cells' size at the
/// anchor's face (what its tiles' window is measured by), the kept levels its tiles come from and the clock they're
/// told the time by
enum Round {
    Point((usize, dashu::integer::IBig, dashu::integer::IBig, dashu::integer::IBig)),
    Foot { foot: V3, cell: f64, kept: Arc<Levels>, clock: Instant },
}

/// Where a worker's build is to be round in place of the drone's own point below: the point below p (map units: where
/// the drone will be when the build lands, and on along its flight), walked to from start (the drone's foot's face and
/// base) on the builder's thread
struct Lead {
    p: V3,
    start: (usize, dashu::integer::IBig, dashu::integer::IBig),
}

/// What a level's build stands on: a surface map (the map, the world asked in, and what it's built round), or a sphere
/// of either layout (its frames, the map units a unit, the camera (map units) whose point below's nearest lattice point
/// it's built round, and the drone's height, which the placer's digits are for)
enum On {
    Surface { map: Arc<Map>, world: Arc<World>, round: Round, lead: Option<Lead> },
    Sphere { frames: Arc<FramesMap>, rho: f64, q: V3, h: f64 },
}

/// An instanced level's build asked of the level builder's thread (a smooth map's: its chart's cost, a few
/// milliseconds a level and half a second a first whole one, off the frame; a substitution map's: its tiles from the
/// kept levels, which may wait for a cut; a sphere's: its lattice walked and placed, and the point's decimals when
/// it's far from the anchor): what it stands on, the world asked in (its text and levels), the level and how far out,
/// and what its pieces' levels of detail are chosen by
struct LevelJob {
    on: On,
    levels: i64,
    text: String,
    level: i64,
    radius: f64,
    choice: Choice,
}

/// A level built: its pieces, and what they're round (a substitution map's corner: its face and ring offset; a
/// sphere's lattice point, as the add-on writes a key)
struct Made {
    pieces: Pieces,
    corner: Option<(i64, [i64; 4])>,
    key: Option<Vec<String>>,
    /// The foot a substitution map's level was built round (map units: the lead's point below, where there was one)
    foot: Option<V3>,
}

impl LevelJob {
    /// The level's pieces: a cells map's (mesh_pieces::build(), a level kept whole given its whole lattice, made once in
    /// wholes), a substitution map's (sub_pieces::build(): round the corner nearest the foot; with no corner near, an
    /// error beginning sub_pieces::NO_CORNERS), a sphere's (its layout's build(), in the thread's world of the job's
    /// text with its placer: round the lattice point nearest the camera's point below)
    fn build(&self, wholes: &mut BTreeMap<i64, Whole>, worlds: &mut SphereWorlds) -> Result<Made, String> {
        let (map, world, round, lead) = match &self.on {
            On::Sphere { frames, rho, q, h } => {
                let (world, placer) = worlds.get(&self.text, *rho, *h)?;
                let (pieces, center) = world.build(placer, frames, *q, self.level, self.radius)?;
                return Ok(Made { pieces, corner: None, key: Some(key_text(&center)), foot: None });
            }
            On::Surface { map, world, round, lead } => (map, world, round, lead),
        };
        let frames = map.frames.as_ref().ok_or("a map with no frames")?;
        let chart = map.chart();
        // The point below where the drone will be (the tick's lead), found here, off the frame; without one (a chart
        // that leaves the search to the host there), round the drone's own as the job has it
        let led: Option<Below> = lead.as_ref().and_then(|lead| {
            map.asked(|| below(&map.mesh, &chart, &map.search, world, lead.p, Some(lead.start.clone()))).ok()
        });
        match round {
            Round::Foot { foot, cell, kept, clock } => {
                let foot = &led.as_ref().map_or(*foot, |b| b.foot.map(|x| x * world.rho));
                let floor = map.rule_floor.as_ref().ok_or("not a substitution map")?;
                let lattice = floor.lattice.as_ref().ok_or("a substitution map's frames with no lattice")?;
                let of = map.levels_map(&chart).ok_or("not a substitution map")?;
                let here = levels::Here { text: &self.text, world, levels: self.levels };
                map.asked(|| {
                    let now = clock.elapsed().as_secs_f64();
                    sub_pieces::build(&of, lattice, kept, &here, &frames.solids, frames.posts, frames.beams, self.level, *foot, self.radius, *cell, now)
                })
                .map(|built| Made { pieces: built.pieces, corner: Some(built.corner), key: None, foot: Some(*foot) })
                .map_err(|e| match e {
                    Stop::Bad(why) => why,
                    other => format!("{other:?}"),
                })
            }
            Round::Point(center) => {
                let led = led.as_ref().and_then(|b| mesh_pieces::lattice_point(&map.mesh, b, self.levels, map.k, self.level));
                let center = led.as_ref().unwrap_or(center);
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
                        world,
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
                .map(|pieces| Made { pieces, corner: None, key: None, foot: None })
                .map_err(|e| format!("{e:?}"))
            }
        }
    }
}

/// A level's build come back: the world it was built in (a surface map's, its levels and text), the level and how
/// far out, what it was round (a substitution map's foot, a sphere's camera: map units of that world), the pieces and
/// their instances (or why not) and the angle they were laid out for, and how long it ran (s)
struct LevelDone {
    world: Option<Arc<World>>,
    levels: i64,
    text: String,
    level: i64,
    radius: f64,
    foot: Option<V3>,
    camera: Option<V3>,
    built: Result<(Made, Vec<Vec<f32>>), String>,
    limit: f64,
    ran: f64,
}

/// The level builder's jobs waiting, oldest first, and whether the builder's gone (its thread then ends)
#[derive(Default)]
struct Queue {
    jobs: std::collections::VecDeque<LevelJob>,
    closed: bool,
}

/// The level builder: its thread's jobs waiting (a queue the main thread can still change a job in: replace()) and
/// answers, and the levels asked and not yet back
struct LevelBuilder {
    queue: std::sync::Arc<(Mutex<Queue>, std::sync::Condvar)>,
    done: std::sync::mpsc::Receiver<LevelDone>,
    asked: std::collections::BTreeSet<i64>,
    /// When each level asked was (its wait, asked to taken, is what the next builds are led by: Motion::took())
    since: BTreeMap<i64, Instant>,
    /// Where the camera was (map units) and in which world when each level was last asked
    asked_at: BTreeMap<i64, (String, V3)>,
}

impl Drop for LevelBuilder {
    fn drop(&mut self) {
        let (lock, ready) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        ready.notify_all();
    }
}

impl LevelBuilder {
    fn new() -> LevelBuilder {
        let queue = std::sync::Arc::new((Mutex::new(Queue::default()), std::sync::Condvar::new()));
        let (answers, done) = std::sync::mpsc::channel::<LevelDone>();
        // BUILDERS threads take the jobs (a run's --builders=<n> another number: a test's): one built a level at a
        // time, and in a dive of several levels a second each waited behind the last, its own build 0.3 to 2 s
        // (a test's --cut-wait: the frames' builds wait for the floor's cuts of their levels, as they did)
        if crate::user_args().iter().any(|a| a == "--cut-wait") {
            sub_pieces::CUT_APART.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        for _ in 0..builders() {
        let taken = queue.clone();
        let answers = answers.clone();
        std::thread::spawn(move || {
            // The levels kept whole: their whole lattices, made once; a sphere's world and placers, kept by text
            let mut wholes: std::collections::BTreeMap<i64, Whole> = std::collections::BTreeMap::new();
            let mut worlds = SphereWorlds::default();
            loop {
                let job = {
                    let (lock, ready) = &*taken;
                    let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if queue.closed {
                            return;
                        }
                        if let Some(job) = queue.jobs.pop_front() {
                            break job;
                        }
                        queue = ready.wait(queue).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let began = Instant::now();
                let _ = crate::map::asked_tally();
                let built = job.build(&mut wholes, &mut worlds);
                // (the build's own time, what the frames' scheduling rates builds by; the instances made after it)
                let ran = began.elapsed().as_secs_f64();
                // A build over SLOW_BUILD s said in the log, with what its questions of the chart cost it (a test's or a
                // replayed flight's log then names the builds the frames fell behind by)
                if ran > SLOW_BUILD {
                    let tally = crate::map::asked_tally();
                    println!(
                        "SLOW BUILD level {} of {} levels, radius {}: {:.0} ms, asked again {} times ({:.0} ms given, {:.0} ms waiting), {}",
                        job.level, job.levels, job.radius, 1000.0 * ran, tally.retries, 1000.0 * tally.given, 1000.0 * tally.waited,
                        match &built { Ok(made) => format!("{} pieces", made.pieces.kinds.len()), Err(e) => format!("failed: {e}") }
                    );
                }
                let built = built.map(|made| {
                    let buffers = instances(&made.pieces, &job.choice, None);
                    (made, buffers)
                });
                let (world, foot, camera) = match &job.on {
                    On::Surface { world, round: Round::Foot { foot, .. }, .. } => {
                        // (the foot it was built round: the lead's, where the build found one)
                        (Some(world.clone()), Some(built.as_ref().ok().and_then(|(made, _)| made.foot).unwrap_or(*foot)), None)
                    }
                    On::Surface { world, round: Round::Point(_), .. } => (Some(world.clone()), None, None),
                    On::Sphere { q, .. } => (None, None, Some(*q)),
                };
                let answer = LevelDone {
                    world,
                    levels: job.levels,
                    text: job.text,
                    level: job.level,
                    radius: job.radius,
                    foot,
                    camera,
                    built,
                    limit: job.choice.limit,
                    ran,
                };
                if answers.send(answer).is_err() {
                    return;
                }
            }
        });
        }
        LevelBuilder {
            queue,
            done,
            asked: std::collections::BTreeSet::new(),
            since: BTreeMap::new(),
            asked_at: BTreeMap::new(),
        }
    }

    /// A job queued for the thread
    fn send(&self, job: LevelJob) {
        let (lock, ready) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).jobs.push_back(job);
        ready.notify_one();
    }

    /// The waiting jobs put in order (the levels' order: one not in it after those that are, as they were), and those
    /// of levels not kept let go, as if never asked
    fn arrange(&mut self, order: &[i64], kept: &dyn Fn(i64) -> bool) {
        let (lock, _) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        let dropped: Vec<i64> = queue.jobs.iter().map(|j| j.level).filter(|&l| !kept(l)).collect();
        queue.jobs.retain(|j| kept(j.level));
        let place = |level: i64| order.iter().position(|&l| l == level).unwrap_or(usize::MAX);
        queue.jobs.make_contiguous().sort_by_key(|j| place(j.level));
        drop(queue);
        for level in dropped {
            self.asked.remove(&level);
            self.since.remove(&level);
            self.asked_at.remove(&level);
        }
    }

    /// Whether a level's job is still waiting (not yet taken by the thread)
    fn waiting(&self, level: i64) -> bool {
        let (lock, _) = &*self.queue;
        lock.lock().unwrap_or_else(|e| e.into_inner()).jobs.iter().any(|j| j.level == level)
    }

    /// A waiting job of the same level replaced in its place in the queue: false if the thread has taken it since
    fn replace(&self, job: LevelJob) -> bool {
        let (lock, _) = &*self.queue;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        match queue.jobs.iter_mut().find(|j| j.level == job.level) {
            Some(waiting) => {
                *waiting = job;
                true
            }
            None => false,
        }
    }
}

/// A level-n cell's size at face f's point (I, J) of the world's level, in map units (mesh_pieces::level_cell()): on a
/// smooth map from the chart's frame there (Smooth::frame(): right at an extraordinary corner, where the drone is as
/// often as not and the surface's own derivatives pinch, the leaf's beside it; taken from the derivatives there, a
/// smooth Suzanne's cells came out a tenth of their size and no level of frames was wanted at all)
fn level_cell(surface: &Surface, f: usize, i: &dashu::integer::IBig, j: &dashu::integer::IBig) -> f64 {
    match surface.map.chart() {
        Chart::Flat(flat) => mesh_pieces::level_cell(flat, surface.world, f, i, j),
        Chart::Smooth(smooth) => {
            let Ok((a, b, _twist)) = surface.map.asked(|| smooth.frame(f, i, j, &surface.world.n)) else { return f64::NAN };
            let norm = |d: [f64; 3]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            surface.world.rho * (norm(a) * norm(b)).sqrt()
        }
    }
}

/// Face f's size as the map's chart has it (Chart::edge_size()): a smooth chart's from its limit surface's corners,
/// not the mesh's (a smooth Suzanne's faces are some 2e-4 smaller, and a rule's levels' cells, windows and first
/// radius are sized by it); the mesh's own where the chart can't say
fn face_size(map: &Arc<Map>, f: usize) -> f64 {
    map.asked(|| map.chart().edge_size(f)).unwrap_or_else(|_| map.chart.edge_size(f))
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
                        text: done.text,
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
                    godot_warn!("{}: the giant levels' windows ({} failed): {error}", self.host, self.failures);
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
        let (offset, scale) = here.place(build.world.as_ref(), build.levels, &build.text)?;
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
            let on = match &here.on {
                Lattice::Surface(s) => GiantOn::Surface {
                    map: s.map.clone(),
                    world: s.world.clone(),
                    kept: s.kept.clone(),
                    below: s.below.clone(),
                },
                Lattice::Sphere(s) => GiantOn::Sphere { frames: s.frames.clone(), rho: s.rho },
            };
            let job = GiantJob {
                on,
                levels: here.levels,
                text: here.text.to_string(),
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
            // (as Godot's floats: one built many levels up, in a dive faster than its builds, is past their range here)
            let placed = placed.map(|(offset, scale)| {
                let at = [0, 1, 2].map(|i| (offset[i] + scale * build.center[i] - here.camera[i]) as f32);
                (Vector3::new(at[0], at[1], at[2]), scale as f32)
            });
            // (a build with no placing at all is one whose world today's can't be read from; one placed at no number is
            // the count's)
            let unplaced = placed.is_some_and(|(at, scale)| !(at.is_finite() && scale.is_finite()));
            match placed.filter(|(at, scale)| at.is_finite() && scale.is_finite()) {
                Some((at, scale)) => {
                    node.set_position(at);
                    node.set_scale(Vector3::splat(scale));
                    node.set_visible(true);
                }
                None => node.set_visible(false),
            }
            self.unplaced += unplaced as u64;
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
        // (the piece it's of, and which side of its ground: cut_at_ground())
        let (piece, pieces) = (index[face].max(0) as usize, map.colors.len().max(1));
        let c = map.colors.get(piece % pieces).map_or([0.8, 0.8, 0.8, 1.0], |list| list[phase % list.len()]);
        let color = Color::from_rgba(c[0], c[1], c[2], if piece >= pieces { OVER_ALPHA } else { UNDER_ALPHA });
        mesh.polygon(points.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]), normal, color);
    }
    mesh.finish()
}
