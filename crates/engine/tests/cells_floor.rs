//! A cells floor level built all in one ([`eternal_return_engine::cells::floor`]) on a flat unit cube: a plain build
//! is its walk's cells, each one's face's root placed and (u, v) gathered, their bars and the bars' cut near the
//! camera, as each of those does it; and a coarse build's re-rooting of faces whose cells are far from their root
//! moves no bar. (On real maps it's held to the bit against the add-on's own build on recorded builds.)

use dashu::integer::IBig;
use eternal_return_engine::bars::{self, Bars, Measures, Tables, View};
use eternal_return_engine::below::World;
use eternal_return_engine::cells::{Ask, FloorAsk, cells, floor};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::numbers::quotient;
use eternal_return_engine::tiling::split_near_flat;

fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

// A square cell's bars: the cell, and a triangle in it
const POLYGONS: [f64; 16] = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.25, 0.25, 0.75, 0.25, 0.5, 0.75, f64::NAN, f64::NAN];
const ORIENT: [f64; 8] = [1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0];
const MEASURES: Measures = Measures { bar_flatness: 2e-3, push_share: 0.5, push_step: 100000.0 / 16777216.0, push_least_height: 0.25, push_least_sin: 0.017, split_ahead: 0.5 };

struct Case {
    positions: Vec<V3>,
    faces: Vec<Vec<usize>>,
    mesh: Mesh,
    world: World,
    m: IBig,
}

fn case() -> Case {
    let (positions, faces) = cube();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    // The anchor face 0's middle, 1024 units across a face; level M = 64 cells across a face, a cell 16 map units
    Case { positions, faces, mesh, world: World::new(IBig::from(1024), 1.0, 0, IBig::from(512), IBig::from(512)), m: IBig::from(64) }
}

/// A build of the case's level round center out to reach (a coarse one: re-rooted past coarse_coef steps)
fn built<'a>(c: &'a Case, chart: &Chart, center: V3, reach: f64, coarse: bool, coarse_coef: i64) -> (Ask<'a>, View, eternal_return_engine::cells::Floor) {
    let window = if coarse { reach * 2f64.sqrt() } else { reach };
    let ask = Ask { m: &c.m, scale: 16.0, center, window, cap: 1024, start: (0, IBig::from(32), IBig::from(32)) };
    let view = View { center, window: reach, boxed: coarse, cover_reach: if coarse { Some(reach * 0.999) } else { None }, camera: Some([center[0], center[1], 40.0]), outline_within: 0.0, height: 30.0 };
    let tables = Tables { kinds: &[0], rots: 1, orient: &ORIENT, middles: &[0.5, 0.5], radii: &[0.75] };
    let level = bars::Level { scale: 16.0, small: 1.0 / 64.0, unit: Some(1.0 / 1024.0) };
    let motif = [Bars { kind: 0, mirror: false, polygons: &POLYGONS, counts: &[4, 3], codes: &[0, 4], width: 4, span: 2f64.sqrt(), probe: &[0, 2] }];
    let (ones, zeros) = (vec![1.0; 6], vec![0.0; 6]);
    let floor_ask = FloorAsk {
        coarse, coarse_coef, sigma: &ones, sigma_hi: &ones, twist: &zeros, tables: &tables, level: &level, outlined: &motif, cores: None,
        view: &View { ..view }, measures: &MEASURES, split_middle: [center[0], center[1], 40.0], split_tile: 15.0, split_ratio: 4.0,
    };
    let found = floor(&c.mesh, chart, &c.world, &ask, &floor_ask).unwrap();
    (ask, view, found)
}

#[test]
fn a_plain_build_is_its_walk_bars_and_cut() {
    let c = case();
    let flat_chart = Bilinear::new(&c.positions, &c.faces).unwrap();
    let chart = Chart::Flat(&flat_chart);
    let center = [40.0, -25.0, 0.0];
    let (ask, view, found) = built(&c, &chart, center, 300.0, false, 16);
    assert!(!found.sizes.is_empty() && found.left.is_empty() && !found.bends);
    // As each step does it
    let walked = cells(&c.mesh, &chart, &c.world, &ask).unwrap();
    let n = walked.face.len();
    let root = |f: i64| walked.roots.iter().find(|r| r.face as i64 == f).unwrap();
    let place: Vec<f64> = walked.face.iter().flat_map(|&f| root(f).place).collect();
    let ur: Vec<f64> = walked.face.iter().map(|&f| quotient(&root(f).i, &c.m)).collect();
    let vr: Vec<f64> = walked.face.iter().map(|&f| quotient(&root(f).j, &c.m)).collect();
    let kind: Vec<i64> = walked.kind.iter().map(|&k| k as i64).collect();
    let rel: Vec<f64> = walked.coef.iter().flat_map(|c| [c[0] as f64, c[1] as f64]).collect();
    let (rot, mirror, ev_x, ones, zeros) = (vec![0i64; n], vec![0u8; n], vec![0.0; n], vec![1.0; n], vec![0.0; n]);
    let tiles = bars::Tiles {
        face: &walked.face, kind: &kind, rot: &rot, mirror: &mirror, rel: &rel, place: &place, ur: &ur, vr: &vr, ev_x: &ev_x, ev_y: &ones,
        sigma: &ones, sigma_hi: &ones, twist: &zeros, sides: None,
    };
    let tables = Tables { kinds: &[0], rots: 1, orient: &ORIENT, middles: &[0.5, 0.5], radii: &[0.75] };
    let motif = [Bars { kind: 0, mirror: false, polygons: &POLYGONS, counts: &[4, 3], codes: &[0, 4], width: 4, span: 2f64.sqrt(), probe: &[0, 2] }];
    let level = bars::Level { scale: 16.0, small: 1.0 / 64.0, unit: Some(1.0 / 1024.0) };
    let plain = bars::level_bars(&chart, &tiles, &tables, &level, &motif, None, &view, &MEASURES).unwrap();
    let (corners, sizes, rows) = split_near_flat(&plain.corners, &plain.sizes, 3, [center[0], center[1], 40.0], 15.0, 4.0).unwrap();
    let codes: Vec<i8> = rows.iter().map(|&r| plain.codes[r as usize]).collect();
    let from_center: Vec<f32> = corners.chunks_exact(3).flat_map(|p| [(p[0] - center[0]) as f32, (p[1] - center[1]) as f32, (p[2] - center[2]) as f32]).collect();
    assert_eq!((found.sizes, found.codes, found.corners), (sizes, codes, from_center));
}

#[test]
fn re_rooting_a_coarse_build_moves_no_bar() {
    let c = case();
    let flat_chart = Bilinear::new(&c.positions, &c.faces).unwrap();
    let chart = Chart::Flat(&flat_chart);
    let center = [40.0, -25.0, 0.0];
    let reach = 600.0;
    // Its cells reach well past 16 steps from their roots
    let (ask, _view, rerooted) = built(&c, &chart, center, reach, true, 16);
    let walked = cells(&c.mesh, &chart, &c.world, &ask).unwrap();
    assert!(walked.coef.iter().any(|c| c[0].abs().max(c[1].abs()) >= 16), "the cells reach past 16 steps");
    let (_ask, _view, as_rooted) = built(&c, &chart, center, reach, true, i64::MAX);
    assert!(!rerooted.sizes.is_empty());
    assert_eq!((&rerooted.sizes, &rerooted.codes, rerooted.cover), (&as_rooted.sizes, &as_rooted.codes, as_rooted.cover));
    let most = rerooted.corners.iter().zip(&as_rooted.corners).fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
    assert!(most <= 1e-3, "corners {most} apart");
}
