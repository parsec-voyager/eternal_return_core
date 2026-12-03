//! A smooth chart's supplier (supply.rs: what the chart's trees ask for, answered from the mesh itself) against
//! what the add-on's own chart gave the core in the recorded cases (smooth.json: the roots, the shapes' children and
//! limit masks, the exact patches, nodes and corners): whole numbers and fractions to the last digit, floats within
//! rounding. The cases' meshes are the add-on's tools/checks/chart_points.py's, made again here.

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::supply::Supplier;
use serde_json::Value;
use std::collections::HashMap;

type Mesh = (Vec<[f64; 3]>, Vec<Vec<usize>>);

/// (as float32, the coordinates a mesh has)
fn single(p: [f64; 3]) -> [f64; 3] {
    [p[0] as f32 as f64, p[1] as f32 as f64, p[2] as f32 as f64]
}

fn cube() -> Mesh {
    let mut positions = Vec::new();
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                positions.push([x, y, z]);
            }
        }
    }
    (positions, vec![vec![0, 1, 3, 2], vec![4, 6, 7, 5], vec![0, 4, 5, 1], vec![2, 3, 7, 6], vec![0, 2, 6, 4], vec![1, 5, 7, 3]])
}

fn torus() -> Mesh {
    let (around, along) = (6usize, 8usize);
    let (mut positions, mut faces) = (Vec::new(), Vec::new());
    for i in 0..around {
        for j in 0..along {
            let (a, b) = (std::f64::consts::TAU * i as f64 / around as f64, std::f64::consts::TAU * j as f64 / along as f64);
            let r = 2.0 + 0.7 * a.cos();
            positions.push(single([r * b.cos(), r * b.sin(), 0.7 * a.sin()]));
            faces.push(vec![i * along + j, ((i + 1) % around) * along + j, ((i + 1) % around) * along + (j + 1) % along, i * along + (j + 1) % along]);
        }
    }
    (positions, faces)
}

fn tetrahedron() -> Mesh {
    (
        vec![[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]],
        vec![vec![0, 1, 2], vec![0, 3, 1], vec![0, 2, 3], vec![1, 3, 2]],
    )
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn wholes(v: &Value) -> Vec<IBig> {
    v.as_array().unwrap().iter().map(whole).collect()
}

fn point(v: &Value) -> [RBig; 3] {
    let f = |c: &Value| RBig::from_parts(whole(&c[0]), UBig::try_from(whole(&c[1])).unwrap());
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| f64::from_bits(x.as_u64().unwrap())).collect()
}

fn path(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|c| c.as_u64().unwrap() as u8).collect()
}

fn close(name: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{name}: how many numbers");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 1e-13 * w.abs().max(1.0), "{name}: {g} for {w}");
    }
}

