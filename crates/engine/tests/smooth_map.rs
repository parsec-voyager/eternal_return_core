//! The smooth monkey's map as the substitution tests load it (vectors/engine/map_monkey_penrose.json, written by
//! tools/engine_maps.py from the add-on's tile_monkey_penrose): its chart made from the mesh alone by the supplier, and
//! what a smooth map's file holds beside the mesh (the faces' bounds, the balls the search ranks faces by, the
//! search's polynomials) the supplier's own, within what the add-on's chart gave on the small meshes of
//! supply_bounds.rs: a billionth of a value's own size where the computation is direct (their worst was 1e-11), the
//! same for an irregular face's fitted polynomial (the fit's two solvers agree to fewer digits than a sum does).

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::smooth::Stop;
use eternal_return_engine::supply::Supplier;

/// The largest difference, as a share of the largest number (or of 1, for tiny ones), which must be under `tolerance`
fn apart(name: &str, got: &[f64], want: &[f64], tolerance: f64) -> f64 {
    assert_eq!(got.len(), want.len(), "{name}: how many");
    let size = want.iter().fold(1.0f64, |m, w| m.max(w.abs()));
    let worst = got.iter().zip(want).fold(0.0f64, |m, (g, w)| m.max((g - w).abs())) / size;
    assert!(worst <= tolerance, "{name}: {worst:e} of {size} apart");
    worst
}

#[test]
fn the_monkeys_bounds_from_its_mesh_are_the_add_ons() {
    bounds_of("monkey_penrose");
}

/// The smooth Darb torus's (vectors/engine/map_darb_torus_smooth.json: Loop's chart on 1,980 triangles, the girih mesh of the
/// add-on's Darb builder): the same checks on a chart of triangles, whose order is 5 and whose special points are the 10
/// corners of the outer rim and the 10 of the inner
#[test]
fn the_smooth_darb_torus_bounds_from_its_mesh_are_the_add_ons() {
    bounds_of("darb_torus_smooth");
}

fn bounds_of(name: &str) {
    let map = sub_map::sub_map(name);
    let smooth = map.smooth.as_ref().expect("a smooth map");
    let data = &map.data;
    assert_eq!(smooth.chart.order, data["order"].as_u64().unwrap() as usize);
    let positions: Vec<[f64; 3]> = sub_map::floats(&data["positions"]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let corners: Vec<Vec<usize>> = data["faces"].as_array().unwrap().iter().map(|f| sub_map::ints(f).into_iter().map(|v| v as usize).collect()).collect();
    let mut supplier = Supplier::new(positions, corners).unwrap();
    let chart = supplier.chart().unwrap();
    let found = loop {
        match supplier.bounds(&chart) {
            Err(Stop::Need(need)) => supplier.give(&chart, &need).unwrap(),
            other => break other.unwrap(),
        }
    };
    let faces = map.mesh.len();
    let each = [
        ("sigma_lo", apart("sigma_lo", &found.sigma_lo, &sub_map::floats(&data["mesh_sigma_lo"]), 1e-9)),
        ("sigma_hi", apart("sigma_hi", &found.sigma_hi, &sub_map::floats(&data["mesh_sigma_hi"]), 1e-9)),
        ("bend", apart("bend", &found.bend, &sub_map::floats(&data["bend"]), 1e-9)),
        ("middle", apart("middle", &found.middle.concat(), &sub_map::floats(&data["ball_middle"]), 1e-9)),
        ("radius", apart("radius", &found.radius, &sub_map::floats(&data["ball_radius"]), 1e-9)),
    ];
    // The search's polynomials: every eighth face's, a face's 4 x 4 x 3 numbers
    let every = data["search_every"].as_u64().unwrap() as usize;
    let sample = sub_map::floats(&data["search_sample"]);
    let width = found.search.len() / faces;
    let mine: Vec<f64> = (0..faces).step_by(every).flat_map(|f| found.search[f * width..(f + 1) * width].to_vec()).collect();
    let search = apart("the search patches", &mine, &sample, 1e-9);
    // The search runs on the supplier's own polynomials: the map the tests load made them from the same mesh
    assert_eq!(map.search.patches.as_ref().unwrap(), &found.search, "the map's search patches are the supplier's");
    let irregular = smooth.chart.regular.iter().filter(|r| !**r).count();
    println!("{name}: {faces} faces, {irregular} irregular; apart: {}, search {search:e}", each.iter().map(|(n, w)| format!("{n} {w:e}")).collect::<Vec<_>>().join(", "));
    assert!(irregular >= 6, "{irregular} irregular faces");
}
