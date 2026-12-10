//! A 3D Tiles tileset streamed (the add-on's tiles3d.Tileset): its tree, the tiles loaded, the loader, what a view
//! draws of it, and the ground under the drone.
//!
//! What's drawn (select()): the tileset's tree walked from its root, each tile's screen-space error (its geometric
//! error over its distance to its bounding box, in pixels) against the target, with HYSTERESIS. A tile is replaced by
//! its children in view once they're loaded (REPLACE; ADD draws both); where one isn't yet, the tile stands in for it,
//! drawn only within its footprint (a fallback), so a tile coming into view never takes the finer ones beside it back
//! to their parent's detail. Tiles out of the view, or behind the horizon, are left out, but for those straight below
//! the camera and around it, whose ground the drone measures to, and refined tiles' children out of view are loaded
//! too (prefetched). What's needed is loaded in the order the view misses it: the drone's ground, then whatever is
//! coarsest on screen, and of that what's nearest the middle of the view. Detail that the view's motion smears (ground
//! streaking past) isn't loaded until it slows (MOTION_SHARP); what's loaded is drawn at any speed.
//!
//! The tree is a row a node, a tileset's nodes a block of rows in a row, breadth first, so every node's children are
//! in a row too. Flying on, the tilesets no selection has walked for the longest are freed past NODES, their rows used
//! again: kept, the tree grew by a few thousand nodes a second of flight. Tiles that haven't been needed for a while
//! are dropped once their data passes the memory kept, the ones a view from where the camera is would miss least
//! first. Nothing is kept on disk: Google's terms allow storing their content only as their responses' cache headers
//! say.
//!
//! Google: the root's request starts a session, whose id its children's links carry; it's the only request Google
//! bills, made once a run (the loader keeps the root: a tileset made again, for the map flown again after another,
//! starts in the same session), or again if the session expires.
//!
//! All of it on the frame's thread but the loading: a selection walks a thousand or two of the tree's nodes, well
//! under a millisecond here.

use crate::content::Content;
use crate::geo::{LOWEST, V3, WGS84_B, add, dot, length, sub, times, unit, up_and_height};
use crate::ground::{TileMesh, line_meets_box, outside_box};
use crate::loader::{Failed, Loaded, Loader};
use crate::records::{GLB, JSON, NONE, Records};
use crate::geo::M4;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

pub const GOOGLE: &str = "google";
pub const GOOGLE_ROOT: &str = "https://tile.googleapis.com/v1/3dtiles/root.json";

/// The most requests a second, and how many may go at once after a pause. Google allows 12,000 tile requests a
/// minute, 200 a second, and answers 429 past it.
const RATE: f64 = 185.0;
const RATE_BURST: f64 = 40.0;
/// How long a failed tile waits to be asked for again (s; doubling each time, up to RETRY_MAX)
const RETRY: f64 = 2.0;
const RETRY_MAX: f64 = 120.0;
/// How many selections ago a tile was last needed for it to count as lately (trim())
const KEEP_SELECTIONS: i64 = 60;
/// A tile that comes in when the last STALE selections didn't want it isn't made
const STALE: i64 = 4;
/// Detail the view's motion smears isn't loaded: a tile whose place moves up to MOTION_SHARP pixels a frame (of FRAME
/// seconds) across the screen is refined to the target error, a faster one to as many times the target as it's
/// faster, up to MOTION_MOST times. The view's motion is smoothed over MOTION_SMOOTH seconds.
const MOTION_SHARP: f64 = 8.0;
const MOTION_MOST: f64 = 4.0;
const MOTION_SMOOTH: f64 = 0.15;
const FRAME: f64 = 1.0 / 60.0;
/// The selection is made again once the camera moves this share of its distance to the nearest ground, or turns
/// about this many radians, or tiles were loaded or dropped (at most every SELECT_INTERVAL seconds for that), and for
/// moves and turns no sooner than SELECT_MIN_INTERVAL after the last
const SELECT_MOVE: f64 = 0.05;
const SELECT_TURN: f64 = 0.03;
const SELECT_INTERVAL: f64 = 0.1;
const SELECT_MIN_INTERVAL: f64 = 0.05;
/// The tree's nodes kept: past it, the tilesets no selection has walked for the longest are freed, but not ones walked
/// in the last PRUNE_KEEP selections
const NODES: usize = 150_000;
const PRUNE_KEEP: i64 = 30;
/// A tile refined stays refined until its screen-space error is this many times under the target
const HYSTERESIS: f64 = 1.25;
/// Tiles out of view whose siblings are in view are loaded too, as this many levels deeper than they are
const PREFETCH_LEVELS: f64 = 3.0;
/// The ground the drone measures to is selected within this many times its distance to it, in view or not, and
/// straight down from anywhere within this less one times it
const AROUND: f64 = 1.25;
/// The most holes a tile stands in for, clipped to their footprints
pub const MAX_HOLES: usize = 8;
/// Root requests again for a tileset whose session has expired: tile requests failing this many times in a row, the
/// session at least SESSION_MIN seconds old
const SESSION_FAILURES: u32 = 24;
const SESSION_MIN: f64 = 1800.0;
/// loaded_around() keeps the loaded tiles near a point this long (s), while it moves (and the reach grows) less than
/// this share of the reach
const AROUND_KEPT: f64 = 0.2;
const AROUND_MOVE: f64 = 0.1;

/// A node's state: its content's, or for a tileset's link its tileset's
const NEW: u8 = 0;
const QUEUED: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;
/// A selection's marks
const REPLACED: u8 = 1;
const COVERED: u8 = 2;

/// How a tileset loads and how much it keeps: the loader's threads, the most requests queued or in flight at once,
/// and the bytes of tiles kept before ones not needed lately are dropped
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub workers: usize,
    pub decoders: usize,
    pub in_flight: usize,
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { workers: 48, decoders: 2, in_flight: 56, memory: 500_000_000 }
    }
}

#[derive(Clone)]
struct Node {
    center: V3,
    radius: f64,
    axes: [V3; 3],
    halves: V3,
    error: f64,
    /// Whether the last selection that visited it refined it (the hysteresis)
    refined: bool,
    parent: i32,
    first_child: u32,
    child_count: u32,
    depth: i32,
    kind: u8,
    add: bool,
    state: u8,
    has_tile: bool,
    /// The last selection that needed it
    drawn: i64,
    block: u32,
    /// How many times its row has been freed (a load asked for before isn't its own any more)
    epoch: u32,
    url: Option<String>,
}

impl Node {
    fn empty() -> Node {
        Node {
            center: [0.0; 3],
            radius: 0.0,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            halves: [0.0; 3],
            error: 0.0,
            refined: false,
            parent: -1,
            first_child: 0,
            child_count: 0,
            depth: 0,
            kind: NONE,
            add: false,
            state: NEW,
            has_tile: false,
            drawn: -1,
            block: 0,
            epoch: 0,
            url: None,
        }
    }
}

/// A tileset's rows: where they start, how many, the node that links to it (-1: the root's own), the blocks linked
/// from its nodes, and the last selection that walked it
struct Block {
    first: usize,
    count: usize,
    link: i32,
    children: HashSet<u32>,
    seen: i64,
}

