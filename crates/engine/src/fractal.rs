//! Endless digit fractals: the add-on's fractal.py, with what it takes of endless.py (the anchor, its loops,
//! recenters and made-up digits), for a fractal that fills space, like the Sierpinski tetrahedron or Cantor dust,
//! built cell by cell around the drone, which auto scale measures the distance to in all three axes.
//!
//! The fractal lives on a cube lattice. Every cell of level k splits into factor^3 cells of level k + 1, and only some
//! of them, the "kept" digits, are part of it: a cell is part of the fractal if it and every bigger cell holding it is
//! kept, which depends on its index's digits only, at every level alike. So the fractal is the same after a loop by a
//! power of the factor about the lattice's origin, once the anchor (where the map's origin is in the lattice, whole
//! steps in big integers) scales with it, and moving by whole steps only moves it.
//!
//! What's drawn: each cell opens up as the eye (the drone camera) gets near it, by its distance in its own cells, r:
//! closed (one solid shape) beyond r_out, fully open within r_in, where its kept children draw themselves instead; in
//! between its children are drawn and its middle shrinks away, or (bud) its children grow out of it. [`drawn`] works
//! that out for a level's cells as the map's geometry nodes do; [`search`] finds the closest point on what's drawn
//! (auto scale's mesh mode measures to it), from the biggest cells within a bound down; [`crossing`] marches a move
//! by those distances (stop at surface); [`level_range`] says which levels can draw anything for the eye;
//! [`build_level`] a level's cells within reach of it, as points in its own cells from a corner near it (float32
//! exact) with their parents' places and both their digits (the palette's colors); [`scale_frame`] and
//! [`shift_frame`] move a built level's frame through a loop and a recenter, which only relabel what's built.
//! [`Measures`] keeps the last distance found, as the add-on does between ticks.
//!
//! Exact where the add-on is (Python's Fraction: the anchor, the cell sizes, where the origin is in each level's
//! cells, the frames), float64 elsewhere, each step in numpy's order, so a level's cells and frames are the add-on's
//! to the bit and its closest points and distances within a few float steps (numpy's einsum sums its dot products in
//! an order of its own, which a few last bits show).

use crate::chart::V3;
use crate::numbers::quotient;
use dashu::base::DivRemEuclid;
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// The most steps [`crossing`] marches (the add-on's MARCH_STEPS): a flight is only marched when it's longer than
/// half the distance to the nearest shape, and then for about as many steps as it's longer; a drone that far off the
/// usual ratio has everything that near inside its clip start, out of sight
pub const MARCH_STEPS: usize = 8;

/// The alive() answers kept, at most this many (the add-on's cache's size)
const ALIVE_KEPT: usize = 100_000;

/// A shape a cell draws, closed or as its middle: kind "tetra", the regular tetrahedron on alternate corners of a cube
/// size to each side; "octa", the octahedron with corners size out along the axes; "box", a cube size to each side,
/// or a box with a size per axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Tetra,
    Octa,
    Box,
}

/// A shape's size in its cells: one, or one per axis (a box's only)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Even(f64),
    Axes(V3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub size: Size,
}

/// The random digits made up beyond the anchor's stack (endless.py's "random"): from the lowest digit out of sight to
/// the highest kept made up, and above that, optionally, a background of kept digits repeating upward for so many
/// places (fractal.keep_background())
#[derive(Clone, Debug, PartialEq)]
pub struct Random {
    pub from: i64,
    pub to: i64,
    pub background: Option<Vec<[i64; 3]>>,
    pub background_depth: i64,
}

/// An endless fractal's settings (the map object's "endless" property with its "fractal"), exact where the add-on
/// takes them so (endless.exact(): a setting as written, 0.035 as 7/200)
#[derive(Clone, Debug)]
pub struct Fractal {
    pub factor: i64,
    /// How far the drone moves back to stay near the map's origin: as written, and exactly
    pub step_value: f64,
    pub step: RBig,
    /// Level 0's cell size, exactly (level k's is cell / factor^k)
    pub cell: RBig,
    pub cell_value: f64,
    /// The kept digits, each [x, y, z] from 0 to factor - 1, and each digit's place among them (None: not kept), by
    /// x f^2 + y f + z
    pub kept: Vec<[i64; 3]>,
    kept_code: Vec<Option<usize>>,
    pub r_in: f64,
    pub r_out: f64,
    /// How far from the drone cells are built, as written and exactly (fractal.choose_digit() takes it exactly)
    pub window: f64,
    pub window_exact: RBig,
    pub finest: f64,
    pub margin: f64,
    pub bud: bool,
    pub closed: Vec<Shape>,
    pub middle: Vec<Shape>,
    /// A color (linear RGBA, float32) per kept digit
    pub palette: Vec<[f32; 4]>,
    pub random: Option<Random>,
}

/// A setting as an exact fraction, as written (the add-on's endless.exact(): Fraction(repr(float(value)))): the
/// shortest decimal that reads back as the float, made exact. Rust's shortest form and Python's repr give the same
/// digits. None for an infinity or NaN.
pub fn exact(value: f64) -> Option<RBig> {
    if !value.is_finite() {
        return None;
    }
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e')?;
    let exponent: i64 = exponent.parse().ok()?;
    let (negative, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, mantissa),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits: IBig = format!("{whole}{fraction}").parse().ok()?;
    let digits = if negative { -digits } else { digits };
    let power = exponent - fraction.len() as i64;
    let ten = UBig::from(10u8).pow(power.unsigned_abs() as usize);
    Some(if power >= 0 { RBig::from(digits * IBig::from(ten)) } else { RBig::from_parts(digits, ten) })
}

/// A fraction as the nearest float (Python's float(Fraction): ties to even)
pub fn float(x: &RBig) -> f64 {
    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
}

fn number(value: &Value, name: &str) -> Result<f64, String> {
    value.get(name).and_then(Value::as_f64).ok_or_else(|| format!("{name}: not a number"))
}

