//! A substitution map's whole surface as the recorders write it (vectors/engine/map_<name>.json: the repo's
//! tools/engine_maps.py), and a kept level's summary and hash as they work them out: what the tests of whole maps
//! share (the kept levels' store, a level's build).

#![allow(dead_code)]

use dashu::base::BitTest;
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::below::Search;
use eternal_return_engine::chart::{Bilinear, Chart};
use eternal_return_engine::faces::Faces;
use eternal_return_engine::keep::Frames;
use eternal_return_engine::kept::Kept;
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::near;
use eternal_return_engine::numbers::Q5;
use eternal_return_engine::rule::{Rule, Tile};
use eternal_return_engine::smooth::{Smooth, Stop};
use eternal_return_engine::supply::Supplier;
use eternal_return_engine::sub_pieces::{self, Labels};
use serde_json::Value;
use std::sync::Mutex;

pub fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

/// An array of floats: a list of their 64 bits, or one string of them (little endian, base64 without its padding: the
/// recorders' `PB()`, where a long array would make the file too big)
pub fn floats(value: &Value) -> Vec<f64> {
    match value.as_str() {
        Some(text) => unpacked(text).chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect(),
        None => value.as_array().unwrap().iter().map(float).collect(),
    }
}

fn unpacked(text: &str) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {}", c as char),
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for group in text.as_bytes().chunks(4) {
        let bits = group.iter().fold(0u32, |all, &c| (all << 6) | digit(c) as u32) << (6 * (4 - group.len()));
        out.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    out
}

pub fn point(value: &Value) -> [f64; 3] {
    let p = floats(value);
    [p[0], p[1], p[2]]
}

pub fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
}

pub fn big(value: &Value) -> IBig {
    value.as_str().unwrap().parse().unwrap()
}

pub fn q5(value: &Value) -> Q5 {
    let fraction = |v: &Value| RBig::from_parts(big(&v[0]), v[1].as_str().unwrap().parse::<UBig>().unwrap());
    Q5::new(fraction(&value[0]), fraction(&value[1]))
}

fn element(value: &Value) -> [IBig; 4] {
    std::array::from_fn(|k| big(&value[k]))
}