/// A loaded tile: what the ground under the drone is found from, and what it's counted as
pub struct Tile {
    pub mesh: TileMesh,
    pub radius: f64,
    pub copyright: String,
    pub bytes: usize,
}

/// A view: the camera (ECEF meters), the way it looks, its sides' planes (in meters from the camera: n.x + d >= 0
/// inside, n unit), k (pixels per unit of the view's tangent: the screen-space error's scale) and the target error
/// (pixels)
#[derive(Debug, Clone)]
pub struct View {
    pub camera: V3,
    pub forward: V3,
    pub planes: Vec<[f64; 4]>,
    pub k: f64,
    pub target: f64,
}

/// What a view draws of a tileset: the tiles (node indexes), the fallbacks (tiles standing in for children not in
/// yet, drawn only within those children's footprints: (index, the holes' nodes)), whether they cover everything in
/// view (complete), and the ground selected, in view or not: its tiles and its fallbacks with their holes
#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub draw: Vec<usize>,
    pub fallbacks: Vec<(usize, Vec<usize>)>,
    pub ground: Vec<usize>,
    pub ground_fallbacks: Vec<(usize, Vec<usize>)>,
    pub complete: bool,
    /// Which selection it is
    pub number: i64,
    wanted: Vec<usize>,
    asked: usize,
    applied: bool,
    camera: V3,
    forward: V3,
    key: (i64, u64, usize),
    made: f64,
    version: u64,
    smear: f64,
}

impl Selection {
    /// How many nodes the view wants that weren't loaded when it was made
    pub fn wanted(&self) -> usize {
        self.wanted.len()
    }
}

/// A hole's footprint for a host's shader (Tileset::hole_footprint()): its box seen from its up, in meters from the
/// tile's center: its center, and its two axes across its up with their half lengths
#[derive(Debug, Clone, Copy)]
pub struct Footprint {
    pub center: [f32; 3],
    pub axes: [[f32; 3]; 2],
    pub halves: [f32; 2],
}

/// The loaded tiles near a point (loaded_around()): when and where it was made, how wide, and the tiles, finest first
struct Around {
    made: f64,
    point: V3,
    wide: f64,
    rows: Vec<usize>,
}

pub struct Tileset {
    pub google: bool,
    root_url: String,
    limits: Limits,
    loader: Loader,
    started: Instant,
    generation: u64,
    nodes: Vec<Node>,
    hole_sums: Vec<i32>,
    shown_sums: Vec<i32>,
    marks: Vec<u8>,
    /// The rows used so far, freed ones among them; the tree's nodes
    size: usize,
    live: usize,
    transforms: HashMap<usize, M4>,
    /// node -> (failures, when it may be asked for again), for the failed
    retries: HashMap<usize, (u32, f64)>,
    /// Freed rows, (first, count) in order, for the next tilesets
    free: Vec<(usize, usize)>,
    blocks: HashMap<u32, Block>,
    next_block: u32,
    block_ids: Vec<u32>,
    tiles: HashMap<usize, Tile>,
    /// The tiles dropped since the host last asked (dropped())
    dropped: Vec<usize>,
    drops: u64,
    bytes: usize,
    in_flight: usize,
    selections: i64,
    latest: Option<Selection>,
    allowance: f64,
    allowed_at: f64,
    stale: u64,
    /// The view's motion as of its last frame: (when, where, facing, velocity, turning)
    motion: Option<(f64, V3, V3, V3, f64)>,
    eye: Option<V3>,
    /// Counts the tree's and the tiles' changes
    version: u64,
    failures_in_a_row: u32,
    session_started: f64,
    pub loaded: u64,
    pruned: u64,
    /// What went wrong last (None once tiles load again)
    pub error_message: Option<String>,
    /// The tile ground() last found the ground in
    ground_tile: Option<usize>,
    around: Option<Around>,
}