fn digit_triples(value: &Value, name: &str) -> Result<Vec<[i64; 3]>, String> {
    let list = value.as_array().ok_or_else(|| format!("{name}: not a list"))?;
    list.iter()
        .map(|d| {
            let d = d.as_array().filter(|d| d.len() == 3).ok_or_else(|| format!("{name}: not [x, y, z] digits"))?;
            let x = |k: usize| d[k].as_f64().map(|v| v as i64).ok_or_else(|| format!("{name}: not a whole number"));
            Ok([x(0)?, x(1)?, x(2)?])
        })
        .collect()
}

fn shapes(value: Option<&Value>, name: &str) -> Result<Vec<Shape>, String> {
    let list = value.and_then(Value::as_array).ok_or_else(|| format!("{name}: not a list of shapes"))?;
    list.iter()
        .map(|shape| {
            let kind = match shape.get("kind").and_then(Value::as_str) {
                Some("tetra") => Kind::Tetra,
                Some("octa") => Kind::Octa,
                Some("box") => Kind::Box,
                other => return Err(format!("{name}: no shape {other:?} (tetra, octa or box)")),
            };
            let size = match shape.get("size") {
                Some(Value::Array(axes)) if axes.len() == 3 && kind == Kind::Box => {
                    let f: Option<Vec<f64>> = axes.iter().map(Value::as_f64).collect();
                    let f = f.ok_or_else(|| format!("{name}: a box's sizes aren't numbers"))?;
                    Size::Axes([f[0], f[1], f[2]])
                }
                Some(Value::Array(_)) => return Err(format!("{name}: a size per axis is a box's only")),
                Some(size) => Size::Even(size.as_f64().ok_or_else(|| format!("{name}: a size isn't a number"))?),
                None => return Err(format!("{name}: a shape without a size")),
            };
            Ok(Shape { kind, size })
        })
        .collect()
}

