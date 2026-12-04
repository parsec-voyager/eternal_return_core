//! The floor's builds on worker threads of this host's own: a queue the lowest priority first (the floor's decisions
//! rate them so), an ask for a level whose build is still waiting taking its place (or only rating it again where it
//! waits), one under way left to finish. Each build is the engine's on the map shared read-only: a cells map's
//! (cell_floor::build()), or a substitution map's (sub_floor::build()), whose levels' tiles are cut from the map's
//! kept levels, shared by the workers and the tick (levels::Levels: a level two builds want is cut once).

use crate::map::Map;
use crate::mesh_data::{MeshBuilder, MeshData};
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::cell_floor::{BuildAsk, BuildMap, build};
use eternal_return_engine::cells::Floor;
use eternal_return_engine::chart::V3;
use eternal_return_engine::levels::{self, Here, Levels};
use eternal_return_engine::records::Built;
use eternal_return_engine::sub_floor;
use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// A build asked for: its level, priority (lower first), what to build and the world it was asked in (its text, its
/// levels: a loop or a recenter makes another while it waits), the camera then (map units) and on a substitution map
/// the point below it (a deep level kept far wider than the build wants is trimmed round it)
pub struct Job {
    pub d: i64,
    pub priority: f64,
    pub ask: BuildAsk,
    pub world: Arc<World>,
    pub text: String,
    pub levels: i64,
    pub camera: V3,
    pub below: Option<Below>,
}

/// A level's bars as its mesh's surface, colored by its level's table, laid out on the worker as Godot keeps it
/// (mesh_data): a smooth map's levels are tens of thousands of bars each, cut to follow the surface; laid out on the
/// frame's thread they took 6 to 17 ms of it a level, and Godot's own conversion of the arrays 9 to 17 ms more
pub fn level_mesh(map: &Map, d: i64, bars: &Floor) -> MeshData {
    use godot::prelude::Color;
    let table = map.level_colors(d);
    let corners: usize = bars.sizes.iter().map(|s| *s as usize).sum();
    let mut mesh = MeshBuilder::with_capacity(corners);
    let mut at = 0usize;
    for (bar, &size) in bars.sizes.iter().enumerate() {
        let size = size as usize;
        let p: Vec<eternal_return_engine::chart::V3> = (at..at + size)
            .map(|c| [bars.corners[3 * c] as f64, bars.corners[3 * c + 1] as f64, bars.corners[3 * c + 2] as f64])
            .collect();
        at += size;
        let normal = crate::polygon_normal(&p);
        let c = table.get(bars.codes[bar].max(0) as usize).copied().unwrap_or(map.colors.outline);
        let color = Color::from_rgba(c[0], c[1], c[2], c[3]);
        mesh.polygon(p.iter().map(|q| [q[0] as f32, q[1] as f32, q[2] as f32]), normal, color);
    }
    mesh.finish()
}

/// A build finished: its level, the world it was built in (its text), its mesh, record and how many bars it drew (or
/// why it failed), how long it ran (s), and what it was asked for (the ask and the camera then)
pub struct Done {
    pub d: i64,
    pub text: String,
    pub result: Result<(MeshData, Built, usize), String>,
    pub ran: f64,
    pub ask: BuildAsk,
    pub camera: V3,
}

/// What an ask became: handed in (new, or in place of one still waiting), only rated again where it waits, or left to
/// one under way
pub enum Asked {
    Submitted,
    Rated,
    Running,
}

#[derive(Default)]
struct Queue {
    pending: Vec<Job>,
    running: BTreeSet<i64>,
    done: Vec<Done>,
    stop: bool,
}

pub struct Workers {
    shared: Arc<(Mutex<Queue>, Condvar)>,
    threads: Vec<JoinHandle<()>>,
}

/// A substitution map's build (sub_floor::build()): its level's tiles from the kept levels (cut there if they're not
/// kept wide enough), told the time now on the tick's clock (how recent the other builds' needs of the level are)
fn run_rule(map: &Map, kept: &Levels, clock: Instant, job: &Job) -> Result<(Floor, Built), String> {
    let floor = map.rule_floor.as_ref().ok_or("not a substitution map")?;
    let below = job.below.as_ref().ok_or("a substitution map's build without the point below")?;
    let chart = map.chart();
    let of = levels::Map {
        rule: floor.rule,
        mesh: &map.mesh,
        chart: &chart,
        search: &map.search,
        faces: &floor.faces,
        corner_edges: &map.corner_edges,
        overbuilt: map.tunables.overbuilt,
    };
    let at = sub_floor::BuildMap { levels: &of, twist: &map.twist, drawing: &floor.drawing, constants: &map.constants };
    let here = Here { text: &job.text, world: &job.world, levels: job.levels };
    map.asked(|| sub_floor::build(&at, kept, &here, below, &job.ask, clock.elapsed().as_secs_f64())).map_err(|e| format!("{e:?}"))
}

