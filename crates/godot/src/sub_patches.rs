//! A substitution map's floor levels drawn with no builds (the engine's sub_ground.rs): each level its rule's
//! supertiles, a mesh a kind and mirroring made once, placed every frame at the tiles of the level `j` coarser near
//! the drone; a level whose tiles are bigger than the sight its bars cut near the foot on the spot (as a cells map's
//! coarse levels are: patches.rs).
//!
//! The tiles near the foot are kept a level each (a rung: sub_ground::Rung), cut from the level above when the foot
//! has left what they cover, in the world they were cut in and placed in today's as the drone loops (the map's
//! places, kept through loops). A level's supertiles are a node a face and mesh, the rung's tiles near the foot its
//! instances (written again only when the rung is cut again, or the foot has moved a share of the level's radius);
//! the node is moved every frame. The patches' material draws them: a bar's code read against the level's colors.

use crate::map::Map;
use crate::mesh_data::MeshBuilder;
use crate::patches::{NEAR_COARSE, NEAR_REACH, Today};
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::chart::V3;
use eternal_return_engine::kept::{In, Kept};
use eternal_return_engine::levels::{self, Here, Levels};
use eternal_return_engine::rule::Rule;
use eternal_return_engine::smooth::Stop;
use eternal_return_engine::sub_ground::{self, Rung, RungFace};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{ArrayMesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, Shader, ShaderMaterial};
use godot::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A level is supertiles when the sight is at least this many of its tiles' radii, and cut near the foot when it's
/// fewer
const SUPER_LEAST: f64 = 2.5;
/// A rung is cut this many times as wide as it's needed: it's kept till the foot has flown the difference
const RUNG_SLACK: f64 = 1.5;
/// A level's supertiles are placed again (its instances written) once the foot has moved this share of its radius
/// since they were
const REFILL: f64 = 0.25;
/// A supertile's bars are in parts no more than this many of the drone's heights across (the patches' PATCH_PIECE)
const PIECE: f64 = 1024.0;
/// A coarse level's bars are cut finest within this many of the drone's heights of the foot (the patches' NEAR_FINE)
const NEAR_FINE: f64 = 0.125;
/// Over how many frames a level's share of its colors goes to what the floor wants of it (a new level from nothing):
/// all at once, the levels coming in at the loops changed over 1% of the picture in a frame (the battery's floor
/// dive on the Penrose plane: 11 pops, built 2; over 4 frames, 3). In frames, not seconds: eased over half a second,
/// a fast dive's Darb-i Imam levels (8.5 times their neighbors, a tenth of a second each) were never more than faint,
/// the floor half its pattern
const FADE_FRAMES: f64 = 4.0;
/// How many codes a level's table of colors has room for (the patches' TABLE)
const TABLE: usize = 24;
/// A MultiMesh instance's floats: a 3 x 4 transform, row by row
const INSTANCE: usize = 12;

/// The supertiles' material: the patches' (a face's color its level's for its bar's code, the share shown, the
/// layers' push, the fog). On a map whose tiles are cut to their faces, a face whose sides come into a level's reach is
/// cut at them (`clip`: a fragment past one of `face_sides` in the face's frame, `to_face`, the level's units from its
/// root, is thrown away). What's drawn of a level is chosen as its instances are written (place()), not each frame: a
/// bar kept or dropped by its distance from the foot each frame (a build's window) came and went along the window's
/// edge as the drone moved, and a tile outlined or not by the drone's (a build's outlines) flipped as it came down,
/// some 1% of the picture a frame (the floor dive's pops: 140, built 2); written so, they're 8.
pub const SHADER: &str = "shader_type spatial;
render_mode cull_disabled;
#include \"res://fog.gdshaderinc\"
uniform float shown = 1.0;
uniform vec4 floor_color : source_color;
uniform vec3 table[24];
uniform float push = 0.0;
uniform bool clip = false;
uniform mat4 to_face;
uniform vec3 face_sides[4];
uniform int side_count = 0;
varying vec3 world;
void vertex() {
    world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
    POSITION = PROJECTION_MATRIX * MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
    POSITION.z /= 1.0 + push;
}
void fragment() {
    if (clip) {
        vec2 p = (to_face * vec4(world, 1.0)).xy;
        for (int i = 0; i < side_count; i++) {
            if (dot(face_sides[i].xy, p) > face_sides[i].z) {
                discard;
            }
        }
    }
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = mix(floor_color.rgb, table[int(COLOR.r * 255.0 + 0.5)], shown) * fog.tint;
    if (!FRONT_FACING) { NORMAL = -NORMAL; }
    FOG = fog.fog;
}
";

/// How many levels down a rule's supertiles are: Penrose's three (some 18 half rhombs each), Darb-i Imam's one (its
/// loop factor is 2 phi^3: some 70 tiles)
pub fn levels_down(rule: &Rule) -> u32 {
    if rule.loop_factor > 4.0 { 1 } else { 3 }
}

/// A rung kept: the level's tiles near the foot, placed, the world it was cut in, and its number (each cut's own)
struct KeptRung {
    rung: Rung,
    world: Arc<World>,
    levels: i64,
    number: u64,
}

/// A node of a level's supertiles on a face, of one mesh, and what its instances were written for
struct Slot {
    node: Gd<MultiMeshInstance3D>,
    multimesh: Gd<MultiMesh>,
    filled: Option<Filled>,
    /// Its instances as last written (not written again if the same), its triangles, and how many instances its
    /// multimesh holds (some spare: setting the count makes its buffers anew, and a dive changes it every few frames)
    buffer: Vec<f32>,
    triangles: usize,
    capacity: usize,
    /// The material it has (its face's, or -1's: placed again if that changes) and whether it's shown
    dressed: Option<i64>,
    shown: bool,
    used: bool,
}