impl Fractal {
    /// The settings as the add-on keeps them on the map's object (its "endless" property: factor, step, axes, the
    /// "fractal" settings and the "random" ones), or why they can't be flown
    pub fn from_settings(endless: &Value) -> Result<Fractal, String> {
        let factor = number(endless, "factor")? as i64;
        if factor < 2 {
            return Err(format!("factor {factor}: a fractal's lattice splits each cell in 2 or more along each axis"));
        }
        let axes: Vec<i64> = endless
            .get("axes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_else(|| vec![0, 1]);
        if axes != [0, 1, 2] {
            return Err(format!("axes {axes:?}: a fractal's anchor counts along X, Y and Z"));
        }
        let step_value = number(endless, "step")?;
        let fractal = endless.get("fractal").ok_or("no fractal settings")?;
        let cell_value = number(fractal, "cell")?;
        let kept = digit_triples(fractal.get("kept").ok_or("no kept digits")?, "kept")?;
        let f = factor;
        let mut kept_code = vec![None; (f * f * f) as usize];
        for (i, d) in kept.iter().enumerate() {
            if d.iter().any(|&v| !(0..f).contains(&v)) {
                return Err(format!("kept digit {d:?} isn't one of the lattice's (0 to {})", f - 1));
            }
            kept_code[((d[0] * f + d[1]) * f + d[2]) as usize] = Some(i);
        }
        if kept.is_empty() {
            return Err("no kept digits".into());
        }
        let open = fractal.get("open").and_then(Value::as_array).ok_or("open: not [r_in, r_out]")?;
        let (r_in, r_out) = match (open.first().and_then(Value::as_f64), open.get(1).and_then(Value::as_f64)) {
            (Some(a), Some(b)) => (a, b),
            _ => return Err("open: not [r_in, r_out]".into()),
        };
        let palette = fractal
            .get("palette")
            .and_then(Value::as_array)
            .ok_or("palette: not a list of colors")?
            .iter()
            .map(|c| {
                let c: Option<Vec<f64>> = c.as_array()?.iter().map(Value::as_f64).collect();
                let c = c?;
                (c.len() >= 3).then(|| [c[0] as f32, c[1] as f32, c[2] as f32, c.get(3).copied().unwrap_or(1.0) as f32])
            })
            .collect::<Option<Vec<_>>>()
            .ok_or("palette: not a list of colors")?;
        if palette.len() < kept.len() {
            return Err(format!("{} colors for {} kept digits", palette.len(), kept.len()));
        }
        let random = match endless.get("random").filter(|r| r.is_object()) {
            Some(r) => Some(Random {
                from: number(r, "from")? as i64,
                to: number(r, "to")? as i64,
                background: match r.get("background").filter(|b| !b.is_null()) {
                    Some(b) => Some(digit_triples(b, "background")?).filter(|b| !b.is_empty()),
                    None => None,
                },
                background_depth: r.get("background_depth").and_then(Value::as_f64).unwrap_or(12.0) as i64,
            }),
            None => None,
        };
        let window = number(fractal, "window")?;
        let bad = |name: &str| format!("{name}: not a finite number");
        Ok(Fractal {
            factor,
            step_value,
            step: exact(step_value).ok_or_else(|| bad("step"))?,
            cell: exact(cell_value).ok_or_else(|| bad("cell"))?,
            cell_value,
            kept,
            kept_code,
            r_in,
            r_out,
            window,
            window_exact: exact(window).ok_or_else(|| bad("window"))?,
            finest: number(fractal, "finest")?,
            margin: number(fractal, "margin")?,
            bud: fractal.get("bud").and_then(Value::as_bool).unwrap_or(false),
            closed: shapes(fractal.get("closed"), "closed")?,
            middle: shapes(fractal.get("middle"), "middle")?,
            palette,
            random,
        })
    }

    /// The place among the kept digits of the digit (x, y, z), each 0 to factor - 1; None if it isn't kept
    pub fn kept_index(&self, d: [i64; 3]) -> Option<usize> {
        let f = self.factor;
        self.kept_code[((d[0] * f + d[1]) * f + d[2]) as usize]
    }

    /// From a cell's center to its parent's, in the cell's own cells (fractal.parent_offsets())
    pub fn parent_offset(&self, digit: usize) -> V3 {
        let half = (self.factor - 1) as f64 / 2.0;
        let d = self.kept[digit];
        [half - d[0] as f64, half - d[1] as f64, half - d[2] as f64]
    }

    /// factor^power, exactly
    fn power(&self, power: usize) -> IBig {
        IBig::from(self.factor).pow(power)
    }
}

/// How open a cell is, 0 (closed) to 1, r cells from it: smoothstep from r_out down to r_in (the map's geometry nodes
/// work it out the same way)
pub fn openness(r: f64, r_in: f64, r_out: f64) -> f64 {
    let t = ((r_out - r) / (r_out - r_in)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn times(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// numpy's norm along a row: the squares summed left to right
pub fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A whole number's floor division and remainder by a positive whole number (Python's // and %)
fn floor_div_rem(a: &IBig, f: i64) -> (IBig, i64) {
    let (q, r) = a.div_rem_euclid(IBig::from(f));
    (q, i64::try_from(&r).expect("a remainder under the factor"))
}

/// Where the map's origin is in one level's cells: the index of the cell holding it along each axis and how far into
/// it, in cells, exactly and as floats; the level's cell size as a float
#[derive(Clone, Debug)]
struct Base {
    index: [IBig; 3],
    into_exact: [RBig; 3],
    into: V3,
    size_f: f64,
}

/// A level's cells: their indices from the level's base, their digits and their parents' (places among the kept)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cells {
    pub cells: Vec<[i64; 3]>,
    pub digits: Vec<usize>,
    pub parents: Vec<usize>,
}

impl Cells {
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Only the cells keep says so of, in order
    fn retain(&mut self, keep: impl Fn(usize) -> bool) {
        let mut out = Cells::default();
        for i in 0..self.cells.len() {
            if keep(i) {
                out.cells.push(self.cells[i]);
                out.digits.push(self.digits[i]);
                out.parents.push(self.parents[i]);
            }
        }
        *self = out;
    }
}

/// An endless fractal's lattice with its anchor as it is (the add-on's Lattice): exact cell sizes, and where the map's
/// origin is in each level's cells, worked out once a level. Cell indices are kept relative to the cell holding the
/// origin (the level's base), so they stay small near the drone wherever the anchor is.
pub struct Lattice {
    pub fractal: Arc<Fractal>,
    pub anchor: [IBig; 3],
    origin: [RBig; 3],
    bases: RefCell<HashMap<i64, Base>>,
    /// alive() by absolute index: the same at every level and for every anchor, so kept from lattice to lattice
    alive: RefCell<HashMap<[IBig; 3], bool>>,
}

impl Lattice {
    /// The lattice with the map's origin where the anchor puts it (endless.anchor_position(): anchor x step)
    pub fn new(fractal: Arc<Fractal>, anchor: [IBig; 3]) -> Lattice {
        let step = fractal.step.clone();
        let origin = anchor.clone().map(|a| RBig::from(a) * &step);
        Lattice { fractal, anchor, origin, bases: RefCell::default(), alive: RefCell::default() }
    }

    /// The same fractal with another anchor, what alive() knew kept
    pub fn moved(&self, anchor: [IBig; 3]) -> Lattice {
        let lattice = Lattice::new(self.fractal.clone(), anchor);
        *lattice.alive.borrow_mut() = std::mem::take(&mut *self.alive.borrow_mut());
        lattice
    }

    /// Level's cell size, exactly
    pub fn size(&self, level: i64) -> RBig {
        let f = self.fractal.power(level.unsigned_abs() as usize);
        if level >= 0 {
            self.fractal.cell.clone() / RBig::from(f)
        } else {
            self.fractal.cell.clone() * RBig::from(f)
        }
    }

    fn with_base<T>(&self, level: i64, then: impl FnOnce(&Base) -> T) -> T {
        if let Some(base) = self.bases.borrow().get(&level) {
            return then(base);
        }
        let size = self.size(level);
        let mut index = [IBig::ZERO, IBig::ZERO, IBig::ZERO];
        let mut into_exact = [RBig::ZERO, RBig::ZERO, RBig::ZERO];
        for k in 0..3 {
            let q = self.origin[k].clone() / &size;
            let whole = q.floor();
            into_exact[k] = q - RBig::from(whole.clone());
            index[k] = whole;
        }
        let into = [float(&into_exact[0]), float(&into_exact[1]), float(&into_exact[2])];
        let base = Base { index, into_exact, into, size_f: float(&size) };
        let out = then(&base);
        self.bases.borrow_mut().insert(level, base);
        out
    }

    /// Level's cell size as a float (float(size))
    pub fn size_f(&self, level: i64) -> f64 {
        self.with_base(level, |b| b.size_f)
    }

    /// How far into its cell of level the map's origin is, in cells, as floats
    pub fn into(&self, level: i64) -> V3 {
        self.with_base(level, |b| b.into)
    }

    /// The same, exactly
    pub fn into_exact(&self, level: i64) -> [RBig; 3] {
        self.with_base(level, |b| b.into_exact.clone())
    }

    /// The index of level's cell holding the map's origin
    pub fn base_index(&self, level: i64) -> [IBig; 3] {
        self.with_base(level, |b| b.index.clone())
    }

    /// Whether the cell with this index (an absolute one) is part of the fractal: its digit, and every bigger cell's
    /// holding it, is kept. Far enough up, the index is 0 or -1 along each axis, and its digit stays the same from
    /// there on (0 or factor - 1).
    pub fn alive(&self, index: &[IBig; 3]) -> bool {
        if let Some(&known) = self.alive.borrow().get(index) {
            return known;
        }
        let f = self.fractal.factor;
        let mut n = index.clone();
        let alive = loop {
            let (q0, r0) = floor_div_rem(&n[0], f);
            let (q1, r1) = floor_div_rem(&n[1], f);
            let (q2, r2) = floor_div_rem(&n[2], f);
            if self.fractal.kept_index([r0, r1, r2]).is_none() {
                break false;
            }
            let top = |v: &IBig| *v == IBig::ZERO || *v == IBig::NEG_ONE;
            if n.iter().all(top) {
                break true;
            }
            n = [q0, q1, q2];
        };
        let mut kept = self.alive.borrow_mut();
        if kept.len() > ALIVE_KEPT {
            kept.clear();
        }
        kept.insert(index.clone(), alive);
        alive
    }

    /// The finest level whose cells are at least 2 x extent across: at most 2 x 2 x 2 of them reach within extent of
    /// any point
    pub fn top_level(&self, extent: f64) -> i64 {
        let f = self.fractal.factor as f64;
        let mut level = ((self.fractal.cell_value / (2.0 * extent)).ln() / f.ln()).floor() as i64;
        if let Some(extent) = exact(extent) {
            let twice = extent * RBig::from(2u8);
            while self.size(level) < twice {
                level -= 1;
            }
        }
        level
    }

    /// The cells of level that are part of the fractal and whose cubes come within radius of point (from the map's
    /// origin): their indices from the base, their digits and their parents'
    pub fn top(&self, level: i64, point: V3, radius: f64) -> Cells {
        let (size, into, base) = self.with_base(level, |b| (b.size_f, b.into, b.index.clone()));
        let lo: [i64; 3] = std::array::from_fn(|k| ((point[k] - radius) / size + into[k]).floor() as i64);
        let hi: [i64; 3] = std::array::from_fn(|k| ((point[k] + radius) / size + into[k]).floor() as i64);
        let f = self.fractal.factor;
        let mut out = Cells::default();
        for i in lo[0]..=hi[0] {
            for j in lo[1]..=hi[1] {
                for k in lo[2]..=hi[2] {
                    let offset = [i, j, k];
                    let index: [IBig; 3] = std::array::from_fn(|a| &base[a] + IBig::from(offset[a]));
                    if self.alive(&index) {
                        let split = index.clone().map(|v| floor_div_rem(&v, f));
                        let digit = [split[0].1, split[1].1, split[2].1];
                        let parent = [
                            floor_div_rem(&split[0].0, f).1,
                            floor_div_rem(&split[1].0, f).1,
                            floor_div_rem(&split[2].0, f).1,
                        ];
                        out.cells.push(offset);
                        out.digits.push(self.fractal.kept_index(digit).expect("an alive cell's digit is kept"));
                        out.parents.push(self.fractal.kept_index(parent).expect("an alive cell's parent is kept"));
                    }
                }
            }
        }
        let distances: Vec<f64> = out.cells.iter().map(|c| self.cube_distance(level, *c, point)).collect();
        out.retain(|i| distances[i] <= radius);
        out
    }

    /// The kept children, at level + 1, of cells of level: their indices, digits and parents' digits
    pub fn children(&self, level: i64, cells: &Cells) -> Cells {
        let f = self.fractal.factor;
        let base = self.base_index(level);
        let child_base = self.base_index(level + 1);
        // Where the children's base is in the parents' base, times the factor: 0 unless the origin isn't on a corner
        let delta: [i64; 3] = std::array::from_fn(|k| {
            i64::try_from(&(IBig::from(f) * &base[k] - &child_base[k])).expect("a base within a cell of its parent's")
        });
        let count = self.fractal.kept.len();
        let mut out = Cells {
            cells: Vec::with_capacity(cells.len() * count),
            digits: Vec::with_capacity(cells.len() * count),
            parents: Vec::with_capacity(cells.len() * count),
        };
        for (c, &digit) in cells.cells.iter().zip(&cells.digits) {
            for (k, kept) in self.fractal.kept.iter().enumerate() {
                out.cells.push(std::array::from_fn(|a| f * c[a] + kept[a] + delta[a]));
                out.digits.push(k);
                out.parents.push(digit);
            }
        }
        out
    }

    /// A cell's center from the map's origin
    pub fn center(&self, level: i64, cell: [i64; 3]) -> V3 {
        let (size, into) = self.with_base(level, |b| (b.size_f, b.into));
        std::array::from_fn(|k| (cell[k] as f64 + 0.5 - into[k]) * size)
    }

    /// How far point is from a cell's cube, 0 inside it
    pub fn cube_distance(&self, level: i64, cell: [i64; 3], point: V3) -> f64 {
        let (size, into) = self.with_base(level, |b| (b.size_f, b.into));
        let gap: V3 = std::array::from_fn(|k| {
            let low = (cell[k] as f64 - into[k]) * size;
            (low - point[k]).max(point[k] - (low + size)).max(0.0)
        });
        norm(gap)
    }
}

// --- The shapes cells draw, and the distance to them -------------------------------------------------------------

/// The regular tetrahedron's corners on alternate corners of a cube 1 to each side, and its faces (wound outward)
const TETRA: [V3; 4] = [[-1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, 1.0, 1.0]];
const TETRA_FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
/// Inside the tetrahedron: on the inner side of all four faces, x + y + z <= h and the like
const TETRA_SIGNS: [V3; 4] = [[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]];

/// The closest point on triangle abc to p (Ericson, Real-Time Collision Detection 5.1.5), the add-on's: the face's
/// inside first, then the edges and corners, each overriding the last
pub fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap, bp, cp) = (sub(b, a), sub(c, a), sub(p, a), sub(p, b), sub(p, c));
    let (d1, d2, d3, d4, d5, d6) = (dot(ab, ap), dot(ac, ap), dot(ab, bp), dot(ac, bp), dot(ab, cp), dot(ac, cp));
    let (va, vb, vc) = (d3 * d6 - d5 * d4, d5 * d2 - d1 * d6, d1 * d4 - d3 * d2);
    let total = va + vb + vc;
    let mut result = add(add(a, times(ab, vb / total)), times(ac, vc / total));
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        result = add(b, times(sub(c, b), w));
    }
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        result = add(a, times(ac, d2 / (d2 - d6)));
    }
    if d6 >= 0.0 && d5 <= d6 {
        result = c;
    }
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        result = add(a, times(ab, d1 / (d1 - d3)));
    }
    if d3 >= 0.0 && d4 <= d3 {
        result = b;
    }
    if d1 <= 0.0 && d2 <= 0.0 {
        result = a;
    }
    result
}