fn run(map: &Map, kept: &Levels, clock: Instant, job: &Job) -> Result<(Floor, Built), String> {
    if map.rule_floor.is_some() {
        return run_rule(map, kept, clock, job);
    }
    let (outlined, cores): (Vec<_>, Option<Vec<_>>) = (map.outlined.iter().map(|b| b.borrowed()).collect(), map.cores.as_ref().map(|c| c.iter().map(|b| b.borrowed()).collect()));
    let tables = eternal_return_engine::bars::Tables { kinds: &map.kinds, rots: map.orient.len() / 8, orient: &map.orient, middles: &map.middles, radii: &map.radii };
    let chart = map.chart();
    let at = BuildMap {
        mesh: &map.mesh,
        chart: &chart,
        search: &map.search,
        sigma: &map.sigma,
        sigma_hi: &map.sigma_hi,
        twist: &map.twist,
        tables: &tables,
        outlined: &outlined,
        cores: cores.as_deref(),
        constants: &map.constants,
    };
    map.asked(|| build(&at, &job.world, job.levels, map.k, &job.ask)).map_err(|e| format!("{e:?}"))
}

impl Workers {
    /// Workers for the map's builds, with its kept levels (a substitution map's; a cells map's stay empty) and the
    /// tick's clock
    pub fn new(map: Arc<Map>, kept: Arc<Levels>, clock: Instant, count: usize) -> Workers {
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let threads = (0..count)
            .map(|_| {
                let (shared, map, kept) = (shared.clone(), map.clone(), kept.clone());
                std::thread::spawn(move || {
                    let (lock, ready) = &*shared;
                    loop {
                        let job = {
                            let mut queue = lock.lock().expect("the queue's lock");
                            while queue.pending.is_empty() && !queue.stop {
                                queue = ready.wait(queue).expect("the queue's lock");
                            }
                            if queue.stop {
                                return;
                            }
                            let first = (0..queue.pending.len()).fold(0, |best, i| if queue.pending[i].priority < queue.pending[best].priority { i } else { best });
                            let job = queue.pending.remove(first);
                            queue.running.insert(job.d);
                            job
                        };
                        let began = Instant::now();
                        let result = run(&map, &kept, clock, &job).map(|(bars, built)| (level_mesh(&map, job.d, &bars), built, bars.sizes.len()));
                        let ran = began.elapsed().as_secs_f64();
                        let mut queue = lock.lock().expect("the queue's lock");
                        queue.running.remove(&job.d);
                        queue.done.push(Done { d: job.d, text: job.text, result, ran, ask: job.ask, camera: job.camera });
                    }
                })
            })
            .collect();
        Workers { shared, threads }
    }

    /// A build asked for: in place of its level's still waiting, or left to one under way
    pub fn ask(&self, job: Job) -> Asked {
        let (lock, ready) = &*self.shared;
        let mut queue = lock.lock().expect("the queue's lock");
        if queue.running.contains(&job.d) {
            return Asked::Running;
        }
        match queue.pending.iter_mut().find(|waiting| waiting.d == job.d) {
            Some(waiting) => *waiting = job,
            None => queue.pending.push(job),
        }
        ready.notify_one();
        Asked::Submitted
    }

    /// Level d's build still waiting rated again (its priority), not handed in again (Rated); Running if it's under
    /// way; None if there's none
    pub fn rate(&self, d: i64, priority: f64) -> Option<Asked> {
        let mut queue = self.shared.0.lock().expect("the queue's lock");
        if queue.running.contains(&d) {
            return Some(Asked::Running);
        }
        let waiting = queue.pending.iter_mut().find(|waiting| waiting.d == d)?;
        waiting.priority = priority;
        Some(Asked::Rated)
    }

    /// Level d's build let go, if it's still waiting
    pub fn cancel(&self, d: i64) {
        self.shared.0.lock().expect("the queue's lock").pending.retain(|waiting| waiting.d != d);
    }

    /// The builds finished since the last look
    pub fn finished(&self) -> Vec<Done> {
        std::mem::take(&mut self.shared.0.lock().expect("the queue's lock").done)
    }

    /// (waiting, under way)
    pub fn load(&self) -> (usize, usize) {
        let queue = self.shared.0.lock().expect("the queue's lock");
        (queue.pending.len(), queue.running.len())
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shared.0.lock().expect("the queue's lock").stop = true;
        self.shared.1.notify_all();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
