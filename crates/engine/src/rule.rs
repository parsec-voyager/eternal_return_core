//! Substitution rules: what an endless floor's tiles are, and how each splits into the next level's.
//!
//! A rule is data (`crates/engine/rules/*.json`): each kind of tile's corners as ring points, and for each kind,
//! slot, turn and mirror of a parent, its child there (kind, turn, mirror, place). A tile is `(kind, rot, mirror,
//! tau)`: the prototile mirrored across x (if mirror), turned `rot * 360 / N` degrees, moved by `tau`, in its
//! level's own units; its children are the next level down's, in theirs: `tau_child = LAMBDA tau + place`.
//!
//! Two rules are built in: Penrose's rhombs as Robinson half rhombs (looping by the golden ratio) and Darb-i
//! Imam's girih tiles (decagons, elongated hexagons, bowties, looping by `2 phi^3`). What the rules' makers worked
//! out with a platform's sine and cosine is part of the data, so a rule gives the same numbers everywhere.

use crate::numbers::{Element, Q5, Ring, phi_power_float, q_phi};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use serde_json::Value;

/// Float tests closer than this (relative) are too close to call.
pub const MARGIN: f64 = 1e-9;

/// A tile of a level: its kind, turn, mirror, and place in the level's units.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub kind: usize,
    pub rot: u8,
    pub mirror: bool,
    pub tau: Element,
}

/// A ring element over a power of 2: `c / 2^shift`, with no factor of 2 left to cancel. A rule whose loop factor
/// isn't a unit of the ring (Darb-i Imam's `2 phi^3`) scales down into these.
#[derive(Debug, Clone, PartialEq)]
pub struct Scaled {
    pub c: Element,
    pub shift: usize,
}

impl Scaled {
    pub fn whole(c: Element) -> Scaled {
        Scaled { c, shift: 0 }
    }

    fn tidy(mut self) -> Scaled {
        let two = IBig::from(2);
        while self.shift > 0 && self.c.iter().all(|x| (x % &two).is_zero()) {
            self.c = self.c.map(|x| x / &two);
            self.shift -= 1;
        }
        self
    }
}

/// A child relative to its parent: its turn, mirror and place (the child is at `LAMBDA tau + place`).
#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    pub rot: u8,
    pub mirror: bool,
    pub place: [i64; 4],
}

/// A rule's data can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadRule(pub String);

/// A substitution rule and its tables.
#[derive(Debug, Clone)]
pub struct Rule {
    pub name: String,
    pub ring: Ring,
    /// The ring's N: a tile's turns are multiples of 360 / N degrees
    pub n: usize,
    pub kinds: usize,
    /// Whether tiles come mirrored (a rule without has the unmirrored child in both places of its tables)
    pub mirrors: bool,
    /// The loop factor LAMBDA: as a float, its log, as a ring element, and its inverse
    pub loop_factor: f64,
    pub log_loop: f64,
    pub lambda: Element,
    pub lambda_inv: Scaled,
    /// LAMBDA = 2^two_power phi^phi_power
    pub two_power: i64,
    pub phi_power: i64,
    pub extra: i64,
    /// How far outside a tile what it decides reaches, a tile from its place, and a child from its parent
    pub pad: f64,
    pub reach: f64,
    pub child_reach: f64,
    /// Whether two parents can have the same child
    pub straddle: bool,
    pub classes: usize,
    /// Each kind's corners
    pub prototile: Vec<Vec<Element>>,
    /// `child_kind[kind][slot]`, and `poses[kind][slot][rot][mirror]`
    pub child_kind: Vec<Vec<usize>>,
    pub poses: Vec<Vec<Vec<[Pose; 2]>>>,
    /// `color_class[kind][rot][mirror]`: which way a tile lies, the same at every level
    pub color_class: Vec<Vec<[u8; 2]>>,
    /// `orient[rot][mirror]`: a turn (and mirror) as a matrix, rows first
    pub orient: Vec<[[[f64; 2]; 2]; 2]>,
    exact_corners: bool,
    turn: Vec<[f64; 2]>,
    corners: Vec<Vec<[f64; 2]>>,
    // Made from the data:
    /// The ring's basis powers' x and y
    pub basis_x: [f64; 4],
    pub basis_y: [f64; 4],
    /// `lambda_matrix[i][j]`: coefficient i of LAMBDA zeta^j
    pub lambda_matrix: [[i64; 4]; 4],
    /// `offset[kind][rot][mirror][slot]`: a child's place as floats, and `boxes`: its bounding box from there (x
    /// from, x to, y from, y to)
    pub offset: Vec<Vec<[Vec<[f64; 2]>; 2]>>,
    pub boxes: Vec<Vec<[Vec<[f64; 4]>; 2]>>,
    /// Each kind's corners as floats, padded to the most any kind has with copies of its last
    pub padded_corners: Vec<Vec<[f64; 2]>>,
    /// Each kind's corners' middle, and how far its corners are from it
    pub middles: Vec<[f64; 2]>,
    pub radii: Vec<f64>,
    pub most_children: usize,
}