/// The closest point to p on the tetrahedron (see TETRA) half to each side, centered on the origin: p itself inside
pub fn tetra_closest(p: V3, half: f64) -> V3 {
    let corners = TETRA.map(|c| times(c, half));
    let (mut best, mut best_distance) = (p, f64::INFINITY);
    for face in TETRA_FACES {
        let q = closest_on_triangle(p, corners[face[0]], corners[face[1]], corners[face[2]]);
        let d = norm(sub(p, q));
        if d < best_distance {
            (best, best_distance) = (q, d);
        }
    }
    if TETRA_SIGNS.iter().all(|s| p[0] * s[0] + p[1] * s[1] + p[2] * s[2] <= half) {
        best = p;
    }
    best
}

/// The closest point to p on the box half to each side along each axis, centered on the origin
pub fn box_closest(p: V3, half: V3) -> V3 {
    std::array::from_fn(|k| p[k].max(-half[k]).min(half[k]))
}

/// The closest point to p on the octahedron |x| + |y| + |z| <= size: projected onto its face's plane, then onto the
/// face's triangle
pub fn octa_closest(p: V3, size: f64) -> V3 {
    let signs = p.map(|x| if x < 0.0 { -1.0 } else { 1.0 });
    let q = p.map(f64::abs);
    let mut closest = closest_on_triangle(q, [size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, size]);
    if q[0] + q[1] + q[2] <= size {
        closest = q;
    }
    std::array::from_fn(|k| closest[k] * signs[k])
}

