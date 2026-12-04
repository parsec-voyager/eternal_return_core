//! Which faces a rule's data is allowed on (faces::Faces::fits): the add-on draws Darb-i Imam's girih pieces on triangles
//! (the Darb torus, flat or on Loop's smooth surface) and Penrose's rhombs on quads only (`surface_substitution.Faces.rhombs()`
//! raises on a triangle; `tile_object` lays a Penrose map out as quads even when triangles are asked for), so the engine
//! takes the maps the add-on makes and refuses the ones it can't: a rhomb rule's data on a triangle mesh, a girih rule's
//! polygons on faces of another number of corners, data for another number of faces. Nothing is drawn wrong.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use sub_map::sub_map;

#[test]
fn the_maps_the_add_on_makes_are_taken() {
    for name in ["plane_penrose", "sphere_penrose", "monkey_penrose", "darb_torus"] {
        let map = sub_map(name);
        map.faces.fits(&map.mesh).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn a_rhomb_rule_on_triangles_is_refused() {
    // Darb's torus is all triangles: its faces' data made a rhomb rule's (tiles not cut to the faces) is what a Penrose map
    // on triangles would have
    let darb = sub_map("darb_torus");
    assert!((0..darb.mesh.len()).all(|f| darb.mesh.sides(f) == 3));
    let mut faces = darb.faces.clone();
    faces.frames.clip = false;
    let error = faces.fits(&darb.mesh).unwrap_err();
    assert!(error.contains("quads only"), "{error}");
}

#[test]
fn faces_that_are_not_the_meshs_are_refused() {
    let (darb, monkey) = (sub_map("darb_torus"), sub_map("monkey_penrose"));
    // The right number of faces' worth, the wrong shapes: a girih polygon of three corners on a quad
    let mut faces = darb.faces.clone();
    let quads = monkey.mesh.len();
    faces.frames.polygon = vec![faces.frames.polygon[0].clone(); quads];
    faces.tiles.truncate(quads.min(faces.tiles.len()));
    faces.tiles.resize(quads, Vec::new());
    let error = faces.fits(&monkey.mesh).unwrap_err();
    assert!(error.contains("polygon of 3 corners"), "{error}");
    // Another number of faces
    let error = darb.faces.fits(&monkey.mesh).unwrap_err();
    assert!(error.contains("a rule's faces for"), "{error}");
}
