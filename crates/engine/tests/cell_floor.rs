//! A cells map's floor kept by the engine ([`eternal_return_engine::cell_floor`]): a start left to the host, the
//! builds under way in the order they were asked for, and a finished build taken in. (The whole tick is held to the
//! bit against the add-on's FloorTick in flight by its tools/probes/cell_floor_check.py.)

use dashu::integer::IBig;
use eternal_return_engine::below::World;
use eternal_return_engine::cell_floor::{CellFloor, Finished, Job, Map, Ticked};
use eternal_return_engine::chart::{Bilinear, Chart};
use eternal_return_engine::inside::CellMotif;
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::motion::Motion;
use eternal_return_engine::records::Built;
use eternal_return_engine::settle::Tunables;
use eternal_return_engine::tick::Settings;

fn job(asked: f64, urgent: bool) -> Job {
    Job { asked, priority: 1.0, center: [0.0; 3], world: "4 2 0 8 8".into(), coarse: false, urgent }
}

#[test]
fn builds_under_way_in_the_order_they_were_asked_for() {
    let mut floor = CellFloor::default();
    floor.submitted(5, job(1.0, false));
    floor.submitted(3, job(2.0, false));
    floor.submitted(5, job(3.0, true));
    assert_eq!(floor.jobs.iter().map(|(d, j)| (*d, j.asked)).collect::<Vec<_>>(), vec![(5, 3.0), (3, 2.0)], "asked again: in its place");
    floor.rerated(3, -2.0, true);
    floor.rerated(3, -3.0, false);
    assert_eq!((floor.jobs[1].1.priority, floor.jobs[1].1.urgent), (-3.0, true), "urgent if either was");
    floor.forget_job(5);
    floor.submitted(5, job(4.0, false));
    assert_eq!(floor.jobs.iter().map(|(d, _)| *d).collect::<Vec<_>>(), vec![3, 5], "gone and asked again: last");
}

#[test]
fn a_start_is_the_hosts_and_a_finished_build_is_taken_in() {
    let positions: Vec<[f64; 3]> = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let mesh = Mesh::new(faces, vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let text = "4 2 0 8 8";
    let (_, world) = World::from_text(text, 1.0, 2, &mesh).unwrap();
    let motif = CellMotif::default();
    let eight = IBig::from(8);
    let map = Map {
        text,
        world: &world,
        levels: 4,
        k: 2,
        mesh: &mesh,
        chart: &flat,
        corner_edges: &[1.0; 8],
        motif: &motif,
        face: 0,
        sides: 4,
        sigma: 1.0,
        base: (&eight, &eight),
        d: [0.0, 0.0],
        height: -0.25,
        foot: [0.5, 0.5, 0.0],
    };
    let settings = Settings { focal: 1000.0, bar: 0.01, outline: 1.0, radius: 12.0, min_bar_px: 0.3, sight: 100.0, fade: vec![], fade_grain: 32.0, fade_steps: 8.0 };
    let tunables = Tunables {
        fade_steps: 8.0,
        fade_grain: 32.0,
        fade_hold: 0.25,
        ink: 1.0,
        urgent_share: 0.1,
        refresh: 0.001,
        view_reach: 2.0,
        urgency_time: 0.5,
        build_slack: 1.4,
        overbuilt: 4.0,
        split_follow: 0.7,
        write_faces: 20000,
        dive_lead: 0.0,
    };
    let (mut floor, mut motion) = (CellFloor::default(), Motion::default());
    // Nothing drawn at a start: the host builds here and now
    let ticked = floor.tick(&mut motion, &map, [0.5, 0.5, -0.25], settings.clone(), &tunables, 0.0, 0.0, true, true, vec![]).unwrap();
    assert!(matches!(ticked, Ticked::Start));
    // A build asked for and finished: kept to write, its job done, its cost learned
    floor.submitted(2, Job { asked: 0.0, priority: -1.0, center: [0.5, 0.5, 0.0], world: text.into(), coarse: false, urgent: true });
    let built = Built { center: [0.5, 0.5, 0.0], camera: None, window: 50.0, shown: 1.0, coarse: false, cover: false, empty: false, split_height: None, holds: None, urgent: None, faces: 4 };
    let done = vec![Finished::Built { d: 2, world: text.into(), built, ran: Some(0.004) }, Finished::Failed { d: 9 }];
    floor.tick(&mut motion, &map, [0.5, 0.5, -0.25], settings, &tunables, 0.05, 0.05, true, true, done).unwrap();
    assert!(floor.jobs.is_empty());
    assert_eq!(motion.costs.guess("floor plain", 1.0, 0.02), 0.004);
    // The latency, from asked to collected, smoothed from its first guess: 0.1 + 0.2 (0.05 - 0.1)
    assert!((motion.wait("floor") - 0.09).abs() < 1e-12);
    let (_, ready) = floor.records.summary();
    assert_eq!(ready, vec![2]);
}
