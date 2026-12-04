//! A sphere map's planet in the Godot host (the add-on's planet.py): a whole planet's image, a tile pyramid made by the
//! add-on's tools/make_planet.py (NASA's Blue Marble for Earth), drawn by the floor's shader as the sphere's surface
//! where it has detail (sphere_planet.gdshaderinc's planetColor(): the level whose texels are about a pixel, a tile not
//! loaded falling back to a coarser one), the motif taking over below that (the engine's plans start at the planet's
//! handoff level). ErSphere has one if its map names a pyramid's folder ("planet").
//!
//! The pyramid on disk (read in place, never copied): planet.json (the tile size T, level 0's columns and rows, the
//! levels, its name and credit), and for each level k its pack, level<k>.pack, every tile's JPEG one after another, and
//! its index, level<k>.index.npy, each tile's offset and length in the pack (int64, rows x columns x 2, rows from the
//! south pole, columns east from longitude -180). A tile is T + 2 texels square, a texel of its neighbors' all round,
//! so the shader blends across a tile's edge without fetching two.
//!
//! The loading, as the add-on's Planet.update() but off the frame's thread: the view's tiles (the engine's
//! planet::view_tiles(), worked out again once the camera has moved VIEW_MOVE of its height or turned VIEW_TURN, as the
//! add-on's Floor.planet_tiles()) are asked of WORKERS threads, coarse levels first, at most IN_FLIGHT at a time, each
//! frame's asks put in place of the last's not yet taken, so a view that moved on doesn't wait behind tiles it no
//! longer needs; a worker reads a tile from its level's pack and decodes it (the Earth crate's JPEG decoder, zune-jpeg).
//! On the frame's thread, within LOAD_BUDGET a frame (the add-on's), decoded tiles the view still needs go into the
//! atlas's slots (the engine's planet::Slots: least recently used, a tile in view never given up, level 0 always in,
//! loaded when the map is) and the page table is remade if it changed.
//!
//! Where it parts from the add-on: the atlas is a Texture2DArray, a tile a layer (SLOTS of them, the add-on's 18 x 18),
//! not one 2D texture of tiles side by side: Godot updates a texture's layer at a time, not a part of one, and a tile's
//! layer is all its own; the shader fetches the slot's layer (uPlanetGrid.w: the slots, not the add-on's slots each
//! way).

use eternal_return_earth::content::decode_jpeg;
use eternal_return_engine::planet::{Grid, Key, PAGE, Slots};
use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture, Texture2DArray};
use godot::prelude::*;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// The most a frame spends putting decoded tiles into the atlas, seconds (the add-on's LOAD_BUDGET, which read and
/// decoded them too: here the workers do), at least one tile a frame
const LOAD_BUDGET: f64 = 0.002;
/// The atlas's slots, one tile each: the add-on's 18 x 18 (its ATLAS_SIZE of 4096 texels of the Blue Marble's 227),
/// 67 MB of the GPU's at that tile size
pub const SLOTS: usize = 324;
/// Tiles asked of the workers and not back yet, at most, and the workers reading and decoding them
const IN_FLIGHT: usize = 8;
const WORKERS: usize = 2;
/// The view's tiles are found again once the camera has moved this share of its height, or turned about this many
/// radians (the add-on's VIEW_MOVE and VIEW_TURN)
pub const VIEW_MOVE: f64 = 0.02;
pub const VIEW_TURN: f64 = 0.01;

/// A pyramid's files: its geometry, name and credit, each level's index, and where its packs are
pub struct Pyramid {
    folder: PathBuf,
    pub grid: Grid,
    pub name: String,
    pub credit: String,
    /// Each level's tiles' (offset, length) in its pack, row by row from the south pole
    indexes: Vec<Vec<(u64, u64)>>,
}

