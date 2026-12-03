//! A smooth chart's faces' bounds and search patches made from the mesh alone (supply_bounds.rs) against what the
//! add-on's chart had, as its export writes them into a map's file (supply_bounds.json: the search patches, sigma_lo
//! and sigma_hi, the bend, each face's ball). The cases' meshes are the add-on's tools/checks/chart_points.py's, made
//! again here, and the torus's quads cut into triangles.

use eternal_return_engine::smooth::Stop;
use eternal_return_engine::supply::Supplier;
use serde_json::Value;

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

/// The torus's quads each cut in two along the same diagonal: every vertex of six triangles
fn triangle_torus() -> Mesh {
    let (positions, faces) = torus();
    (positions, faces.iter().flat_map(|f| [vec![f[0], f[1], f[2]], vec![f[0], f[2], f[3]]]).collect())
}

fn tetrahedron() -> Mesh {
    (
        vec![[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]],
        vec![vec![0, 1, 2], vec![0, 3, 1], vec![0, 2, 3], vec![1, 3, 2]],
    )
}

/// Quads round its side, a fan of triangles on each end
fn cylinder() -> Mesh {
    let (around, rings) = (6usize, 3usize);
    let (mut positions, mut faces) = (Vec::new(), Vec::new());
    for k in 0..rings {
        for j in 0..around {
            let a = std::f64::consts::TAU * j as f64 / around as f64;
            positions.push(single([a.cos(), a.sin(), k as f64]));
        }
    }
    for k in 0..rings - 1 {
        for j in 0..around {
            faces.push(vec![k * around + j, k * around + (j + 1) % around, (k + 1) * around + (j + 1) % around, (k + 1) * around + j]);
        }
    }
    let (bottom, top) = (positions.len(), positions.len() + 1);
    positions.push(single([0.0, 0.0, -0.6]));
    positions.push(single([0.0, 0.0, rings as f64 - 0.4]));
    for j in 0..around {
        faces.push(vec![bottom, (j + 1) % around, j]);
        faces.push(vec![top, (rings - 1) * around + j, (rings - 1) * around + (j + 1) % around]);
    }
    (positions, faces)
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| f64::from_bits(x.as_u64().unwrap())).collect()
}

/// The most two arrays differ, per face (each face's `per` numbers), as a share of the wanted number's size (or
/// of 1, the meshes' own size, where it's smaller): (among the regular faces, among the irregular ones)
fn apart(name: &str, got: &[f64], want: &[f64], per: usize, regular: &[bool]) -> (f64, f64) {
    assert_eq!(got.len(), want.len(), "{name}: how many numbers");
    assert_eq!(want.len(), per * regular.len(), "{name}: how many a face");
    let mut worst = (0.0f64, 0.0f64);
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(g.is_finite(), "{name}: {g} for {w}");
        let share = (g - w).abs() / w.abs().max(1.0);
        if regular[i / per] {
            worst.0 = worst.0.max(share);
        } else {
            worst.1 = worst.1.max(share);
        }
    }
    worst
}

/// Where the computation is direct (a patch's values on a grid, sums and square roots of them, a mean of
/// vertices; an irregular face's samples, which are the chart's own points and derivatives both there and here):
/// the add-on's numbers to rounding. (They come out the same to the last bit or two.)
const DIRECT: f64 = 1e-9;
/// An irregular face's fitted polynomial: looser only in that it's a fit. The least-squares problem is the add-on's
/// to the last bit, but its solutions (numpy's by the singular values, this one's by Householder reflections) each
/// carry rounding times the monomials' condition, so they agree to fewer digits than a sum does: within 1.1e-12
/// on these meshes, where the patches themselves are good to some 1e-3 of the face.
const FITTED: f64 = 1e-10;