#[test]
fn the_supplier_gives_what_the_add_on_gave() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/engine/smooth.json")).unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    let (mut roots, mut matrices, mut nodes, mut patches, mut corners) = (0, 0, 0, 0, 0);
    for (name, (positions, faces)) in [("cube", cube()), ("torus of quads", torus()), ("tetrahedron", tetrahedron())] {
        let case = data["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).expect("the case");
        let mut supplier = Supplier::new(positions, faces).unwrap();
        assert_eq!(supplier.order, case["order"].as_u64().unwrap() as usize, "{name}: the order");
        assert_eq!(supplier.border(), case["border"].as_bool().unwrap(), "{name}: the border");
        let regular: Vec<bool> = case["regular"].as_array().unwrap().iter().map(|r| r.as_bool().unwrap()).collect();
        assert_eq!(supplier.controls.iter().map(|c| c.is_some()).collect::<Vec<_>>(), regular, "{name}: the regular faces");
        // The float trees: the roots, then the shapes' children as far as the Python asked. The Python's shapes'
        // numbers to this supplier's (each numbers them as they're first asked for).
        let mut mine: HashMap<u64, usize> = HashMap::new();
        for root in case["roots"].as_array().unwrap() {
            let (face, theirs) = (root[0].as_u64().unwrap() as usize, root[1].as_u64().unwrap());
            let (shape, points, corner_regular) = supplier.root(face, None).unwrap();
            assert_eq!(*mine.entry(theirs).or_insert(shape), shape, "{name}: face {face}'s root's shape");
            close(&format!("{name}: face {face}'s root's points"), &points.concat(), &floats(&root[2]));
            let want: Vec<bool> = root[3].as_array().unwrap().iter().map(|r| r.as_bool().unwrap()).collect();
            assert_eq!(corner_regular, want, "{name}: face {face}'s regular corners");
            roots += 1;
        }
        let weights = floats(&case["weights"]);
        let children = case["children"].as_object().unwrap();
        let mut left: Vec<&String> = children.keys().collect();
        while !left.is_empty() {
            let before = left.len();
            left.retain(|key| {
                let (theirs, child) = key.split_once(',').unwrap();
                let (theirs, child): (u64, usize) = (theirs.parse().unwrap(), child.parse().unwrap());
                let Some(&shape) = mine.get(&theirs) else { return true };
                let told = &children[*key];
                let found = supplier.child(shape, child, None).unwrap();
                assert_eq!(found.is_some(), !told.is_null(), "{name}: whether shape {theirs}'s child {child} can be worked out");
                if let Some((to, matrix)) = found {
                    assert_eq!(*mine.entry(told[0].as_u64().unwrap()).or_insert(to), to, "{name}: shape {theirs}'s child {child}'s shape");
                    let columns = supplier.shapes()[shape].n;
                    let mut want = vec![0.0; matrix.len()];
                    for entry in told[1].as_array().unwrap().chunks(3) {
                        let (row, column, weight) = (entry[0].as_u64().unwrap() as usize, entry[1].as_u64().unwrap() as usize, entry[2].as_u64().unwrap() as usize);
                        want[row * columns + column] = weights[weight];
                    }
                    close(&format!("{name}: shape {theirs}'s child {child}'s matrix"), &matrix, &want);
                    matrices += 1;
                }
                false
            });
            assert!(left.len() < before, "{name}: children of shapes no root or child leads to");
        }
        for (theirs, shape) in &mine {
            let told = &case["shapes"][*theirs as usize];
            let own = &supplier.shapes()[*shape];
            assert_eq!(own.n as u64, told["n"].as_u64().unwrap(), "{name}: shape {theirs}'s vertices");
            let control: Option<Vec<usize>> = told["control"].as_array().map(|c| c.iter().map(|x| x.as_u64().unwrap() as usize).collect());
            assert_eq!(own.control, control, "{name}: shape {theirs}'s control points");
            if let Some(limits) = case["limits"].get(theirs.to_string()) {
                close(&format!("{name}: shape {theirs}'s limit masks"), &supplier.limits(*shape).unwrap(), &floats(limits));
            }
        }
        // The exact trees
        let exact = &case["exact"];
        for patch in exact["patches"].as_array().unwrap() {
            let face = patch[0].as_u64().unwrap() as usize;
            assert_eq!(supplier.patch(face).unwrap(), (whole(&patch[1]), wholes(&patch[2])), "{name}: face {face}'s patch");
            patches += 1;
        }
        for node in exact["nodes"].as_array().unwrap() {
            let (face, down) = (node[0].as_u64().unwrap() as usize, path(&node[1]));
            let leaf = if node[2].is_null() { None } else { Some((whole(&node[2]), wholes(&node[3]))) };
            let corner = if node[4].is_null() { None } else { Some((node[4].as_u64().unwrap() as usize, point(&node[5]))) };
            assert_eq!(supplier.at_node(face, &down).unwrap(), (leaf, corner), "{name}: face {face}'s node down {down:?}");
            nodes += 1;
        }
        for corner in exact["corners"].as_array().unwrap() {
            let (face, down, k) = (corner[0].as_u64().unwrap() as usize, path(&corner[1]), corner[2].as_u64().unwrap() as usize);
            assert_eq!(supplier.corner(face, &down, k).unwrap(), point(&corner[3]), "{name}: face {face}'s corner {k} down {down:?}");
            corners += 1;
        }
    }
    println!("{roots} roots, {matrices} children's matrices, {patches} exact patches, {nodes} exact nodes, {corners} corners");
    assert!(roots >= 10 && matrices >= 20 && nodes >= 10 && patches >= 1, "{roots} roots, {matrices} matrices, {nodes} nodes, {patches} patches");
}