/// A file of the recorded vectors, read
pub fn read(name: &str) -> Value {
    let path = super::common::vectors(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn mixed(x: u64) -> u64 {
    let mut x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 32)
}

/// The recorders' hash of whole numbers in order: each mixed with its place, all summed, wrapping
pub fn hash_words(words: &[u64]) -> u64 {
    words.iter().enumerate().fold(0u64, |sum, (at, &word)| sum.wrapping_add(mixed(word ^ (at as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))))
}

/// A level's tiles as one number whatever their order, as the recorders': each tile's eight numbers hashed, that
/// mixed again, all summed, wrapping
fn tiles_sum(level: &Kept) -> u64 {
    let tiles = &level.tiles;
    (0..tiles.len()).fold(0u64, |sum, t| {
        let c = &tiles.coef[4 * t..4 * t + 4];
        let words = [tiles.face[t] as u64, tiles.kind[t] as i64 as u64, tiles.rot[t] as i64 as u64, tiles.mirror[t] as u64, c[0] as u64, c[1] as u64, c[2] as u64, c[3] as u64];
        sum.wrapping_add(mixed(hash_words(&words)))
    })
}

/// A level but for its window as one number, as the recorders': its center and scale, its tiles' arrays in order, then its
/// roots by face (each coefficient's low 64 bits, length in bits and sign)
pub fn level_hash(level: &Kept, ordered: bool) -> u64 {
    let mut words = vec![level.center[0].to_bits(), level.center[1].to_bits(), level.center[2].to_bits(), level.scale.to_bits()];
    let tiles = &level.tiles;
    words.push(tiles.len() as u64);
    if ordered {
        words.extend(tiles.face.iter().map(|&f| f as u64));
        words.extend(tiles.kind.iter().map(|&k| k as i64 as u64));
        words.extend(tiles.rot.iter().map(|&r| r as i64 as u64));
        words.extend(tiles.mirror.iter().map(|&m| m as u64));
        words.extend(tiles.coef.iter().map(|&c| c as u64));
    } else {
        words.push(tiles_sum(level));
    }
    words.push(level.roots.len() as u64);
    for (&f, root) in &level.roots {
        words.push(f as u64);
        for c in &root.tau {
            let (sign, size) = c.clone().into_parts();
            let low = u64::try_from(&size & UBig::from(u64::MAX)).unwrap();
            words.extend([low, size.bit_len() as u64, (sign == dashu::base::Sign::Negative && size != UBig::ZERO) as u64]);
        }
    }
    hash_words(&words)
}

/// A level's summary as the recorders write it, but for its world (the text itself): d, tiles, roots, window,
/// center, scale, hash, and hash whatever its tiles' order
pub type Summary = (i64, usize, usize, u64, [u64; 3], u64, u64, u64);

pub fn summary(level: &Kept) -> Summary {
    (level.d, level.tiles.len(), level.roots.len(), level.window.to_bits(), level.center.map(f64::to_bits), level.scale.to_bits(), level_hash(level, true), level_hash(level, false))
}

/// The same of a recorded summary (its world's place in the run's list first)
pub fn summary_of(row: &Value) -> (usize, Summary) {
    let center = row[5].as_array().unwrap();
    let whole = |v: &Value| v.as_u64().unwrap();
    (whole(&row[0]) as usize, (row[1].as_i64().unwrap(), whole(&row[2]) as usize, whole(&row[3]) as usize, whole(&row[4]), [whole(&center[0]), whole(&center[1]), whole(&center[2])], whole(&row[6]), whole(&row[7]), whole(&row[8])))
}

/// A smooth map's chart and what answers its trees' needs: the chart is made from the mesh alone (`Supplier`), as the
/// host makes it
pub struct SmoothPart {
    pub chart: Smooth,
    supplier: Mutex<Supplier>,
}

/// A map's surface: its rule, rho, mesh and chart (flat; a smooth map's `chart` is its faces' bilinear patches, which
/// nothing flies on: use `chart()`), the point below's search, its faces as the rule sees them, each vertex's tile
/// edge, each face's bend, and the file itself (what else a recorder wrote)
pub struct SubMap {
    pub rule: &'static Rule,
    pub rho: f64,
    pub chart: Bilinear,
    pub mesh: Mesh,
    pub search: Search,
    pub faces: Faces,
    pub corner_edges: Vec<f64>,
    pub bend: Vec<f64>,
    pub data: Value,
    pub smooth: Option<SmoothPart>,
}

impl SubMap {
    /// The chart the map is flown on: its smooth one, else its faces' flat patches
    pub fn chart(&self) -> Chart<'_> {
        match &self.smooth {
            Some(smooth) => Chart::Smooth(&smooth.chart),
            None => Chart::Flat(&self.chart),
        }
    }

    /// A call of the chart's made until it is answered: what a smooth chart's trees lack (`Stop::Need`) given by the
    /// supplier, and the call made again whole (a flat map's chart never asks)
    pub fn asked<T>(&self, mut ask: impl FnMut() -> Result<T, Stop>) -> Result<T, Stop> {
        loop {
            match ask() {
                Err(Stop::Need(need)) => {
                    let smooth = self.smooth.as_ref().ok_or_else(|| Stop::Bad("a flat chart asked for a tree".into()))?;
                    smooth.supplier.lock().unwrap().give(&smooth.chart, &need)?;
                }
                other => return other,
            }
        }
    }
}

