//! sphere_sierpinski.json: the sphere maps' Sierpinski motifs (the cube's binary carpet, the icosahedron's Sierpinski
//! globe) against the add-on's own (its sphere_sierpinski.py, recorded by tools/record_engine_sphere_sierpinski.py):
//! the constants, the counts of cells, the sRGB colors, the float32 words, the zones, the levels' data and rows, the
//! views that are one color and the counts of cut-outs to the last bit; the linear colors within rounding.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::sphere_sierpinski::{self as motifs, Carpet, CarpetLevel, Color, Gasket, GasketLevel, Uniform, Zone};
use serde_json::Value;
use std::collections::BTreeMap;

/// The linear colors alone are compared within a tolerance: an sRGB channel made linear is one power of 2.4, which
/// each math library rounds its own way (to a last bit or so; every other step is plain arithmetic, the same in the
/// same order). Of the color's own size, since a channel is never 0 here but may be small. Everything else is
/// whole numbers, exact fractions and plain float arithmetic, and must be the same to the last bit.
const LINEAR_TOLERANCE: f64 = 1e-15;

fn vectors() -> Value {
    let path = common::vectors("sphere_sierpinski.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().expect("a list")
}

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn color(v: &Value) -> Color {
    let f: Vec<f64> = list(v).iter().map(float).collect();
    [f[0], f[1], f[2]]
}

/// A whole number, kept in decimal or (a small one) as a number.
fn whole(v: &Value) -> IBig {
    match v.as_str() {
        Some(text) => text.parse().expect("a whole number"),
        None => IBig::from(v.as_i64().expect("a whole number")),
    }
}

fn fraction(numerator: &Value, denominator: &Value) -> RBig {
    RBig::from_parts(whole(numerator), UBig::try_from(whole(denominator)).unwrap())
}

/// A count of cells as reach() says it: a whole number that's one in a float too.
fn cells(v: &Value) -> f64 {
    v.as_i64().expect("a count of cells") as f64
}

fn words32(v: &Value) -> Vec<u32> {
    list(v).iter().map(|w| w.as_u64().expect("a float32's bits") as u32).collect()
}

fn word_bits(words: &[f32]) -> Vec<u32> {
    words.iter().map(|w| w.to_bits()).collect()
}

/// 2^exponent, made here by its parts.
fn two_to(exponent: i64) -> RBig {
    let power = UBig::ONE << exponent.unsigned_abs() as usize;
    if exponent >= 0 {
        RBig::from(power)
    } else {
        RBig::from_parts(IBig::ONE, power)
    }
}

fn bits_same(what: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{what}: how many");
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(g.to_bits(), w.to_bits(), "{what} [{k}]: {g:e} where {w:e} is wanted");
    }
}

/// How many values were compared within the tolerance, and the worst of them (in tolerances).
#[derive(Default)]
struct Tally {
    count: usize,
    worst: f64,
}

impl Tally {
    fn close(&mut self, what: &str, got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "{what}: how many");
        for (g, w) in got.iter().zip(want) {
            let error = if g == w { 0.0 } else { (g - w).abs() / w.abs() };
            assert!(error <= LINEAR_TOLERANCE, "{what}: {g:e} where {w:e} is wanted ({error:e} of it)");
            self.count += 1;
            self.worst = self.worst.max(error / LINEAR_TOLERANCE);
        }
    }

    fn report(&self, what: &str) {
        println!("{what}: {} linear channels, the worst off by {:.2} of the tolerance", self.count, self.worst);
    }
}

/// The recorded colors of the cut-outs by their pattern's index: sRGB (bright, dim), and linear.
struct Holes {
    srgb: BTreeMap<i64, (Color, Color)>,
    linear: BTreeMap<i64, (Color, Color)>,
}

fn holes(all: &Value) -> Holes {
    let table = |v: &Value| list(v).iter().map(|row| (row[0].as_i64().unwrap(), (color(&row[1]), color(&row[2])))).collect();
    Holes { srgb: table(&all["hole"]["srgb"]), linear: table(&all["hole"]["linear"]) }
}

impl Holes {
    /// A level's colors as its data has them: the module's own for the index to the last bit (which are checked
    /// against every recorded index by `colors`), and the recorded ones where the index is one of them.
    fn check(&self, tally: &mut Tally, what: &str, index: i64, got: (Color, Color)) {
        let own = motifs::hole_colors(index);
        bits_same(what, &[got.0, got.1].concat(), &[own.0, own.1].concat());
        if let Some(want) = self.linear.get(&index) {
            tally.close(what, &[got.0, got.1].concat(), &[want.0, want.1].concat());
        }
    }

