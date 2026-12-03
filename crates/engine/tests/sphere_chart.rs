//! sphere_chart.json: the sphere maps' conformal charts (the cube's and the icosahedron's) against the add-on's own
//! (its sphere_chart.py, recorded by tools/record_engine_sphere_chart.py): the constants and the exact helpers to
//! the last bit, the series, the references' values, offsets forward and back, the walls, the charts and the folds
//! within rounding.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::sphere_chart::{self as chart, Chart, Charts, Complex, IcoReference, Reference, V3};
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only: the two do the same arithmetic in the same order but for the powers, roots and sines of their
/// math libraries (a last bit each) and numpy's sums of products, and no step of the chart cancels, so a value's
/// error is a few dozen roundings (1e-14 at most, measured: see the test's printed tallies). A value is compared by
/// its size as a whole (a complex number's modulus, a vector's length), since a part of it can be 0 to rounding (a
/// point on a wall) while the whole is not.
const TOLERANCE: f64 = 1e-12;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("floats").iter().map(float).collect()
}

fn complex(v: &Value) -> Complex {
    Complex::new(float(&v[0]), float(&v[1]))
}

fn v3(v: &Value) -> V3 {
    let f = floats(v);
    [f[0], f[1], f[2]]
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn fraction(numerator: &Value, denominator: &Value) -> RBig {
    RBig::from_parts(whole(numerator), UBig::try_from(whole(denominator)).unwrap())
}

/// The largest error of each kind of value met, and how many were compared.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, f64)>);

impl Tally {
    /// got against want, both flat lists of floats, by the list's size (and no less than `floor`): within
    /// `tolerance` of it. Infinities and NaN must be the same ones.
    fn close(&mut self, kind: &str, at: &str, got: &[f64], want: &[f64], floor: f64, tolerance: f64) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let entry = self.0.entry(kind.to_string()).or_insert((0, 0.0));
        entry.0 += 1;
        if want.iter().any(|x| !x.is_finite()) || got.iter().any(|x| !x.is_finite()) {
            for (g, w) in got.iter().zip(want) {
                assert!(g == w || (g.is_nan() && w.is_nan()), "{kind} at {at}: {got:?} where {want:?} is wanted");
            }
            return;
        }
        let size = want.iter().fold(0.0f64, |s, x| s.hypot(*x)).max(floor);
        let off = got.iter().zip(want).fold(0.0f64, |s, (g, w)| s.hypot(g - w));
        let error = if off == 0.0 { 0.0 } else { off / size };
        entry.1 = entry.1.max(error / (tolerance / TOLERANCE));
        assert!(error <= tolerance, "{kind} at {at}: {got:?} where {want:?} is wanted ({error:e} of its size)");
    }

    fn complex(&mut self, kind: &str, at: &str, got: Complex, want: Complex, floor: f64, tolerance: f64) {
        self.close(kind, at, &[got.re, got.im], &[want.re, want.im], floor, tolerance);
    }

    fn report(&self) {
        for (kind, (count, worst)) in &self.0 {
            println!("{kind}: {count}, the worst off by {worst:.1e} of its size");
        }
    }
}

fn flat(rows: &[Complex; 3]) -> Vec<f64> {
    rows.iter().flat_map(|z| [z.re, z.im]).collect()
}

fn rows_of(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().flat_map(|z| [float(&z[0]), float(&z[1])]).collect()
}

fn bits_same(what: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{what}: how many");
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(g.to_bits(), w.to_bits(), "{what} [{k}]: {g:e} where {w:e} is wanted");
    }
}

