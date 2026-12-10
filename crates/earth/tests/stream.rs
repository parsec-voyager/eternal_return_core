//! A synthetic tileset streamed from a folder: selected for a view until it's complete, its ground measured, the
//! valley level followed and the floor kept. And served over the web as Google's are, its root starting a session:
//! asked for once a run, however many times a map of it is flown.

use eternal_return_earth::flight::{Ground, Settings};
use eternal_return_earth::geo::{V3, across, add, ecef, length, sub, times, up_and_height};
use eternal_return_earth::loader::Loader;
use eternal_return_earth::synthetic::{height, write};
use eternal_return_earth::tileset::{Limits, Tileset, View};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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

/// What the test's server was asked for: each file's requests, and the sessions the tiles' requests carried
#[derive(Default)]
struct Asked {
    files: BTreeMap<String, usize>,
    sessions: BTreeMap<String, usize>,
}

/// A folder served over HTTP on this machine as Google's tiles are: each request for its root (tileset.json) starts a
/// session, whose id (its count) the root's links carry, and the links under them after them. The port, and what was
/// asked for.
fn serve(folder: PathBuf) -> (u16, Arc<Mutex<Asked>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Asked::default()));
    let kept = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (folder, asked) = (folder.clone(), kept.clone());
            std::thread::spawn(move || answer(stream, &folder, &asked));
        }
    });
    (port, asked)
}

/// A connection's requests answered, one after another (kept alive, as the loader's are)
fn answer(mut stream: TcpStream, folder: &Path, asked: &Mutex<Asked>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            if header.trim().is_empty() {
                break;
            }
        }
        let target = line.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
        let (file, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        let mut body = std::fs::read(folder.join(file)).ok();
        {
            let mut asked = asked.lock().unwrap();
            *asked.files.entry(file.to_string()).or_default() += 1;
            if file == "tileset.json" {
                // A new session, carried by the root's links (the root's tile's and its children's)
                let session = asked.files["tileset.json"];
                body = body.map(|b| {
                    let text = String::from_utf8(b).unwrap();
                    let text = text.replace(".glb\"", &format!(".glb?session={session}\""));
                    text.replace(".json\"", &format!(".json?session={session}\"")).into_bytes()
                });
            } else {
                let session = query.split('&').find_map(|p| p.strip_prefix("session=")).unwrap_or("none");
                *asked.sessions.entry(session.to_string()).or_default() += 1;
            }
        }
        let (status, body) = match body {
            Some(body) => ("200 OK", body),
            None => ("404 Not Found", Vec::new()),
        };
        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n", body.len());
        if stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&body)).is_err() {
            return;
        }
    }
}

#[test]
fn a_session_a_run() {
    let folder = std::env::temp_dir().join(format!("eternal_return_earth_session_{}", std::process::id()));
    write(&folder, FOCUS, 2.0, 7).unwrap();
    let (port, asked) = serve(folder.clone());
    let root = format!("http://127.0.0.1:{port}/tileset.json");
    let limits = Limits { workers: 4, decoders: 2, in_flight: 8, memory: 100_000_000 };
    let high = ecef(FOCUS.0.to_radians(), FOCUS.1.to_radians(), 300_000.0);
    let down = times(up_and_height(high).0, -1.0);
    // The map flown, then another and this one again: its tiles made anew (a new node's), the root not asked for again
    let mut first = Tileset::new(&root, None, limits);
    settle(&mut first, &view(high, down, 16.0), 0.0);
    let shown = first.latest().unwrap().draw.len();
    drop(first);
    let tiles_once: usize = asked.lock().unwrap().sessions.values().sum();
    let mut again = Tileset::new(&root, None, limits);
    settle(&mut again, &view(high, down, 16.0), 0.0);
    assert_eq!(again.latest().unwrap().draw.len(), shown, "flown again, a different view: {}", again.info());
    drop(again);
    {
        let asked = asked.lock().unwrap();
        let roots = asked.files.get("tileset.json");
        assert_eq!(roots, Some(&1), "the root asked for again (a new session): {:?}", asked.files);
        let tiles: usize = asked.sessions.values().sum();
        assert!(tiles > tiles_once && tiles_once > 0, "the tiles not loaded again: {tiles_once}, then {tiles} in all");
        assert_eq!(asked.sessions.keys().collect::<Vec<_>>(), ["1"], "the tiles asked for outside the first session");
    }
    // The session run out (as a tileset tells it: its tiles refused for a while): forgotten, and the next tileset
    // starts a new one
    Loader::new(None, 0, 0).forget_session(&root);
    let mut renewed = Tileset::new(&root, None, limits);
    settle(&mut renewed, &view(high, down, 16.0), 0.0);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.files.get("tileset.json"), Some(&2), "no new session once forgotten: {:?}", asked.files);
    assert!(asked.sessions.get("2").is_some_and(|n| *n > 0), "the tiles not in the new session: {:?}", asked.sessions);
    std::fs::remove_dir_all(&folder).ok();
}