impl Tileset {
    /// source: "google", or a tileset's URL or path; key: Google's
    pub fn new(source: &str, key: Option<String>, limits: Limits) -> Tileset {
        let google = source == GOOGLE;
        let error_message = (google && key.is_none()).then(|| {
            "no Google Maps key (GOOGLE_MAPS_API_KEY, ~/.config/eternal_return/google_maps_key, or in the headset \
             user://google_maps_key: tools/quest_earth.sh puts it there)"
                .to_string()
        });
        let mut tileset = Tileset {
            google,
            root_url: if google { GOOGLE_ROOT.to_string() } else { source.to_string() },
            limits,
            loader: Loader::new(key.filter(|_| google), limits.workers, limits.decoders),
            started: Instant::now(),
            generation: 0,
            nodes: Vec::new(),
            hole_sums: Vec::new(),
            shown_sums: Vec::new(),
            marks: Vec::new(),
            size: 0,
            live: 0,
            transforms: HashMap::new(),
            retries: HashMap::new(),
            free: Vec::new(),
            blocks: HashMap::new(),
            next_block: 0,
            block_ids: Vec::new(),
            tiles: HashMap::new(),
            dropped: Vec::new(),
            drops: 0,
            bytes: 0,
            in_flight: 0,
            selections: 0,
            latest: None,
            allowance: RATE_BURST,
            allowed_at: 0.0,
            stale: 0,
            motion: None,
            eye: None,
            version: 0,
            failures_in_a_row: 0,
            session_started: 0.0,
            loaded: 0,
            pruned: 0,
            error_message,
            ground_tile: None,
            around: None,
        };
        tileset.reset();
        tileset
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The tree from nothing: the root's tileset requested again (with Google, a new session)
    fn reset(&mut self) {
        self.generation += 1;
        self.nodes.clear();
        self.hole_sums.clear();
        self.shown_sums.clear();
        self.marks.clear();
        (self.size, self.live) = (0, 0);
        self.transforms.clear();
        self.retries.clear();
        self.free.clear();
        self.blocks.clear();
        self.next_block = 0;
        self.block_ids.clear();
        self.in_flight = 0;
        self.latest = None;
        self.around = None;
        self.ground_tile = None;
        self.failures_in_a_row = 0;
        // (the session's start: the kept root's, if the loader has one, so its expiry is told by its true age)
        self.session_started = self.now() - self.loader.session_age(&self.root_url).unwrap_or(0.0);
        // The root: a link to the root's tileset, a block of its own
        let root = self.allocate(1);
        let node = &mut self.nodes[root];
        node.radius = 1.0e30;
        node.halves = [1.0e30; 3];
        node.error = 1.0e30;
        node.kind = JSON;
        node.url = Some(self.root_url.clone());
        self.new_block(root, 1, -1);
        self.live = 1;
    }

    // ----- the tree -----

    /// count rows in a row for a tileset's nodes: the first freed run they fit in (the rest of it stays free), else
    /// new ones
    fn allocate(&mut self, count: usize) -> usize {
        for k in 0..self.free.len() {
            let (first, room) = self.free[k];
            if room >= count {
                if room == count {
                    self.free.remove(k);
                } else {
                    self.free[k] = (first + count, room - count);
                }
                return first;
            }
        }
        let first = self.size;
        self.size += count;
        if self.nodes.len() < self.size {
            self.nodes.resize(self.size, Node::empty());
            self.hole_sums.resize(self.size, 0);
            self.shown_sums.resize(self.size, 0);
            self.marks.resize(self.size, 0);
        }
        first
    }

    /// Rows freed, joined with the freed runs beside them
    fn release(&mut self, first: usize, count: usize) {
        let k = self.free.partition_point(|run| run.0 < first);
        self.free.insert(k, (first, count));
        if k + 1 < self.free.len() && first + count == self.free[k + 1].0 {
            self.free[k].1 += self.free.remove(k + 1).1;
        }
        if k > 0 && self.free[k - 1].0 + self.free[k - 1].1 == first {
            self.free[k - 1].1 += self.free.remove(k).1;
        }
    }

    /// A block for a tileset's rows, linked from node link (-1: the root's own)
    fn new_block(&mut self, first: usize, count: usize, link: i32) -> u32 {
        let id = self.block_ids.pop().unwrap_or_else(|| {
            self.next_block += 1;
            self.next_block - 1
        });
        self.blocks.insert(id, Block { first, count, link, children: HashSet::new(), seen: self.selections });
        for node in &mut self.nodes[first..first + count] {
            node.block = id;
        }
        if link >= 0 {
            let above = self.nodes[link as usize].block;
            if let Some(block) = self.blocks.get_mut(&above) {
                block.children.insert(id);
            }
        }
        id
    }

    /// A tileset's tiles under the node that linked to it (its root becomes the node's child): a block of rows
    fn add_records(&mut self, link: usize, records: Records) {
        let count = records.len();
        let first = self.allocate(count);
        let above_depth = self.nodes[link].depth;
        for i in 0..count {
            let epoch = self.nodes[first + i].epoch;
            self.nodes[first + i] = Node {
                center: records.centers[i],
                radius: records.radii[i],
                axes: records.axes[i],
                halves: records.halves[i],
                error: records.errors[i],
                refined: false,
                parent: if i == 0 { link as i32 } else { records.parents[i] + first as i32 },
                first_child: (records.first_child[i] as usize + first) as u32,
                child_count: records.child_count[i] as u32,
                depth: records.depths[i] + above_depth + 1,
                kind: records.kinds[i],
                add: records.adds[i],
                // A node with no content has nothing to load
                state: if records.kinds[i] == NONE { READY } else { NEW },
                has_tile: false,
                drawn: -1,
                block: 0,
                epoch,
                url: None,
            };
            if let Some(t) = records.transforms[i] {
                self.transforms.insert(first + i, t);
            }
        }
        for (i, url) in records.urls.into_iter().enumerate() {
            self.nodes[first + i].url = url;
        }
        self.new_block(first, count, link as i32);
        self.live += count;
        self.nodes[link].first_child = first as u32;
        self.nodes[link].child_count = 1;
        self.version += 1;
    }

    /// A tileset's rows freed, with the tilesets linked from them and all their tiles: its link is as before its
    /// tileset came, and asks for it again when a view needs it
    fn free_block(&mut self, id: u32) {
        let children: Vec<u32> = self.blocks.get(&id).map(|b| b.children.iter().copied().collect()).unwrap_or_default();
        for child in children {
            self.free_block(child);
        }
        let Some(block) = self.blocks.remove(&id) else { return };
        let (first, stop) = (block.first, block.first + block.count);
        if block.link >= 0 {
            let link = block.link as usize;
            self.nodes[link].child_count = 0;
            self.nodes[link].state = NEW;
            let above = self.nodes[link].block;
            if let Some(b) = self.blocks.get_mut(&above) {
                b.children.remove(&id);
            }
        }
        for index in first..stop {
            if self.nodes[index].has_tile {
                self.drop_tile(index);
            }
            // What's still being loaded for them is thrown away when it comes
            let node = &mut self.nodes[index];
            node.epoch += 1;
            node.child_count = 0;
            node.url = None;
            node.state = NEW;
        }
        self.transforms.retain(|i, _| *i < first || *i >= stop);
        self.retries.retain(|i, _| *i < first || *i >= stop);
        self.block_ids.push(id);
        self.release(first, block.count);
        self.live -= block.count;
        self.pruned += block.count as u64;
        self.version += 1;
        // Its rows may be another tileset's soon: the loaded tiles near the drone are found again
        self.around = None;
    }

    /// Past NODES, the tilesets no selection has walked for the longest freed until the tree is a tenth under it, but
    /// not the ones walked in the last PRUNE_KEEP selections: the latest selection, drawn until the next, is of those
    fn prune(&mut self) {
        if self.live <= NODES {
            return;
        }
        let recent = self.selections - PRUNE_KEEP;
        let mut ids: Vec<(i64, u32)> = self.blocks.iter().filter(|(_, b)| b.link >= 0).map(|(id, b)| (b.seen, *id)).collect();
        ids.sort();
        for (seen, id) in ids {
            if self.live as f64 <= 0.9 * NODES as f64 || seen >= recent {
                break;
            }
            // A tileset is walked no later than the ones linked from it, so those went with it already, or go now
            if self.blocks.contains_key(&id) {
                self.free_block(id);
            }
        }
    }

    /// How many levels coarser than the target the view would be at a node with it drawn there (whole numbers: 0 a
    /// tile within the target, 1 one with up to twice its error...)
    fn coarseness(&self, node: usize, near: f64, k: f64, target: f64) -> f64 {
        let over = self.nodes[node].error * k / (near * target);
        over.max(1e-6).log2().ceil().clamp(-1.0, 60.0)
    }

    /// How near the middle of the view a node is: the cosine of its center's angle off the view's direction
    fn toward(&self, node: usize, camera: V3, forward: V3) -> f64 {
        let c = sub(self.nodes[node].center, camera);
        dot(c, forward) / length(c).max(1e-9)
    }

    // ----- loading -----

    /// The loader's results, as many as `more` allows (asked before each: the frame's budget): tilesets added to the
    /// tree, models made into Tiles and handed to `made` (the host's: its GPU's mesh and texture), each with its node.
    /// How many results were taken (none: nothing's in).
    pub fn take_results(&mut self, more: &mut dyn FnMut() -> bool, made: &mut dyn FnMut(usize, &Content)) -> usize {
        let mut taken = 0;
        while more() {
            let Some(((generation, index, epoch), result)) = self.loader.result() else { break };
            taken += 1;
            if generation != self.generation {
                continue; // asked for before a reset
            }
            self.in_flight = self.in_flight.saturating_sub(1);
            if index >= self.nodes.len() || epoch != self.nodes[index].epoch {
                continue; // its tileset was freed meanwhile
            }
            let now = self.now();
            match result {
                Err(Failed { message, status }) => {
                    let failures = self.retries.get(&index).map_or(0, |r| r.0) + 1;
                    let mut retry_at = now + RETRY_MAX.min(RETRY * 2f64.powi(failures as i32 - 1));
                    self.error_message = Some(message);
                    if index == 0 && matches!(status, Some(400 | 401 | 403 | 404)) {
                        // The root itself refused (no key, no API enabled): ask much less often, it's the billed request
                        retry_at = now + RETRY_MAX;
                    }
                    if status.is_some_and(|s| (400..500).contains(&s)) && index != 0 {
                        self.failures_in_a_row += 1;
                    }
                    self.retries.insert(index, (failures, retry_at));
                    self.nodes[index].state = FAILED;
                    continue;
                }
                Ok(loaded) => {
                    self.failures_in_a_row = 0;
                    // Tiles load again: an earlier failure (Google sometimes refuses one, then serves it) is over
                    self.error_message = None;
                    self.retries.remove(&index);
                    match loaded {
                        Loaded::Tileset(records, root) => {
                            if self.nodes[index].kind != JSON || records.is_empty() {
                                self.nodes[index].state = FAILED;
                                self.retries.insert(index, (1, now + RETRY_MAX));
                                continue;
                            }
                            self.add_records(index, records);
                            self.nodes[index].state = READY;
                            if let Some(content) = root {
                                let first = self.nodes[index].first_child as usize;
                                self.take_tile(first, content, made);
                            }
                        }
                        Loaded::Tile(content) => {
                            if self.nodes[index].drawn < self.selections - STALE {
                                // No selection has wanted it since it was asked for (the view has moved on): not made
                                self.nodes[index].state = NEW;
                                self.stale += 1;
                                continue;
                            }
                            self.take_tile(index, content, made);
                        }
                    }
                    self.version += 1;
                }
            }
        }
        if self.google && self.failures_in_a_row >= SESSION_FAILURES && self.now() - self.session_started > SESSION_MIN {
            // Google's session has expired: a new one, from the root (asked for again, not the one kept for the run)
            self.loader.forget_session(&self.root_url);
            self.drop_all();
            self.reset();
        }
        taken
    }

    /// A node's content, loaded, made its Tile
    fn take_tile(&mut self, index: usize, content: Content, made: &mut dyn FnMut(usize, &Content)) {
        if self.nodes[index].has_tile {
            self.drop_tile(index);
        }
        made(index, &content);
        let mesh = TileMesh::new(&content);
        let bytes = content.bytes();
        self.tiles.insert(index, Tile { mesh, radius: content.radius, copyright: content.copyright, bytes });
        // Needed as of now: with what it was last needed at, a tile that came in between a selection's walk and its
        // trim() was dropped as it came
        let node = &mut self.nodes[index];
        node.drawn = self.selections;
        node.has_tile = true;
        node.state = READY;
        self.bytes += bytes;
        self.loaded += 1;
    }

    /// Jobs for the wanted nodes (best first) not loaded or asked for, up to the limit at once, from the start-th of
    /// them on: returns how far down the list it got, to go on from when there's room again
    fn request(&mut self, wanted: &[usize], start: usize) -> usize {
        let now = self.now();
        // No more a second than the server allows (RATE): what the time since the last ones has made room for
        self.allowance = RATE_BURST.min(self.allowance + (now - self.allowed_at) * RATE);
        self.allowed_at = now;
        for at in start..wanted.len() {
            if self.in_flight >= self.limits.in_flight || self.allowance < 1.0 {
                return at;
            }
            let index = wanted[at];
            let node = &self.nodes[index];
            let retry = node.state == FAILED && now >= self.retries.get(&index).map_or(0.0, |r| r.1);
            if node.state == NEW || retry {
                let Some(url) = node.url.clone() else { continue };
                let (kind, add, error, epoch) = (node.kind, node.add, node.error, node.epoch);
                self.nodes[index].state = QUEUED;
                self.in_flight += 1;
                // A tileset is two requests: its own and its root's tile's
                self.allowance -= if kind == JSON { 2.0 } else { 1.0 };
                // (row 0 is the root's link, reset()'s: its tileset is the one a session starts with)
                let (root, transform) = (index == 0, self.transforms.get(&index).copied());
                self.loader.submit((self.generation, index, epoch), url, kind, transform, add, error, root);
            }
        }
        wanted.len()
    }

    fn drop_tile(&mut self, index: usize) {
        if let Some(tile) = self.tiles.remove(&index) {
            self.bytes -= tile.bytes;
            self.drops += 1;
            self.dropped.push(index);
            let node = &mut self.nodes[index];
            node.has_tile = false;
            node.state = NEW;
            self.version += 1;
            if self.ground_tile == Some(index) {
                self.ground_tile = None;
            }
        }
    }

    fn drop_all(&mut self) {
        let all: Vec<usize> = self.tiles.keys().copied().collect();
        for index in all {
            self.drop_tile(index);
        }
    }

    /// The tiles dropped since last asked: the host frees what it made of them (before it makes any tile anew: a
    /// row's next tile may have the same number)
    pub fn dropped(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.dropped)
    }

