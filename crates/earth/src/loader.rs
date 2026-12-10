//! Loading (the add-on's tiles3d.Fetcher and Loader): threads that fetch (HTTPS kept alive, mostly waiting on the
//! network) and threads that decode what was fetched (a tileset's JSON flattened, a model's Content with its texture's
//! pixels), leaving the results for the frame to take. A tileset comes with its root's tile, fetched as soon as the
//! tileset is in: the view that needs a tileset needs its root's tile, to draw or to stand in for what's under it
//! (Google's finest tiles are each a tileset of their own).
//!
//! Google: requests carry the key, which is never in a URL that's kept or in an error's text. The root's request
//! starts a session, the one request Google bills: a web tileset's root is kept for the run (KEPT_ROOTS), so the
//! tiles flown again after another map are in the session they began.

use crate::content::{Content, decode_content};
use crate::geo::M4;
use crate::records::{GLB, JSON, Records, flatten, is_web};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A request's timeout (s)
const TIMEOUT: u64 = 20;
/// Fetchers start RAMP_STEP s apart after the first RAMP_FIRST, so connections open a few at a time: 32 opened at
/// once took 1 to 5 s for their first requests, the root's tilesets among them
const RAMP_FIRST: usize = 4;
const RAMP_STEP: f64 = 0.05;

/// A web tileset's root as first fetched this run, by its URL and the key it went with, and when. Its links carry the
/// session its request started (Google's: the one request Google bills, whose session the tiles under it are asked
/// for in), so a loader made again for the same tiles (a map of them flown again after another: the host's node for
/// it is a new one, its tileset and loader too) starts from it, in that session, rather than asking for the root
/// again. Forgotten when the session runs out (forget_session()), so the next one is asked for. Not a file's: a
/// synthetic tileset is written again for each map's place.
static KEPT_ROOTS: Mutex<Vec<KeptRoot>> = Mutex::new(Vec::new());

struct KeptRoot {
    url: String,
    key: Option<String>,
    data: Vec<u8>,
    at: Instant,
}

/// Whose a job is: the tree's generation, the node, and the node's row's epoch when it was asked for
pub type Key = (u64, usize, u32);

pub struct Job {
    pub key: Key,
    pub url: String,
    pub kind: u8,
    pub transform: Option<M4>,
    pub add: bool,
    pub error: f64,
    /// The tree's root's tileset (a web one's kept for the run: KEPT_ROOTS)
    pub root: bool,
    /// The tileset whose root's tile this is
    records: Option<Records>,
}

/// What couldn't be fetched or read: why (the key never in it), and the server's status if it gave one
#[derive(Debug, Clone)]
pub struct Failed {
    pub message: String,
    pub status: Option<u16>,
}

pub enum Loaded {
    /// A tileset, with its root's tile if it has one and it came
    Tileset(Records, Option<Content>),
    Tile(Content),
}

#[derive(Default)]
struct Queues {
    jobs: VecDeque<Job>,
    fetched: VecDeque<(Job, Vec<u8>)>,
    results: VecDeque<(Key, Result<Loaded, Failed>)>,
}

struct Shared {
    queues: Mutex<Queues>,
    jobs_ready: Condvar,
    fetched_ready: Condvar,
    stopped: AtomicBool,
    requests: AtomicU64,
    received: AtomicU64,
    key: Option<String>,
    agent: ureq::Agent,
}