    /// A uniform view's answer against its recorded code (0 an edge may cross it, 1 no cut-out, 2 a cut-out's dim
    /// color, 3 its bright one).
    fn uniform(&self, what: &str, index: i64, got: Option<Uniform>, code: i64) {
        let want = match code {
            0 => Uniform::Mixed,
            1 => Uniform::Uncut,
            _ => Uniform::Color(motifs::hole_srgb(index, code == 3)),
        };
        match (got, want) {
            (Some(Uniform::Color(g)), Uniform::Color(w)) => {
                bits_same(what, &g, &w);
                if let Some((bright, dim)) = self.srgb.get(&index) {
                    bits_same(what, &g, if code == 3 { bright } else { dim });
                }
            }
            _ => assert_eq!(got, Some(want), "{what}"),
        }
    }
}

#[test]
fn constants_and_defines() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(motifs::MOTIF, c["MOTIF"].as_str().unwrap());
    for (name, got) in [
        ("SHOW_FROM", motifs::SHOW_FROM),
        ("SHOW_FULL", motifs::SHOW_FULL),
        ("OUTLINE", motifs::OUTLINE),
        ("OUTLINE_MIN", motifs::OUTLINE_MIN),
        ("OUTLINE_MAX", motifs::OUTLINE_MAX),
        ("HUE0", motifs::HUE0),
        ("HUE_STEP", motifs::HUE_STEP),
        ("SATURATION", motifs::SATURATION),
        ("DIM", motifs::DIM),
    ] {
        bits_same(name, &[got], &[float(&c[name])]);
    }
    bits_same("INK", &motifs::INK, &color(&c["INK"]));
    bits_same("UNCUT", &motifs::UNCUT, &color(&c["UNCUT"]));
    assert_eq!(motifs::OUT_OF_REACH, c["OUT_OF_REACH"].as_i64().unwrap());
    assert_eq!(motifs::LEVEL_ROWS as u64, c["LEVEL_ROWS"].as_u64().unwrap());
    for (motif, name, layout, first_level, base, finest_footprint) in [
        ("carpet", Carpet::NAME, Carpet::LAYOUT, Carpet::FIRST_LEVEL, Carpet::BASE, Carpet::FINEST_FOOTPRINT),
        ("gasket", Gasket::NAME, Gasket::LAYOUT, Gasket::FIRST_LEVEL, Gasket::BASE, Gasket::FINEST_FOOTPRINT),
    ] {
        let m = &c[motif];
        assert_eq!(name, m["name"].as_str().unwrap(), "{motif}'s name");
        assert_eq!(layout, m["layout"].as_str().unwrap(), "{motif}'s layout");
        assert_eq!(first_level, m["first_level"].as_i64().unwrap(), "{motif}'s first level");
        bits_same(motif, &base, &color(&m["base"]));
        bits_same(motif, &[finest_footprint], &[float(&m["finest_footprint"])]);
    }

    let d = &all["defines"]["values"];
    let got = motifs::defines();
    let scalars = [
        ("SHOW_FROM", got.show_from),
        ("SHOW_FULL", got.show_full),
        ("OUTLINE", got.outline),
        ("OUTLINE_SKEW", got.outline_skew),
        ("OUTLINE_MIN", got.outline_min),
        ("OUTLINE_MAX", got.outline_max),
    ];
    for (name, value) in scalars {
        bits_same(name, &[value], &[float(&d[name])]);
    }
    let mut tally = Tally::default();
    tally.close("the defines' INK", &got.ink, &color(&d["INK"]));
    // Every define the add-on makes is one of these
    assert_eq!(d.as_object().unwrap().len(), scalars.len() + 1);
    tally.report("defines");
}

#[test]
fn reach() {
    let all = vectors();
    for case in list(&all["reach"]) {
        let count = whole(&case[0]);
        assert_eq!(motifs::reach(&count).to_bits(), cells(&case[1]).to_bits(), "reach of {count}");
    }
}

