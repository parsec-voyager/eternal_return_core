//! sphere_planet.json: a planet under the sphere maps' motifs against the add-on's own (its planet.py and sphere.py's
//! Plan given a planet, recorded by tools/record_engine_sphere_planet.py): for cameras over worlds of each layout, under
//! each motif, with pyramids of two geometries and a few handoffs, the plan (the level the motif starts at, the levels
//! drawn, the finest, the base color and its count of cut-outs, whether the planet is under them, the level buffer's
//! rows) and the planet's two rows of the sphere buffer; and the tiles a few views need (view_tiles()).

mod common;

use dashu::integer::IBig;
use eternal_return_engine::planet::{self, Grid, Handoff, Key};
use eternal_return_engine::sphere_chart::V3;
use eternal_return_engine::sphere_ico::{self as ico, IcoPlan, IcoStars, IcoWorld};
use eternal_return_engine::sphere_plan::{self as plan, CubeStars, Motif, Plan};
use eternal_return_engine::sphere_sierpinski::{Carpet, Color, Gasket, LEVEL_ROWS};
use eternal_return_engine::sphere_world::{self as world, World};
use serde_json::Value;
use std::collections::HashSet;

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

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().expect("whole numbers").iter().map(|x| x.as_i64().expect("a whole number")).collect()
}

/// A string of float32s as 8 hex digits each, as their bits.
fn hex32(v: &Value) -> Vec<u32> {
    let text = v.as_str().expect("float32s in hex");
    (0..text.len() / 8).map(|i| u32::from_str_radix(&text[8 * i..8 * i + 8], 16).expect("hex")).collect()
}

fn bits32(rows: &[[f32; 4]]) -> Vec<u32> {
    rows.iter().flatten().map(|x| x.to_bits()).collect()
}

fn vectors() -> Value {
    let path = common::vectors("sphere_planet.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn grid(v: &Value) -> Grid {
    let at = |k: &str| v[k].as_i64().unwrap();
    Grid { tile: at("tile"), columns: at("columns"), rows: at("rows"), levels: at("levels") }
}

/// What the checks read of a plan of either layout and motif.
struct Got {
    first: i64,
    finest: i64,
    fine_from: i64,
    levels: Vec<usize>,
    base: Color,
    base_cuts: i64,
    on_planet: bool,
    newton: (usize, usize),
    n: i64,
    buffer: Vec<[f32; 4]>,
}

macro_rules! got {
    ($plan:expr, $buffer:expr) => {{
        let p = $plan?;
        let buffer = $buffer(&p).expect("a level buffer");
        Some(Got {
            first: p.first,
            finest: p.finest,
            fine_from: p.fine_from,
            levels: p.levels.clone(),
            base: p.base,
            base_cuts: p.base_cuts,
            on_planet: p.on_planet,
            newton: p.newton,
            n: p.n,
            buffer,
        })
    }};
}

/// The plan of a layout's motif over a planet, and the handoff level the planet module gives it.
fn plan_of(layout: &str, motif: &str, case: &Value, want: &Value, handoff: &Handoff) -> (Option<Got>, Option<i64>) {
    let (camera, pixel_angle, clip_end) = (v3(&want["camera"]), float(&want["pixel_angle"]), float(&want["clip_end"]));
    let planet = Some(handoff);
    if layout == "cube" {
        let a = &case["A"];
        let mut w = World::new(case["n"].as_i64().unwrap(), [whole(&a[0]), whole(&a[1]), whole(&a[2])], float(&case["rho"])).unwrap();
        let first = if motif == "stars" { <CubeStars as Motif<World>>::first_level() } else { <Carpet as Motif<World>>::first_level() };
        let level = planet::handoff_level(first, world::LEVEL_SHIFT, world::UNIT_ANGLE, handoff);
        let got = if motif == "stars" {
            (|| got!(Plan::<CubeStars>::with_planet(&mut w, camera, pixel_angle, clip_end, planet), plan::level_buffer))()
        } else {
            (|| got!(Plan::<Carpet>::with_planet(&mut w, camera, pixel_angle, clip_end, planet), plan::level_buffer))()
        };
        (got, level)
    } else {
        let face = ints(&case["face"]);
        let weights = &case["weights"];
        let anchor = ([face[0] as usize, face[1] as usize, face[2] as usize], [whole(&weights[0]), whole(&weights[1]), whole(&weights[2])]);
        let mut w = IcoWorld::new(case["n"].as_i64().unwrap(), &anchor, float(&case["rho"])).unwrap();
        let first = if motif == "stars" { <IcoStars as Motif<IcoWorld>>::first_level() } else { <Gasket as Motif<IcoWorld>>::first_level() };
        let level = planet::handoff_level(first, ico::LEVEL_SHIFT, ico::UNIT_ANGLE, handoff);
        let got = if motif == "stars" {
            (|| got!(IcoPlan::<IcoStars>::with_planet(&mut w, camera, pixel_angle, clip_end, planet), ico::level_buffer))()
        } else {
            (|| got!(IcoPlan::<Gasket>::with_planet(&mut w, camera, pixel_angle, clip_end, planet), ico::level_buffer))()
        };
        (got, level)
    }
}

#[test]
fn constants() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(planet::PAGE as i64, c["PAGE"].as_i64().unwrap());
    assert_eq!(planet::POLE_GUARD.to_bits(), c["POLE_GUARD"].as_u64().unwrap());
    assert_eq!(vec![planet::GRID.0 as i64, planet::GRID.1 as i64], ints(&c["GRID"]));
    for (name, p) in c["pyramids"].as_object().unwrap() {
        let g = grid(p);
        assert_eq!(g.tau().to_bits(), p["tau"].as_u64().unwrap(), "{name}: tau");
        assert_eq!(g.finest_texel().to_bits(), p["finest_texel"].as_u64().unwrap(), "{name}: the finest texel");
    }
    assert_eq!(world::LEVEL_SHIFT, c["level_shift"]["cube"].as_i64().unwrap());
    assert_eq!(ico::LEVEL_SHIFT, c["level_shift"]["ico"].as_i64().unwrap());
    assert_eq!(world::UNIT_ANGLE.to_bits(), c["unit_angle"]["cube"].as_u64().unwrap());
    assert_eq!(ico::UNIT_ANGLE.to_bits(), c["unit_angle"]["ico"].as_u64().unwrap());
}