/// The closest point to p on a cell's shapes (the "closed" or "middle" settings), from the shapes' center, for a cell
/// size across: (the point, its distance). The first shape's unless another is strictly nearer.
pub fn shapes_closest(shapes: &[Shape], p: V3, size: f64) -> Option<(V3, f64)> {
    let mut best: Option<(V3, f64)> = None;
    for shape in shapes {
        let q = match (shape.kind, shape.size) {
            (Kind::Tetra, Size::Even(s)) => tetra_closest(p, s * size),
            (Kind::Octa, Size::Even(s)) => octa_closest(p, s * size),
            (Kind::Box, Size::Even(s)) => box_closest(p, [s * size; 3]),
            (Kind::Box, Size::Axes(s)) => box_closest(p, s.map(|x| x * size)),
            (_, Size::Axes(_)) => continue,
        };
        let d = norm(sub(p, q));
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((q, d));
        }
    }
    best
}

/// What one cell draws, seen from the eye (fractal.drawn()): its openness, its closed shape if it's drawn (where, how
/// big) and its middle if it's drawn (its size; it's at the cell's center)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub center: V3,
    pub open: f64,
    pub closed: Option<(V3, f64)>,
    pub middle: Option<f64>,
}

/// What a cell of level draws, seen from eye, like the map's geometry nodes: a cell whose parent is opening and which
/// isn't itself draws its closed shape (with bud, grown out of its parent's center as that opens), an opening cell its
/// middle, shrinking away
pub fn drawn(lat: &Lattice, level: i64, cell: [i64; 3], digit: usize, eye: V3) -> Drawn {
    let fractal = &lat.fractal;
    let size = lat.size_f(level);
    let center = lat.center(level, cell);
    let open = openness(norm(sub(center, eye)) / size, fractal.r_in, fractal.r_out);
    let offset = fractal.parent_offset(digit);
    let parent: V3 = std::array::from_fn(|k| center[k] + offset[k] * size);
    let parent_open =
        openness(norm(sub(parent, eye)) / (fractal.factor as f64 * size), fractal.r_in, fractal.r_out);
    let closed = (parent_open > 0.0 && open <= 0.0).then(|| {
        if fractal.bud {
            let at: V3 = std::array::from_fn(|k| parent[k] + (center[k] - parent[k]) * parent_open);
            (at, parent_open * size)
        } else {
            (center, size)
        }
    });
    let middle = (open > 0.0 && open < 1.0).then_some((1.0 - open) * size);
    Drawn { center, open, closed, middle }
}

/// The closest point to eye on any shape drawn within bound of it, and its distance, or (None, bound): from the
/// biggest cells within bound down, opening only cells that are open and may hold something closer than the closest
/// found yet
pub fn search(lat: &Lattice, eye: V3, bound: f64) -> (Option<V3>, f64) {
    let fractal = &lat.fractal;
    // (no level for a bound that isn't a distance, nor cells about an eye that isn't a place)
    if !(bound > 0.0 && bound.is_finite() && eye.iter().all(|x| x.is_finite())) {
        return (None, bound);
    }
    let mut level = lat.top_level(bound);
    let mut cells = lat.top(level, eye, bound);
    let (mut best, mut best_distance): (Option<V3>, f64) = (None, bound);
    while !cells.is_empty() {
        let seen: Vec<Drawn> =
            cells.cells.iter().zip(&cells.digits).map(|(&c, &d)| drawn(lat, level, c, d, eye)).collect();
        // The closed shapes first, then the middles, each the first nearest of its kind (numpy's argmin)
        for (shapes, middles) in [(&fractal.closed, false), (&fractal.middle, true)] {
            for s in &seen {
                let (at, size) = match (middles, s.closed, s.middle) {
                    (false, Some((at, size)), _) => (at, size),
                    (true, _, Some(size)) => (s.center, size),
                    _ => continue,
                };
                if let Some((q, d)) = shapes_closest(shapes, sub(eye, at), size)
                    && d < best_distance
                {
                    (best, best_distance) = (Some(add(q, at)), d);
                }
            }
        }
        // Only open cells have children drawn, and only within the closest found can they be closer
        cells.retain(|i| seen[i].open > 0.0);
        let near: Vec<bool> = cells.cells.iter().map(|&c| lat.cube_distance(level, c, eye) < best_distance).collect();
        cells.retain(|i| near[i]);
        if cells.is_empty() {
            break;
        }
        cells = lat.children(level, &cells);
        level += 1;
    }
    (best, best_distance)
}

/// search() within twice guess (a distance it's likely about), then further out until something's found: searching
/// the whole window, every open cell in it is opened down to where shapes are drawn
pub fn search_near(lat: &Lattice, eye: V3, guess: Option<f64>) -> (Option<V3>, f64) {
    let window = lat.fractal.window;
    let mut bound = match guess {
        Some(g) if g > 0.0 => (2.0 * g).min(window),
        _ => window,
    };
    loop {
        let (point, distance) = search(lat, eye, bound);
        if point.is_some() || bound >= window {
            return (point, distance);
        }
        bound = (4.0 * bound).min(window);
    }
}