fn vectors() -> Value {
    let path = common::vectors("sphere_chart.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

#[test]
fn constants_and_exact_helpers() {
    let all = vectors();
    let c = &all["constants"];
    bits_same("A_RANCIC", &chart::A_RANCIC, &floats(&c["A_RANCIC"]));
    bits_same("RA", &[chart::RA], &[float(&c["RA"])]);
    for (name, got) in [("CB", chart::CB), ("CC", chart::CC), ("I13", chart::I13), ("MOBIUS_DET", chart::MOBIUS_DET)] {
        bits_same(name, &[got.re, got.im], &floats(&c[name]));
    }
    bits_same("WALLS", &chart::WALLS.concat(), &floats(&c["WALLS"]));
    bits_same("FAR_WALL", &[chart::FAR_WALL, chart::FAR_WALL_DISTANCE], &[float(&c["FAR_WALL"]), float(&c["FAR_WALL_DISTANCE"])]);
    assert_eq!(chart::FOLD_STEPS as u64, c["FOLD_STEPS"].as_u64().unwrap());
    assert_eq!(chart::ICO_FOLD_STEPS as u64, c["ICO_FOLD_STEPS"].as_u64().unwrap());
    bits_same("H_ICO", &chart::H_ICO, &floats(&c["H_ICO"]));
    bits_same("G_ICO", chart::g_ico(), &floats(&c["G_ICO"]));
    bits_same(
        "the icosahedron's angles",
        &[chart::ICO_SIDE, chart::ICO_ALTITUDE, chart::ROOT3_HALF],
        &[float(&c["ICO_SIDE"]), float(&c["ICO_ALTITUDE"]), float(&c["ROOT3_HALF"])],
    );
    bits_same("ICO_WALLS", &chart::ICO_WALLS.concat(), &floats(&c["ICO_WALLS"]));
    let geometry = chart::ico_geometry();
    let mut tally = Tally::default();
    // The vertices are walked to by reflections, sums of products that numpy may round another way
    tally.close("ICO_VERTICES", "all", &geometry.vertices.concat(), &floats(&c["ICO_VERTICES"]), 1.0, TOLERANCE);
    let faces: Vec<Vec<u64>> = c["ICO_FACES"].as_array().unwrap().iter().map(|f| f.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect()).collect();
    assert_eq!(geometry.faces.iter().map(|f| f.iter().map(|x| *x as u64).collect::<Vec<_>>()).collect::<Vec<_>>(), faces);

    let numbers = &all["numbers"];
    for case in numbers["fraction_float"].as_array().unwrap() {
        let got = chart::fraction_float(&whole(&case[0]), &whole(&case[1]), case[2].as_i64().unwrap());
        assert_eq!(got.to_bits(), case[3].as_u64().unwrap(), "fraction_float of {} / {} * 2^{}: {got:e}", case[0], case[1], case[2]);
    }
    for case in numbers["log2_int"].as_array().unwrap() {
        let got = chart::log2_int(&whole(&case[0]));
        assert_eq!(got.to_bits(), case[1].as_u64().unwrap(), "log2_int: {got} where {} is wanted", float(&case[1]));
    }
    for case in numbers["is_far"].as_array().unwrap() {
        assert_eq!(chart::is_far(complex(&case[0])), case[1].as_bool().unwrap(), "is_far of {:?}", complex(&case[0]));
    }
    for case in numbers["length"].as_array().unwrap() {
        assert_eq!(chart::length(v3(&case[0])).to_bits(), case[1].as_u64().unwrap(), "length of {:?}", v3(&case[0]));
    }
    for case in numbers["fold_point"].as_array().unwrap() {
        let p: Vec<IBig> = case[0].as_array().unwrap().iter().map(whole).collect();
        let (folded, g) = chart::fold_point(&[p[0].clone(), p[1].clone(), p[2].clone()]);
        let want: Vec<IBig> = case[1].as_array().unwrap().iter().map(whole).collect();
        assert_eq!(folded.to_vec(), want, "fold_point of {p:?}");
        let want_g: Vec<Vec<i64>> = case[2].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()).collect();
        assert_eq!(g.iter().map(|r| r.to_vec()).collect::<Vec<_>>(), want_g, "fold_point's matrix of {p:?}");
    }
    for case in numbers["fifth_power"].as_array().unwrap() {
        let got = chart::series_fifth_power(&floats(&case[0]), case[1].as_u64().unwrap() as usize);
        bits_same("series_fifth_power", &got, &floats(&case[2]));
    }

    let ico = &all["ico"];
    for case in ico["fold_point"].as_array().unwrap() {
        let vertices: Vec<usize> = case[0].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        let weights: Vec<IBig> = case[1].as_array().unwrap().iter().map(whole).collect();
        let (sorted, corners, g) =
            chart::ico_fold_point([vertices[0], vertices[1], vertices[2]], &[weights[0].clone(), weights[1].clone(), weights[2].clone()]).unwrap();
        assert_eq!(sorted.to_vec(), case[2].as_array().unwrap().iter().map(whole).collect::<Vec<_>>(), "ico_fold_point's weights");
        assert_eq!(corners.to_vec(), case[3].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect::<Vec<_>>());
        // A whole matrix by its size (3 unit rows): its zeros are zeros to rounding
        tally.close("ico_fold_point's matrix", &format!("{vertices:?}"), &g.concat(), &floats(&case[4]), 1.0, TOLERANCE);
    }
    for case in ico["vertex"].as_array().unwrap() {
        assert_eq!(chart::ico_vertex(v3(&case[0])) as u64, case[1].as_u64().unwrap(), "ico_vertex of {:?}", v3(&case[0]));
    }
    tally.report();
}

#[test]
fn series_and_roots() {
    let all = vectors();
    let mut tally = Tally::default();
    for (k, case) in all["series"].as_array().unwrap().iter().enumerate() {
        let (z0, z1, terms) = (complex(&case["Z0"]), complex(&case["Z1"]), case["terms"].as_u64().unwrap() as usize);
        let at = format!("case {k}");
        let mut check = |kind: &str, got: Complex, want: &Value| tally.complex(kind, &at, got, complex(want), 0.0, TOLERANCE);
        check("series_ratio", chart::series_ratio(z0, terms), &case["ratio"]);
        check("series_slope", chart::series_slope(z0, terms), &case["slope"]);
        check("series_divided", chart::series_divided(z0, z1, terms, &chart::A_RANCIC), &case["divided"]);
        check("quartic_divided", chart::quartic_divided(z0, z1), &case["quartic"]);
        check("fourth_root", chart::fourth_root(z0), &case["fourth_root"]);
        check("ico_series_ratio", chart::ico_series_ratio(z0, terms.min(16)), &case["ico_ratio"]);
        check("ico_series_slope", chart::ico_series_slope(z0, terms.min(16)), &case["ico_slope"]);
        check("ico_series_divided", chart::ico_series_divided(z0, z1, terms.min(16)), &case["ico_divided"]);
        let (x0, x1) = (Complex::from(3.0) * z0, Complex::from(3.0) * z1);
        for (i, p) in [5u32, 6].into_iter().enumerate() {
            check("power_divided", chart::power_divided(x0, x1, p), &case["power_divided"][i]);
            check("sector_root", chart::sector_root(x0, p), &case["sector_root"][i]);
        }
    }
    tally.report();
}

/// A reference's values against the recorded ones.
fn fields_same(tally: &mut Tally, at: &str, f: &Value, e: (i64, i64), reals: &[(&str, f64)], complexes: &[(&str, Complex)], n0: V3) {
    assert_eq!(e, (f["e_delta"].as_i64().unwrap(), f["e"].as_i64().unwrap()), "{at}: e_delta and e");
    for (name, got) in reals {
        // Powers of 2 (the scales) and 1 + |w0|^2
        tally.close("a reference's scales", &format!("{at} {name}"), &[*got], &[float(&f[*name])], 0.0, TOLERANCE);
    }
    for (name, got) in complexes {
        // w0 is a difference at the face's middle (u - RA): by 1, the size of what it's a difference of. The scaled
        // values are of size 1 too, or exactly 0 at the corner.
        tally.complex("a reference's values", &format!("{at} {name}"), *got, complex(&f[*name]), 1.0, TOLERANCE);
    }
    tally.close("a reference's direction", at, &n0, &floats(&f["n0"]), 1.0, TOLERANCE);
}

fn cube_fields(tally: &mut Tally, at: &str, f: &Value, r: &Reference) {
    fields_same(
        tally,
        at,
        f,
        (r.e_delta, r.e),
        &[("t", r.t), ("r", r.r), ("rho1", r.rho1), ("sigma", r.sigma), ("scale", r.scale), ("unit_scale", r.unit_scale), ("s0", r.s0)],
        &[("z0", r.z0), ("Z0", r.big_z0), ("W0", r.w0_series), ("v0", r.v0), ("u0", r.u0), ("w0", r.w0)],
        r.n0,
    );
}

fn ico_fields(tally: &mut Tally, at: &str, f: &Value, r: &IcoReference) {
    fields_same(
        tally,
        at,
        f,
        (r.e_delta, r.e),
        &[("t", r.t), ("r", r.r), ("rho1", r.rho1), ("sigma", r.sigma), ("scale", r.scale), ("unit_scale", r.unit_scale), ("s0", r.s0)],
        &[("xi0", r.xi0), ("T0", r.t0), ("G0", r.g0), ("w0t", r.w0t), ("w0", r.w0)],
        r.n0,
    );
}

/// How much the way back from m loses at a point: the series' root, z = Z^(1/4) (xi = T^(1/6)), is taken of the
/// anchor's Z plus a difference, so a point far nearer the domain's corner than the anchor keeps only the anchor's
/// digits (the reason for [`Charts`]: it measures such points from the corner). The root's error is rounding times
/// (|z0| / |z1|)^p, and the offset's, which divides by a sum of p terms of sizes |z0|^(p-1) down to |z1|^(p-1), that
/// times |z1| / |z0|.
fn way_back_loss(z0: Complex, z1: Complex, p: i32) -> f64 {
    if z1.abs() == 0.0 {
        return f64::INFINITY;
    }
    (z0.abs() / z1.abs()).powi(p - 1).max(1.0)
}

/// One reference's (or charts') answers: forward, back, the walls, the charts and the folds.
#[allow(clippy::too_many_arguments)]
fn answers<R: Chart>(
    tally: &mut Tally,
    at: &str,
    case: &Value,
    charts: &Charts<R>,
    forward: impl Fn(Complex) -> V3,
    back: impl Fn(V3, usize, usize) -> (Complex, [Complex; 3]),
    estimate: impl Fn(V3) -> Complex,
    at_point: impl Fn(Complex) -> (Complex, Complex),
    power: i32,
    normals: &chart::M3,
    steps: usize,
    walls: V3,
) {
    tally.close("the corner's offset", at, &charts.m_corner, &floats(&case["m_corner"]), 0.0, TOLERANCE);
    for (k, point) in case["points"].as_array().unwrap().iter().enumerate() {
        let at = format!("{at} point {k}");
        let d = complex(&point["D"]);
        let m = v3(&point["m"]);
        tally.close("forward_difference", &at, &forward(d), &m, 0.0, TOLERANCE);
        // Back from the recorded m (not this side's, so that the two start from the same bits)
        let want = complex(&point["back"]);
        let (z0, z1) = at_point(want);
        let loss = way_back_loss(z0, z1, power);
        if !(loss <= 1e9) || !want.re.is_finite() {
            // At the corner itself (or next to nothing from it) from an anchor away from it: nothing is kept, on
            // either side. Counted, not compared.
            tally.0.entry("inverse_difference past any digits (not compared)".to_string()).or_insert((0, 0.0)).0 += 1;
            continue;
        }
        let (got, rows) = back(m, chart::NEWTON, charts.anchor.terms());
        tally.complex("inverse_difference", &at, got, want, 0.0, TOLERANCE * loss);
        tally.complex("inverse_difference, as an estimate", &at, estimate(m), complex(&point["estimate"]), 0.0, TOLERANCE * loss);
        if !point["J"].is_null() {
            tally.close("inverse_difference's Jacobian", &at, &flat(&rows), &rows_of(&point["J"]), 0.0, TOLERANCE * loss);
        }
    }
    for (k, point) in case["charts"].as_array().unwrap().iter().enumerate() {
        let at = format!("{at} chart point {k}");
        let m = v3(&point["m"]);
        let corner = point["corner"].as_bool().unwrap();
        assert_eq!(charts.choose(m), corner, "{at}: which reference");
        let want = complex(&point["D"]);
        // The same loss where the anchor's reference is the one used (a point less than twice as near the corner).
        // A point measured from the corner is given by its offset from the anchor all the same, and the two sides'
        // offsets of the corner (m_corner) differ by a rounding: of the point's offset from the corner, that is a
        // rounding times how much nearer the corner it is than the anchor.
        let loss = if corner {
            let from_corner = [m[0] - charts.m_corner[0], m[1] - charts.m_corner[1], m[2] - charts.m_corner[2]];
            (chart::length(charts.m_corner) / chart::length(from_corner)).max(1.0)
        } else {
            let (z0, z1) = at_point(want);
            way_back_loss(z0, z1, power)
        };
        if !(loss <= 1e9) {
            tally.0.entry("Charts.inverse past any digits (not compared)".to_string()).or_insert((0, 0.0)).0 += 1;
            continue;
        }
        let (got, rows, used) = charts.inverse_jacobian(m, false);
        assert_eq!(used, corner);
        tally.complex("Charts.inverse", &at, got, want, 0.0, TOLERANCE * loss);
        tally.close("Charts.inverse's Jacobian", &at, &flat(&rows), &rows_of(&point["J"]), 0.0, TOLERANCE * loss);
        let (got, _) = charts.inverse(m, true);
        tally.complex("Charts.inverse, as an estimate", &at, got, complex(&point["estimate"]), 0.0, TOLERANCE * loss);
    }
    for (k, fold) in case["folds"].as_array().unwrap().iter().enumerate() {
        let at = format!("{at} fold {k}");
        let m = v3(&fold[0]);
        // The recorded walls, so both fold the same point across the same planes
        let (folded, r) = chart::fold_offsets(m, walls, steps, normals);
        // By the point's size before the fold: a fold lands some points next to the anchor from far away
        tally.close("fold_offsets", &at, &folded, &floats(&fold[1]), chart::length(m), TOLERANCE);
        tally.close("fold_offsets' reflection", &at, &r.concat(), &floats(&fold[2]), 1.0, TOLERANCE);
    }
}

#[test]
fn references_charts_and_folds() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut cube, mut ico) = (0, 0);
    for case in all["references"].as_array().unwrap() {
        let (n, a, b) = (case["n"].as_i64().unwrap(), whole(&case["a"]), whole(&case["b"]));
        let view = float(&case["view"]);
        let corner_view = if case["corner_view"].is_null() { None } else { Some(float(&case["corner_view"])) };
        let kind = case["kind"].as_str().unwrap();
        let at = format!("{kind} n {n} anchor ({a}, {b}) view {view}");
        let walls = v3(&case["walls"]);
        if kind == "cube" {
            cube += 1;
            let charts = Charts::cube(n, &a, &b, view, corner_view).expect("an anchor in the domain");
            let r = &charts.anchor;
            cube_fields(&mut tally, &at, &case["fields"], r);
            cube_fields(&mut tally, &format!("{at}, the corner's"), &case["corner"], &charts.corner);
            for d in case["dz_of"].as_array().unwrap() {
                let got = r.dz_of(&fraction(&d[0], &d[1]), &fraction(&d[2], &d[3]));
                bits_same(&format!("{at} dz_of"), &[got.re, got.im], &floats(&d[4]));
            }
            // A wall's distance is a forward difference like any other (to the wall's foot), so by its own size
            tally.close("wall_distances", &at, &r.wall_distances(), &walls, 0.0, TOLERANCE);
            tally.close("wall_distances", &at, &charts.corner.wall_distances(), &floats(&case["corner_walls"]), 0.0, TOLERANCE);
            answers(
                &mut tally,
                &at,
                case,
                &charts,
                |d| r.forward_difference(d),
                |m, newton, terms| r.inverse_jacobian(m, newton, terms),
                |m| r.inverse_difference(m, chart::ESTIMATE_NEWTON, chart::ESTIMATE_TERMS),
                |d| (r.z0, r.z0 + Complex::from(r.rho1) * (d / r.unit_scale)),
                4,
                &chart::WALLS,
                chart::FOLD_STEPS,
                walls,
            );
        } else {
            ico += 1;
            let charts = Charts::ico(n, &a, &b, view, corner_view).expect("an anchor in the domain");
            let r = &charts.anchor;
            ico_fields(&mut tally, &at, &case["fields"], r);
            ico_fields(&mut tally, &format!("{at}, the corner's"), &case["corner"], &charts.corner);
            for d in case["dz_of"].as_array().unwrap() {
                let got = r.dz_of(&fraction(&d[0], &d[1]), &fraction(&d[2], &d[3]));
                bits_same(&format!("{at} dz_of"), &[got.re, got.im], &floats(&d[4]));
            }
            tally.close("wall_distances", &at, &r.wall_distances(), &walls, 0.0, TOLERANCE);
            tally.close("wall_distances", &at, &charts.corner.wall_distances(), &floats(&case["corner_walls"]), 0.0, TOLERANCE);
            for point in case["points"].as_array().unwrap() {
                let (di, dj) = IcoReference::lattice_offset(complex(&point["D"]));
                bits_same(&format!("{at} lattice_offset"), &[di, dj], &floats(&point["lattice"]));
            }
            answers(
                &mut tally,
                &at,
                case,
                &charts,
                |d| r.forward_difference(d),
                |m, newton, terms| r.inverse_jacobian(m, newton, terms),
                |m| r.inverse_difference(m, chart::ESTIMATE_NEWTON, chart::ESTIMATE_TERMS),
                |d| (r.xi0, r.xi0 + Complex::from(r.rho1) * (d / r.unit_scale)),
                6,
                &chart::ICO_WALLS,
                chart::ICO_FOLD_STEPS,
                walls,
            );
        }
    }
    assert!(cube > 20 && ico > 20, "{cube} cube references and {ico} of the icosahedron's");
    println!("{cube} cube references, {ico} of the icosahedron's");
    tally.report();
}