/// An .npy file of int64 (its header's descr '<i8', C order) as its shape and numbers
fn read_npy(path: &Path) -> Result<(Vec<usize>, Vec<i64>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = |what: &str| format!("{}: {what}", path.display());
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err(bad("not an .npy file"));
    }
    let (length, start) = if bytes[6] == 1 {
        (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10)
    } else {
        let b = bytes.get(8..12).ok_or_else(|| bad("cut short"))?;
        (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize, 12)
    };
    let header = std::str::from_utf8(bytes.get(start..start + length).ok_or_else(|| bad("cut short"))?)
        .map_err(|_| bad("a header that isn't text"))?;
    if !header.contains("'descr': '<i8'") || !header.contains("'fortran_order': False") {
        return Err(bad("not little-endian int64 in C order"));
    }
    let shape_text =
        header.split("'shape': (").nth(1).and_then(|s| s.split(')').next()).ok_or_else(|| bad("no shape"))?;
    let shape: Vec<usize> = shape_text
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().parse().map_err(|_| bad("a shape that isn't numbers")))
        .collect::<Result<_, _>>()?;
    let data = &bytes[start + length..];
    let count: usize = shape.iter().product();
    if data.len() < 8 * count {
        return Err(bad("fewer numbers than its shape"));
    }
    Ok((shape, data.chunks_exact(8).take(count).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect()))
}

impl Pyramid {
    /// The pyramid in a folder (its planet.json and every level's index), or what's wrong with it
    pub fn open(folder: &Path) -> Result<Pyramid, String> {
        let meta_path = folder.join("planet.json");
        let text = std::fs::read_to_string(&meta_path).map_err(|e| format!("{}: {e}", meta_path.display()))?;
        let meta: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", meta_path.display()))?;
        let number = |key: &str| {
            meta.get(key).and_then(Value::as_i64).filter(|x| *x > 0).ok_or(format!("planet.json: no {key}"))
        };
        if meta.get("format").and_then(Value::as_str).is_some_and(|f| f != "jpeg") {
            return Err("planet.json: not a pyramid of JPEGs".into());
        }
        let grid = Grid {
            tile: number("tile")?,
            columns: number("columns")?,
            rows: number("rows")?,
            levels: number("levels")?,
        };
        if grid.levels > 20 || grid.tile > 4096 {
            return Err("planet.json: more levels or bigger tiles than a pyramid has".into());
        }
        let mut indexes = Vec::new();
        for k in 0..grid.levels {
            let (shape, numbers) = read_npy(&folder.join(format!("level{k}.index.npy")))?;
            let (columns, rows) = grid.tiles(k);
            if shape != [rows as usize, columns as usize, 2] {
                return Err(format!("level {k}'s index: {shape:?}, not {rows} x {columns} x 2"));
            }
            indexes.push(numbers.chunks_exact(2).map(|p| (p[0].max(0) as u64, p[1].max(0) as u64)).collect());
        }
        let text = |key: &str| meta.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        Ok(Pyramid { folder: folder.to_path_buf(), grid, name: text("name"), credit: text("credit"), indexes })
    }

    /// A tile's stored size each way, T and its border
    pub fn size(&self) -> usize {
        self.grid.tile as usize + 2
    }

    /// A tile's pixels, RGBA8, rows from the south (as the add-on's ImBuf gives them, bottom up, and the shader counts
    /// a tile's rows), (T + 2) x (T + 2); packs: each level's pack, opened the first time it's read
    fn tile_pixels(&self, key: Key, packs: &mut [Option<File>]) -> Result<Vec<u8>, String> {
        let (k, r, c) = key;
        let (columns, _) = self.grid.tiles(k);
        let (offset, length) = *self
            .indexes
            .get(k as usize)
            .and_then(|index| index.get((r * columns + c) as usize))
            .ok_or_else(|| format!("no tile {key:?}"))?;
        let pack = &mut packs[k as usize];
        if pack.is_none() {
            let path = self.folder.join(format!("level{k}.pack"));
            *pack = Some(File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?);
        }
        let file = pack.as_mut().unwrap();
        let mut bytes = vec![0u8; length as usize];
        file.seek(SeekFrom::Start(offset))
            .and_then(|_| file.read_exact(&mut bytes))
            .map_err(|e| format!("tile {key:?}: {e}"))?;
        let pixels = decode_jpeg(&bytes).map_err(|e| format!("tile {key:?}: {e}"))?;
        let size = self.size();
        if pixels.width as usize != size || pixels.height as usize != size {
            return Err(format!("tile {key:?}: {} x {}, not {size} square", pixels.width, pixels.height));
        }
        // (the JPEG's rows run down from the north)
        let row = 4 * size;
        Ok(pixels.rgba.chunks_exact(row).rev().flatten().copied().collect())
    }
}