/// The chart made from the mesh alone, asked the recorded questions, its trees given what they ask for by the supplier:
/// the add-on's answers, within what the recording allows (its slack, and 1e-9 of a value's own size)
#[test]
fn a_chart_from_the_mesh_alone_answers_as_the_add_on() {
    use eternal_return_engine::smooth::Stop;
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/engine/smooth.json")).unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    let (mut asks, mut numbers, mut gives) = (0, 0, 0);
    for (name, (positions, faces)) in [("cube", cube()), ("torus of quads", torus()), ("tetrahedron", tetrahedron())] {
        let case = data["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).expect("the case");
        let mut supplier = Supplier::new(positions, faces).unwrap();
        let chart = supplier.chart().unwrap();
        // What the chart is made with, against what the add-on made its own with
        close(&format!("{name}: the regular patches"), &chart.patches, &floats(&case["patches"]));
        close(&format!("{name}: the sides' normals"), &chart.sides.normal.concat().concat(), &floats(&case["side_normal"]));
        close(&format!("{name}: the sides' points"), &chart.sides.point.concat().concat(), &floats(&case["side_point"]));
        close(&format!("{name}: the sides' maps"), &chart.sides.map.concat().concat().concat(), &floats(&case["beyond_map"]));
        let whole_numbers = |v: &Value| -> Vec<i64> { v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect() };
        assert_eq!(chart.sides.beyond.concat(), whole_numbers(&case["beyond"]), "{name}: the faces beyond the sides");
        assert_eq!(chart.sides.beyond_side.concat(), whole_numbers(&case["beyond_side"]), "{name}: their sides");
        for ask in case["asks"].as_array().unwrap() {
            let kind = ask["points"].as_str().unwrap();
            let faces = whole_numbers(&ask["faces"]);
            let (u, v) = (floats(&ask["u"]), floats(&ask["v"]));
            let wanted: Vec<(usize, usize)> =
                ask["wanted"].as_array().unwrap().iter().map(|w| (w[0].as_u64().unwrap() as usize, w[1].as_u64().unwrap() as usize)).collect();
            let depth = ask["depth"].as_u64().map(|d| d as usize);
            let found = loop {
                match chart.evaluate(&faces, &u, &v, &wanted, depth) {
                    Ok(found) => break found,
                    Err(Stop::Need(need)) => {
                        supplier.give(&chart, &need).unwrap_or_else(|e| panic!("{name}, {kind}: giving {need:?}: {e:?}"));
                        gives += 1;
                    }
                    Err(other) => panic!("{name}, {kind}: {other:?}"),
                }
            };
            for ((got, want), slack) in found.iter().zip(ask["out"].as_array().unwrap()).zip(ask["slack"].as_array().unwrap()) {
                let (want, slack) = (floats(want), floats(slack));
                assert_eq!(got.len(), want.len(), "{name}, {kind}: how many numbers");
                // (a slack a point: its three numbers')
                for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                    let s = slack[i / 3];
                    assert!(g == w || (g - w).abs() <= s + 1e-9 * w.abs(), "{name}, {kind}: {g} for {w} (slack {s})");
                    numbers += 1;
                }
            }
            asks += 1;
        }
    }
    println!("{asks} asks, {numbers} numbers, {gives} gives");
    assert!(asks >= 40 && numbers > 5000 && gives > 20);
}