#[test]
fn plans_over_a_planet() {
    let all = vectors();
    let pyramids = &all["constants"]["pyramids"];
    let across = all["constants"]["ACROSS"].as_u64().unwrap() as usize;
    let (mut plans, mut nones, mut on, mut covered, mut odd, mut handed) = (0, 0, 0, 0, 0, 0);
    for layout in ["cube", "ico"] {
        for case in all[layout].as_array().unwrap() {
            let at = format!("the {layout} world {}, rho {}", case["text"], float(&case["rho"]));
            for want in case["plans"].as_array().unwrap() {
                let motif = want["motif"].as_str().unwrap();
                let name = want["pyramid"].as_str().unwrap();
                let g = grid(&pyramids[name]);
                let handoff = Handoff { finest_texel: g.finest_texel(), handoff: float(&want["handoff"]) };
                let at = format!("{at}, {motif} over {name} handing off at {}, camera {:?}", handoff.handoff, v3(&want["camera"]));
                let (got, level) = plan_of(layout, motif, case, want, &handoff);
                if want.get("none").is_some() {
                    assert!(got.is_none(), "{at}: the add-on raises");
                    nones += 1;
                    continue;
                }
                let got = got.unwrap_or_else(|| panic!("{at}: no plan"));
                plans += 1;
                assert_eq!(level, want["handoff_level"].as_i64(), "{at}: the handoff level");
                assert_eq!(got.first, want["first"].as_i64().unwrap(), "{at}: the first level");
                assert_eq!(got.finest, want["finest"].as_i64().unwrap(), "{at}: the finest level");
                assert_eq!(got.fine_from, want["fine_from"].as_i64().unwrap(), "{at}: the first fine level");
                assert_eq!(got.levels.iter().map(|l| *l as i64).collect::<Vec<_>>(), ints(&want["levels"]), "{at}: the levels");
                assert_eq!(got.base_cuts, want["base_cuts"].as_i64().unwrap(), "{at}: the base's cuts");
                assert_eq!(got.on_planet, want["on_planet"].as_bool().unwrap(), "{at}: on the planet");
                assert_eq!(vec![got.newton.0 as i64, got.newton.1 as i64], ints(&want["newton"]), "{at}: the Newton steps");
                let base: Vec<u64> = want["base"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
                assert_eq!(got.base.map(f64::to_bits).to_vec(), base, "{at}: the base color");
                // The level buffer to the bit: each level's first row the plan's, the rest the world's
                assert_eq!(got.buffer.len(), got.levels.len() * LEVEL_ROWS, "{at}: the level buffer's rows");
                let heads = hex32(&want["level_heads"]);
                for (i, level) in got.levels.iter().enumerate() {
                    let rows = bits32(&got.buffer[i * LEVEL_ROWS..(i + 1) * LEVEL_ROWS]);
                    assert_eq!(rows[0..4], heads[4 * i..4 * i + 4], "{at}: level {level}'s first row");
                    let key = format!("{level} {}", i64::from(*level as i64 >= got.fine_from));
                    assert_eq!(rows[4..], hex32(&case["level_rows"][motif][&key])[..], "{at}: level {level}'s rows");
                }
                // The planet's rows of the sphere buffer (the add-on's atlas's slots each way in the last)
                let rows = planet::planet_rows(&g, got.on_planet, got.n, 0.5, across).map(|r| r.map(|x| plan::clamp32(x) as f32));
                assert_eq!(bits32(&rows), hex32(&want["planet_rows"]), "{at}: the planet's rows");
                on += usize::from(got.on_planet);
                covered += usize::from(!got.on_planet);
                odd += usize::from(got.base_cuts != 0);
                handed += usize::from(got.first > 1 && !got.levels.is_empty());
            }
        }
    }
    println!("{plans} plans ({on} on the planet, {covered} covered, {odd} counted odd, {handed} drawing levels from a handoff), {nones} the add-on raises for");
    assert!(plans > 400 && on > 400 && covered > 10 && odd >= 4 && handed > 200 && nones >= 90);
}

#[test]
fn tiles_in_view() {
    let all = vectors();
    let pyramids = &all["constants"]["pyramids"];
    let (mut views, mut tiles, mut differing) = (0, 0, 0);
    for v in all["views"].as_array().unwrap() {
        let name = v["name"].as_str().unwrap();
        let g = grid(&pyramids[v["pyramid"].as_str().unwrap()]);
        let m = floats(&v["rays"]);
        // (the add-on's ray matrix by rows; the engine's rays by columns)
        let rays = [0, 1, 2].map(|c| [m[c], m[3 + c], m[6 + c]]);
        let size = floats(&v["pixel_size"]);
        let got = planet::view_tiles(
            &g,
            v3(&v["camera"]),
            v3(&v["normal"]),
            float(&v["kappa"]),
            float(&v["rho"]),
            v["n"].as_i64().unwrap(),
            &rays,
            [size[0], size[1]],
            float(&v["bias"]),
            planet::GRID,
        );
        let want: Vec<Key> = v["tiles"].as_array().unwrap().iter().map(|t| {
            let t = ints(t);
            (t[0], t[1], t[2])
        }).collect();
        // Every tile the add-on's: the rays' arithmetic is the same in the same order but for numpy's sums, so a ray
        // right on a tile's edge could fall either side of it; none has
        let (a, b): (HashSet<Key>, HashSet<Key>) = (got.iter().copied().collect(), want.iter().copied().collect());
        let off = a.symmetric_difference(&b).count();
        assert_eq!(off, 0, "{name}: {off} tiles not the add-on's ({:?} more, {:?} fewer)", a.difference(&b).collect::<Vec<_>>(), b.difference(&a).collect::<Vec<_>>());
        assert_eq!(got, want, "{name}: the tiles' order");
        // Coarse levels first, each tile of the pyramid's
        assert!(got.windows(2).all(|w| w[0].0 <= w[1].0) && got.iter().all(|t| g.has(*t)), "{name}: coarse first");
        views += 1;
        tiles += got.len();
        differing += off;
    }
    println!("{views} views, {tiles} tiles, {differing} not the add-on's");
    assert!(views >= 18 && tiles > 500);
}