#[test]
fn colors() {
    let all = vectors();
    let mut tally = Tally::default();
    for case in list(&all["hsv"]) {
        let (h, s, v) = (float(&case[0]), float(&case[1]), float(&case[2]));
        bits_same(&format!("hsv of {h:e}, {s}, {v}"), &motifs::hsv(h, s, v), &color(&case[3]));
    }
    for case in list(&all["linear"]) {
        let rgb = color(&case[0]);
        tally.close(&format!("srgb_to_linear of {rgb:?}"), &motifs::srgb_to_linear(rgb), &color(&case[1]));
    }
    let holes = holes(&all);
    assert_eq!(*holes.srgb.keys().next().unwrap(), all["hole"]["first"].as_i64().unwrap());
    for (index, (bright, dim)) in &holes.srgb {
        bits_same(&format!("hole_srgb of {index}, bright"), &motifs::hole_srgb(*index, true), bright);
        bits_same(&format!("hole_srgb of {index}, dim"), &motifs::hole_srgb(*index, false), dim);
    }
    for (index, (bright, dim)) in &holes.linear {
        let got = motifs::hole_colors(*index);
        tally.close(&format!("hole_colors of {index}"), &[got.0, got.1].concat(), &[*bright, *dim].concat());
    }
    println!("{} hsv, {} sRGB cut-outs (to the last bit)", list(&all["hsv"]).len(), 2 * holes.srgb.len());
    tally.report("colors");
}

#[test]
fn words() {
    let all = vectors();
    for case in list(&all["words"]) {
        let value = fraction(&case[0], &case[1]);
        assert_eq!(word_bits(&motifs::words(&value)), words32(&case[2]), "words of {value}");
    }
}

#[test]
fn zones() {
    let all = vectors();
    let mut counts = [0usize; 3];
    for (k, case) in list(&all["zones"]).iter().enumerate() {
        let (c, extent, cell) = (whole(&case[0]), fraction(&case[1], &case[2]), fraction(&case[3], &case[4]));
        let (side, margin) = (whole(&case[5]), fraction(&case[6], &case[7]));
        let code = case[8].as_u64().unwrap() as usize;
        let want = [None, Some(Zone::Far), Some(Zone::Cut)][code];
        assert_eq!(motifs::carpet_zone(&c, &extent, &cell, &side, &margin), want, "carpet_zone, case {k}");
        counts[code] += 1;
    }
    println!("zones: {} neither, {} far, {} cut", counts[0], counts[1], counts[2]);
    // Cells of no size, where the add-on's divides by 0: no zone
    assert_eq!(motifs::carpet_zone(&IBig::from(3), &RBig::ONE, &RBig::ZERO, &IBig::from(8), &RBig::ZERO), None);
}

fn carpet_level_same(what: &str, got: &CarpetLevel, case: &Value) {
    assert_eq!(word_bits(&got.words), words32(&case[1]), "{what}: words");
    bits_same(&format!("{what}: low"), &got.low, &[cells(&case[2][0]), cells(&case[2][1])]);
    bits_same(&format!("{what}: high"), &got.high, &[cells(&case[3][0]), cells(&case[3][1])]);
    bits_same(&format!("{what}: corner_low"), &[got.corner_low], &[cells(&case[4])]);
}

/// A level's recorded rows against the ones made here: the same to the last bit but the colors' rows, which are
/// linear.
fn rows_same(tally: &mut Tally, what: &str, got: &[[f64; 4]; motifs::LEVEL_ROWS], want: &Value) {
    let want: Vec<f64> = list(want).iter().map(float).collect();
    assert_eq!(want.len(), 4 * motifs::LEVEL_ROWS, "{what}: how many");
    for (r, row) in got.iter().enumerate() {
        let wanted = &want[4 * r..4 * r + 4];
        if r < 4 {
            bits_same(&format!("{what}, row {r}"), row, wanted);
        } else {
            tally.close(&format!("{what}, row {r}"), &row[..3], &wanted[..3]);
            bits_same(&format!("{what}, row {r}'s last"), &row[3..], &wanted[3..]);
        }
    }
}