#[test]
fn the_bounds_from_the_mesh_alone_are_the_add_ons() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/engine/supply_bounds.json")).unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    let (mut faces_checked, mut irregular) = (0, 0);
    let mut worst = [(0.0f64, 0.0f64); 6];
    for (name, (positions, faces)) in
        [("cube", cube()), ("torus of quads", torus()), ("tetrahedron", tetrahedron()), ("capped cylinder", cylinder()), ("torus of triangles", triangle_torus())]
    {
        let case = data["cases"].as_array().unwrap().iter().find(|c| c["name"] == name).expect("the case");
        let mut supplier = Supplier::new(positions, faces).unwrap();
        let chart = supplier.chart().unwrap();
        let regular: Vec<bool> = case["regular"].as_array().unwrap().iter().map(|r| r.as_bool().unwrap()).collect();
        assert_eq!(chart.regular, regular, "{name}: the regular faces");
        assert_eq!(chart.order, case["order"].as_u64().unwrap() as usize, "{name}: the order");
        let n = chart.order;
        let found = supplier.bounds(&chart).unwrap_or_else(|e: Stop| panic!("{name}: {e:?}"));
        assert_eq!(found.order, n);
        let each = [
            ("the search patches", apart(&format!("{name}: the search patches"), &found.search, &floats(&case["search"]), n * n * 3, &regular), (DIRECT, FITTED)),
            ("sigma_lo", apart(&format!("{name}: sigma_lo"), &found.sigma_lo, &floats(&case["sigma_lo"]), 1, &regular), (DIRECT, DIRECT)),
            ("sigma_hi", apart(&format!("{name}: sigma_hi"), &found.sigma_hi, &floats(&case["sigma_hi"]), 1, &regular), (DIRECT, DIRECT)),
            ("the bend", apart(&format!("{name}: the bend"), &found.bend, &floats(&case["bend"]), 1, &regular), (DIRECT, DIRECT)),
            ("the middles", apart(&format!("{name}: the middles"), &found.middle.concat(), &floats(&case["middle"]), 3, &regular), (DIRECT, DIRECT)),
            ("the radii", apart(&format!("{name}: the radii"), &found.radius, &floats(&case["radius"]), 1, &regular), (DIRECT, DIRECT)),
        ];
        for (i, (what, (smooth, rough), (direct, loose))) in each.into_iter().enumerate() {
            println!("{name}: {what} apart by {smooth:.1e} (regular faces), {rough:.1e} (irregular)");
            assert!(smooth <= direct, "{name}: {what} of regular faces apart by {smooth:e}");
            assert!(rough <= loose, "{name}: {what} of irregular faces apart by {rough:e}");
            worst[i] = (worst[i].0.max(smooth), worst[i].1.max(rough));
        }
        // Each on its own gives what all at once did
        assert_eq!(supplier.search_patches(&chart).unwrap(), found.search, "{name}: the search patches, asked again");
        assert_eq!(supplier.sigma_bounds(&chart).unwrap(), (found.sigma_lo.clone(), found.sigma_hi.clone()), "{name}: sigma, asked again");
        assert_eq!(supplier.bend_norms(&chart).unwrap(), found.bend, "{name}: the bend, asked again");
        assert_eq!(supplier.balls(&chart).unwrap(), (found.middle.clone(), found.radius.clone()), "{name}: the balls, asked again");
        faces_checked += regular.len();
        irregular += regular.iter().filter(|r| !**r).count();
    }
    let worst: Vec<String> = worst.iter().map(|(smooth, rough)| format!("{smooth:.1e} and {rough:.1e}")).collect();
    println!(
        "{faces_checked} faces, {irregular} irregular; the worst (regular and irregular faces): search {}, sigma_lo {}, sigma_hi {}, bend {}, middle {}, radius {}",
        worst[0], worst[1], worst[2], worst[3], worst[4], worst[5]
    );
    assert!(faces_checked >= 170 && irregular >= 30, "{faces_checked} faces, {irregular} irregular");
}

/// A chart of another mesh is refused, not walked
#[test]
fn a_chart_of_another_mesh_is_refused() {
    let (positions, faces) = cube();
    let mut supplier = Supplier::new(positions, faces).unwrap();
    let (positions, faces) = torus();
    let other = Supplier::new(positions, faces).unwrap().chart().unwrap();
    assert!(matches!(supplier.bounds(&other), Err(Stop::Bad(_))));
}
