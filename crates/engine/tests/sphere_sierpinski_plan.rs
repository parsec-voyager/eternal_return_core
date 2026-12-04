//! sphere_sierpinski_plan.json: the plans of the sphere maps' Sierpinski motifs (the cube's binary carpet, the
//! icosahedron's Sierpinski globe) against the add-on's own (its sphere.py's Plan with sphere_sierpinski.py's CARPET
//! and GASKET, recorded by tools/record_engine_sphere_sierpinski_plan.py): for cameras over worlds of each layout, the
//! plan (the levels drawn, the finest, the base color and its count of cut-outs, the Newton steps, the extent, the
//! walls) and the rows of the two buffers; and the add-on's views of the shader's fixtures for these motifs
//! (godot/tests), whose rows the plans must come to.

mod common;

use dashu::integer::IBig;
use eternal_return_engine::sphere_chart::V3;
use eternal_return_engine::sphere_ico::{self as ico, IcoPlan, IcoWorld};
use eternal_return_engine::sphere_plan::{self as plan, Frame, Motif, Plan};
use eternal_return_engine::sphere_sierpinski::{Carpet, Color, Gasket, LEVEL_ROWS, MOTIF};
use eternal_return_engine::sphere_world::World;
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only, as the stars' plans (tests/sphere_plan.rs): the chart's and the sphere's arithmetic is the same in
/// the same order but for the math libraries' last bits, and nothing cancels. A float is compared by its row's or
/// list's size as a whole.
const TOLERANCE: f64 = 1e-12;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("floats").iter().map(float).collect()
}