/// What a supertile node's instances were written for: its rung (cut number), where they're from (the foot then, the
/// level's units from the face's root), its mesh's split, the level's radius then (level units), its outlines' reach
/// (level units) and the band of the drone's height in which none of its tiles would be outlined otherwise (in
/// height squared less reach squared: a tile is outlined where that is at most minus its distance squared)
#[derive(Clone, Copy)]
struct Filled {
    number: u64,
    from: [f64; 2],
    split: u32,
    window: f64,
    outline: Option<f64>,
    band: (f64, f64),
}

/// A coarse level's bars cut near the foot: their mesh (corners from the foot, map units of the world it was cut in),
/// the foot (that world's map units), how far it reaches, how fine it's cut there, whether a bar holds the box, and
/// its node
struct NearCut {
    mesh: Gd<ArrayMesh>,
    triangles: usize,
    world: Arc<World>,
    levels: i64,
    foot: V3,
    reach: f64,
    fine: f64,
    cover: bool,
    node: Option<Gd<MeshInstance3D>>,
    fresh: bool,
    used: bool,
}

/// What a tick draws with no builds: the levels as supertiles and those cut near (each a face), the levels not to be
/// built (drawn so with room to spare, or under a bar that holds the view), and why the first one left to the builds
/// is
#[derive(Default)]
pub struct Drawn {
    pub supers: Vec<i64>,
    pub near: Vec<(i64, i64)>,
    pub unbuilt: BTreeSet<i64>,
    pub why: String,
}

/// A level drawn this frame: its push, the share of its colors it shows and how far from the drone its tiles are
/// outlined (map units; None: the cores alone everywhere)
pub struct Placed {
    pub d: i64,
    pub push: f64,
    pub shown: f64,
    pub outline_within: Option<f64>,
}

