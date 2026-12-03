//! A synthetic tileset streamed from a folder: selected for a view until it's complete, its ground measured, the
//! valley level followed and the floor kept.

use eternal_return_earth::flight::{Ground, Settings};
use eternal_return_earth::geo::{V3, across, add, ecef, length, sub, times, up_and_height};
use eternal_return_earth::synthetic::{height, write};
use eternal_return_earth::tileset::{Limits, Tileset, View};
use std::time::{Duration, Instant};

const FOCUS: (f64, f64) = (46.5, 10.0);

/// A view from camera looking along forward, 45 degrees to each side, on a screen 1000 pixels high
fn view(camera: V3, forward: V3, target: f64) -> View {
    let (side, other) = across(forward);
    let s = 0.5f64.sqrt();
    let planes = [add(times(forward, s), times(side, s)), sub(times(forward, s), times(side, s)),
        add(times(forward, s), times(other, s)), sub(times(forward, s), times(other, s))]
        .iter().map(|n| [n[0], n[1], n[2], 0.0]).collect();
    View { camera, forward, planes, k: 500.0, target }
}

/// The tileset streamed for a view until its selection is complete and nothing's loading (at most 20 s)
fn settle(tiles: &mut Tileset, view: &View, around: f64) {
    let started = Instant::now();
    // (a selection is made for a moved view no sooner than a twentieth of a second after the last)
    std::thread::sleep(Duration::from_millis(60));
    let mut made = false;
    loop {
        tiles.take_results(&mut || true, &mut |_, _| {});
        made |= tiles.selection(view, around.max(1.0), around, false);
        let done = made && tiles.latest().is_some_and(|s| s.complete && s.wanted() == 0) && tiles.requests().1 == 0;
        if done || started.elapsed() > Duration::from_secs(20) {
            assert!(done, "the view never completed: {} ({:?})", tiles.info(), tiles.error_message);
            return;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

#[test]
fn streamed_and_measured() {
    let folder = std::env::temp_dir().join(format!("eternal_return_earth_{}", std::process::id()));
    let root = write(&folder, FOCUS, 2.0, 7).unwrap();
    let limits = Limits { workers: 8, decoders: 2, in_flight: 16, memory: 100_000_000 };
    let mut tiles = Tileset::new(&root, None, limits);
    // From 300 km up, looking straight down: the coarse tiles, the view complete
    let high = ecef(FOCUS.0.to_radians(), FOCUS.1.to_radians(), 300_000.0);
    let down = times(up_and_height(high).0, -1.0);
    settle(&mut tiles, &view(high, down, 16.0), 0.0);
    let coarse = tiles.latest().unwrap().draw.len();
    assert!(coarse >= 1, "nothing drawn from 300 km: {}", tiles.info());
    // From 2 km over the plain, 0.3 degrees north of the mountain: finer tiles, the ground where the tileset has it
    let (lat, lon) = (FOCUS.0 + 0.3, FOCUS.1);
    let low = ecef(lat.to_radians(), lon.to_radians(), height(FOCUS, lat, lon) + 2000.0);
    let down = times(up_and_height(low).0, -1.0);
    settle(&mut tiles, &view(low, down, 16.0), 2000.0);
    let fine = tiles.latest().unwrap();
    assert!(fine.draw.len() > coarse, "no finer from 2 km: {} then {}", coarse, fine.draw.len());
    assert!(fine.fallbacks.is_empty(), "stand-ins in a complete view");
    let mut ground = Ground::new(Settings::default());
    let over = ground.ground_height(&mut tiles, low).expect("ground under the camera");
    // (the finest tiles' cells are flat between their corners: a few meters off the bumpy ground)
    assert!((over - 2000.0).abs() < 20.0, "the ground {over} m under a camera 2000 m over it");
    let near = ground.surface_distance(&mut tiles, low).unwrap();
    assert!(near <= over + 1e-6 && near > 0.9 * over, "the nearest ground {near} m, straight down {over}");
    // Under the ground: negative, and the floor moves the drone out to a floor over it
    let under = add(low, times(down, over + 50.0));
    let depth = ground.ground_height(&mut tiles, under).unwrap();
    assert!(depth < 0.0 && depth > -100.0, "50 m under the ground reads {depth}");
    let reach = 5.0;
    let moved = ground.floor_move(&mut tiles, under, reach).expect("a move out of the ground");
    let out = add(under, moved);
    let floor = ground.floor_of(out, reach);
    let clear = ground.ground_height(&mut tiles, out).unwrap();
    assert!(clear > 0.0 && (tiles.nearest_ground(out, 1e4).unwrap().0 - floor).abs() < 0.01 * floor + 0.05,
        "moved {} m to {clear} m over the ground, the floor {floor}", length(moved));
    // Far over the ground: no move
    assert!(ground.floor_move(&mut tiles, low, reach).is_none());
    // The valley level: on the mountain's side the base comes down toward the plain's level, never over the ground
    let (lat, lon) = (FOCUS.0, FOCUS.1 + 0.03);
    let slope = ecef(lat.to_radians(), lon.to_radians(), height(FOCUS, lat, lon) + 500.0);
    let down = times(up_and_height(slope).0, -1.0);
    settle(&mut tiles, &view(slope, down, 16.0), 500.0);
    ground.follow_base(&mut tiles, slope);
    let below = up_and_height(slope).1 - ground.ground_height(&mut tiles, slope).unwrap();
    let base = ground.base();
    assert!(base <= below + 1e-6 && base < height(FOCUS, lat, lon) - 200.0 && base > 150.0,
        "the valley level {base} m, the ground below at {below}");
    assert!(ground.base_height(slope) > 500.0);
    assert_eq!(tiles.attribution(), "Synthetic; Test");
    std::fs::remove_dir_all(&folder).ok();
}