/// If flying from start to end (from the map's origin) goes through a drawn shape, how far along it that is from each
/// end, for stop at surface; otherwise None (fractal.crossing()). first: the distance to what's drawn from start.
/// Marched from the start by the distance to the closest shape each time, which nothing drawn is nearer than, so it
/// can't step past one; each step's shapes are what's drawn seen from there. Within a thousandth of the distance it
/// started at, it's hit; not settled in MARCH_STEPS, it's let pass unless the flight ends inside a shape.
pub fn crossing(lat: &Lattice, start: V3, end: V3, first: f64) -> Option<(f64, f64)> {
    let length = norm(sub(end, start));
    if length == 0.0 || length < 0.5 * first {
        return None;
    }
    let direction = [(end[0] - start[0]) / length, (end[1] - start[1]) / length, (end[2] - start[2]) / length];
    let (mut travelled, mut distance) = (first, first);
    let mut safe = 0.0;
    for _ in 0..MARCH_STEPS {
        if travelled >= length {
            return None;
        }
        let at: V3 = std::array::from_fn(|k| start[k] + direction[k] * travelled);
        distance = search_near(lat, at, Some(distance)).1;
        if distance <= 1e-3 * first {
            return Some((travelled, length - travelled));
        }
        safe = travelled;
        travelled += distance;
    }
    if travelled >= length {
        return None;
    }
    let distance = search_near(lat, end, Some(distance)).1;
    (distance <= 1e-3 * first).then_some((safe, length - safe))
}

/// The levels that can draw something: from the coarsest whose cells open within the window to the finest whose
/// active cells (within factor x (r_out + 1) of their cells) can reach the closest shape, distance away, or the
/// camera's near clip, near away (map units), whichever is further, and one more for the drone getting closer. None
/// finer than the finest setting, and no more than pool levels, the finest left out first (fractal.level_range()).
pub fn level_range(fractal: &Fractal, distance: f64, near: f64, pool: Option<usize>) -> (i64, i64) {
    let f = fractal.factor as f64;
    let log = |x: f64| x.ln() / f.ln();
    let coarse = log(fractal.cell_value * fractal.r_in / fractal.window).ceil() as i64;
    let reach = f * (fractal.r_out + 1.0) + 2.0;
    let distance = distance.max(near).max(fractal.finest * reach);
    let mut fine = log(fractal.cell_value * reach / distance).floor() as i64 + 1;
    fine = fine.min(log(fractal.cell_value / fractal.finest).floor() as i64);
    if let Some(pool) = pool {
        fine = fine.min(coarse + pool as i64 - 1);
    }
    (coarse, coarse.max(fine))
}

/// A level built for an eye (fractal.build_level()): its frame (the corner of the eye's cell from the map's origin,
/// exactly), and every cell part of the fractal whose center is within reach of the eye for as long as it stays within
/// margin cells: its center in the level's own cells from the frame, its digit and its parent's
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub level: i64,
    pub frame: [RBig; 3],
    pub points: Vec<V3>,
    pub digits: Vec<usize>,
    pub parents: Vec<usize>,
}

impl Build {
    /// Each cell's parent's center, in the same units
    pub fn parent_points(&self, fractal: &Fractal) -> Vec<V3> {
        self.points.iter().zip(&self.digits).map(|(p, &d)| add(*p, fractal.parent_offset(d))).collect()
    }
}

/// How far from its frame (in its cells) a level built for an eye reaches: children are active while their parent
/// is opening, within r_out of its cells, so within factor x (r_out + 1) of theirs, and the drone may move margin cells
/// before it's built again
pub fn build_reach(fractal: &Fractal) -> f64 {
    fractal.factor as f64 * (fractal.r_out + 1.0) + fractal.margin
}

/// Level built for eye (map units from the origin); an eye that isn't a place builds nothing there
pub fn build_level(lat: &Lattice, level: i64, eye: V3) -> Build {
    let size = lat.size(level);
    if !eye.iter().all(|x| x.is_finite()) {
        let frame = [RBig::ZERO, RBig::ZERO, RBig::ZERO];
        return Build { level, frame, points: Vec::new(), digits: Vec::new(), parents: Vec::new() };
    }
    let (size_f, into) = (lat.size_f(level), lat.into(level));
    let into_exact = lat.into_exact(level);
    let corner: [i64; 3] = std::array::from_fn(|k| (eye[k] / size_f + into[k]).floor() as i64);
    let frame: [RBig; 3] =
        std::array::from_fn(|k| (RBig::from(corner[k]) - into_exact[k].clone()) * size.clone());
    let frame_float = [float(&frame[0]), float(&frame[1]), float(&frame[2])];
    let radius_cells = build_reach(&lat.fractal);
    let radius = radius_cells * size_f;
    let top = lat.top_level(radius);
    let mut cells = lat.top(top, frame_float, radius);
    for k in top..level {
        let near: Vec<bool> = cells.cells.iter().map(|&c| lat.cube_distance(k, c, frame_float) <= radius).collect();
        cells.retain(|i| near[i]);
        cells = lat.children(k, &cells);
    }
    let mut out = Build { level, frame, points: Vec::new(), digits: Vec::new(), parents: Vec::new() };
    for i in 0..cells.len() {
        let c = cells.cells[i];
        let point: V3 = std::array::from_fn(|k| (c[k] - corner[k]) as f64 + 0.5);
        if norm(point) <= radius_cells {
            out.points.push(point);
            out.digits.push(cells.digits[i]);
            out.parents.push(cells.parents[i]);
        }
    }
    out
}

/// Which levels a refresh builds (fractal.refresh()): the level range for the eye (the distance to what's drawn, the
/// near clip, the pool of levels), each level in it that's not built, or whose frame the eye is more than margin of its
/// cells from (or every one, rebuild); held: the levels built and their frames (floats). Levels out of the range are
/// let go.
pub fn refresh(
    lat: &Lattice,
    held: &[(i64, V3)],
    eye: V3,
    distance: f64,
    near: f64,
    pool: Option<usize>,
    rebuild: bool,
) -> (i64, i64, Vec<i64>) {
    let (coarse, fine) = level_range(&lat.fractal, distance, near, pool);
    let mut build = Vec::new();
    for level in coarse..=fine {
        match held.iter().find(|(l, _)| *l == level) {
            Some((_, frame)) if !rebuild => {
                if norm(sub(eye, *frame)) / lat.size_f(level) > lat.fractal.margin {
                    build.push(level);
                }
            }
            _ => build.push(level),
        }
    }
    (coarse, fine, build)
}