fn v3(v: &Value) -> V3 {
    let f = floats(v);
    [f[0], f[1], f[2]]
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

/// A string of float32s as 8 hex digits each.
fn hex32(v: &Value) -> Vec<f32> {
    let text = v.as_str().expect("float32s in hex");
    (0..text.len() / 8).map(|i| f32::from_bits(u32::from_str_radix(&text[8 * i..8 * i + 8], 16).expect("hex"))).collect()
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().expect("whole numbers").iter().map(|x| x.as_i64().expect("a whole number")).collect()
}

fn vectors() -> Value {
    let path = common::vectors("sphere_sierpinski_plan.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn cube_world(case: &Value) -> World {
    let a = &case["A"];
    World::new(case["n"].as_i64().unwrap(), [whole(&a[0]), whole(&a[1]), whole(&a[2])], float(&case["rho"])).expect("a world")
}

fn ico_world(case: &Value) -> IcoWorld {
    let face = ints(&case["face"]);
    let w = &case["weights"];
    let anchor = ([face[0] as usize, face[1] as usize, face[2] as usize], [whole(&w[0]), whole(&w[1]), whole(&w[2])]);
    IcoWorld::new(case["n"].as_i64().unwrap(), &anchor, float(&case["rho"])).expect("a world")
}

/// The largest error of each kind of value met, and how many were compared.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, f64)>);

impl Tally {
    /// got against want, both flat lists of floats, by the list's size: within TOLERANCE of it. Infinities and NaN
    /// must be the same ones.
    fn close(&mut self, kind: &str, at: &str, got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let entry = self.0.entry(kind.to_string()).or_insert((0, 0.0));
        entry.0 += 1;
        if want.iter().any(|x| !x.is_finite()) || got.iter().any(|x| !x.is_finite()) {
            for (g, w) in got.iter().zip(want) {
                assert!(g == w || (g.is_nan() && w.is_nan()), "{kind} at {at}: {got:?} where {want:?} is wanted");
            }
            return;
        }
        let size = want.iter().fold(0.0f64, |s, x| s.hypot(*x));
        let off = got.iter().zip(want).fold(0.0f64, |s, (g, w)| s.hypot(g - w));
        let error = if off == 0.0 { 0.0 } else { off / size };
        entry.1 = entry.1.max(error);
        assert!(error <= TOLERANCE, "{kind} at {at}: {got:?} where {want:?} is wanted ({error:e} of its size)");
    }

    /// float32 rows made of floats (the chart's, within rounding): each number within a float32 step of the add-on's,
    /// or within TOLERANCE of its row's size (as tests/sphere_plan.rs's close32()).
    fn close32(&mut self, kind: &str, at: &str, got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let (mut count, mut worst, mut differing) = (0, 0.0f64, 0);
        for (r, (g_row, w_row)) in got.chunks(4).zip(want.chunks(4)).enumerate() {
            let size = w_row.iter().fold(0.0f64, |s, x| s.hypot(f64::from(*x)));
            for (i, (g, w)) in g_row.iter().zip(w_row).enumerate() {
                count += 1;
                let steps = if g.to_bits() == w.to_bits() || (*g == 0.0 && *w == 0.0) || (g.is_nan() && w.is_nan()) {
                    0.0
                } else if g.is_finite() && w.is_finite() && g.is_sign_negative() == w.is_sign_negative() {
                    (i64::from(g.to_bits()) - i64::from(w.to_bits())).abs() as f64
                } else if g.is_finite() && w.is_finite() {
                    f64::INFINITY
                } else {
                    f64::NAN
                };
                differing += usize::from(steps != 0.0);
                if steps > 1.0 || steps.is_nan() {
                    let off = (f64::from(*g) - f64::from(*w)).abs();
                    assert!(off <= TOLERANCE * size, "{kind} at {at}: row {r} number {i} is {g:e} where {w:e} is wanted");
                } else {
                    worst = worst.max(steps);
                }
            }
        }
        let entry = self.0.entry(format!("{kind} (float32 numbers, the worst a step off)")).or_insert((0, 0.0));
        entry.0 += count;
        entry.1 = entry.1.max(worst);
        self.0.entry(format!("{kind} (float32 numbers not bit-equal)")).or_insert((0, 0.0)).0 += differing;
    }

    fn report(&self) {
        for (kind, (count, worst)) in &self.0 {
            println!("{kind}: {count}, the worst off by {worst:.1e}");
        }
    }
}

/// What the checks read of a plan of either layout, and its sphere rows for a frame.
struct Got {
    finest: i64,
    fine_from: i64,
    first: i64,
    levels: Vec<usize>,
    base: Color,
    base_cuts: i64,
    on_planet: bool,
    newton: (usize, usize),
    e_delta: [i64; 2],
    height: f64,
    extent: f64,
    walls: V3,
    m_corner: V3,
    /// The anchor's and the corner's reference rows.
    references: [Vec<f64>; 2],
    buffer: Vec<[f32; 4]>,
    fold: Vec<f32>,
    rows: Box<dyn Fn(&Frame) -> Vec<[f32; 4]>>,
}

/// The carpet's plan on a cube world, its levels' data checked to be the motif's own at its levels.
fn carpet_plan(world: &mut World, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<Got> {
    let got = Plan::<Carpet>::with_motif(world, camera, pixel_angle, clip_end)?;
    let data: Vec<_> = got.levels.iter().map(|l| <Carpet as Motif<World>>::level_data(world, *l).unwrap()).collect();
    assert_eq!(got.data, data, "the levels' data");
    let corner: Vec<_> = got.levels.iter().map(|l| <Carpet as Motif<World>>::corner_level_data(*l).unwrap()).collect();
    assert_eq!(got.corner_data, corner, "the levels' data from the corner");
    let flat = |rows: [[f64; 4]; 5]| rows.iter().flatten().copied().collect::<Vec<f64>>();
    Some(Got {
        finest: got.finest,
        fine_from: got.fine_from,
        first: got.first,
        levels: got.levels.clone(),
        base: got.base,
        base_cuts: got.base_cuts,
        on_planet: got.on_planet,
        newton: got.newton,
        e_delta: [got.charts.anchor.e_delta, got.charts.corner.e_delta],
        height: got.height,
        extent: got.extent,
        walls: got.walls,
        m_corner: got.charts.m_corner,
        references: [flat(plan::reference_rows(&got.charts.anchor, got.newton.0)), flat(plan::reference_rows(&got.charts.corner, got.newton.1))],
        buffer: plan::level_buffer(&got).expect("a level buffer"),
        fold: plan::fold_matrix(&got.fold).to_vec(),
        rows: Box::new(move |frame| plan::sphere_rows(&got, frame)),
    })
}

/// The gasket's plan on an icosahedron world (as carpet_plan()).
fn gasket_plan(world: &mut IcoWorld, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<Got> {
    let got = IcoPlan::<Gasket>::with_motif(world, camera, pixel_angle, clip_end)?;
    let data: Vec<_> = got.levels.iter().map(|l| <Gasket as Motif<IcoWorld>>::level_data(world, *l).unwrap()).collect();
    assert_eq!(got.data, data, "the levels' data");
    let corner: Vec<_> = got.levels.iter().map(|l| <Gasket as Motif<IcoWorld>>::corner_level_data(*l).unwrap()).collect();
    assert_eq!(got.corner_data, corner, "the levels' data from the corner");
    let flat = |rows: [[f64; 4]; 5]| rows.iter().flatten().copied().collect::<Vec<f64>>();
    Some(Got {
        finest: got.finest,
        fine_from: got.fine_from,
        first: got.first,
        levels: got.levels.clone(),
        base: got.base,
        base_cuts: got.base_cuts,
        on_planet: got.on_planet,
        newton: got.newton,
        e_delta: [got.charts.anchor.e_delta, got.charts.corner.e_delta],
        height: got.height,
        extent: got.extent,
        walls: got.walls,
        m_corner: got.charts.m_corner,
        references: [flat(ico::reference_rows(&got.charts.anchor, got.newton.0)), flat(ico::reference_rows(&got.charts.corner, got.newton.1))],
        buffer: ico::level_buffer(&got).expect("a level buffer"),
        fold: ico::fold_matrix(&got.fold).to_vec(),
        rows: Box::new(move |frame| ico::sphere_rows(&got, frame)),
    })
}

#[test]
fn constants() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(LEVEL_ROWS as i64, c["LEVEL_ROWS"].as_i64().unwrap());
    assert_eq!(plan::MAX_LEVELS as i64, c["MAX_LEVELS"].as_i64().unwrap());
    // (the add-on's default motif: a map that doesn't say draws it)
    assert_eq!(MOTIF, c["default"].as_str().unwrap());
    let bits = |v: &Value| v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect::<Vec<_>>();
    for (key, name, first, footprint, base) in [
        ("carpet", <Carpet as Motif<World>>::name(), <Carpet as Motif<World>>::first_level(), <Carpet as Motif<World>>::finest_footprint(), <Carpet as Motif<World>>::base()),
        ("gasket", <Gasket as Motif<IcoWorld>>::name(), <Gasket as Motif<IcoWorld>>::first_level(), <Gasket as Motif<IcoWorld>>::finest_footprint(), <Gasket as Motif<IcoWorld>>::base()),
    ] {
        let want = &c[key];
        assert_eq!(name, want["name"].as_str().unwrap(), "{key}: its name");
        assert_eq!(first, want["first_level"].as_i64().unwrap(), "{key}: its first level");
        assert_eq!(footprint.to_bits(), want["finest_footprint"].as_u64().unwrap(), "{key}: its finest footprint");
        assert_eq!(base.map(f64::to_bits).to_vec(), bits(&want["base"]), "{key}: its base");
    }
}

#[test]
fn plans_and_buffers() {
    let all = vectors();
    let colors = &all["colors"];
    let mut tally = Tally::default();
    let (mut plans, mut nones, mut frames, mut covered, mut counted) = (0, 0, 0, 0, 0);
    for layout in ["cube", "ico"] {
        for case in all[layout].as_array().unwrap() {
            let at = format!("the {layout} world 2^{} at {}, rho {}", case["n"], case["text"], float(&case["rho"]));
            let (mut cube, mut icosahedron) = if layout == "cube" { (Some(cube_world(case)), None) } else { (None, Some(ico_world(case))) };
            for want in case["plans"].as_array().unwrap() {
                let at = format!("{at}, camera {:?}", v3(&want["camera"]));
                let (camera, pixel_angle, clip_end) = (v3(&want["camera"]), float(&want["pixel_angle"]), float(&want["clip_end"]));
                let got = match (cube.as_mut(), icosahedron.as_mut()) {
                    (Some(world), _) => carpet_plan(world, camera, pixel_angle, clip_end),
                    (_, Some(world)) => gasket_plan(world, camera, pixel_angle, clip_end),
                    _ => unreachable!(),
                };
                if want.get("none").is_some() {
                    assert!(got.is_none(), "{at}: the add-on raises");
                    nones += 1;
                    continue;
                }
                let got = got.unwrap_or_else(|| panic!("{at}: no plan"));
                plans += 1;
                // Whole numbers, flags and the levels drawn: exactly
                assert_eq!(got.finest, want["finest"].as_i64().unwrap(), "{at}: the finest level");
                assert_eq!(got.fine_from, want["fine_from"].as_i64().unwrap(), "{at}: the first fine level");
                assert_eq!(got.first, want["first"].as_i64().unwrap(), "{at}: the first level");
                assert_eq!(got.levels.iter().map(|l| *l as i64).collect::<Vec<_>>(), ints(&want["levels"]), "{at}: the levels");
                assert_eq!(got.base_cuts, want["base_cuts"].as_i64().unwrap(), "{at}: the base's cuts");
                assert_eq!(got.on_planet, want["on_planet"].as_bool().unwrap(), "{at}: on the planet");
                assert_eq!(vec![got.newton.0 as i64, got.newton.1 as i64], ints(&want["newton"]), "{at}: the Newton steps");
                assert_eq!(got.e_delta.to_vec(), ints(&want["e_delta"]), "{at}: the references' views");
                // (the base is the motif's or a cut-out's color, to the last bit)
                let base: Vec<u64> = want["base"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
                assert_eq!(got.base.map(f64::to_bits).to_vec(), base, "{at}: the base color");
                covered += usize::from(got.base != Carpet::BASE);
                counted += usize::from(got.base_cuts != 0);
                // Floats, from the chart's and the sphere's arithmetic
                tally.close("height", &at, &[got.height], &[float(&want["height"])]);
                tally.close("extent", &at, &[got.extent], &[float(&want["extent"])]);
                tally.close("walls", &at, &got.walls, &floats(&want["walls"]));
                tally.close("corner offset", &at, &got.m_corner, &floats(&want["m_corner"]));
                for (k, name) in ["reference_anchor", "reference_corner"].iter().enumerate() {
                    let Some(wanted) = want.get(*name) else { continue };
                    // (a row's own size: its parts are different powers of the view's size, which a flat norm would swamp)
                    for (r, (g, w)) in got.references[k].chunks(4).zip(floats(wanted).chunks(4)).enumerate() {
                        tally.close(name, &format!("{at}, row {r}"), g, w);
                    }
                }
                // The level buffer, every row to the bit: the first of each level the plan's, the next three the world's
                // (the anchor's place in the level's cells), the last two the level's colors
                assert_eq!(got.buffer.len(), got.levels.len() * LEVEL_ROWS, "{at}: the level buffer's rows");
                let heads = hex32(&want["level_heads"]);
                for (i, level) in got.levels.iter().enumerate() {
                    let rows: Vec<f32> = got.buffer[i * LEVEL_ROWS..(i + 1) * LEVEL_ROWS].iter().flatten().copied().collect();
                    let bits = |values: &[f32]| values.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                    assert_eq!(bits(&rows[0..4]), bits(&heads[4 * i..4 * i + 4]), "{at}: level {level}'s first row");
                    assert_eq!(bits(&rows[4..16]), bits(&hex32(&case["level_rows"][level.to_string()])), "{at}: level {level}'s place");
                    let index = if layout == "cube" { *level as i64 - 1 } else { *level as i64 };
                    assert_eq!(bits(&rows[16..24]), bits(&hex32(&colors[index.to_string()])), "{at}: level {level}'s colors");
                }
                // The sphere buffer's rows for the frames recorded
                for frame in want["frames"].as_array().unwrap() {
                    let fog = floats(&frame["fog"]);
                    let tiles = floats(&frame["tiles"]);
                    let size = floats(&frame["pixel_size"]);
                    let input = Frame {
                        camera,
                        pixel_size: [size[0], size[1]],
                        fog: [0, 1, 2, 3, 4].map(|r| [fog[4 * r], fog[4 * r + 1], fog[4 * r + 2], fog[4 * r + 3]]),
                        sun_direction: v3(&frame["sun"]),
                        tiles: [tiles[0], tiles[1], tiles[2], tiles[3]],
                        behind: frame["behind"].as_bool().unwrap(),
                    };
                    let rows = (got.rows)(&input);
                    assert_eq!(rows.len(), plan::SPHERE_ROWS.len());
                    let flat: Vec<f32> = rows.iter().flatten().copied().collect();
                    tally.close32("sphere rows", &at, &flat, &hex32(&frame["rows"]));
                    frames += 1;
                }
            }
        }
    }
    println!("{plans} plans ({covered} under a coarser level's cut-out, {counted} of them counted odd), {nones} the add-on raises for, {frames} frames' rows");
    tally.report();
    // (the vectors have views under cut-outs of both counts, and plans that the add-on raises for)
    assert!(plans > 150 && frames > 60 && covered > 40 && counted > 10 && nones >= 8);
}

/// A fixture's views (tools/sphere_shader_fixture.py's, for a motif) against the plans: the levels, the finest and
/// the Newton steps, and every row of both buffers.
fn fixture_views(file: &str) {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../godot/tests").join(file);
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap();
    let mut tally = Tally::default();
    for view in fixture["views"].as_array().unwrap() {
        let name = view["name"].as_str().unwrap();
        let p = &view["plan"];
        assert_eq!(p["motif"].as_str(), Some(MOTIF), "{name}: the motif");
        let weights = [whole(&p["anchor"][0]), whole(&p["anchor"][1]), whole(&p["anchor"][2])];
        let (n, rho) = (p["n"].as_i64().unwrap(), p["rho"].as_f64().unwrap());
        let camera: Vec<f64> = view["camera"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let camera = [camera[0], camera[1], camera[2]];
        let height = view["height"].as_f64().unwrap();
        let pixel_angle = 2.0 * (view["fov"].as_f64().unwrap().to_radians() / 2.0).tan() / height;
        let far = view["far"].as_f64().unwrap();
        let got = if p["layout"].as_str() == Some(ico::LAYOUT) {
            let face = ints(&p["face"]);
            let anchor = ([face[0] as usize, face[1] as usize, face[2] as usize], weights);
            gasket_plan(&mut IcoWorld::new(n, &anchor, rho).expect("a world"), camera, pixel_angle, far)
        } else {
            carpet_plan(&mut World::new(n, weights, rho).expect("a world"), camera, pixel_angle, far)
        }
        .expect("a plan");
        let levels: Vec<usize> = p["levels"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(got.levels, levels, "{name}: the levels");
        assert_eq!(got.finest, p["finest"].as_i64().unwrap(), "{name}: the finest level");
        assert_eq!(vec![got.newton.0 as i64, got.newton.1 as i64], ints(&p["newton"]), "{name}: the Newton steps");
        // The fixture's rows: its camera, a sun, the picture's pixels and no tile pass, no fog
        let (width, tall) = ((height as i64 * 16 / 9) as f64, height);
        let sun = [0.35f64, -0.45, 0.82];
        let length = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
        let input = Frame {
            camera,
            pixel_size: [2.0 / width, 2.0 / tall],
            fog: [[0.0; 4]; 5],
            sun_direction: sun.map(|x| x / length),
            tiles: [width, tall, 0.0, 0.0],
            behind: false,
        };
        let rows: Vec<f32> = (got.rows)(&input).iter().flatten().copied().collect();
        let wanted = |rows: &Value| -> Vec<f32> { rows.as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32)).collect() };
        tally.close32(&format!("{name}: sphere rows"), name, &rows, &wanted(&view["rows"]));
        let buffer: Vec<f32> = got.buffer.iter().flatten().copied().collect();
        let want_levels = wanted(&view["levels"]);
        assert_eq!(buffer.len(), want_levels.len(), "{name}: the levels' rows");
        assert_eq!(buffer, want_levels, "{name}: the levels' rows");
        // The fold by rows as the shader's mat4 by columns (the icosahedron's in floats, the port's and the add-on's
        // each their own roundings of it)
        let fold: Vec<f64> = view["fold"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let mut want_fold = [0.0f32; 16];
        want_fold[15] = 1.0;
        for r in 0..3 {
            for c in 0..3 {
                want_fold[4 * c + r] = fold[3 * r + c] as f32;
            }
        }
        tally.close32(&format!("{name}: the fold"), name, &got.fold, &want_fold);
    }
    tally.report();
}

#[test]
fn the_carpet_fixtures_views() {
    fixture_views("sphere_carpet_shader_fixture.json");
}

#[test]
fn the_gasket_fixtures_views() {
    fixture_views("sphere_gasket_shader_fixture.json");
}