#[test]
fn carpet() {
    let all = vectors();
    let holes = holes(&all);
    let mut tally = Tally::default();
    let (mut levels, mut rows, mut views, mut counts) = (0, 0, 0, 0);
    let mut answers = [0usize; 4];
    for world in list(&all["carpet"]) {
        let (n, a, b) = (world["n"].as_i64().unwrap(), whole(&world["a"]), whole(&world["b"]));
        let at = |level: i64| format!("the carpet at n {n}, ({a}, {b}), level {level}");
        for case in list(&world["levels"]) {
            let level = case[0].as_i64().unwrap();
            let got = Carpet::level_data(n, &a, &b, level).unwrap_or_else(|| panic!("{}: no data", at(level)));
            carpet_level_same(&at(level), &got, case);
            assert_eq!(got.cell, Some(two_to(n + 1 - level)), "{}: cell", at(level));
            assert_eq!(Carpet::cell(n, level), got.cell, "{}: cell", at(level));
            holes.check(&mut tally, &at(level), level - 1, got.colors);
            levels += 1;
        }
        for case in list(&world["rows"]) {
            let (level, corner) = (case[0].as_i64().unwrap(), case[1].as_u64().unwrap() == 1);
            let data = if corner { Carpet::corner_level_data(level) } else { Carpet::level_data(n, &a, &b, level) }.unwrap();
            let got = Carpet::level_rows(&data, float(&case[2][0]), float(&case[2][1]));
            rows_same(&mut tally, &format!("{}'s rows (corner: {corner})", at(level)), &got, &case[3]);
            rows += 1;
        }
        let flat: Vec<i64> = list(&world["uniform"]).iter().map(|x| x.as_i64().unwrap()).collect();
        assert_eq!(flat.len() % 5, 0);
        for view in flat.chunks(5) {
            let (level, m, k, offset, code) = (view[0], view[1], view[2], view[3], view[4]);
            let extent = RBig::from(m) * two_to(k);
            let got = Carpet::uniform(n, &a, &b, level, &extent, offset);
            holes.uniform(&format!("{}, a view of {m} * 2^{k}, {offset} not counted", at(level)), level - 1, got, code);
            answers[code as usize] += 1;
            views += 1;
        }
        let flat: Vec<i64> = list(&world["cuts"]).iter().map(|x| x.as_i64().unwrap()).collect();
        for pair in flat.chunks(2) {
            assert_eq!(Carpet::cuts(n, &a, &b, pair[0]).map(i64::from), Some(pair[1]), "{}: cuts", at(pair[0]));
            counts += 1;
        }
    }
    for case in list(&all["carpet_corner"]) {
        let level = case[0].as_i64().unwrap();
        let got = Carpet::corner_level_data(level).unwrap();
        carpet_level_same(&format!("the carpet's corner at level {level}"), &got, case);
        assert_eq!(got.cell, None);
        holes.check(&mut tally, &format!("the carpet's corner at level {level}"), level - 1, got.colors);
    }
    println!(
        "carpet: {} worlds, {levels} levels, {rows} levels' rows, {} corner levels, {counts} counts, {views} views ({} mixed, {} uncut, {} dim, {} bright)",
        list(&all["carpet"]).len(),
        list(&all["carpet_corner"]).len(),
        answers[0],
        answers[1],
        answers[2],
        answers[3]
    );
    tally.report("carpet");
}

fn gasket_level_same(what: &str, got: &GasketLevel, case: &Value) {
    assert_eq!(word_bits(&got.words), words32(&case[1]), "{what}: words");
    bits_same(&format!("{what}: to_corner"), &[got.to_corner], &[cells(&case[2])]);
}