/// The workers' asks: the tiles to read, the first first, and whether to stop
struct Asks {
    tiles: VecDeque<Key>,
    stop: bool,
}

type Decoded = (Key, Result<Vec<u8>, String>);

/// A worker: tiles taken from the asks one at a time, read and decoded, sent back, until it's told to stop
fn work(pyramid: Arc<Pyramid>, asks: Arc<(Mutex<Asks>, Condvar)>, back: Sender<Decoded>) {
    let mut packs: Vec<Option<File>> = (0..pyramid.grid.levels).map(|_| None).collect();
    loop {
        let key = {
            let (lock, wake) = &*asks;
            let Ok(mut asked) = lock.lock() else { return };
            loop {
                if asked.stop {
                    return;
                }
                if let Some(key) = asked.tiles.pop_front() {
                    break key;
                }
                asked = match wake.wait(asked) {
                    Ok(a) => a,
                    Err(_) => return,
                };
            }
        };
        if back.send((key, pyramid.tile_pixels(key, &mut packs))).is_err() {
            return;
        }
    }
}

/// A tile's pixels as a layer of the atlas
fn layer_image(size: usize, pixels: &[u8]) -> Option<Gd<Image>> {
    Image::create_from_data(size as i32, size as i32, false, Format::RGBA8, &PackedByteArray::from(pixels))
}

/// The tiles the view needs and what they were found for: the world's text, the camera (map units) and each eye's
/// rays, the pixel's size and the level bias
pub struct View {
    pub text: String,
    pub camera: [f64; 3],
    pub rays: Vec<[[f64; 3]; 3]>,
    pub pixel_size: [f64; 2],
    pub bias: f64,
    pub tiles: Vec<Key>,
}

/// A pyramid's tiles on the GPU (the add-on's Planet): the atlas (a layer a slot) and the page table, which tile is in
/// which slot, and the workers reading the tiles the view needs
pub struct Planet {
    pub pyramid: Arc<Pyramid>,
    pub slots: Slots,
    pub atlas: Gd<Texture2DArray>,
    pub pages: Gd<ImageTexture>,
    asks: Arc<(Mutex<Asks>, Condvar)>,
    back: Receiver<Decoded>,
    workers: Vec<JoinHandle<()>>,
    /// Tiles asked and not back (queued or a worker's), and decoded ones not in the atlas yet
    asked: HashSet<Key>,
    ready: Vec<(Key, Vec<u8>)>,
    /// The view's tiles, last found
    pub view: Option<View>,
    /// How many of the view's tiles aren't in yet, how many couldn't be read (and the first one's error), and how long
    /// the last frame's update took (ms)
    pub missing: usize,
    pub failures: usize,
    pub error: Option<String>,
    pub update_ms: f64,
}

