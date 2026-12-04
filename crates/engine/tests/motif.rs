//! motif.json: the floors' motifs (motif) against the add-on's Python: both rules' lines and convex pieces, their
//! motifs as the maps' settings make them (outlined and cores alone, every kind, both mirrorings), the designs' cell
//! motifs, and the cutting on its own.

mod common;

use eternal_return_engine::motif::{self, Laid, Motif, Piece, Point, Segment};
use eternal_return_engine::rule::Rule;
use serde_json::Value;

/// How far a float may be from the Python's (and that times its size, past 1): rounding only. The polygons are cut
/// by the same steps in the same order, so on the machine that recorded them the lines and the motifs' corners,
/// boxes, middles and spans come out to the bit; a polygon's area is a last bit off now and then (the Python's numpy
/// hands its dot products to a BLAS, whose order of adding and fused multiplies aren't ours), and another
/// platform's tangent, arc cosine and hypotenuse may be too. None of these cuts is ill-conditioned: no corner sits
/// on a line it's cut by to within the tolerance but those that are on it exactly. The one choice that is, is the
/// outermost corners' (outermost()).
const TOLERANCE: f64 = 1e-12;

fn vectors() -> Value {
    let text = std::fs::read_to_string(common::vectors("motif.json")).expect("vectors/engine/motif.json");
    serde_json::from_str(&text).unwrap()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(float).collect()
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
}

fn bools(value: &Value) -> Vec<bool> {
    value.as_array().unwrap().iter().map(|v| v.as_bool().unwrap()).collect()
}