#[derive(Default)]
pub struct SubPatches {
    rungs: BTreeMap<i64, KeptRung>,
    cut: u64,
    /// The supertiles' meshes by kind, mirroring, outlined (or the cores alone) and split
    meshes: BTreeMap<(usize, bool, bool, u32), (Gd<ArrayMesh>, usize)>,
    /// The supertiles' nodes by level, face, kind, mirroring and outlined
    slots: BTreeMap<(i64, i64, usize, bool, bool), Slot>,
    near: BTreeMap<(i64, i64), NearCut>,
    shader_code: String,
    shader: Option<Gd<Shader>>,
    /// The levels drawn as supertiles this tick, each with its radius (its own level units)
    plan: BTreeMap<i64, f64>,
    /// Triangles placed last; rungs cut so far (how many, the time they took, s); cuts near so far (the same)
    pub triangles: usize,
    pub rung_cuts: (usize, f64),
    pub near_cuts: (usize, f64),
    /// How long the last place() took (s)
    pub placing: f64,
    /// Each level placed last: its outlines' reach (its own units), push and share shown (--sub-debug)
    placed_last: BTreeMap<i64, (f64, f64, f64)>,
    /// Each level's share of its colors as drawn, eased toward the floor's over FADE_FRAMES frames
    faded: BTreeMap<i64, f64>,
    /// The sight and the drone's height the last tick had (map units: --sub-debug)
    sight_last: (f64, f64),
    /// Each level's unit (map units) in the world of so many levels (a rule's shrink to a level's power is worked out
    /// exactly each time it's asked: a tick asks it of every level several times)
    units: (i64, BTreeMap<i64, f64>),
    /// A level's materials (outlined or the cores alone; a face's own where it's cut at its sides, else -1's), shared by
    /// its nodes: their settings set once a frame
    materials: BTreeMap<(i64, bool, i64), Gd<ShaderMaterial>>,
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Where a world's map is in today's, and how many times bigger its units are there (None if the chart can't say now,
/// or it's past a float's range: a world kept from a thousand loops ago)
fn placed_in(today: &Today, world: &Arc<World>, levels: i64) -> Option<(V3, f64)> {
    let placed = if Arc::ptr_eq(world, today.world) { Some(([0.0; 3], 1.0)) } else { (today.place)(world, levels) };
    placed.filter(|(offset, scale)| offset.iter().all(|x| x.is_finite()) && scale.is_finite() && *scale > 0.0)
}

impl SubPatches {
    /// With the patches' material's code as the host draws it (lib.rs's material_code() of patches::SHADER)
    pub fn new(shader_code: String) -> SubPatches {
        SubPatches { shader_code, ..Default::default() }
    }

    /// Level d's unit (map units a level unit) in a world of `levels` levels and that rho: kept a level
    pub fn unit(&mut self, rule: &Rule, rho: f64, levels: i64, d: i64) -> f64 {
        // (kept in the world of the levels it was first asked in: a world a loop finer has every unit twice that, to
        // the bit, so a loop keeps them all; past a thousand loops they're worked out again)
        let (kept, units) = &mut self.units;
        if (levels - *kept).abs() > 900 {
            (*kept, *units) = (levels, BTreeMap::new());
        }
        let at = *kept;
        let unit = *units.entry(d).or_insert_with(|| rho * rule.shrink_float(d, at));
        unit * 2f64.powi((levels - at) as i32)
    }

    /// The rungs the levels need (level, window: map units round the foot, today's), each kept if it covers its
    /// window and cut again from the level above if not (the coarsest's parent the kept levels', cut there if it
    /// isn't kept: level 0 from the faces). Every level between the coarsest and the finest wanted has a rung, each as
    /// wide as the next finer one's cut needs too. The levels whose rungs are ready after.
    fn keep_rungs(
        &mut self, of: &levels::Map, here: &Here, below: &Below, kept: &Levels, today: &Today, needs: &BTreeMap<i64, f64>, foot: V3,
    ) -> Result<BTreeSet<i64>, Stop> {
        let mut ready = BTreeSet::new();
        let (Some(&lo), Some(&hi)) = (needs.keys().next(), needs.keys().next_back()) else { return Ok(ready) };
        let rule = of.rule;
        // What a level's cut needs of the one above, past its own window: its children's reach out of their parents
        let within = In { text: here.text, levels: here.levels, rho: here.world.rho };
        let units: BTreeMap<i64, f64> = (lo - 1..=hi).map(|d| (d, self.unit(rule, here.world.rho, here.levels, d))).collect();
        let past = |d: i64| (levels::PAD_STRETCH * rule.pad + rule.child_reach) * units[&(d - 1)];
        let mut window: BTreeMap<i64, f64> = BTreeMap::new();
        let mut finer = 0.0f64;
        for d in (lo..=hi).rev() {
            let w = needs.get(&d).copied().unwrap_or(0.0).max(finer);
            window.insert(d, w);
            finer = w + past(d);
        }
        self.rungs.retain(|d, _| (lo..=hi).contains(d));
        for d in lo..=hi {
            let w = window[&d];
            let holds = self
                .rungs
                .get(&d)
                .and_then(|k| placed_in(today, &k.world, k.levels).map(|(offset, scale)| k.rung.level.covers(offset, scale, foot, w)))
                .unwrap_or(false);
            if holds {
                ready.insert(d);
                continue;
            }
            // Its parent, today's
            let parent: Option<Arc<Kept>> = if d == 0 {
                None
            } else if d == lo {
                let need = w + past(d);
                match kept.kept(of, here, d - 1, foot, need)? {
                    Some(level) => Some(level),
                    None => {
                        kept.kept_levels(of, here, below, d - 1, foot, &|_| need, Some(d - 1))?;
                        match kept.kept(of, here, d - 1, foot, need)? {
                            Some(level) => Some(level),
                            None => break,
                        }
                    }
                }
            } else {
                let Some(above) = self.rungs.get(&(d - 1)).filter(|_| ready.contains(&(d - 1))) else { break };
                if Arc::ptr_eq(&above.world, today.world) {
                    Some(Arc::new(above.rung.level.clone()))
                } else {
                    let Some((offset, scale)) = placed_in(today, &above.world, above.levels) else { break };
                    Some(Arc::new(above.rung.level.rebased(rule, &within, offset, scale)))
                }
            };
            // (cut exactly, the point below as each face near it sees it: a cut by the rung above's frames, linear
            // from each face's root, kept too few tiles on a curved map's faces, and the levels cut from those fewer
            // still, till a dive's fine levels had none: the Penrose torus blank, 12 December 2026)
            let began = std::time::Instant::now();
            let rung = sub_ground::cut_rung(of, here, below, parent, d, w * RUNG_SLACK, foot)?;
            self.rung_cuts = (self.rung_cuts.0 + 1, self.rung_cuts.1 + began.elapsed().as_secs_f64());
            self.cut += 1;
            self.rungs.insert(d, KeptRung { rung, world: today.world.clone(), levels: today.levels, number: self.cut });
            ready.insert(d);
        }
        Ok(ready)
    }

    /// A supertile's mesh (kind, mirroring, outlined or the cores alone, its bars in parts no more than 2^-split of a
    /// level unit across): made once
    fn mesh(&mut self, map: &Map, kind: usize, mirror: bool, outlined: bool, split: u32) -> Option<(Gd<ArrayMesh>, usize)> {
        if let Some(found) = self.meshes.get(&(kind, mirror, outlined, split)) {
            return Some(found.clone());
        }
        let floor = map.rule_floor.as_ref()?;
        let rule = floor.rule;
        let motif = if outlined { floor.drawing.outlined() } else { floor.drawing.cores()? };
        let j = levels_down(rule);
        let tiles = sub_ground::descendants(rule, kind, 0, mirror, j).ok()?;
        let grown = rule.loop_factor.powi(j as i32);
        let m = sub_ground::tile_middle(rule, kind, 0, mirror);
        let bars = sub_ground::super_bars(rule, motif, &tiles, [grown * m[0], grown * m[1]]);
        let (mut vertices, mut colors) = (PackedVector3Array::new(), PackedColorArray::new());
        let mut add = |corners: &[[f64; 2]], color: Color| {
            for k in 1..corners.len().saturating_sub(1) {
                for c in [corners[0], corners[k], corners[k + 1]] {
                    vertices.push(Vector3::new(c[0] as f32, c[1] as f32, 0.0));
                    colors.push(color);
                }
            }
        };
        let mut at = 0;
        for (&size, &code) in bars.sizes.iter().zip(&bars.codes) {
            let corners = &bars.corners[at..at + size];
            at += size;
            // (the bar's code as the face's color: a byte, read back whole by the shader)
            let color = Color::from_rgba((code.max(0) as f32 + 0.5) / 255.0, 0.0, 0.0, 1.0);
            if split == 0 {
                add(corners, color);
            } else {
                for part in eternal_return_engine::ground::split(corners, 0.5f64.powi(split as i32)) {
                    add(&part, color);
                }
            }
        }
        let triangles = vertices.len() / 3;
        let normals = PackedVector3Array::from(vec![Vector3::new(0.0, 0.0, 1.0); vertices.len()].as_slice());
        let mut arrays = VarArray::new();
        arrays.resize(godot::classes::mesh::ArrayType::MAX.ord() as usize, &Variant::nil());
        arrays.set(godot::classes::mesh::ArrayType::VERTEX.ord() as usize, &vertices.to_variant());
        arrays.set(godot::classes::mesh::ArrayType::NORMAL.ord() as usize, &normals.to_variant());
        arrays.set(godot::classes::mesh::ArrayType::COLOR.ord() as usize, &colors.to_variant());
        let mut mesh = ArrayMesh::new_gd();
        if triangles > 0 {
            mesh.add_surface_from_arrays(godot::classes::mesh::PrimitiveType::TRIANGLES, &arrays);
        }
        let made = (mesh, triangles);
        self.meshes.insert((kind, mirror, outlined, split), made.clone());
        Some(made)
    }

    /// The tick's levels drawn with no builds (`wanted`: the floor's, finest first, (d, shown, coarse)): the rungs they
    /// need kept, each level as supertiles where its rung's faces' sides leave it room (else it's built as before) or
    /// cut near the foot, and the coarser levels under a bar that holds the view neither drawn nor built. `foot`: the
    /// foot's place (map units, today's); `sight`: map units; `full`: how many tiles out a level is drawn at most;
    /// `outlines`: how far from the drone a level's tiles are outlined (map units; None: nowhere).
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self, map: &Map, of: &levels::Map, here: &Here, below: &Below, kept: &Levels, today: &Today, wanted: &[(i64, f64, bool)], foot: V3,
        sight: f64, height: f64, full: f64, outlines: &dyn Fn(i64) -> Option<f64>,
    ) -> Result<Drawn, Stop> {
        // (what a bar may stray from the surface, of its distance: the map's)
        let flatness = map.constants.measures[0];
        let mut out = Drawn::default();
        self.sight_last = (sight, height);
        self.plan.clear();
        for near in self.near.values_mut() {
            near.used = false;
        }
        let Some(floor) = map.rule_floor.as_ref() else { return Ok(out) };
        let rule = of.rule;
        let j = levels_down(rule) as i64;
        let grown = rule.loop_factor.powi(j as i32);
        let tile = rule.radii.iter().copied().fold(0.0, f64::max);
        let (lo, hi) = wanted.iter().fold((i64::MAX, i64::MIN), |(lo, hi), w| (lo.min(w.0), hi.max(w.0)));
        let units: BTreeMap<i64, f64> = if lo <= hi { (lo - j..=hi).map(|d| (d, self.unit(rule, here.world.rho, here.levels, d))).collect() } else { BTreeMap::new() };
        let unit = |d: i64| units.get(&d).copied().unwrap_or_else(|| here.world.rho * rule.shrink_float(d, here.levels));
        // Each level's way and what it needs: supertiles from the rung j levels up out to its radius, or its bars
        // cut near the foot from its own rung, out to its box's corner
        let mut ways: Vec<(i64, f64, bool, f64)> = Vec::new();
        let mut needs: BTreeMap<i64, f64> = BTreeMap::new();
        for &(d, _shown, _coarse) in wanted {
            let u = unit(d);
            if !(u > 0.0 && u.is_finite()) {
                continue;
            }
            let across = sight / u;
            if across >= SUPER_LEAST * tile && d >= j {
                let radius = (across + tile).min(full);
                ways.push((d, radius, true, u));
                let need = radius * u + rule.pad * unit(d - j);
                let at = needs.entry(d - j).or_insert(0.0);
                *at = at.max(need);
            } else if across < SUPER_LEAST * tile {
                let half = NEAR_REACH * across;
                ways.push((d, half, false, u));
                let at = needs.entry(d).or_insert(0.0);
                *at = at.max((half * std::f64::consts::SQRT_2 + tile) * u);
            }
        }
        let ready = self.keep_rungs(of, here, below, kept, today, &needs, foot)?;
        let mut covered = false;
        for &(d, radius, supers, u) in &ways {
            if covered {
                out.unbuilt.insert(d);
                continue;
            }
            let from = if supers { d - j } else { d };
            let Some(kept_rung) = self.rungs.get(&from).filter(|_| ready.contains(&from)) else {
                if out.why.is_empty() {
                    out.why = format!(" ({d}: no rung at {from})");
                }
                continue;
            };
            let Some((offset, scale)) = placed_in(today, &kept_rung.world, kept_rung.levels) else { continue };
            // The foot in the rung's world
            let there = [0, 1, 2].map(|a| (foot[a] - offset[a]) / scale);
            if supers {
                // How much room the level has to its faces' sides (where tiles are cut to faces)
                let room = |face: &RungFace| -> f64 {
                    let at = sub_ground::from_root(face, there);
                    face.sides.iter().flatten().map(|&(a, c)| (c - (a[0] * at[0] + a[1] * at[1])) * grown).fold(f64::INFINITY, f64::min)
                };
                // (a face whose sides come in is cut at them as it's drawn: place())
                let tight = kept_rung.rung.faces.iter().map(room).fold(f64::INFINITY, f64::min);
                // ... and flat enough out to its radius: the surface no further from the frame than the patches allow
                // a cells map's (a share of what a bar may stray, of that distance)
                let out_to = (radius + tile) / grown;
                let stray = kept_rung.rung.faces.iter().map(|face| face.bend * out_to * out_to).fold(0.0, f64::max);
                let allowed = crate::PATCH_FLAT * flatness * ((radius + tile) * u).max(height);
                if stray > allowed {
                    if out.why.is_empty() {
                        out.why = format!(" ({d}: bent {stray:.2e} of {allowed:.2e})");
                    }
                    continue;
                }
                self.plan.insert(d, radius);
                out.supers.push(d);
                let _ = tight;
                out.unbuilt.insert(d);
                continue;
            }
            // Cut near the foot on each of the rung's faces (kept while it serves: patches.rs's near()), if the surface
            // is flat enough out to the box's corner
            let corner = radius * std::f64::consts::SQRT_2;
            let stray = kept_rung.rung.faces.iter().map(|face| face.bend * corner * corner).fold(0.0, f64::max);
            let allowed = crate::PATCH_FLAT * flatness * (corner * u).max(height);
            if stray > allowed {
                if out.why.is_empty() {
                    out.why = format!(" ({d}: bent {stray:.2e} of {allowed:.2e} cut near)");
                }
                continue;
            }
            let (mut held, mut drawn) = (true, false);
            for f in kept_rung.rung.faces.iter().map(|face| face.face).collect::<Vec<_>>() {
                let key = (d, f);
                let serves = self.near.get(&key).is_some_and(|cut| {
                    placed_in(today, &cut.world, cut.levels).is_some_and(|(o, s)| {
                        let apart = norm([0, 1, 2].map(|a| o[a] + s * cut.foot[a] - foot[a]));
                        ((apart + sight) / (s * cut.reach)).max((s * cut.fine).max(apart) / (NEAR_COARSE * height)) <= 1.0
                    })
                });
                if !serves {
                    let kept_rung = &self.rungs[&from];
                    let Some(face) = kept_rung.rung.faces.iter().find(|face| face.face == f) else { continue };
                    let at = sub_ground::from_root(face, there);
                    let began = std::time::Instant::now();
                    // (finer by the level's number, so levels cut in one tick don't wear out in one)
                    let fine_units = NEAR_FINE * height / (1u32 << d.rem_euclid(4)) as f64;
                    // (outlined where the drone is within its outlines' reach of a tile, as the supertiles and a build)
                    let reach = outlines(d).map_or(-1.0, |w| w / u);
                    let found = sub_ground::near(rule, &kept_rung.rung, face, floor.drawing.outlined(), floor.drawing.cores(), reach, height / u, at, radius, fine_units / u);
                    let Some(found) = found else {
                        if let Some(mut node) = self.near.remove(&key).and_then(|cut| cut.node) {
                            node.queue_free();
                        }
                        continue;
                    };
                    let table = map.level_colors(d);
                    let [ex, ey] = face.frame;
                    let cross = [ex[1] * ey[2] - ex[2] * ey[1], ex[2] * ey[0] - ex[0] * ey[2], ex[0] * ey[1] - ex[1] * ey[0]];
                    let normal = Vector3::new(cross[0] as f32, cross[1] as f32, cross[2] as f32).normalized();
                    let mut mesh = MeshBuilder::default();
                    let mut c = 0;
                    for (&size, &code) in found.sizes.iter().zip(&found.codes) {
                        let corners = found.corners[c..c + size].iter().map(|p| [0, 1, 2].map(|a| (p[0] * ex[a] + p[1] * ey[a]) as f32));
                        c += size;
                        let color = table.get(code.max(0) as usize).copied().unwrap_or(map.colors.outline);
                        mesh.polygon(corners, normal, Color::from_rgba(color[0], color[1], color[2], 1.0));
                    }
                    let data = mesh.finish();
                    self.near_cuts = (self.near_cuts.0 + 1, self.near_cuts.1 + began.elapsed().as_secs_f64());
                    let node = self.near.remove(&key).and_then(|cut| cut.node);
                    // (the cut's corners are from the foot's place on the face, in the rung's world)
                    let on = [0, 1, 2].map(|a| face.place[a] + at[0] * ex[a] + at[1] * ey[a]);
                    let (world, levels) = (kept_rung.world.clone(), kept_rung.levels);
                    let cut = NearCut {
                        mesh: data.mesh(),
                        triangles: data.triangles(),
                        world,
                        levels,
                        foot: on,
                        reach: radius * norm(ex).min(norm(ey)),
                        fine: fine_units / scale,
                        cover: found.cover,
                        node,
                        fresh: true,
                        used: false,
                    };
                    self.near.insert(key, cut);
                }
                if let Some(cut) = self.near.get_mut(&key) {
                    cut.used = true;
                    held &= cut.cover;
                    drawn = true;
                    out.near.push(key);
                }
            }
            covered = drawn && held;
            if drawn {
                out.unbuilt.insert(d);
            }
        }
        Ok(out)
    }

    /// The levels drawn this tick placed about the camera (map units, today's): each supertile node's instances
    /// written where its rung was cut again or the foot has moved on (`foot`: today's), the node moved; each near
    /// cut's node placed (`material` makes one: the built levels' material); the rest let go.
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &mut self, parent: &mut Node3D, map: &Map, today: &Today, camera: V3, foot: V3, height: f64, placed: &[Placed],
        material: &dyn Fn() -> Gd<ShaderMaterial>,
    ) {
        self.triangles = 0;
        self.placed_last.clear();
        let began = std::time::Instant::now();
        let faded: BTreeMap<i64, f64> = placed
            .iter()
            .map(|level| {
                let was = self.faded.get(&level.d).copied().unwrap_or(0.0);
                let step = 1.0 / FADE_FRAMES;
                (level.d, if level.shown > was { (was + step).min(level.shown) } else { (was - step).max(level.shown) })
            })
            .collect();
        self.faded = faded;
        for slot in self.slots.values_mut() {
            slot.used = false;
        }
        if let Some(floor) = map.rule_floor.as_ref() {
            let rule = floor.rule;
            let cores = floor.drawing.cores().is_some();
            let j = levels_down(rule) as i64;
            let grown = rule.loop_factor.powi(j as i32);
            let tile = rule.radii.iter().copied().fold(0.0, f64::max);
            for level in placed {
                let d = level.d;
                let Some(&radius) = self.plan.get(&d) else { continue };
                let u = self.unit(rule, map.rho, today.levels, d);
                self.placed_last.insert(d, (level.outline_within.map_or(-1.0, |w| w / u), level.push, level.shown));
                let Some(kept_rung) = self.rungs.get(&(d - j)) else { continue };
                let Some((offset, scale)) = placed_in(today, &kept_rung.world, kept_rung.levels) else { continue };
                let number = kept_rung.number;
                let there = [0, 1, 2].map(|a| (foot[a] - offset[a]) / scale);
                let split = (u * tile / (PIECE * height)).log2().ceil().clamp(0.0, 8.0) as u32;
                let (faces, tiles, rel) = (kept_rung.rung.faces.clone(), Arc::clone(&kept_rung.rung.level.tiles), Arc::clone(&kept_rung.rung.level.rel));
                for face in &faces {
                    // The node: from the level's units (a supertile's: the rung's frame over LAMBDA^j) to the map's,
                    // about the camera
                    let [ex, ey] = face.frame;
                    let column = |v: V3| Vector3::new((scale * v[0] / grown) as f32, (scale * v[1] / grown) as f32, (scale * v[2] / grown) as f32);
                    let (cx, cy) = (column(ex), column(ey));
                    let basis = Basis::from_cols(cx, cy, cx.cross(cy).normalized() * cx.length());
                    // (a node's origin is where the foot was when its instances were written, the rung's level units
                    // from the face's root, and its instances are from there: a root can be far from the drone, and a
                    // corner a float's digits of that distance off: a coarse level a million of the drone's heights
                    // off its root was drawn over the camera, the floor all its color)
                    let placed_at = |from: [f64; 2]| {
                        let at = [0, 1, 2].map(|a| (offset[a] + scale * (face.place[a] + from[0] * ex[a] + from[1] * ey[a]) - camera[a]) as f32);
                        Transform3D::new(basis, Vector3::new(at[0], at[1], at[2]))
                    };
                    let foot_at = sub_ground::from_root(face, there);
                    // (cut at its sides if one comes within the level's radius and a tile of the foot: level units)
                    let room = face.sides.iter().flatten().map(|&(a, c)| (c - (a[0] * foot_at[0] + a[1] * foot_at[1])) * grown).fold(f64::INFINITY, f64::min);
                    let clipped = room < radius + tile;
                    let material_face = if clipped { face.face } else { -1 };
                    let mut kinds: Vec<(usize, bool)> = face.rows.iter().map(|&t| (tiles.kind[t] as usize, tiles.mirror[t])).collect();
                    kinds.sort_unstable();
                    kinds.dedup();
                    // How far from the foot its bars are drawn, and outlined from the camera, the level's units
                    // (out to its radius from the foot; outlined where the drone is within its outlines' reach, the
                    // level's units)
                    let window = radius;
                    let outline = if cores { level.outline_within.map(|w| w / u) } else { None };
                    let drone = height / u;
                    for (kind, mirror) in kinds {
                        for outlined in [true, false] {
                            // (the cores alone where outlines are nowhere; the outlined bars alone on a map with no cores)
                            if outlined && cores && outline.is_none() || !outlined && !cores {
                                continue;
                            }
                            let key = (d, face.face, kind, mirror, outlined);
                            let slot = self.slots.entry(key).or_insert_with(|| {
                                let mut multimesh = MultiMesh::new_gd();
                                multimesh.set_transform_format(TransformFormat::TRANSFORM_3D);
                                let mut node = MultiMeshInstance3D::new_alloc();
                                node.set_multimesh(&multimesh);
                                parent.add_child(&node);
                                Slot { node, multimesh, filled: None, buffer: Vec::new(), triangles: 0, capacity: 0, dressed: None, shown: true, used: false }
                            });
                            slot.used = true;
                            // (written again once the foot has moved on, the level's radius grown past what was
                            // written or shrunk to half of it, or the drone come down or gone up past a height where a
                            // tile would be outlined otherwise: in a dive the height changes a share every frame, and
                            // most levels' tiles are all outlined or none; its origin, where its instances are from,
                            // moved only with the foot or the radius, so the same tiles are the same floats, and aren't sent)
                            let q = outline.map(|o| drone * drone - o * o);
                            let (refill, from) = match slot.filled {
                                Some(was) if was.number == number && was.split == split && was.outline.is_some() == outline.is_some() => {
                                    let moved = (foot_at[0] - was.from[0]).hypot(foot_at[1] - was.from[1]) * grown;
                                    let anew = moved > REFILL * was.window || moved + window > (1.0 + REFILL) * was.window || 2.0 * window < was.window;
                                    let crossed = q.is_some_and(|q| !(was.band.0 < q && q <= was.band.1));
                                    (anew || crossed, if anew { foot_at } else { was.from })
                                }
                                _ => (true, foot_at),
                            };
                            if refill {
                                let Some((mesh, triangles)) = self.mesh(map, kind, mirror, outlined, split) else { continue };
                                let slot = self.slots.get_mut(&key).expect("just made");
                                let multimesh = &mut slot.multimesh;
                                // Its instances: the rung's tiles of its kind and mirroring whose supertiles reach the
                                // level's radius round the foot, and as far as the foot may go before they're written
                                // again; those the drone is within the outlines' reach of outlined, the rest the cores
                                // alone (each supertile one or the other); each turned as it is
                                let written = if from == foot_at { window } else { slot.filled.map_or(window, |was| was.window) };
                                let reach = (1.0 + REFILL) * written + (foot_at[0] - from[0]).hypot(foot_at[1] - from[1]) * grown;
                                let mut band = (f64::NEG_INFINITY, f64::INFINITY);
                                let mut buffer: Vec<f32> = Vec::new();
                                for &t in &face.rows {
                                    if tiles.kind[t] as usize != kind || tiles.mirror[t] != mirror {
                                        continue;
                                    }
                                    let m = sub_ground::tile_middle(rule, kind, tiles.rot[t] as u8, mirror);
                                    let apart = ((rel[t][0] + m[0] - foot_at[0]).hypot(rel[t][1] + m[1] - foot_at[1]) - rule.radii[kind]) * grown;
                                    if apart > reach {
                                        continue;
                                    }
                                    // (outlined where the drone's height squared less the reach squared is at most minus
                                    // its distance squared: the band the height may move in without any changing)
                                    let near = match q {
                                        Some(q) => {
                                            let at = -apart.max(0.0).powi(2);
                                            if at >= q {
                                                band.1 = band.1.min(at);
                                            } else {
                                                band.0 = band.0.max(at);
                                            }
                                            at >= q
                                        }
                                        None => false,
                                    };
                                    if cores && near != outlined {
                                        continue;
                                    }
                                    let turn = rule.orient[tiles.rot[t] as usize][0];
                                    let (x, y) = ((grown * (rel[t][0] - from[0])) as f32, (grown * (rel[t][1] - from[1])) as f32);
                                    let (a, b, c, e) = (turn[0][0] as f32, turn[0][1] as f32, turn[1][0] as f32, turn[1][1] as f32);
                                    buffer.extend([a, b, 0.0, x, c, e, 0.0, y, 0.0, 0.0, 1.0, 0.0]);
                                }
                                let same_mesh = slot.filled.is_some_and(|was| was.split == split);
                                if buffer != slot.buffer || !same_mesh {
                                    let count = buffer.len() / INSTANCE;
                                    if !same_mesh {
                                        multimesh.set_instance_count(0);
                                        multimesh.set_mesh(&mesh);
                                        slot.capacity = 0;
                                    }
                                    // (room for twice as many, kept till it's four times too big)
                                    if count > slot.capacity || 4 * count.max(8) < slot.capacity {
                                        slot.capacity = (2 * count).max(16);
                                        multimesh.set_instance_count(slot.capacity as i32);
                                    }
                                    multimesh.set_visible_instance_count(count as i32);
                                    let mut sent = PackedFloat32Array::from(buffer.as_slice());
                                    sent.resize(slot.capacity * INSTANCE);
                                    multimesh.set_buffer(&sent);
                                    slot.triangles = triangles * count;
                                    slot.buffer = buffer;
                                }
                                let window = if from == foot_at { window } else { written };
                                slot.filled = Some(Filled { number, from, split, window, outline, band });
                            }
                            let slot = self.slots.get_mut(&key).expect("just made");
                            self.triangles += slot.triangles;
                            // Its material: the level's (its colors, push, share shown and where its bars are drawn)
                            let material = self.materials.entry((d, outlined, material_face)).or_insert_with(|| {
                                let code = &self.shader_code;
                                let shader = self.shader.get_or_insert_with(|| {
                                    let mut shader = Shader::new_gd();
                                    shader.set_code(code);
                                    shader
                                });
                                let mut made = ShaderMaterial::new_gd();
                                made.set_shader(&*shader);
                                let floor = map.colors.floor;
                                made.set_shader_parameter("floor_color", &Color::from_rgba(floor[0], floor[1], floor[2], floor[3]).to_variant());
                                made.set_shader_parameter("outlined", &outlined.to_variant());
                                let mut table = PackedVector3Array::new();
                                for color in map.level_colors(d).iter().take(TABLE) {
                                    table.push(Vector3::new(color[0], color[1], color[2]));
                                }
                                table.resize(TABLE);
                                made.set_shader_parameter("table", &table.to_variant());
                                made
                            });
                            if slot.dressed != Some(material_face) {
                                slot.node.set_material_override(&*material);
                                slot.dressed = Some(material_face);
                            }
                            // (a node Godot can't place, past a float's range, not shown)
                            let placed = slot.filled.map(|was| placed_at(was.from)).filter(|t| t.origin.is_finite() && t.basis.col_a().is_finite() && t.basis.col_b().is_finite() && t.basis.col_c().is_finite());
                            match placed {
                                Some(transform) => slot.node.set_transform(transform),
                                None => {
                                    slot.node.set_visible(false);
                                    slot.shown = false;
                                    continue;
                                }
                            }
                            if !slot.shown {
                                slot.node.set_visible(true);
                                slot.shown = true;
                            }
                        }
                    }
                    // A face cut at its sides: where they are in its frame (the level's units from its root)
                    if clipped {
                        let mut sides = PackedVector3Array::new();
                        for &(a, c) in face.sides.iter().flatten().take(4) {
                            sides.push(Vector3::new(a[0] as f32, a[1] as f32, (c * grown) as f32));
                        }
                        let count = sides.len() as i32;
                        sides.resize(4);
                        // (from the map, about the camera, to the face's frame from its root: worked out from the
                        // foot's place, near the camera, and moved to the root in the level's units)
                        let from_foot = placed_at(foot_at).affine_inverse();
                        let to_face = Transform3D::new(from_foot.basis, from_foot.origin + Vector3::new((grown * foot_at[0]) as f32, (grown * foot_at[1]) as f32, 0.0));
                        for outlined in [true, false] {
                            if let Some(material) = self.materials.get_mut(&(d, outlined, face.face)) {
                                material.set_shader_parameter("clip", &true.to_variant());
                                material.set_shader_parameter("to_face", &to_face.to_variant());
                                material.set_shader_parameter("face_sides", &sides.to_variant());
                                material.set_shader_parameter("side_count", &count.to_variant());
                            }
                        }
                    }
                }
                // The level's materials' settings, once a frame
                let shown = self.faded.get(&d).copied().unwrap_or(level.shown);
                for ((_, _, _), material) in self.materials.range_mut((d, false, i64::MIN)..=(d, true, i64::MAX)) {
                    material.set_shader_parameter("push", &level.push.to_variant());
                    material.set_shader_parameter("shown", &shown.to_variant());
                }
            }
            let drawn: BTreeSet<i64> = placed.iter().map(|p| p.d).collect();
            self.materials.retain(|(d, _, _), _| drawn.contains(d));
        }
        // The near cuts placed
        let pushes: BTreeMap<i64, f64> = placed.iter().map(|p| (p.d, p.push)).collect();
        for ((d, _f), cut) in self.near.iter_mut().filter(|(_, cut)| cut.used) {
            let node = cut.node.get_or_insert_with(|| {
                let mut node = MeshInstance3D::new_alloc();
                node.set_material_override(&material());
                parent.add_child(&node);
                node
            });
            if cut.fresh {
                node.set_mesh(&cut.mesh);
                cut.fresh = false;
            }
            if let Some(material) = node.get_material_override() {
                material.cast::<ShaderMaterial>().set_shader_parameter("push", &pushes.get(d).copied().unwrap_or(0.0).to_variant());
            }
            let at = placed_in(today, &cut.world, cut.levels).map(|(o, s)| ([0, 1, 2].map(|a| (o[a] + s * cut.foot[a] - camera[a]) as f32), s as f32));
            match at.filter(|(at, s)| at.iter().all(|x| x.is_finite()) && s.is_finite()) {
                Some((at, s)) => {
                    node.set_position(Vector3::new(at[0], at[1], at[2]));
                    node.set_scale(Vector3::splat(s));
                    node.set_visible(true);
                    self.triangles += cut.triangles;
                }
                None => node.set_visible(false),
            }
        }
        // The rest let go
        self.near.retain(|_, cut| {
            if !cut.used
                && let Some(mut node) = cut.node.take()
            {
                node.queue_free();
            }
            cut.used
        });
        self.slots.retain(|_, slot| {
            if !slot.used {
                slot.node.clone().queue_free();
            }
            slot.used
        });
        self.placing = began.elapsed().as_secs_f64();
    }