/// A built level's frame through a loop by factor^power about the map's origin (fractal.scale_frames()), with the
/// anchor as it was before: the same cells, a level power bigger (or smaller), its frame scaled with them; scaling
/// down, also moved by the anchor's remainder as the drone is
pub fn scale_frame(fractal: &Fractal, frame: &[RBig; 3], power: i64, anchor_before: &[IBig; 3]) -> [RBig; 3] {
    if power > 0 {
        let k = RBig::from(fractal.power(power as usize));
        return frame.clone().map(|v| v * &k);
    }
    let divisor = fractal.power(power.unsigned_abs() as usize);
    let d = RBig::from(divisor.clone());
    std::array::from_fn(|a| {
        let remainder = (&anchor_before[a]).div_rem_euclid(divisor.clone()).1;
        frame[a].clone() / &d + RBig::from(IBig::from(remainder)) * &fractal.step / &d
    })
}

/// A built level's frame as the map's origin moves by steps along each axis (the drone moving back toward it:
/// fractal.shift_frames())
pub fn shift_frame(fractal: &Fractal, frame: &[RBig; 3], steps: [i64; 3]) -> [RBig; 3] {
    std::array::from_fn(|k| frame[k].clone() - RBig::from(steps[k]) * &fractal.step)
}

// --- The anchor (endless.py) -------------------------------------------------------------------------------------

/// How many whole steps along each axis the drone camera (camera: map units from the origin) moves back toward the
/// map's origin, all 0 while it's within a step of it; moved back to within half a step, so it doesn't move back and
/// forth (endless.recenter_steps(): Python's round(), ties to even)
pub fn recenter_steps(fractal: &Fractal, camera: V3) -> [i64; 3] {
    let step = fractal.step_value;
    camera.map(|c| if c.abs() > step { (c / step).round_ties_even() as i64 } else { 0 })
}

/// An anchor's digits from a background pattern, upward (fractal.keep_background()): the anchor with its
/// background's digits (kept digits, one per axis) from just above the made-up ones (last) to top, in the lattice's own
/// digits, 0 to factor - 1. A climb moves them all down a place, so the top one is continued from the pattern below it,
/// and an anchor without them gets the pattern.
pub fn keep_background(anchor: &[IBig; 3], background: &[[i64; 3]], last: i64, top: i64, factor: i64) -> [IBig; 3] {
    let period = background.len() as i64;
    let f = IBig::from(factor);
    let place_value = |place: i64| f.pow(place as usize);
    let digit = |a: &IBig, place: i64| -> i64 {
        let q = a.div_rem_euclid(place_value(place)).0;
        floor_div_rem(&q, factor).1
    };
    let pattern =
        |place: i64, phase: i64, axis: usize| background[(place - last - 1 + phase).rem_euclid(period) as usize][axis];
    std::array::from_fn(|axis| {
        let mut a = anchor[axis].clone();
        // Below its top (which a climb has just brought down from above), the pattern in either phase. A climb shifts
        // it a place, so writing it afresh by place flipped its phase every time.
        let below_top = last + 1..top - period + 1;
        let matched =
            (0..period).any(|phase| below_top.clone().all(|place| digit(&a, place) == pattern(place, phase, axis)));
        if !matched {
            for place in last + 1..top + 1 {
                a += IBig::from(pattern(place, 0, axis) - digit(&a, place)) * place_value(place);
            }
        }
        for place in top - period + 1..top + 1 {
            a += IBig::from(digit(&a, place - period) - digit(&a, place)) * place_value(place);
        }
        a
    })
}

/// The anchor with a random kept digit at place_value (a power of the factor, in steps), along all three axes
/// together, if what's in view stays the same: the drone's window is inside its cell of that size, whose contents are
/// the same for every kept digit; otherwise the anchor as it is (fractal.choose_digit()). drone: where the drone is
/// (map units from the origin); pick: a random place among count kept digits (Python's random.choice()), asked only
/// when the digit can change.
pub fn choose_digit(
    fractal: &Fractal,
    anchor: &[IBig; 3],
    place_value: &IBig,
    drone: V3,
    pick: &mut dyn FnMut(usize) -> usize,
) -> [IBig; 3] {
    // Plus where the drone may really be: on a loop, drone is where the camera was before it, up to factor steps off
    let window = fractal.window_exact.clone() + RBig::from(2 * fractal.factor) * &fractal.step;
    let size = RBig::from(place_value.clone()) * &fractal.step;
    let inside = (0..3).all(|k| {
        let Some(d) = exact(drone[k]) else { return false };
        let into = RBig::from(IBig::from((&anchor[k]).div_rem_euclid(place_value.clone()).1)) * &fractal.step + d;
        // (Python's % of fractions: never negative for a positive size)
        let at = into.clone() - RBig::from((into / &size).floor()) * &size;
        window < at && at < size.clone() - &window
    });
    if !inside {
        return anchor.clone();
    }
    let new = fractal.kept[pick(fractal.kept.len()) % fractal.kept.len()];
    std::array::from_fn(|k| {
        let current = floor_div_rem(&(&anchor[k]).div_rem_euclid(place_value.clone()).0, fractal.factor).1;
        &anchor[k] + IBig::from(new[k] - current) * place_value
    })
}

/// The anchor with random digits added beyond horizon, up to the random settings' "to", and the new horizon
/// (endless.make_up_digits()): unchanged without random settings. camera: where the drone camera is (map units from
/// the origin); remainder: what the drone is about to move by (a climbing loop's)
pub fn make_up_digits(
    fractal: &Fractal,
    anchor: &[IBig; 3],
    horizon: Option<i64>,
    camera: V3,
    remainder: Option<V3>,
    pick: &mut dyn FnMut(usize) -> usize,
) -> ([IBig; 3], Option<i64>) {
    let Some(random) = fractal.random.as_ref() else { return (anchor.clone(), horizon) };
    let (first, last) = (random.from, random.to);
    let mut horizon = horizon.map_or(first - 1, |h| h.max(first - 1));
    if horizon >= last {
        return (anchor.clone(), Some(horizon));
    }
    let drone = match remainder {
        Some(r) => add(camera, r),
        None => camera,
    };
    let mut anchor = anchor.clone();
    if let Some(background) = random.background.as_ref() {
        anchor = keep_background(&anchor, background, last, last + random.background_depth, fractal.factor);
    }
    while horizon < last {
        horizon += 1;
        anchor = choose_digit(fractal, &anchor, &fractal.power(horizon as usize), drone, pick);
    }
    (anchor, Some(horizon))
}