pub fn sub_map(name: &str) -> SubMap {
    let data = read(&format!("map_{name}.json"));
    let rule = Rule::shared(data["rule"].as_str().unwrap()).unwrap();
    let positions: Vec<[f64; 3]> = floats(&data["positions"]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let corners: Vec<Vec<usize>> = data["faces"].as_array().unwrap().iter().map(|f| ints(f).into_iter().map(|v| v as usize).collect()).collect();
    let chart = Bilinear::new(&positions, &corners).unwrap();
    let bend = floats(&data["bend"]);
    // A smooth map: the bounds are the chart's own (the file's), its chart and the search's polynomials made from the mesh
    let smooth = data.get("chart").is_some();
    let (sigma_lo, sigma_hi) = if smooth { (floats(&data["mesh_sigma_lo"]), floats(&data["mesh_sigma_hi"])) } else { (chart.sigma_lo.clone(), chart.sigma_hi.clone()) };
    let mesh = Mesh::new(corners.clone(), sigma_lo, sigma_hi, bend.clone()).unwrap();
    let clip = data["clip"].as_bool().unwrap();
    let shapes = data["shapes"].as_array().unwrap();
    let of: Vec<&Value> = ints(&data["shape_of"]).into_iter().map(|s| &shapes[s as usize]).collect();
    let frames = Frames {
        clip,
        ev_x: of.iter().map(|s| float(&s["ev_x"])).collect(),
        ev_y: of.iter().map(|s| float(&s["ev_y"])).collect(),
        q_ev_x: of.iter().map(|s| q5(&s["q_ev_x"])).collect(),
        q_ev_y: of.iter().map(|s| q5(&s["q_ev_y"])).collect(),
        sigma: floats(&data["sigma"]),
        sigma_hi: floats(&data["sigma_hi"]),
        polygon: if clip { of.iter().map(|s| s["polygon"].as_array().unwrap().iter().map(element).collect()).collect() } else { Vec::new() },
        side_normals: if clip {
            of.iter().map(|s| floats(&s["side_normals"])).map(|n| [[n[0], n[1]], [n[2], n[3]], [n[4], n[5]], [n[6], n[7]]]).collect()
        } else {
            Vec::new()
        },
        side_lengths: if clip { of.iter().map(|s| floats(&s["side_lengths"])).map(|l| [l[0], l[1], l[2], l[3]]).collect() } else { Vec::new() },
    };
    let sets = data["tile_sets"].as_array().unwrap();
    let tiles = ints(&data["tiles_of"])
        .into_iter()
        .map(|s| {
            sets[s as usize]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| Tile { kind: t[0].as_u64().unwrap() as usize, rot: t[1].as_u64().unwrap() as u8, mirror: t[2].as_bool().unwrap(), tau: element(&t[3]) })
                .collect()
        })
        .collect();
    // (the balls round the faces are the Python faces' own: the chart's are a rounding off them)
    let middle = floats(&data["middle"]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let faces = Faces { frames, tiles, middle, radius: floats(&data["radius"]) };
    let mut search = Search { middle: chart.middle.clone(), radius: chart.radius.clone(), order: 0, patches: None };
    let smooth = smooth.then(|| {
        let mut supplier = Supplier::new(positions.clone(), corners).unwrap();
        let made = supplier.chart().unwrap();
        // (the balls the search ranks faces by are the mesh's own as the add-on's chart has them, which the host's file
        // has too; the polynomials it evaluates the supplier's: `tests/smooth_map.rs` holds them to the add-on's)
        let patches = loop {
            match supplier.search_patches(&made) {
                Err(Stop::Need(need)) => supplier.give(&made, &need).unwrap(),
                other => break other.unwrap(),
            }
        };
        let balls = floats(&data["ball_middle"]);
        search = Search { middle: balls.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(), radius: floats(&data["ball_radius"]), order: made.order, patches: Some(patches) };
        SmoothPart { chart: made, supplier: Mutex::new(supplier) }
    });
    SubMap { rule, rho: float(&data["rho"]), chart, mesh, search, faces, corner_edges: floats(&data["corner_edges"]), bend, data, smooth }
}

/// A clipped map's faces' frames' turns and first corners' labels, as its file has them (None for a rhomb map's)
pub fn labels_of(map: &SubMap) -> Option<Labels> {
    let turn = map.data.get("turn")?;
    Some(Labels { turn: ints(turn), first: map.data["first"].as_array().unwrap().iter().map(element).collect() })
}

/// The lattice tables the frames' corners and edges stand on, made from the map as its file has it
pub fn lattice_of(map: &SubMap) -> near::Mesh {
    sub_pieces::lattice(map.rule, &map.mesh, &map.faces, labels_of(map).as_ref()).unwrap()
}