    /// Each level drawn last (the stats line's with --sub-debug): a supertile level's instances on each face, its
    /// node's distance from the camera, unit and normal's up; a cut one's triangles, C if a bar holds its box
    pub fn debug(&self) -> String {
        let mut by: BTreeMap<(i64, i64), (usize, f32, f32, f32)> = BTreeMap::new();
        for ((d, f, ..), slot) in &self.slots {
            let t = slot.node.get_transform();
            let normal = t.basis.col_c().normalized();
            let at = by.entry((*d, *f)).or_default();
            *at = (at.0 + slot.buffer.len() / INSTANCE, t.origin.length(), t.basis.col_a().length(), normal.y);
        }
        let supers: Vec<String> = by.iter().map(|((d, f), (n, far, unit, up))| format!("{d}/{f}:{n}@{far:.2e}u{unit:.1e}n{up:.2}")).collect();
        let near: Vec<String> = self.near.iter().map(|((d, f), cut)| format!("{d}/{f}:{}{}", cut.triangles, if cut.cover { "C" } else { "" })).collect();
        let levels: Vec<String> = self.placed_last.iter().map(|(d, (o, p, sh))| format!("{d}:o{o:.2}p{p:.4}s{sh:.2}")).collect();
        format!(" [sight {:.4e} height {:.4e} ratio {:.4} | supers {} | near {} | levels {}]", self.sight_last.0, self.sight_last.1, self.sight_last.0 / self.sight_last.1, supers.join(" "), near.join(" "), levels.join(" "))
    }

    /// Each level drawn as its node has it: its number, push and size (tests/floor_order.gd, as patches.rs's)
    pub fn pushes(&self) -> Vec<(i64, f64, f64)> {
        let push = |material: Option<Gd<godot::classes::Material>>| {
            material
                .and_then(|m| m.try_cast::<ShaderMaterial>().ok())
                .map_or(f64::NAN, |m| m.get_shader_parameter("push").try_to::<f64>().unwrap_or(f64::NAN))
        };
        let mut out = Vec::new();
        for ((d, ..), slot) in &self.slots {
            if slot.node.is_visible() {
                out.push((*d, push(slot.node.get_material_override()), slot.node.get_transform().basis.col_a().length() as f64));
            }
        }
        for ((d, _), cut) in &self.near {
            if let Some(node) = cut.node.as_ref().filter(|node| node.is_visible()) {
                out.push((*d, push(node.get_material_override()), node.get_scale().x as f64));
            }
        }
        out
    }
}