impl Planet {
    /// The pyramid in a folder on the GPU, level 0 in (read here, the map's load waiting for it: the shader falls back
    /// to it everywhere), its workers started; or what's wrong with it
    pub fn open(folder: &Path) -> Result<Planet, String> {
        let pyramid = Arc::new(Pyramid::open(folder)?);
        let mut slots = Slots::new(pyramid.grid, SLOTS).ok_or("the atlas can't hold level 0")?;
        let size = pyramid.size();
        let mut packs: Vec<Option<File>> = (0..pyramid.grid.levels).map(|_| None).collect();
        let none = HashSet::new();
        let blank = vec![0u8; 4 * size * size];
        let mut layers: Vec<Option<Vec<u8>>> = vec![None; SLOTS];
        for key in slots.pinned() {
            let pixels = pyramid.tile_pixels(key, &mut packs)?;
            let slot = slots.place(key, &none).ok_or("no slot for level 0")?;
            layers[slot] = Some(pixels);
        }
        let mut images: Array<Gd<Image>> = Array::new();
        for layer in &layers {
            images.push(&layer_image(size, layer.as_deref().unwrap_or(&blank)).ok_or("a tile's image")?);
        }
        let mut atlas = Texture2DArray::new_gd();
        if atlas.create_from_images(&images) != godot::global::Error::OK {
            return Err("the atlas couldn't be made".into());
        }
        let pages = ImageTexture::create_from_image(&pages_image(&mut slots).ok_or("the page table's image")?)
            .ok_or("the page table couldn't be made")?;
        let asks = Arc::new((Mutex::new(Asks { tiles: VecDeque::new(), stop: false }), Condvar::new()));
        let (send, back) = channel();
        let workers = (0..WORKERS)
            .map(|i| {
                let (pyramid, asks, send) = (pyramid.clone(), asks.clone(), send.clone());
                std::thread::Builder::new()
                    .name(format!("planet tiles {i}"))
                    .spawn(move || work(pyramid, asks, send))
                    .map_err(|e| format!("a worker: {e}"))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Planet {
            pyramid,
            slots,
            atlas,
            pages,
            asks,
            back,
            workers,
            asked: HashSet::new(),
            ready: Vec::new(),
            view: None,
            missing: 0,
            failures: 0,
            error: None,
            update_ms: 0.0,
        })
    }

    /// A frame's loading, for the tiles the view needs (coarse first): decoded tiles it still needs into the atlas,
    /// within LOAD_BUDGET; the next of those not in asked of the workers in place of the last frame's asks; the page
    /// table remade if anything moved
    pub fn update(&mut self, needed: &[Key]) {
        let began = Instant::now();
        self.slots.touch(needed);
        while let Ok((key, result)) = self.back.try_recv() {
            self.asked.remove(&key);
            match result {
                Ok(pixels) => self.ready.push((key, pixels)),
                Err(error) => {
                    self.failures += 1;
                    self.error.get_or_insert(error);
                }
            }
        }
        let wanted: HashSet<Key> = needed.iter().copied().collect();
        // Those the view no longer needs are let go (asked again if it comes back to them); those it does go in, the
        // coarse first, as long as the budget lasts
        self.ready.retain(|(key, _)| wanted.contains(key) && !self.slots.has(key));
        self.ready.sort_by_key(|(key, _)| *key);
        let size = self.pyramid.size();
        let mut placed = 0;
        while !self.ready.is_empty() && (placed == 0 || began.elapsed().as_secs_f64() < LOAD_BUDGET) {
            let (key, pixels) = self.ready.remove(0);
            let Some(slot) = self.slots.place(key, &wanted) else { continue };
            if let Some(image) = layer_image(size, &pixels) {
                self.atlas.update_layer(&image, slot as i32);
            }
            placed += 1;
        }
        // The asks: the view's tiles not in, not back and not decoded, in its order, as many as the workers may have
        let waiting: HashSet<Key> = self.ready.iter().map(|(key, _)| *key).collect();
        {
            let (lock, wake) = &*self.asks;
            if let Ok(mut asks) = lock.lock() {
                for key in asks.tiles.drain(..) {
                    self.asked.remove(&key);
                }
                for key in needed {
                    if self.asked.len() >= IN_FLIGHT {
                        break;
                    }
                    if !self.slots.has(key)
                        && !self.asked.contains(key)
                        && !waiting.contains(key)
                        && self.pyramid.grid.has(*key)
                    {
                        asks.tiles.push_back(*key);
                        self.asked.insert(*key);
                    }
                }
                wake.notify_all();
            }
        }
        self.missing = needed.iter().filter(|key| !self.slots.has(key)).count();
        if self.slots.changed
            && let Some(image) = pages_image(&mut self.slots)
        {
            self.pages.update(&image);
        }
        self.update_ms = 1000.0 * began.elapsed().as_secs_f64();
    }

    /// Tiles asked of the workers and not back yet
    pub fn in_flight(&self) -> usize {
        self.asked.len()
    }
}

impl Drop for Planet {
    /// The workers told to stop (each finishes the tile it's on)
    fn drop(&mut self) {
        let (lock, wake) = &*self.asks;
        if let Ok(mut asks) = lock.lock() {
            asks.stop = true;
            asks.tiles.clear();
        }
        wake.notify_all();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

/// The page table as an image of floats (PAGE across, PAGE rows a level), marked taken
fn pages_image(slots: &mut Slots) -> Option<Gd<Image>> {
    let levels = slots.grid.levels as usize;
    let bytes: Vec<u8> = slots.pages().iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    Image::create_from_data(
        PAGE as i32,
        (PAGE * levels) as i32,
        false,
        Format::RGBAF,
        &PackedByteArray::from(bytes.as_slice()),
    )
}