fn points(value: &Value) -> Vec<Point> {
    floats(value).chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

fn segments(value: &Value) -> Vec<Segment> {
    floats(value).chunks_exact(4).map(|s| [[s[0], s[1]], [s[2], s[3]]]).collect()
}

/// Floats held to the Python's: as many, each within the tolerance. How many of them, and how many to the bit.
fn close(got: &[f64], wanted: &[f64], what: &str, tally: &mut Tally) {
    assert_eq!(got.len(), wanted.len(), "{what}: how many numbers");
    for (i, (g, w)) in got.iter().zip(wanted).enumerate() {
        assert!((g - w).abs() <= TOLERANCE * w.abs().max(1.0), "{what}: number {i}: {g} for {w} ({:e} off)", (g - w).abs());
        tally.floats += 1;
        tally.same += (g.to_bits() == w.to_bits() || (*g == 0.0 && *w == 0.0)) as usize;
        tally.worst = tally.worst.max((g - w).abs() / w.abs().max(1.0));
    }
}

fn flat(points: &[Point]) -> Vec<f64> {
    points.iter().flatten().copied().collect()
}

#[derive(Default, Debug)]
struct Tally {
    polygons: usize,
    floats: usize,
    same: usize,
    worst: f64,
    probes: usize,
    probes_same: usize,
}

/// Whether corners (which of a kind's, padding counted, in order) are its outermost in the eight directions: each
/// the furthest out in one of them, and every direction with one of them. The furthest out to within the tolerance:
/// this one choice is ill-conditioned. A tile's corners mirror one another, so two of them are often as far out in a
/// direction but for rounding, and which is ahead by a last bit is the order of a product's rounding (the Python's
/// numpy hands that product to a BLAS, whose fused multiplies vary from one entry to the next). Either is a corner
/// as far out as any.
fn outermost(flat: &[f64], found: &[usize]) -> bool {
    let reach = |i: usize, k: usize| {
        let angle = k as f64 * (std::f64::consts::PI / 4.0);
        flat[2 * i] * angle.cos() + flat[2 * i + 1] * angle.sin()
    };
    let count = flat.len() / 2;
    let most: Vec<f64> = (0..8).map(|k| (0..count).map(|i| reach(i, k)).fold(f64::NEG_INFINITY, f64::max)).collect();
    let furthest = |i: usize, k: usize| reach(i, k) >= most[k] - TOLERANCE;
    found.windows(2).all(|pair| pair[0] < pair[1])
        && found.iter().all(|&i| i < count && (0..8).any(|k| furthest(i, k)))
        && (0..8).all(|k| count == 0 || found.iter().any(|&i| furthest(i, k)))
}

/// A laid-out kind held against the Python's: its width, counts, strips, paints, codes and sizes exactly, its
/// polygons (in the Python's order, each from the Python's first corner), boxes, middles and span within the
/// tolerance; its mirrored polygons the same corners the other way round (the recorder holds the Python's to that
/// too); its outermost corners the Python's but for ties (outermost())
fn same_laid(laid: &Laid, wanted: &Value, what: &str, tally: &mut Tally) {
    assert_eq!(laid.width as u64, wanted["width"].as_u64().unwrap(), "{what}: width");
    assert_eq!(laid.counts, ints(&wanted["counts"]), "{what}: counts");
    assert_eq!(laid.edges, bools(&wanted["edges"]), "{what}: strips");
    assert_eq!(laid.paints, ints(&wanted["paints"]), "{what}: paints");
    close(&laid.polygons, &floats(&wanted["polygons"]), &format!("{what}: polygons"), tally);
    close(&flat(&laid.lo), &floats(&wanted["lo"]), &format!("{what}: boxes' low corners"), tally);
    close(&flat(&laid.hi), &floats(&wanted["hi"]), &format!("{what}: boxes' high corners"), tally);
    assert_eq!(laid.reversed.len(), laid.polygons.len(), "{what}: mirrored polygons");
    for i in 0..laid.len() {
        let mut forward = laid.polygon(i, false);
        assert_eq!(forward.len() as i64, laid.counts[i], "{what}: polygon {i}'s corners");
        forward.reverse();
        assert_eq!(laid.polygon(i, true), forward, "{what}: polygon {i} mirrored");
        let padding = &laid.reversed[2 * (i * laid.width + forward.len())..2 * (i + 1) * laid.width];
        assert!(padding.iter().all(|&x| x == 0.0), "{what}: polygon {i}'s mirrored padding");
    }
    tally.polygons += laid.len();
    for (mirror, wanted) in [false, true].into_iter().zip(wanted["mirrors"].as_array().unwrap()) {
        let what = format!("{what}, mirror {mirror}");
        let codes: Vec<i64> = laid.codes().iter().map(|&c| c as i64).collect();
        assert_eq!(codes, ints(&wanted["codes"]), "{what}: codes");
        close(&flat(&laid.middles(mirror)), &floats(&wanted["middles"]), &format!("{what}: middles"), tally);
        let by_size: Vec<(usize, Vec<usize>)> = wanted["by_size"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| (pair[0].as_u64().unwrap() as usize, ints(&pair[1]).iter().map(|&i| i as usize).collect()))
            .collect();
        assert_eq!(laid.by_size().into_iter().collect::<Vec<_>>(), by_size, "{what}: polygons by size");
        close(&[laid.span(mirror)], &[float(&wanted["span"])], &format!("{what}: span"), tally);
        let probe: Vec<usize> = ints(&wanted["probe"]).iter().map(|&i| i as usize).collect();
        let got = laid.probe(mirror);
        tally.probes += 1;
        tally.probes_same += (got == probe) as usize;
        for (which, found) in [("ours", &got), ("the Python's", &probe)] {
            assert!(outermost(laid.bars(mirror), found), "{what}: outermost corners, {which}: {got:?} for {probe:?}");
        }
        // What a level's build takes is these together
        let level = laid.level(7, mirror);
        let bars = level.borrowed();
        assert_eq!((bars.kind, bars.mirror, bars.width), (7, mirror, laid.width), "{what}: level bars");
        assert_eq!((bars.polygons, bars.counts, bars.probe), (laid.bars(mirror), &laid.counts[..], &got[..]), "{what}: level bars");
        assert_eq!((bars.codes, bars.span.to_bits()), (&laid.codes()[..], laid.span(mirror).to_bits()), "{what}: level bars");
    }
}

// (macOS only: a tile's mirror-image lines are paired by their lengths' last bit, the math library's, as the
// add-on pairs them; the vectors are macOS's, and another library pairs some the other way round)
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "the pairing of equally long lines is the math library's last bit")]
fn the_rules_lines_and_pieces_are_pythons() {
    let data = vectors();
    let cases = data["lines"].as_array().unwrap();
    assert!(cases.len() >= 45);
    let mut tally = Tally::default();
    let mut none = 0;
    for case in cases {
        let (name, kind, theta) = (case["rule"].as_str().unwrap(), case["kind"].as_u64().unwrap() as usize, float(&case["theta"]));
        let rule = Rule::shared(name).unwrap();
        let what = format!("{name}'s kind {kind} at {theta} degrees");
        let pieces = motif::tile_pieces(rule, kind).unwrap_or_else(|| panic!("{what}: no pieces"));
        let wanted = case["pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), wanted.len(), "{what}: how many pieces");
        for (piece, wanted) in pieces.iter().zip(wanted) {
            close(&flat(piece), &floats(wanted), &format!("{what}: a piece"), &mut tally);
        }
        let lines = motif::lines(rule, kind, theta);
        match &case["lines"] {
            Value::Null => {
                assert!(lines.is_none(), "{what}: lines where the Python has none");
                none += 1;
            }
            wanted => {
                let lines = lines.unwrap_or_else(|| panic!("{what}: no lines"));
                let got: Vec<f64> = lines.iter().flatten().flatten().copied().collect();
                close(&got, &floats(wanted), &format!("{what}: lines"), &mut tally);
                tally.polygons += lines.len();
            }
        }
    }
    // A kind the rule hasn't, and an angle that can't be read, are no motif
    let rule = Rule::shared("darb_imam").unwrap();
    assert!(motif::lines(rule, rule.kinds, 54.0).is_none() && motif::tile_pieces(rule, rule.kinds).is_none());
    assert!(Motif::hankin(rule, "hankin", 0.007, 0.25).is_none() && Motif::hankin(rule, "hankinx", 0.007, 0.25).is_none());
    assert!(Motif::hankin(rule, "hankin90", 0.007, 0.25).is_none() && Motif::hankin(rule, "hankin5__4", 0.007, 0.25).is_none());
    // Any other style is 54 degrees, and an angle is read as Python's float() reads it
    let girih = Motif::hankin(rule, "hankin54", 0.007, 0.25).unwrap();
    for style in ["star", "hankin 54", "hankin5_4", "hankin5.4e1"] {
        assert_eq!(Motif::hankin(rule, style, 0.007, 0.25).as_ref(), Some(&girih), "{style}");
    }
    assert!(none >= 6, "angles with no lines: {none}");
    println!("lines: {} cases ({none} with none), {} segments, {tally:?}", cases.len(), tally.polygons);
}

// (macOS only: a tile's mirror-image lines are paired by their lengths' last bit, the math library's, as the
// add-on pairs them; the vectors are macOS's, and another library pairs some the other way round)
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "the pairing of equally long lines is the math library's last bit")]
fn the_rules_motifs_are_pythons() {
    let data = vectors();
    let cases = data["motifs"].as_array().unwrap();
    assert!(cases.len() >= 12);
    let mut tally = Tally::default();
    let mut pairs = 0;
    for case in cases {
        let (name, style) = (case["rule"].as_str().unwrap(), case["style"].as_str().unwrap());
        let (half_width, outline) = (float(&case["half_width"]), float(&case["outline"]));
        let rule = Rule::shared(name).unwrap();
        let what = format!("{name} {style} {half_width} {outline}");
        let made = Motif::of_rule(rule, style, half_width, outline).unwrap_or_else(|| panic!("{what}: no motif"));
        assert_eq!(made.paint_names, ["bar"], "{what}: paints");
        let wanted = case["kinds"].as_array().unwrap();
        assert_eq!(made.kinds.len(), wanted.len(), "{what}: kinds");
        for (kind, (laid, wanted)) in made.kinds.iter().zip(wanted).enumerate() {
            same_laid(laid, wanted, &format!("{what}, kind {kind}"), &mut tally);
        }
        // The pair a map's settings make (outlined, cores): the recorder's cases come in such pairs, the outlined
        // one first
        if outline > 0.0 {
            let (outlined, cores) = motif::rule_motifs(rule, style, half_width, outline).unwrap();
            assert_eq!(outlined, made, "{what}: the pair's outlined motif");
            let cores = cores.unwrap_or_else(|| panic!("{what}: no cores"));
            let next = &cases[pairs * 2 + 1];
            assert_eq!((next["rule"].as_str().unwrap(), next["style"].as_str().unwrap(), float(&next["outline"])), (name, style, 0.0));
            assert_eq!(cores, Motif::of_rule(rule, style, float(&next["half_width"]), 0.0).unwrap(), "{what}: the pair's cores");
            pairs += 1;
        }
        // What tells which bar a point is in: every kind's polygons, both ways round, and its strips
        let inside = made.inside();
        assert_eq!(inside.len(), rule.kinds);
        for (kind, laid) in made.kinds.iter().enumerate() {
            let bars = &inside[&(kind as i64)];
            assert_eq!((&bars.polygons, &bars.reversed, bars.width, &bars.counts, &bars.edges), (&laid.polygons, &laid.reversed, laid.width, &laid.counts, &laid.edges));
        }
    }
    assert_eq!(pairs * 2, cases.len());
    // A motif with no outline is drawn with itself far off
    let (_plain, cores) = motif::rule_motifs(Rule::shared("penrose").unwrap(), "hankin54", 0.007, 0.0).unwrap();
    assert!(cores.is_none());
    println!("rules' motifs: {} cases, {tally:?}", cases.len());
}