/// What a loop did to the anchor (endless.scale_anchor()): its power of the factor (positive: the drone scaled up,
/// diving), the anchor before and after, the horizon after, and scaling down, the remainder the drone moves by (map
/// units, after the loop)
#[derive(Clone, Debug, PartialEq)]
pub struct Scaled {
    pub power: i64,
    pub before: [IBig; 3],
    pub anchor: [IBig; 3],
    pub horizon: Option<i64>,
    pub remainder: Option<V3>,
}

/// The anchor through a loop of loop_factor about the map's origin, with the drone camera at camera (map units, after
/// the loop): only by whole powers of the factor, the only loops the lattice repeats under (None for anything else).
/// Scaling down leaves a remainder of less than a step, which the drone has to move by.
pub fn scale_anchor(
    fractal: &Fractal,
    anchor: &[IBig; 3],
    horizon: Option<i64>,
    loop_factor: f64,
    camera: V3,
    pick: &mut dyn FnMut(usize) -> usize,
) -> Option<Scaled> {
    let f = fractal.factor;
    let power = (loop_factor.ln() / (f as f64).ln()).round_ties_even() as i64;
    let k = if power >= 0 { (f as f64).powi(power as i32) } else { 1.0 / (f as f64).powi(-power as i32) };
    // (Python's factor ** power: a whole number, or for a negative power the float 1 / factor ** -power)
    if power == 0 || (k / loop_factor - 1.0).abs() > 1e-6 {
        return None;
    }
    let before = anchor.clone();
    let (anchor, remainder) = if power > 0 {
        let k = fractal.power(power as usize);
        (anchor.clone().map(|a| a * &k), None)
    } else {
        let divisor = fractal.power(power.unsigned_abs() as usize);
        let split = anchor.clone().map(|a| a.div_rem_euclid(divisor.clone()));
        let d = RBig::from(divisor.clone());
        let remainder =
            std::array::from_fn(|k| float(&(RBig::from(IBig::from(split[k].1.clone())) * &fractal.step / &d)));
        (split.map(|(q, _)| q), Some(remainder))
    };
    let horizon = horizon.map(|h| h + power);
    let (anchor, horizon) = make_up_digits(fractal, &anchor, horizon, camera, remainder, pick);
    Some(Scaled { power, before, anchor, horizon, remainder })
}

/// An anchor as the add-on stores it (endless.get_anchor()): whole numbers in hex (Python's hex(): "0x1f", "-0x3")
/// or, in old maps, decimal, one per axis, missing ones 0
pub fn parse_anchor(text: &str) -> Option<[IBig; 3]> {
    let mut out = [IBig::ZERO, IBig::ZERO, IBig::ZERO];
    for (k, word) in text.split_whitespace().take(3).enumerate() {
        let (negative, word) = match word.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, word),
        };
        let value = match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
            Some(hex) => IBig::from_str_radix(hex, 16).ok()?,
            None => word.parse::<IBig>().ok()?,
        };
        out[k] = if negative { -value } else { value };
    }
    Some(out)
}

/// An anchor as the add-on stores it (endless.set_anchor(): Python's hex() of each)
pub fn anchor_text(anchor: &[IBig; 3]) -> String {
    anchor
        .iter()
        .map(|a| if *a < IBig::ZERO { format!("-0x{:x}", -a.clone()) } else { format!("0x{a:x}") })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The last distance found to what's drawn, as the add-on keeps it between searches (its _distances and _guesses):
/// what it was searched from (the anchor then, the eye) and found (the point, its distance), and after a loop the
/// distance scaled with it, the next search's guess
#[derive(Clone, Debug, Default)]
pub struct Measures {
    last: Option<([IBig; 3], V3, Option<V3>, f64)>,
    guess: Option<f64>,
}

impl Measures {
    /// The closest point on what's drawn to eye and its distance (fractal.visible_distance()): the last one if it was
    /// searched from the same eye with the same anchor, else searched near the last distance (or the loop's guess)
    pub fn visible(&mut self, lat: &Lattice, eye: V3) -> (Option<V3>, f64) {
        if let Some((anchor, at, point, distance)) = self.last.as_ref()
            && *anchor == lat.anchor
            && *at == eye
        {
            return (*point, *distance);
        }
        let guess = self.guess.take().or(self.last.as_ref().map(|l| l.3));
        let (point, distance) = search_near(lat, eye, guess);
        self.last = Some((lat.anchor.clone(), eye, point, distance));
        (point, distance)
    }

    /// A distance from eye to what's drawn never more than the true one, which is all choosing the levels needs
    /// (fractal.distance_at_most()): the last one found less how far the eye has moved since, if that's with the
    /// anchor as it is and little has; otherwise found anew
    pub fn at_most(&mut self, lat: &Lattice, eye: V3) -> f64 {
        if let Some((anchor, at, _, distance)) = self.last.as_ref()
            && *anchor == lat.anchor
            && *distance > 0.0
        {
            let moved = norm(sub(eye, *at));
            if moved < 0.5 * distance {
                return distance - moved;
            }
        }
        self.visible(lat, eye).1
    }

    /// A loop by factor (the drone scaled by it): the distance found scaled with everything, the next search's guess
    pub fn looped(&mut self, factor: f64) {
        if let Some(last) = self.last.as_ref() {
            self.guess = Some(last.3 * factor);
        }
    }

    /// The last distance found, if any
    pub fn last(&self) -> Option<(V3, Option<V3>, f64)> {
        self.last.as_ref().map(|l| (l.1, l.2, l.3))
    }
}