#[test]
fn gasket() {
    let all = vectors();
    let holes = holes(&all);
    let mut tally = Tally::default();
    let (mut levels, mut cells_told, mut rows, mut views) = (0, 0, 0, 0);
    let mut answers = [0usize; 4];
    for world in list(&all["gasket"]) {
        let (n, i, j) = (world["n"].as_i64().unwrap(), whole(&world["i"]), whole(&world["j"]));
        let at = |level: i64| format!("the gasket at n {n}, ({i}, {j}), level {level}");
        for case in list(&world["levels"]) {
            let level = case[0].as_i64().unwrap();
            let got = Gasket::level_data(n, &i, &j, level).unwrap_or_else(|| panic!("{}: no data", at(level)));
            gasket_level_same(&at(level), &got, case);
            assert_eq!(got.cell, Some(two_to(n - level)), "{}: cell", at(level));
            assert_eq!(Gasket::cell(n, level), got.cell, "{}: cell", at(level));
            holes.check(&mut tally, &at(level), level, got.colors);
            assert_eq!(Gasket::cuts(n, &i, &j, level), 0);
            levels += 1;
        }
        for case in list(&world["cells"]) {
            let level = case[0].as_i64().unwrap();
            let (cell, [(ki, ri), (kj, rj)]) = Gasket::level_cell(n, &i, &j, level).unwrap();
            assert_eq!(cell, two_to(n - level), "{}: cell", at(level));
            assert_eq!((ki, kj), (whole(&case[1]), whole(&case[2])), "{}: its cells", at(level));
            assert_eq!((ri, rj), (fraction(&case[3], &case[4]), fraction(&case[5], &case[6])), "{}: its places", at(level));
            cells_told += 1;
        }
        for case in list(&world["rows"]) {
            let (level, corner) = (case[0].as_i64().unwrap(), case[1].as_u64().unwrap() == 1);
            let data = if corner { Gasket::corner_level_data(level) } else { Gasket::level_data(n, &i, &j, level).unwrap() };
            let got = Gasket::level_rows(&data, float(&case[2][0]), float(&case[2][1]));
            rows_same(&mut tally, &format!("{}'s rows (corner: {corner})", at(level)), &got, &case[3]);
            rows += 1;
        }
        let flat: Vec<i64> = list(&world["uniform"]).iter().map(|x| x.as_i64().unwrap()).collect();
        assert_eq!(flat.len() % 4, 0);
        for view in flat.chunks(4) {
            let (level, m, k, code) = (view[0], view[1], view[2], view[3]);
            let extent = RBig::from(m) * two_to(k);
            let got = Gasket::uniform(n, &i, &j, level, &extent);
            holes.uniform(&format!("{}, a view of {m} * 2^{k}", at(level)), level, got, code);
            answers[code as usize] += 1;
            views += 1;
        }
    }
    for case in list(&all["gasket_corner"]) {
        let level = case[0].as_i64().unwrap();
        let got = Gasket::corner_level_data(level);
        gasket_level_same(&format!("the gasket's corner at level {level}"), &got, case);
        assert_eq!(got.cell, None);
        holes.check(&mut tally, &format!("the gasket's corner at level {level}"), level, got.colors);
    }
    println!(
        "gasket: {} worlds, {levels} levels, {cells_told} exact cells, {rows} levels' rows, {} corner levels, {views} views ({} mixed, {} uncut, {} dim, {} bright)",
        list(&all["gasket"]).len(),
        list(&all["gasket_corner"]).len(),
        answers[0],
        answers[1],
        answers[2],
        answers[3]
    );
    tally.report("gasket");
}

/// Levels below what a function is made for: None here where the add-on's raises, an answer where it answers. The
/// recorded worlds: the cube's (8, 5, 2) and, on its edge, (8, 8, 2), and the icosahedron's (5, 2, 1), all n = 3.
#[test]
fn refused() {
    let all = vectors();
    let extent = two_to(-20);
    let cube = [(IBig::from(5), IBig::from(2)), (IBig::from(8), IBig::from(2))];
    let (i, j) = (IBig::from(2), IBig::from(1));
    for case in list(&all["refused"]) {
        let (name, level, world) = (case[0].as_str().unwrap(), case[1].as_i64().unwrap(), case[2].as_u64().unwrap() as usize);
        let (a, b) = &cube[world];
        let answered = match name {
            "carpet level_data" => Carpet::level_data(3, a, b, level).is_some(),
            "carpet corner_level_data" => Carpet::corner_level_data(level).is_some(),
            "carpet uniform" => Carpet::uniform(3, a, b, level, &extent, 0).is_some(),
            "carpet cuts" => Carpet::cuts(3, a, b, level).is_some(),
            "gasket level_data" => Gasket::level_data(3, &i, &j, level).is_some(),
            "gasket corner_level_data" => Gasket::corner_level_data(level).cell.is_none(),
            "gasket uniform" => Gasket::uniform(3, &i, &j, level, &extent).is_some(),
            "gasket cuts" => Gasket::cuts(3, &i, &j, level) == 0,
            other => panic!("{other}: not a function recorded"),
        };
        assert_eq!(answered, !case[3].as_bool().unwrap(), "{name} at level {level}, world {world}");
    }
    // A lattice of no size is no map (the add-on's worlds refuse it)
    assert!(Carpet::level_data(-1, &IBig::ZERO, &IBig::ZERO, 1).is_none() && Carpet::cuts(-1, &IBig::ZERO, &IBig::ZERO, 1).is_none());
    assert!(Gasket::level_data(-1, &IBig::ZERO, &IBig::ZERO, 1).is_none());
}