fn field<'a>(data: &'a Value, name: &str) -> Result<&'a Value, BadRule> {
    data.get(name).ok_or_else(|| BadRule(format!("no {name}")))
}

fn float(value: &Value, what: &str) -> Result<f64, BadRule> {
    value.as_u64().map(f64::from_bits).ok_or_else(|| BadRule(format!("{what} isn't a float's bits")))
}

fn floats(value: &Value, what: &str) -> Result<Vec<f64>, BadRule> {
    value.as_array().ok_or_else(|| BadRule(format!("{what} isn't a list")))?.iter().map(|v| float(v, what)).collect()
}

fn whole(value: &Value, what: &str) -> Result<i64, BadRule> {
    value.as_i64().ok_or_else(|| BadRule(format!("{what} isn't a whole number")))
}

fn element(value: &Value, what: &str) -> Result<Element, BadRule> {
    let parts = value.as_array().filter(|a| a.len() == 4).ok_or_else(|| BadRule(format!("{what} isn't four numbers")))?;
    let mut out = [IBig::ZERO, IBig::ZERO, IBig::ZERO, IBig::ZERO];
    for (k, part) in parts.iter().enumerate() {
        out[k] = match part {
            Value::String(text) => text.parse().map_err(|_| BadRule(format!("{what}: {text} isn't a whole number")))?,
            other => IBig::from(whole(other, what)?),
        };
    }
    Ok(out)
}

fn list<'a>(value: &'a Value, what: &str) -> Result<&'a Vec<Value>, BadRule> {
    value.as_array().ok_or_else(|| BadRule(format!("{what} isn't a list")))
}

fn small(place: &[i64; 4]) -> Element {
    place.map(IBig::from)
}

impl Rule {
    /// Penrose's rhombs, as Robinson half rhombs.
    pub fn penrose() -> Rule {
        Rule::from_json(include_str!("../rules/penrose.json")).expect("the built-in Penrose rule")
    }

    /// Darb-i Imam's girih tiles.
    pub fn darb_imam() -> Rule {
        Rule::from_json(include_str!("../rules/darb_imam.json")).expect("the built-in Darb-i Imam rule")
    }