pub struct Loader {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

/// The calling thread out of the frame's way: macOS's utility quality of service (run on the efficiency cores while
/// others want the performance ones), a lower priority elsewhere
fn to_background() {
    #[cfg(target_os = "macos")]
    // SAFETY: sets the calling thread's own quality of service
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: on Linux a thread has its own nice value, and 0 is the calling thread
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

impl Shared {
    fn redact(&self, text: &str) -> String {
        match &self.key {
            Some(key) if !key.is_empty() => text.replace(key, "<key>"),
            _ => text.to_string(),
        }
    }

    /// A URL's (or a file's) bytes; the key added to a web request's query
    fn get(&self, url: &str) -> Result<Vec<u8>, Failed> {
        if !is_web(url) {
            let path = url.strip_prefix("file://").unwrap_or(url).split(['?', '#']).next().unwrap_or("");
            return std::fs::read(path).map_err(|e| Failed { message: format!("{path}: {e}"), status: None });
        }
        let target = match &self.key {
            Some(key) => format!("{url}{}key={key}", if url.contains('?') { "&" } else { "?" }),
            None => url.to_string(),
        };
        let host = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("");
        // A kept-alive connection the server closed fails its next request: once more on another
        let mut last = Failed { message: String::new(), status: None };
        for _attempt in 0..2 {
            let response = match self.agent.get(&target).call() {
                Ok(response) => response,
                Err(error) => {
                    last = Failed { message: self.redact(&format!("{host}: {error}")), status: None };
                    continue;
                }
            };
            let status = response.status().as_u16();
            let mut body = response.into_body();
            let data = match body.with_config().limit(1 << 28).read_to_vec() {
                Ok(data) => data,
                Err(error) => {
                    last = Failed { message: self.redact(&format!("{host}: {error}")), status: None };
                    continue;
                }
            };
            self.requests.fetch_add(1, Ordering::Relaxed);
            self.received.fetch_add(data.len() as u64, Ordering::Relaxed);
            if status != 200 {
                return Err(Failed { message: self.redact(&format!("HTTP {status}: {}", error_message(&data))), status: Some(status) });
            }
            return Ok(data);
        }
        Err(last)
    }

    /// The tree's root's tileset: as kept this run for its URL and this key, else fetched (and kept, if it's a web
    /// one: KEPT_ROOTS)
    fn root(&self, url: &str) -> Result<Vec<u8>, Failed> {
        let mut kept = KEPT_ROOTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(root) = kept.iter().find(|r| r.url == url && r.key == self.key) {
            return Ok(root.data.clone());
        }
        // (not held while it's fetched: another loader's root, or this one's again, waits on no one's request)
        drop(kept);
        let data = self.get(url)?;
        if is_web(url) {
            kept = KEPT_ROOTS.lock().unwrap_or_else(|e| e.into_inner());
            kept.retain(|r| !(r.url == url && r.key == self.key));
            kept.push(KeptRoot { url: url.to_string(), key: self.key.clone(), data: data.clone(), at: Instant::now() });
        }
        Ok(data)
    }
}

/// A web API's error response's message (Google's JSON, sometimes in a list), else its first bytes
fn error_message(data: &[u8]) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_slice(data).ok();
    let body = parsed.as_ref().map(|b| b.get(0).unwrap_or(b));
    match body.and_then(|b| b.pointer("/error/message")).and_then(|m| m.as_str()) {
        Some(message) => message.to_string(),
        None => String::from_utf8_lossy(&data[..data.len().min(200)]).to_string(),
    }
}

fn fetch(shared: Arc<Shared>, i: usize) {
    to_background();
    if i >= RAMP_FIRST {
        std::thread::sleep(Duration::from_secs_f64((i - RAMP_FIRST + 1) as f64 * RAMP_STEP));
    }
    loop {
        let job = {
            let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if shared.stopped.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(job) = queues.jobs.pop_front() {
                    break job;
                }
                queues = shared.jobs_ready.wait(queues).unwrap_or_else(|e| e.into_inner());
            }
        };
        let fetched = if job.root { shared.root(&job.url) } else { shared.get(&job.url) };
        match fetched {
            Ok(data) => {
                let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
                // Tilesets first: what's under them isn't known, nor asked for, till they're in
                if job.kind == JSON {
                    queues.fetched.push_front((job, data));
                } else {
                    queues.fetched.push_back((job, data));
                }
                shared.fetched_ready.notify_one();
            }
            Err(failed) => {
                let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
                // A tileset's root's tile that didn't come: the tileset without it
                let result = match job.records {
                    Some(records) => Ok(Loaded::Tileset(records, None)),
                    None => Err(failed),
                };
                queues.results.push_back((job.key, result));
            }
        }
    }
}

