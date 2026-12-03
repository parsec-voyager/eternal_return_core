//! The floor's builds on worker threads of this host's own: a queue the lowest priority first (the floor's decisions
//! rate them so), an ask for a level whose build is still waiting taking its place, one under way left to finish.
//! Each build is the engine's (cell_floor::build()) on the map shared read-only.

use crate::map::Map;
use eternal_return_engine::below::World;
use eternal_return_engine::cell_floor::{BuildAsk, BuildMap, build};
use eternal_return_engine::cells::Floor;
use eternal_return_engine::records::Built;
use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// A build asked for: its level, priority (lower first), what to build and the world it was asked in (its text, its
/// levels: a loop or a recenter makes another while it waits)
pub struct Job {
    pub d: i64,
    pub priority: f64,
    pub ask: BuildAsk,
    pub world: Arc<World>,
    pub text: String,
    pub levels: i64,
}

/// A built level's mesh as Godot takes it (its bars' corners, each bar's normal and color on each, the triangles'
/// corners), made on the worker: a smooth map's levels are tens of thousands of bars each, cut to follow the surface,
/// and laid out on the frame's thread they took 6 to 17 ms of it a level
pub struct LevelMesh {
    pub vertices: Vec<godot::prelude::Vector3>,
    pub normals: Vec<godot::prelude::Vector3>,
    pub colors: Vec<godot::prelude::Color>,
    pub indices: Vec<i32>,
}

/// A level's bars as its mesh's arrays, colored by its level's table
pub fn level_mesh(map: &Map, d: i64, bars: &Floor) -> LevelMesh {
    use godot::prelude::{Color, Vector3};
    let table = map.level_colors(d);
    let corners: usize = bars.sizes.iter().map(|s| *s as usize).sum();
    let (mut vertices, mut normals, mut colors, mut indices) =
        (Vec::with_capacity(corners), Vec::with_capacity(corners), Vec::with_capacity(corners), Vec::with_capacity(3 * corners));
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
        let first = vertices.len() as i32;
        for q in &p {
            vertices.push(Vector3::new(q[0] as f32, q[1] as f32, q[2] as f32));
            normals.push(normal);
            colors.push(color);
        }
        for i in 1..size as i32 - 1 {
            indices.extend([first, first + i, first + i + 1]);
        }
    }
    LevelMesh { vertices, normals, colors, indices }
}

/// A build finished: its level, the world it was built in (its text), its mesh and record (or why it failed), and
/// how long it ran (s)
pub struct Done {
    pub d: i64,
    pub text: String,
    pub result: Result<(LevelMesh, Built), String>,
    pub ran: f64,
}

/// What an ask became: handed in (new, or in place of one still waiting), or left to one under way
pub enum Asked {
    Submitted,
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

fn run(map: &Map, job: &Job) -> Result<(Floor, Built), String> {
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
    pub fn new(map: Arc<Map>, count: usize) -> Workers {
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let threads = (0..count)
            .map(|_| {
                let (shared, map) = (shared.clone(), map.clone());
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
                        let result = run(&map, &job).map(|(bars, built)| (level_mesh(&map, job.d, &bars), built));
                        let ran = began.elapsed().as_secs_f64();
                        let mut queue = lock.lock().expect("the queue's lock");
                        queue.running.remove(&job.d);
                        queue.done.push(Done { d: job.d, text: job.text, result, ran });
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