    /// A built-in rule by its name, made the first time it's asked for and kept (its tables take a moment to make).
    pub fn shared(name: &str) -> Option<&'static Rule> {
        static PENROSE: std::sync::OnceLock<Rule> = std::sync::OnceLock::new();
        static DARB_IMAM: std::sync::OnceLock<Rule> = std::sync::OnceLock::new();
        match name {
            "penrose" => Some(PENROSE.get_or_init(Rule::penrose)),
            "darb_imam" => Some(DARB_IMAM.get_or_init(Rule::darb_imam)),
            _ => None,
        }
    }

    /// A built-in rule by its name.
    pub fn named(name: &str) -> Option<Rule> {
        match name {
            "penrose" => Some(Rule::penrose()),
            "darb_imam" => Some(Rule::darb_imam()),
            _ => None,
        }
    }

    /// A rule from its data (the layout of `crates/engine/rules/*.json`).
    pub fn from_json(text: &str) -> Result<Rule, BadRule> {
        let data: Value = serde_json::from_str(text).map_err(|error| BadRule(error.to_string()))?;
        let n = whole(field(&data, "n")?, "n")? as usize;
        let ring = Ring::new(n as u32).ok_or_else(|| BadRule(format!("no ring for N = {n}")))?;
        let kinds = whole(field(&data, "kinds")?, "kinds")? as usize;
        let mirrors = field(&data, "mirrors")?.as_bool().unwrap_or(false);
        let inverse = field(&data, "lambda_inv")?;
        let lambda_inv = Scaled {
            c: element(field(inverse, "c")?, "lambda_inv")?,
            shift: whole(field(inverse, "shift")?, "lambda_inv's shift")? as usize,
        };
        let mut prototile = Vec::new();
        for kind in list(field(&data, "prototile")?, "prototile")? {
            prototile.push(list(kind, "a prototile")?.iter().map(|v| element(v, "a corner")).collect::<Result<Vec<_>, _>>()?);
        }
        let (mut child_kind, mut poses) = (Vec::new(), Vec::new());
        for kind in list(field(&data, "children")?, "children")? {
            child_kind.push(
                list(field(kind, "kind")?, "children's kinds")?.iter().map(|v| whole(v, "a child's kind").map(|k| k as usize)).collect::<Result<Vec<_>, _>>()?,
            );
            let mut slots = Vec::new();
            for slot in list(field(kind, "poses")?, "poses")? {
                let mut turns = Vec::new();
                for turn in list(slot, "a slot's poses")? {
                    let mut pair = Vec::new();
                    for pose in list(turn, "a turn's poses")? {
                        let parts = list(pose, "a pose")?;
                        let place = list(&parts[2], "a place")?;
                        let mut numbers = [0i64; 4];
                        for (k, number) in place.iter().enumerate().take(4) {
                            numbers[k] = whole(number, "a place")?;
                        }
                        pair.push(Pose {
                            rot: whole(&parts[0], "a pose's turn")? as u8,
                            mirror: parts[1].as_bool().unwrap_or(false),
                            place: numbers,
                        });
                    }
                    // A rule without mirrors has the unmirrored child in both
                    let first = pair.first().cloned().ok_or_else(|| BadRule("a turn with no pose".into()))?;
                    let second = pair.get(1).cloned().unwrap_or_else(|| first.clone());
                    turns.push([first, second]);
                }
                slots.push(turns);
            }
            poses.push(slots);
        }
        let mut color_class = Vec::new();
        for kind in list(field(&data, "color_class")?, "color_class")? {
            let mut turns = Vec::new();
            for turn in list(kind, "a kind's classes")? {
                let pair = list(turn, "a turn's classes")?;
                turns.push([whole(&pair[0], "a class")? as u8, whole(&pair[1], "a class")? as u8]);
            }
            color_class.push(turns);
        }
        let flat = floats(field(&data, "orient")?, "orient")?;
        let orient = flat
            .chunks_exact(8)
            .map(|m| [[[m[0], m[1]], [m[2], m[3]]], [[m[4], m[5]], [m[6], m[7]]]])
            .collect();
        let pairs = |value: &Value, what: &str| -> Result<Vec<[f64; 2]>, BadRule> {
            Ok(floats(value, what)?.chunks_exact(2).map(|p| [p[0], p[1]]).collect())
        };
        let mut corners = Vec::new();
        for kind in list(field(&data, "corners")?, "corners")? {
            corners.push(pairs(kind, "corners")?);
        }
        let loop_factor = float(field(&data, "loop")?, "loop")?;
        let mut rule = Rule {
            name: field(&data, "name")?.as_str().unwrap_or("").to_owned(),
            ring,
            n,
            kinds,
            mirrors,
            loop_factor,
            log_loop: float(field(&data, "log_loop")?, "log_loop")?,
            lambda: element(field(&data, "lambda")?, "lambda")?,
            lambda_inv,
            two_power: whole(field(&data, "two_power")?, "two_power")?,
            phi_power: whole(field(&data, "phi_power")?, "phi_power")?,
            extra: whole(field(&data, "extra")?, "extra")?,
            pad: float(field(&data, "pad")?, "pad")?,
            reach: float(field(&data, "reach")?, "reach")?,
            child_reach: float(field(&data, "child_reach")?, "child_reach")?,
            straddle: field(&data, "straddle")?.as_bool().unwrap_or(false),
            classes: whole(field(&data, "classes")?, "classes")? as usize,
            prototile,
            child_kind,
            poses,
            color_class,
            orient,
            exact_corners: field(&data, "exact_corners")?.as_bool().unwrap_or(true),
            turn: pairs(field(&data, "turn")?, "turn")?,
            corners,
            basis_x: [0.0; 4],
            basis_y: [0.0; 4],
            lambda_matrix: [[0; 4]; 4],
            offset: Vec::new(),
            boxes: Vec::new(),
            padded_corners: Vec::new(),
            middles: Vec::new(),
            radii: Vec::new(),
            most_children: 0,
        };
        if rule.prototile.len() != kinds || rule.child_kind.len() != kinds || rule.poses.len() != kinds {
            return Err(BadRule(format!("{kinds} kinds, but not that many prototiles or children")));
        }
        rule.make_tables()?;
        Ok(rule)
    }

    fn make_tables(&mut self) -> Result<(), BadRule> {
        let ring = self.ring.clone();
        for j in 0..4 {
            let power = ring.power(j as i64);
            let (x, y) = ring.xy_small(&power);
            (self.basis_x[j], self.basis_y[j]) = (x, y);
            let column = ring.mul(&self.lambda, &power);
            for i in 0..4 {
                self.lambda_matrix[i][j] = i64::try_from(&column[i]).map_err(|_| BadRule("LAMBDA is too big".into()))?;
            }
        }
        self.most_children = self.child_kind.iter().map(Vec::len).max().unwrap_or(0);
        let width = self.prototile.iter().map(Vec::len).max().unwrap_or(0);
        for kind in 0..self.kinds {
            let mut points: Vec<[f64; 2]> = self.prototile[kind].iter().map(|v| ring.xy_small(v)).map(|(x, y)| [x, y]).collect();
            // Their middle, and how far they are from it
            let count = points.len() as f64;
            let sum = points.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
            let middle = [sum[0] / count, sum[1] / count];
            let radius = points.iter().map(|p| ((p[0] - middle[0]).powi(2) + (p[1] - middle[1]).powi(2)).sqrt()).fold(0.0, f64::max);
            self.middles.push(middle);
            self.radii.push(radius);
            if let Some(&last) = points.last() {
                points.resize(width, last);
            }
            self.padded_corners.push(points);
            // Each child's place as floats, and its box from the parent's place
            let (mut offsets, mut boxes) = (Vec::new(), Vec::new());
            for rot in 0..self.n {
                let mut by_mirror: [Vec<[f64; 2]>; 2] = [Vec::new(), Vec::new()];
                let mut boxes_by_mirror: [Vec<[f64; 4]>; 2] = [Vec::new(), Vec::new()];
                for mirror in 0..2 {
                    for slot in 0..self.child_kind[kind].len() {
                        let pose = &self.poses[kind][slot].get(rot).ok_or_else(|| BadRule("a slot with too few turns".into()))?[mirror];
                        let place = small(&pose.place);
                        let (x, y) = ring.xy_small(&place);
                        by_mirror[mirror].push([x, y]);
                        let child = Tile { kind: self.child_kind[kind][slot], rot: pose.rot, mirror: pose.mirror, tau: place };
                        let corners = self.corners_float(&child);
                        let mut span = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
                        for corner in corners {
                            span = [span[0].min(corner[0]), span[1].max(corner[0]), span[2].min(corner[1]), span[3].max(corner[1])];
                        }
                        boxes_by_mirror[mirror].push(span);
                    }
                }
                offsets.push(by_mirror);
                boxes.push(boxes_by_mirror);
            }
            self.offset.push(offsets);
            self.boxes.push(boxes);
        }
        Ok(())
    }

    /// A prototile point where a tile puts it, in its level's units.
    pub fn place(&self, tile: &Tile, z: &Element) -> Element {
        let mirrored = if tile.mirror { self.ring.conj(z) } else { z.clone() };
        self.ring.add(&self.ring.rot(&mirrored, tile.rot as i64), &tile.tau)
    }

    /// A tile's corners as accurate floats in its level's units.
    pub fn corners_float(&self, tile: &Tile) -> Vec<[f64; 2]> {
        if self.exact_corners {
            // Its corners' ring points (counterclockwise: a mirrored tile's the other way round)
            let mut corners: Vec<[f64; 2]> =
                self.prototile[tile.kind].iter().map(|v| self.ring.xy_float(&self.place(tile, v))).map(|(x, y)| [x, y]).collect();
            if tile.mirror {
                corners.reverse();
            }
            corners
        } else {
            // Its place, and the kind's corners turned about it
            let (x, y) = self.ring.xy_float(&tile.tau);
            let [c, s] = self.turn[tile.rot as usize];
            self.corners[tile.kind].iter().map(|&[px, py]| [x + c * px - s * py, y + s * px + c * py]).collect()
        }
    }

    /// LAMBDA^k as a float, saturating: level k's tile size in level-0 units.
    pub fn size(&self, k: i64) -> f64 {
        (k as f64 * self.log_loop).clamp(-700.0, 700.0).exp()
    }

    /// `2^shift LAMBDA^-d` as a float accurate to the last bit however big d and shift are: level d's tile size
    /// in level 0's.
    pub fn shrink_float(&self, d: i64, shift: i64) -> f64 {
        phi_power_float(self.phi_power * d, shift - self.two_power * d)
    }

    /// The log of [`Rule::shrink_float`], past a float's range too.
    pub fn log_shrink(&self, d: i64, shift: i64) -> f64 {
        shift as f64 * std::f64::consts::LN_2 - d as f64 * self.log_loop
    }

    /// LAMBDA^d exactly in Q(sqrt 5), d of either sign.
    pub fn q_grow(&self, d: i64) -> Q5 {
        let found = q_phi(self.phi_power * d);
        let two = self.two_power * d;
        if two == 0 {
            return found;
        }
        let power = UBig::ONE << two.unsigned_abs() as usize;
        let factor = if two > 0 { RBig::from(IBig::from(power)) } else { RBig::from_parts(IBig::ONE, power) };
        found.scale(&factor)
    }

    fn scaled_mul(&self, a: &Scaled, b: &Scaled) -> Scaled {
        Scaled { c: self.ring.mul(&a.c, &b.c), shift: a.shift + b.shift }.tidy()
    }

    /// LAMBDA^k as a ring element, for any whole k (over a power of 2 where LAMBDA isn't a unit and k < 0).
    pub fn power(&self, k: i64) -> Scaled {
        let mut base = if k >= 0 { Scaled::whole(self.lambda.clone()) } else { self.lambda_inv.clone() };
        let mut out = Scaled::whole([IBig::ONE, IBig::ZERO, IBig::ZERO, IBig::ZERO]);
        let mut left = k.unsigned_abs();
        while left > 0 {
            if left & 1 == 1 {
                out = self.scaled_mul(&out, &base);
            }
            base = self.scaled_mul(&base, &base);
            left >>= 1;
        }
        out
    }

    /// Whether a tile might meet the square of half side `h` around `center` (its level's units), generously.
    pub fn meets_square(&self, tile: &Tile, h: f64, center: [f64; 2]) -> bool {
        let corners = self.corners_float(tile);
        let biggest = corners.iter().flatten().fold(0.0f64, |m, c| m.max(c.abs()));
        let margin = MARGIN * (1.0 + biggest);
        let mut span = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        for corner in &corners {
            let (x, y) = (corner[0] - center[0], corner[1] - center[1]);
            span = [span[0].min(x), span[1].max(x), span[2].min(y), span[3].max(y)];
        }
        !(span[1] < -h - margin || span[0] > h + margin || span[3] < -h - margin || span[2] > h + margin)
    }

    /// A tile's children, (slot, child), that might meet the square of half side `h` around `center` (the
    /// children's units), in slot order: those whose bounding boxes do, in floats, more generously than
    /// [`Rule::meets_square`], and only those are worked out exactly. (A Darb-i Imam decagon has 211 children, and
    /// near the top, where a level's window is a speck of its tiles, all but one or two are far out of sight.)
    pub fn children_near(&self, tile: &Tile, h: f64, center: [f64; 2]) -> Vec<(usize, Tile)> {
        let grown = self.ring.mul(&tile.tau, &self.lambda);
        let (gx, gy) = self.ring.xy_float(&grown);
        let mirror = tile.mirror as usize;
        let boxes = &self.boxes[tile.kind][tile.rot as usize][mirror];
        let reach = h + 2.0 * MARGIN * (1.0 + gx.abs() + gy.abs()) + 1e-6;
        let (x, y) = (gx - center[0], gy - center[1]);
        let mut found = Vec::new();
        for (slot, span) in boxes.iter().enumerate() {
            if span[1] + x >= -reach && span[0] + x <= reach && span[3] + y >= -reach && span[2] + y <= reach {
                let pose = &self.poses[tile.kind][slot][tile.rot as usize][mirror];
                let child = Tile {
                    kind: self.child_kind[tile.kind][slot],
                    rot: pose.rot,
                    mirror: pose.mirror,
                    tau: self.ring.add(&grown, &small(&pose.place)),
                };
                found.push((slot, child));
            }
        }
        found
    }

    /// The children of `tiles` that meet the square of half side `h` around `center` (their units), each once.
    pub fn cut(&self, tiles: &[Tile], h: f64, center: [f64; 2]) -> Vec<Tile> {
        let mut found: Vec<Tile> = Vec::new();
        for tile in tiles {
            for (_slot, child) in self.children_near(tile, h, center) {
                if self.meets_square(&child, h, center) && !(self.straddle && found.contains(&child)) {
                    found.push(child);
                }
            }
        }
        found
    }
}
