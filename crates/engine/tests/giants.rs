//! A cells map's giant levels ([`eternal_return_engine::giants`]) on the cube, by hand. (Held to the bit against the
//! add-on's by its tools/checks/giants.py, random walks with loops over deep worlds, and in flight by its
//! tools/probes/giants_check.py.)

use dashu::integer::IBig;
use eternal_return_engine::below::{Places, World};
use eternal_return_engine::chart::{Bilinear, Chart};
use eternal_return_engine::giants::{Giants, Here};
use eternal_return_engine::inside::{Bars, CellMotif};
use eternal_return_engine::mesh::Mesh;

fn motif(pieces: &[(Vec<f64>, i64)]) -> CellMotif {
    let mut motif = CellMotif::default();
    if !pieces.is_empty() {
        let polygons = pieces.iter().flat_map(|(p, _)| p.clone()).collect();
        let counts = vec![4; pieces.len()];
        motif.bars.insert(0, Bars { polygons, reversed: Vec::new(), width: 4, counts, edges: vec![false; pieces.len()] });
        motif.paints.insert(0, pieces.iter().map(|(_, paint)| *paint).collect());
    }
    motif
}

#[test]
fn the_tint_of_a_deep_cube() {
    let positions: Vec<[f64; 3]> = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let mesh = Mesh::new(faces, vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    // 30 levels of 2, the anchor at face 0's middle; the drone over it
    let middle = IBig::from(1) << 29;
    let text = format!("30 2 0 {middle:x} {middle:x}");
    let (_, world) = World::from_text(&text, 1.0, 2, &mesh).unwrap();
    let whole = motif(&[(vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0], 7)]);
    let none = motif(&[]);
    let here = |motif| Here {
        text: &text,
        world: &world,
        levels: 30,
        k: 2,
        mesh: &mesh,
        chart: &flat,
        face: 0,
        sides: 4,
        sigma: 1.0,
        base: (&middle, &middle),
        d: [0.25, 0.25],
        foot: [0.0; 3],
        sight: 1.0,
        motif,
    };
    // A piece filling every cell: the walk down from level 5 stops at once, at level 4
    let mut places = Places::default();
    assert_eq!(Giants::default().tint(&mut places, &here(&whole), 5).unwrap(), Some((4, (false, 7))));
    // No pieces: down to level 0 and none found; asked again from the same foot, the walk holds
    let mut giants = Giants::default();
    assert_eq!(giants.tint(&mut places, &here(&none), 5).unwrap(), None);
    assert_eq!(giants.tint(&mut places, &here(&none), 5).unwrap(), None);
    // Each giant level's nearest edge is the face's side: the point is a quarter unit past the face's middle, 2^29 -
    // 0.25 units from it, less the sight. None is within a sight, so the edge draws no giant level
    let (found, left) = giants.answer(&mut places, &here(&none), 3).unwrap();
    assert_eq!((found, left), (None, 2f64.powi(29) - 1.25));
    assert_eq!(giants.edge(&mut places, &here(&none), 6, |_| false).unwrap(), 6);
}