    /// Past the memory kept, the tiles not needed in the last KEEP_SELECTIONS selections dropped until it's back
    /// under it: the ones a view from here would miss least first, whichever way it looked (the least error their
    /// parent would show in their place)
    fn trim(&mut self) {
        if self.bytes <= self.limits.memory {
            return;
        }
        let mut old: Vec<(f64, usize)> = self
            .tiles
            .keys()
            .filter(|i| self.nodes[**i].drawn < self.selections - KEEP_SELECTIONS)
            .map(|i| {
                let missed = match self.eye {
                    Some(eye) => {
                        let above = &self.nodes[self.nodes[*i].parent.max(0) as usize];
                        above.error / (length(sub(above.center, eye)) - above.radius).max(1e-3)
                    }
                    None => 0.0,
                };
                (missed, *i)
            })
            .collect();
        old.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, index) in old {
            if self.bytes <= self.limits.memory {
                break;
            }
            self.drop_tile(index);
        }
    }

    // ----- what a view draws -----

    /// The tiles a view draws, and what it needs loaded (best first, in the selection). The ground is what's drawn
    /// and, in view or not, as finely as if in view, the drone's ground as it moves until the next selection: within
    /// AROUND times `around` (its distance to it, meters) of the camera, and straight down from anywhere within
    /// AROUND - 1 times around of it. motion: the camera's velocity (meters a second) and how fast the view turns
    /// (radians a second), if it counts.
    ///
    /// The tree is walked a depth at a time: down, which nodes are in view and which of them refine into their
    /// children; up, how many holes each one's part of the view has (tiles not in yet); then what's drawn, what stands
    /// in for holes, and what's wanted.
    fn select(&mut self, view: &View, around: f64, motion: Option<(V3, f64)>) -> Selection {
        struct Visit {
            index: usize,
            viewed: bool,
            under: bool,
            near: f64,
            kind: u8,
            count: u32,
            refine: bool,
            replaced: bool,
        }
        let (camera, forward, k, target) = (view.camera, view.forward, view.k, view.target);
        let (velocity, turning) = motion.unwrap_or(([0.0; 3], 0.0));
        let speed2 = dot(velocity, velocity);
        let moving = motion.is_some() && (speed2 > 0.0 || turning > 0.0);
        self.eye = Some(camera);
        let now = self.selections;
        let occluder = WGS84_B + LOWEST;
        let d_camera = length(camera);
        let down = times(up_and_height(camera).0, -1.0);
        let camera_reach = (d_camera > occluder).then(|| (occluder / d_camera).acos());
        let (ball, margin) = (AROUND * around, (AROUND - 1.0) * around);
        let mut visits: Vec<Visit> = Vec::new();
        let mut bounds: Vec<usize> = vec![0];
        let mut prefetched: Vec<(usize, f64)> = Vec::new();
        let mut current: Vec<usize> = vec![0];
        let mut level = 0;
        while !current.is_empty() {
            let mut next: Vec<usize> = Vec::new();
            for &index in &current {
                let node = &self.nodes[index];
                let c = sub(node.center, camera);
                let (r, distance) = (node.radius, length(c));
                // The nearest it can be: outside both its bounding sphere and its box. The sphere alone (a flat tile's
                // is as wide as the tile) put the camera inside the sphere of every tile under it within its width, and
                // so refined them a level or two finer than their screen-space error asked for, near the camera most.
                let near = (distance - r).max(outside_box(camera, node.center, &node.axes, node.halves)).max(1e-3);
                // Within each side of the view by the sphere's radius, or the box's reach across the side if less
                let mut seen = view.planes.iter().all(|p| {
                    let n = [p[0], p[1], p[2]];
                    let reach: f64 = (0..3).map(|a| dot(node.axes[a], n).abs() * node.halves[a]).sum();
                    dot(c, n) + p[3] >= -r.min(reach)
                });
                if let (true, Some(camera_reach)) = (seen, camera_reach) {
                    // The horizon: a sphere is hidden if it's further round the planet than both its horizon and the
                    // camera's
                    let q = length(node.center).max(1.0);
                    let angle = (dot(node.center, camera) / (q * d_camera)).clamp(-1.0, 1.0).acos();
                    let spread = (r / q).min(1.0).asin();
                    let reach = camera_reach + (occluder / (q + r).max(occluder)).min(1.0).acos();
                    seen = angle - spread <= reach;
                }
                let mut viewed = seen;
                // The ground straight below the camera and around it, in view or not: the drone measures to it. Only
                // down to the planet's center: beyond it is the far side, whose ground isn't below.
                let along = dot(c, down);
                let across = length(sub(c, times(down, along)));
                let under = (across <= r + margin && along >= -r && along <= d_camera + r) || near <= ball;
                seen |= under;
                // Refined last time, a tile stays refined until its error is HYSTERESIS times under the target: at
                // the target, every move across it swapped it with its children and back, and the ground under the
                // drone with them
                let error = node.error * k / near;
                let mut coarse = error <= if node.refined { target / HYSTERESIS } else { target };
                if moving && level > 0 && seen && !coarse && !under && node.child_count > 0 {
                    // A tile whose place on screen the view's motion smears (the camera's speed across the way to it,
                    // over its distance, and the view's turning) is refined only into children that are all in
                    // already: their detail is drawn while it's there, but not loaded for a blur. Not the drone's own
                    // ground (under), which is what it is at any speed.
                    let ahead = dot(c, velocity) / distance.max(1e-9);
                    let smear = ((speed2 - ahead * ahead).max(0.0).sqrt() / near + turning) * (k * FRAME);
                    if error <= target * (smear / MOTION_SHARP).clamp(1.0, MOTION_MOST) {
                        let first = node.first_child as usize;
                        let all_there = (first..first + node.child_count as usize).all(|child| {
                            let n = &self.nodes[child];
                            // In: a tile's content, or nothing to load, or a tileset's root's
                            n.has_tile
                                || n.kind == NONE
                                || (n.kind == JSON && n.child_count > 0 && self.nodes[n.first_child as usize].has_tile)
                        });
                        if !all_there {
                            coarse = true;
                        }
                    }
                }
                if level == 0 {
                    (seen, viewed) = (true, true);
                }
                let node = &mut self.nodes[index];
                node.refined = seen && !coarse;
                if let Some(block) = self.blocks.get_mut(&node.block) {
                    block.seen = now;
                }
                if !seen {
                    // Out of view, under a tile that's replaced by its children: loaded too (prefetch, below)
                    if level > 0 && self.marks[node.parent as usize] == REPLACED {
                        prefetched.push((index, near));
                    }
                    continue;
                }
                let (kind, count) = (node.kind, node.child_count);
                // A tile refines into its children if it's too coarse, or has nothing of its own to draw; a tileset's
                // link is its tileset's root, once that's in
                let link = kind == JSON;
                let refine = !link && count > 0 && !(coarse && kind == GLB);
                let replaced = refine && !(kind == GLB && node.add);
                self.marks[index] = if replaced { REPLACED } else { 0 };
                if count > 0 && (link || refine) {
                    let first = node.first_child as usize;
                    next.extend(first..first + count as usize);
                }
                visits.push(Visit { index, viewed, under, near, kind, count, refine, replaced });
            }
            bounds.push(visits.len());
            current = next;
            level += 1;
        }
        let n = visits.len();
        // Needed, drawn or not (children waiting for a sibling to replace their parent): kept by trim()
        let loaded: Vec<bool> = visits.iter().map(|v| self.nodes[v.index].has_tile).collect();
        for (v, there) in visits.iter().zip(&loaded) {
            if *there {
                self.nodes[v.index].drawn = now;
            }
        }
        let content = |v: &Visit| v.kind == GLB;
        let added: Vec<bool> = visits.iter().map(|v| v.refine && content(v) && !v.replaced).collect();
        // A node's own hole: a tile drawn as it is, or drawn with its children (ADD), that isn't loaded; a link whose
        // tileset isn't in
        let missing: Vec<bool> =
            (0..n).map(|i| (content(&visits[i]) && !visits[i].replaced && !loaded[i]) || (visits[i].kind == JSON && visits[i].count == 0)).collect();
        // Loaded, a tile replaced by its children stands in for their holes; else it passes them up, or if they're
        // many, its whole part of the view as one
        let stands: Vec<bool> = (0..n).map(|i| visits[i].replaced && content(&visits[i]) && loaded[i]).collect();
        let passes: Vec<bool> = (0..n).map(|i| visits[i].replaced && !stands[i]).collect();
        let mut below = vec![0i32; n];
        let mut own = vec![0i32; n];
        let mut many = vec![false; n];
        let mut shown_holes = 0;
        // Up: each node's holes, its children's added up (and how many of them are in view, for complete)
        for level in (0..bounds.len() - 1).rev() {
            for i in bounds[level]..bounds[level + 1] {
                let index = visits[i].index;
                let under_it = self.hole_sums[index];
                below[i] = under_it;
                let too_many = passes[i] && under_it > MAX_HOLES as i32;
                many[i] = too_many;
                let holes = if stands[i] { 0 } else if too_many { 1 } else { under_it + missing[i] as i32 };
                own[i] = holes;
                if holes > 0 {
                    let shown = if stands[i] {
                        0
                    } else if too_many {
                        visits[i].viewed as i32
                    } else {
                        self.shown_sums[index] + (missing[i] && visits[i].viewed) as i32
                    };
                    if level > 0 {
                        let parent = self.nodes[index].parent as usize;
                        self.hole_sums[parent] += holes;
                        self.shown_sums[parent] += shown;
                    } else {
                        shown_holes = shown;
                    }
                }
            }
        }
        // Too many holes to clip a stand-in to (MAX_HOLES): the tile itself instead of what's drawn under it
        let cover: Vec<bool> = (0..n).map(|i| stands[i] && below[i] > MAX_HOLES as i32).collect();
        let mut stand_in: Vec<bool> = (0..n).map(|i| stands[i] && below[i] > 0 && !cover[i]).collect();
        let mut drawn: Vec<bool> = (0..n).map(|i| (content(&visits[i]) && !visits[i].replaced && loaded[i]) || cover[i]).collect();
        if cover.iter().any(|c| *c) {
            // Down: what's under a cover isn't drawn
            for v in &visits {
                self.marks[v.index] = 0;
            }
            for level in 0..bounds.len() - 1 {
                for i in bounds[level]..bounds[level + 1] {
                    let index = visits[i].index;
                    let hidden = level > 0 && self.marks[self.nodes[index].parent as usize] == COVERED;
                    self.marks[index] = if cover[i] || hidden { COVERED } else { 0 };
                    if hidden {
                        drawn[i] = false;
                        stand_in[i] = false;
                    }
                }
            }
        }
        // Each stand-in's holes: the nodes whose parts of the view nothing's drawn in, as they're passed up to it
        let mut fallbacks: Vec<(usize, Vec<usize>, bool)> = Vec::new();
        if stand_in.iter().any(|s| *s) {
            let place: HashMap<usize, usize> = (0..n).filter(|i| own[*i] > 0).map(|i| (visits[i].index, i)).collect();
            // What a node passes up: itself, if it's a hole or has too many; else its children's, and itself with
            // them if it's drawn with them (ADD) and not in
            fn holes_of(index: usize, nodes: &[Node], place: &HashMap<usize, usize>, many: &[bool], missing: &[bool], added: &[bool], out: &mut Vec<usize>) {
                let i = place[&index];
                if many[i] || (missing[i] && !added[i]) {
                    out.push(index);
                    return;
                }
                holes_under(index, nodes, place, many, missing, added, out);
                if missing[i] {
                    out.push(index);
                }
            }
            fn holes_under(index: usize, nodes: &[Node], place: &HashMap<usize, usize>, many: &[bool], missing: &[bool], added: &[bool], out: &mut Vec<usize>) {
                let first = nodes[index].first_child as usize;
                for child in first..first + nodes[index].child_count as usize {
                    if place.contains_key(&child) {
                        holes_of(child, nodes, place, many, missing, added, out);
                    }
                }
            }
            for i in 0..n {
                if !stand_in[i] {
                    continue;
                }
                let index = visits[i].index;
                let mut holes = Vec::new();
                holes_under(index, &self.nodes, &place, &many, &missing, &added, &mut holes);
                let node = &self.nodes[index];
                let first = node.first_child as usize;
                if holes.len() == node.child_count as usize && holes.iter().all(|h| (first..first + holes.len()).contains(h)) {
                    // Every one of its children is a hole: drawn whole, as any tile (their footprints are all of it).
                    // While a city streams in, most stand-ins are these, waiting for a next level none of which is in
                    // yet, and clipped they cost a shader that tests every pixel against every hole.
                    drawn[i] = true;
                } else {
                    fallbacks.push((index, holes, visits[i].viewed));
                }
            }
        }
        // What's wanted, by how much it's needed: the ground under the drone first (a finer tile's comes in higher or
        // lower than the coarser one's, by up to its geometric error, and the sooner the drone flies over it, the less
        // often it's caught under it), then the view's, the coarsest on screen first, and of those as coarse as each
        // other, the ones nearest the middle of the view, where the flight is headed. Coarsest on screen, not coarsest
        // in the tree: a city seen from among its towers needs about as many tiles of each of ten depths, the deep
        // ones the near ground, and by depth the far rings came before the street ahead.
        // A tile's children as near the middle as each other (as their parent is), so they're asked for together and
        // come together: a tile with some of its children in is drawn clipped to the rest
        let mut wanted: Vec<(u8, f64, f64, usize)> = Vec::new();
        for i in 0..n {
            let index = visits[i].index;
            if (missing[i] && self.nodes[index].state != READY) || (passes[i] && content(&visits[i]) && below[i] > 0) {
                let parent = self.nodes[index].parent.max(0) as usize;
                wanted.push((
                    if visits[i].under { 0 } else { 1 },
                    -self.coarseness(index, visits[i].near, k, target),
                    -self.toward(parent, camera, forward),
                    index,
                ));
            }
        }
        // Children out of view of a tile that's replaced by its children, loaded too (other 3D Tiles clients'
        // loadSiblings): once the view turns to them, they're there. Through tilesets' links and tiles without
        // content, three levels on, to the tiles that can stand in. They come as if PREFETCH_LEVELS finer than they
        // are: the coarse ones (a few, whose stand-in covers the most) soon, the fine ones once the view's own are in.
        for depth in 0..4 {
            let mut through: Vec<(usize, f64)> = Vec::new();
            for &(index, edge) in &prefetched {
                let node = &self.nodes[index];
                let (tile, there, ready) = (node.kind == GLB, node.has_tile, node.state == READY);
                if tile && there {
                    self.nodes[index].drawn = now;
                }
                let node = &self.nodes[index];
                if (tile && !there) || (node.kind == JSON && !ready) {
                    let parent = node.parent.max(0) as usize;
                    wanted.push((1, PREFETCH_LEVELS - self.coarseness(index, edge, k, target), -self.toward(parent, camera, forward), index));
                }
                if !tile && ready {
                    let first = node.first_child as usize;
                    // As near as the node they're under
                    through.extend((first..first + node.child_count as usize).map(|child| (child, edge)));
                }
            }
            if depth == 3 || through.is_empty() {
                break;
            }
            for (index, _) in &through {
                let block = self.nodes[*index].block;
                if let Some(block) = self.blocks.get_mut(&block) {
                    block.seen = now;
                }
            }
            prefetched = through;
        }
        // (in a total order: a number that isn't one, from a broken tileset, mustn't make the sort panic)
        wanted.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)).then(a.3.cmp(&b.3)));
        let wanted: Vec<usize> = wanted.into_iter().map(|w| w.3).collect();
        // Wanted is needed (trim()): a tile that came in between a selection's walk and its trim() was only as needed
        // as when it was last loaded, and past the memory kept it was dropped as it came and asked for again
        for index in &wanted {
            self.nodes[*index].drawn = now;
        }
        for v in &visits {
            self.hole_sums[v.index] = 0;
            self.shown_sums[v.index] = 0;
            self.marks[v.index] = 0;
        }
        // Drawn: what's in view. The ground out of view only measured; its holes don't keep the view from complete.
        Selection {
            draw: (0..n).filter(|i| drawn[*i] && visits[*i].viewed).map(|i| visits[i].index).collect(),
            fallbacks: fallbacks.iter().filter(|f| f.2).map(|f| (f.0, f.1.clone())).collect(),
            ground: (0..n).filter(|i| drawn[*i]).map(|i| visits[i].index).collect(),
            ground_fallbacks: fallbacks.into_iter().map(|f| (f.0, f.1)).collect(),
            complete: shown_holes == 0,
            number: now,
            wanted,
            ..Selection::default()
        }
    }

    /// The view's motion as of this frame: the camera's velocity (meters a second) and how fast the view turns
    /// (radians a second), smoothed over MOTION_SMOOTH seconds (a frame's own are its hitches too)
    fn view_motion(&mut self, now: f64, camera: V3, forward: V3) -> (V3, f64) {
        let (mut velocity, mut turning) = ([0.0; 3], 0.0);
        if let Some((then, place, facing, v, t)) = self.motion
            && now - then < 0.5
        {
            let dt = now - then;
            if dt < 1e-4 {
                return (v, t);
            }
            let share = 1.0 - (-dt / MOTION_SMOOTH).exp();
            velocity = add(v, times(sub(times(sub(camera, place), 1.0 / dt), v), share));
            turning = t + share * (length(sub(forward, facing)) / dt - t);
        }
        self.motion = Some((now, camera, forward, velocity, turning));
        (velocity, turning)
    }

    /// The view's motion forgotten: its next selection made as if it were still. A host's view jumped (a follower given
    /// a state from a standing start, or after states were lost): measured across the jump, the motion was a flight of
    /// the jump's length in a frame, and the selections till it died down loaded none of the detail it smeared.
    pub fn forget_motion(&mut self) {
        self.motion = None;
    }

    /// The view's latest selection, every frame. A new one is made once the camera has moved SELECT_MOVE of
    /// `nearest` (its distance to the ground, meters) or turned SELECT_TURN since the last, or tiles came or went
    /// (then at most every SELECT_INTERVAL). Each new selection's loads are requested here, and what's not needed any
    /// more trimmed. around: select()'s. moving: whether the view's motion counts (off, it's selected for as if it
    /// were still). True if the selection is a new one.
    pub fn selection(&mut self, view: &View, nearest: f64, around: f64, moving: bool) -> bool {
        let key = (((view.k.max(1e-30)).log2() * 16.0).round() as i64, view.target.to_bits(), view.planes.len());
        let now = self.now();
        let (velocity, turning) = if moving { self.view_motion(now, view.camera, view.forward) } else { ([0.0; 3], 0.0) };
        // How the nearest ground moves on screen, pixels a frame, within what it changes of the selection
        let smear = ((length(velocity) / nearest.max(1e-9) + turning) * view.k * FRAME).clamp(MOTION_SHARP, MOTION_SHARP * MOTION_MOST);
        let again = match &self.latest {
            None => true,
            Some(last) => {
                last.key != key
                    || (last.version != self.version && now - last.made >= SELECT_INTERVAL)
                    || (now - last.made >= SELECT_MIN_INTERVAL
                        && (length(sub(view.camera, last.camera)) >= SELECT_MOVE * nearest
                            || length(sub(view.forward, last.forward)) >= SELECT_TURN
                            // Slowed down (or sped up) since: the detail its motion left out is wanted now
                            || !(0.75..=1.0 / 0.75).contains(&(smear / last.smear))))
            }
        };
        if again {
            let version = self.version;
            self.selections += 1;
            let mut selection = self.select(view, around, moving.then_some((velocity, turning)));
            (selection.camera, selection.forward, selection.key) = (view.camera, view.forward, key);
            (selection.made, selection.version, selection.smear) = (self.now(), version, smear);
            self.latest = Some(selection);
        }
        // Every frame, as results come in and make room: asked for only once a selection, a fifth of the loader's
        // connections waited for the next one
        if let Some(mut latest) = self.latest.take() {
            if latest.asked < latest.wanted.len() && self.in_flight < self.limits.in_flight {
                latest.asked = self.request(&latest.wanted, latest.asked);
            }
            if !latest.applied {
                latest.applied = true;
                self.trim();
                self.prune();
            }
            self.latest = Some(latest);
        }
        again
    }

    /// The latest selection (selection())
    pub fn latest(&self) -> Option<&Selection> {
        self.latest.as_ref()
    }

    /// A node's tile, if it's loaded
    pub fn tile(&self, index: usize) -> Option<&Tile> {
        self.tiles.get(&index)
    }

    /// A hole's footprint from tile's center, as a host's shader clips a stand-in to it
    pub fn hole_footprint(&self, tile_center: V3, hole: usize) -> Footprint {
        let node = &self.nodes[hole];
        let up = unit(node.center);
        let mut order = [0usize, 1, 2];
        order.sort_by(|a, b| dot(node.axes[*a], up).abs().total_cmp(&dot(node.axes[*b], up).abs()));
        let f = |v: V3| [v[0] as f32, v[1] as f32, v[2] as f32];
        Footprint {
            center: f(sub(node.center, tile_center)),
            axes: [f(node.axes[order[0]]), f(node.axes[order[1]])],
            halves: [node.halves[order[0]] as f32, node.halves[order[1]] as f32],
        }
    }

    // ----- the ground -----

    /// Of these tiles, the nearest surface ahead along the line from point, else the nearest behind, and the tile it's
    /// in
    fn first_surface(&self, indexes: impl Iterator<Item = usize>, point: V3, direction: V3, reach: f64) -> Option<(f64, usize)> {
        let (mut ahead, mut behind): (Option<(f64, usize)>, Option<(f64, usize)>) = (None, None);
        for index in indexes {
            let Some(tile) = self.tiles.get(&index) else { continue };
            let (a, b) = tile.mesh.ground(sub(point, tile.mesh.center), direction, reach);
            if let Some(t) = a.filter(|t| ahead.is_none_or(|(best, _)| *t < best)) {
                ahead = Some((t, index));
            }
            if let Some(t) = b.filter(|t| behind.is_none_or(|(best, _)| *t > best)) {
                behind = Some((t, index));
            }
        }
        ahead.or(behind)
    }

    /// Along the line from point (meters) in direction (unit, down), the nearest of the selection's ground tiles'
    /// surfaces ahead (t > 0), else behind (t < 0, so point is under the ground): t, or None if the line meets none of
    /// them. Ahead only as far as the planet's center: from under the ground, the line's next surface ahead was the
    /// far side of the planet.
    pub fn ground(&mut self, point: V3, direction: V3) -> Option<f64> {
        let reach = length(point);
        let selection = self.latest.as_ref()?;
        // The tile the ground was found in last, alone first: drawn tiles don't overlap, so it's usually still the one
        // (its triangle last hit only: the whole tile searched alone would take its skirt, which reaches under its
        // neighbors, for the ground once the drone has crossed over to one)
        if let Some(last) = self.ground_tile.filter(|i| selection.ground.contains(i))
            && let Some(tile) = self.tiles.get(&last)
            && let Some(t) = tile.mesh.last_hit_again(sub(point, tile.mesh.center), direction, reach)
        {
            return Some(t);
        }
        let met = selection.ground.iter().copied().filter(|i| {
            let node = &self.nodes[*i];
            self.tiles.contains_key(i) && line_meets_box(point, direction, node.center, &node.axes, node.halves)
        });
        let (t, found) = self.first_surface(met, point, direction, reach)?;
        self.ground_tile = Some(found);
        Some(t)
    }

    /// ground() where the drawn tiles have a hole: of the stand-ins drawn there, the one with a hole whose footprint
    /// the point is over (as its shader clips it to them). A selection's stand-ins are coarser tiles of every size,
    /// one over another, each drawn only in its own holes: the nearest surface of them all along the line was often
    /// one standing in for a hole somewhere else, a hundred meters over what's drawn here.
    pub fn hole_ground(&self, point: V3, direction: V3) -> Option<f64> {
        let selection = self.latest.as_ref()?;
        let mut stand_ins: Vec<usize> = Vec::new();
        for (index, holes) in &selection.ground_fallbacks {
            if !self.tiles.contains_key(index) || stand_ins.contains(index) {
                continue;
            }
            let over = holes.iter().any(|h| {
                let footprint = self.hole_axes(*h);
                let from = sub(point, self.nodes[*h].center);
                (0..2).all(|a| dot(footprint.0[a], from).abs() <= footprint.1[a])
            });
            if over {
                stand_ins.push(*index);
            }
        }
        self.first_surface(stand_ins.into_iter(), point, direction, length(point)).map(|f| f.0)
    }

    /// A hole's box's two axes across its up, and their half lengths
    fn hole_axes(&self, hole: usize) -> ([V3; 2], [f64; 2]) {
        let node = &self.nodes[hole];
        let up = unit(node.center);
        let mut order = [0usize, 1, 2];
        order.sort_by(|a, b| dot(node.axes[*a], up).abs().total_cmp(&dot(node.axes[*b], up).abs()));
        ([node.axes[order[0]], node.axes[order[1]]], [node.halves[order[0]], node.halves[order[1]]])
    }

    /// The loaded tiles a line from within reach meters of point (across the way up) to the planet's center can meet,
    /// for loaded_ground(): those whose boxes come within reach of the line through point and the center, the finest
    /// first. Kept for AROUND_KEPT seconds, while point's moves and the reach's growth add up to less than AROUND_MOVE
    /// of the reach. A tile loaded since isn't in it yet (the coarser one it refines is), one dropped since is passed
    /// over.
    pub fn loaded_around(&mut self, point: V3, reach: f64) -> Vec<usize> {
        let now = self.now();
        if let Some(kept) = &self.around
            && now - kept.made < AROUND_KEPT
            && reach + length(sub(point, kept.point)) <= kept.wide
        {
            return kept.rows.clone();
        }
        let up = unit(point);
        // Room for the point's moves and the reach's growth while it's kept
        let wide = reach * (1.0 + AROUND_MOVE);
        let mut rows: Vec<usize> = self
            .tiles
            .keys()
            .copied()
            .filter(|i| {
                let node = &self.nodes[*i];
                let across = sub(node.center, times(up, dot(node.center, up)));
                length(across) - length(node.halves) <= wide
            })
            .collect();
        rows.sort_by_key(|i| (-self.nodes[*i].depth, *i));
        self.around = Some(Around { made: now, point, wide, rows: rows.clone() });
        rows
    }

    /// ground() in the finest loaded tile the line meets, selected or not: where the selection's ground has a gap
    /// (the drone flown off it since), coarser or finer than it would be, but the ground nearby, not none. Only among
    /// those given (loaded_around()) if any.
    pub fn loaded_ground(&self, point: V3, direction: V3, among: Option<&[usize]>) -> Option<f64> {
        let reach = length(point);
        let all: Vec<usize>;
        let rows: &[usize] = match among {
            Some(rows) => rows,
            None => {
                let mut rows: Vec<usize> = self.tiles.keys().copied().collect();
                rows.sort_by_key(|i| (-self.nodes[*i].depth, *i));
                all = rows;
                &all
            }
        };
        for index in rows {
            let (Some(tile), node) = (self.tiles.get(index), &self.nodes[*index]) else { continue };
            if !line_meets_box(point, direction, node.center, &node.axes, node.halves) {
                continue;
            }
            // (looked down from beside the drone: the triangle the drone's own search hit last is left as it is)
            let last = tile.mesh.last_hit.get();
            tile.mesh.last_hit.set(None);
            let (ahead, behind) = tile.mesh.ground(sub(point, tile.mesh.center), direction, reach);
            tile.mesh.last_hit.set(last);
            if let Some(t) = ahead.or(behind) {
                return Some(t);
            }
        }
        None
    }

    /// The distance from point (meters) to the nearest of the selection's ground tiles' surfaces, if under limit
    /// (meters), and that nearest point
    pub fn nearest_ground(&self, point: V3, limit: f64) -> Option<(f64, V3)> {
        let selection = self.latest.as_ref()?;
        // How far each tile's box is, at least: nearest first, as far as the nearest found so far
        let mut gaps: Vec<(f64, usize)> = selection
            .ground
            .iter()
            .filter(|i| self.tiles.contains_key(i))
            .map(|i| {
                let node = &self.nodes[*i];
                (outside_box(point, node.center, &node.axes, node.halves), *i)
            })
            .filter(|g| g.0 < limit)
            .collect();
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut best: Option<(f64, V3)> = None;
        let mut limit = limit;
        for (gap, index) in gaps {
            if gap >= limit {
                break;
            }
            let tile = &self.tiles[&index];
            if let Some((d, q)) = tile.mesh.nearest(sub(point, tile.mesh.center), limit) {
                limit = d;
                best = Some((d, add(tile.mesh.center, q)));
            }
        }
        best
    }

    /// The distance from the camera to the nearest tile of the latest selection's ground, outside its bounding sphere
    /// and box, meters (for selection(), where the drone's distance to the ground isn't known: under it, or with
    /// nothing loaded below): near the ground the camera is inside the spheres of the tiles under it. None with no
    /// ground selected.
    pub fn nearest_selected(&self, camera: V3) -> Option<f64> {
        let selection = self.latest.as_ref()?;
        selection
            .ground
            .iter()
            .map(|i| {
                let node = &self.nodes[*i];
                (length(sub(node.center, camera)) - node.radius).max(outside_box(camera, node.center, &node.axes, node.halves))
            })
            .min_by(|a, b| a.total_cmp(b))
            .map(|d| d.max(1e-3))
    }

    /// Whether any tile is loaded
    pub fn has_tiles(&self) -> bool {
        !self.tiles.is_empty()
    }

    /// Google's terms' line: the data providers of the tiles a selection shows, most frequent first
    pub fn attribution(&self) -> String {
        let Some(selection) = self.latest.as_ref() else { return String::new() };
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for index in selection.draw.iter().chain(selection.fallbacks.iter().map(|f| &f.0)) {
            if let Some(tile) = self.tiles.get(index) {
                for part in tile.copyright.split(';').map(|p| p.trim()).filter(|p| !p.is_empty()) {
                    *counts.entry(part).or_insert(0) += 1;
                }
            }
        }
        let mut names: Vec<(&str, usize)> = counts.into_iter().collect();
        names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        names.into_iter().map(|n| n.0).collect::<Vec<_>>().join("; ")
    }

    pub fn info(&self) -> String {
        format!(
            "tiles {} loaded ({:.0} MB), {} loading, {} nodes, {} requests ({:.0} MB), {} stale, {} dropped",
            self.tiles.len(),
            self.bytes as f64 / 1e6,
            self.in_flight,
            self.live,
            self.loader.requests(),
            self.loader.received() as f64 / 1e6,
            self.stale,
            self.drops
        )
    }

    /// How many requests the loader has made, and how many are queued or in flight
    pub fn requests(&self) -> (u64, usize) {
        (self.loader.requests(), self.in_flight)
    }
}