fn decode(shared: Arc<Shared>) {
    to_background();
    loop {
        let (job, data) = {
            let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if shared.stopped.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(item) = queues.fetched.pop_front() {
                    break item;
                }
                queues = shared.fetched_ready.wait(queues).unwrap_or_else(|e| e.into_inner());
            }
        };
        let result = if job.kind == JSON {
            let records = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                serde_json::from_slice::<serde_json::Value>(&data)
                    .map_err(|e| format!("a tileset's JSON: {e}"))
                    .and_then(|tileset| flatten(&tileset, &job.url, job.transform, job.add, job.error))
            }))
            .unwrap_or_else(|_| Err("a tileset that can't be read".into()));
            match records {
                Ok(records) if !records.is_empty() && records.kinds[0] == GLB && records.urls[0].is_some() => {
                    // Its root's tile fetched now, before the jobs waiting, and the two given back as one
                    let root = Job {
                        key: job.key,
                        url: records.urls[0].clone().unwrap_or_default(),
                        kind: GLB,
                        transform: records.transforms[0],
                        add: false,
                        error: 0.0,
                        root: false,
                        records: Some(records),
                    };
                    let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
                    queues.jobs.push_front(root);
                    shared.jobs_ready.notify_one();
                    continue;
                }
                Ok(records) => Ok(Loaded::Tileset(records, None)),
                Err(message) => Err(Failed { message, status: None }),
            }
        } else {
            // (whatever a tile's bytes can do, a panic too, is a failure of that tile, not the end of this thread:
            // with its two decoders gone nothing would load any more, and nothing would say why)
            let content = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_content(&data, job.transform.as_ref())))
                .unwrap_or_else(|_| Err("a tile that can't be read".into()));
            match (job.records, content) {
                (Some(records), content) => Ok(Loaded::Tileset(records, content.ok())),
                (None, Ok(content)) => Ok(Loaded::Tile(content)),
                (None, Err(message)) => Err(Failed { message, status: None }),
            }
        };
        let mut queues = shared.queues.lock().unwrap_or_else(|e| e.into_inner());
        queues.results.push_back((job.key, result));
    }
}

impl Loader {
    /// workers fetching and decoders decoding; key: Google's (None: none added)
    pub fn new(key: Option<String>, workers: usize, decoders: usize) -> Loader {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(TIMEOUT)))
            .http_status_as_error(false)
            .max_idle_connections(workers + 8)
            .max_idle_connections_per_host(workers + 8)
            .user_agent("eternal_return")
            .build()
            .into();
        let shared = Arc::new(Shared {
            queues: Mutex::new(Queues::default()),
            jobs_ready: Condvar::new(),
            fetched_ready: Condvar::new(),
            stopped: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            received: AtomicU64::new(0),
            key,
            agent,
        });
        let mut threads = Vec::new();
        for i in 0..workers {
            let shared = shared.clone();
            if let Ok(thread) = std::thread::Builder::new().name(format!("earth-fetch-{i}")).spawn(move || fetch(shared, i)) {
                threads.push(thread);
            }
        }
        for i in 0..decoders {
            let shared = shared.clone();
            if let Ok(thread) = std::thread::Builder::new().name(format!("earth-decode-{i}")).spawn(move || decode(shared)) {
                threads.push(thread);
            }
        }
        Loader { shared, threads }
    }

    /// A node's tileset or tile asked for; root: the tree's root's tileset (a web one's kept for the run, and taken
    /// from there if it's been fetched: KEPT_ROOTS)
    #[allow(clippy::too_many_arguments)]
    pub fn submit(&self, key: Key, url: String, kind: u8, transform: Option<M4>, add: bool, error: f64, root: bool) {
        let mut queues = self.shared.queues.lock().unwrap_or_else(|e| e.into_inner());
        queues.jobs.push_back(Job { key, url, kind, transform, add, error, root, records: None });
        self.shared.jobs_ready.notify_one();
    }

    /// How long ago (s) the root kept for url and this loader's key was fetched, if one is: its session's age
    pub fn session_age(&self, url: &str) -> Option<f64> {
        let kept = KEPT_ROOTS.lock().unwrap_or_else(|e| e.into_inner());
        kept.iter().find(|r| r.url == url && r.key == self.shared.key).map(|r| r.at.elapsed().as_secs_f64())
    }

    /// The root kept for url and this loader's key forgotten (its session ran out): the next is asked for afresh
    pub fn forget_session(&self, url: &str) {
        let mut kept = KEPT_ROOTS.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|r| !(r.url == url && r.key == self.shared.key));
    }

    /// The next result, if one's in
    pub fn result(&self) -> Option<(Key, Result<Loaded, Failed>)> {
        self.shared.queues.lock().unwrap_or_else(|e| e.into_inner()).results.pop_front()
    }

    pub fn requests(&self) -> u64 {
        self.shared.requests.load(Ordering::Relaxed)
    }

    pub fn received(&self) -> u64 {
        self.shared.received.load(Ordering::Relaxed)
    }
}

impl Drop for Loader {
    /// The threads told to stop; not waited for (one may be in the middle of a request)
    fn drop(&mut self) {
        // (told under the queues' lock: a thread between its look at the flag and its wait would miss it otherwise,
        // and wait for good)
        let queues = self.shared.queues.lock().unwrap_or_else(|e| e.into_inner());
        self.shared.stopped.store(true, Ordering::Relaxed);
        self.shared.jobs_ready.notify_all();
        self.shared.fetched_ready.notify_all();
        drop(queues);
        self.threads.clear();
    }
}