#[test]
fn the_cells_motifs_are_pythons() {
    let data = vectors();
    let cases = data["cells"].as_array().unwrap();
    assert!(cases.len() >= 6);
    let mut tally = Tally::default();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let (outline, cores) = (float(&case["outline"]), case["cores"].as_bool().unwrap());
        let strips: Vec<&str> = case["strips"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        let pieces: Vec<Piece> = case["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|piece| Piece { polygon: points(&piece["uv"]), paint: piece["paint"].as_str().unwrap().to_owned() })
            .collect();
        let what = format!("{name}, cores {cores}");
        let made = Motif::cells(&pieces, outline, cores, &strips);
        let names: Vec<&str> = case["paint_names"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(made.paint_names, names, "{what}: paints' names");
        let wanted = case["kinds"].as_array().unwrap();
        assert_eq!(made.kinds.len(), wanted.len(), "{what}: kinds of cell");
        for (kind, (laid, wanted)) in made.kinds.iter().zip(wanted).enumerate() {
            same_laid(laid, wanted, &format!("{what}, kind {kind}"), &mut tally);
        }
        // The pair a map's settings make: outlined, and the cores alone
        let (outlined, alone) = motif::cell_motifs(&pieces, outline, &strips);
        assert!(outline > 0.0);
        assert_eq!(if cores { alone.unwrap() } else { outlined }, made, "{what}: the pair's");
        let cell = made.cell_motif();
        for (kind, laid) in made.kinds.iter().enumerate() {
            assert_eq!((&cell.paints[&(kind as i64)], &cell.bars[&(kind as i64)].polygons), (&laid.paints, &laid.polygons));
        }
    }
    println!("cells' motifs: {} cases, {tally:?}", cases.len());
}

#[test]
fn the_cutting_is_pythons() {
    let data = vectors();
    let direct = &data["direct"];
    let mut tally = Tally::default();
    let clips = direct["clip"].as_array().unwrap();
    for (number, case) in clips.iter().enumerate() {
        let polygon = points(&case["polygon"]);
        let (a, b) = (points(&case["a"])[0], points(&case["b"])[0]);
        close(&flat(&motif::clip_to_left(&polygon, a, b)), &floats(&case["out"]), &format!("clip {number}"), &mut tally);
        close(&[motif::polygon_area(&polygon)], &[float(&case["area"])], &format!("area {number}"), &mut tally);
    }
    let subtracts = direct["subtract"].as_array().unwrap();
    let mut cut = 0;
    for (number, case) in subtracts.iter().enumerate() {
        let (polygon, hole) = (points(&case["polygon"]), points(&case["hole"]));
        let parts = motif::subtract_convex(&polygon, &hole);
        let wanted = case["out"].as_array().unwrap();
        assert_eq!(parts.len(), wanted.len(), "subtract {number}: how many parts");
        for (part, wanted) in parts.iter().zip(wanted) {
            close(&flat(part), &floats(wanted), &format!("subtract {number}"), &mut tally);
        }
        cut += (parts.len() != 1 || parts[0] != polygon) as usize;
    }
    assert!(cut >= 4, "holes that cut their polygons: {cut}");
    let acrosses = direct["across"].as_array().unwrap();
    for (number, case) in acrosses.iter().enumerate() {
        let quad = points(&case["quad"]);
        let strip = motif::across(&[quad[0], quad[1], quad[2], quad[3]], float(&case["start"]), float(&case["end"]));
        close(&flat(&strip), &floats(&case["out"]), &format!("across {number}"), &mut tally);
    }
    let outlines = direct["outlined"].as_array().unwrap();
    for (number, case) in outlines.iter().enumerate() {
        let pieces: Vec<Vec<Point>> = case["pieces"].as_array().unwrap().iter().map(points).collect();
        let (polygons, edges) = motif::outlined(&segments(&case["segments"]), &pieces, float(&case["half_width"]), float(&case["outline"]));
        let wanted = case["polygons"].as_array().unwrap();
        assert_eq!(edges, bools(&case["edges"]), "outlined {number}: strips");
        assert_eq!(polygons.len(), wanted.len(), "outlined {number}: how many polygons");
        for (polygon, wanted) in polygons.iter().zip(wanted) {
            close(&flat(polygon), &floats(wanted), &format!("outlined {number}"), &mut tally);
        }
        tally.polygons += polygons.len();
    }
    assert!(clips.len() >= 24 && subtracts.len() >= 24 && acrosses.len() >= 6 && outlines.len() >= 4);
    println!("cutting: {} clips, {} subtractions ({cut} cut), {} strips, {} outlined, {tally:?}", clips.len(), subtracts.len(), acrosses.len(), outlines.len());
}
