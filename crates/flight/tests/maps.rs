//! The map files (spec/maps-and-hosts.md): one small map of each kind (vectors/maps/, copied from maps the exporters
//! wrote) has every field the spec lists as required for its kind, of the type it lists, and its flight ("scene",
//! "rig", "configs") makes a flight (scene::Live, as every Godot map node makes one), its own scaling config and the
//! scene's default config applied as a click and a let-go apply them. The Godot host's readers themselves can't run
//! without Godot; this holds the files to what the spec says those readers require.

use eternal_return_flight::scene::{Live, configs};
use serde_json::Value;

/// A JSON type the spec names for a field
#[derive(Clone, Copy, Debug)]
enum Kind {
    Number,
    Whole,
    Text,
    Flag,
    List,
    Table,
    /// Present, maybe null
    Any,
}

fn is(value: &Value, kind: Kind) -> bool {
    match kind {
        Kind::Number => value.is_number(),
        Kind::Whole => value.is_i64() || value.is_u64(),
        Kind::Text => value.is_string(),
        Kind::Flag => value.is_boolean(),
        Kind::List => value.is_array(),
        Kind::Table => value.is_object(),
        Kind::Any => true,
    }
}

/// The fields a kind's reader requires: a path ("mesh/corners") and its type
fn required(kind: &str, data: &Value) -> Vec<(&'static str, Kind)> {
    use Kind::*;
    match kind {
        "surface" => {
            let mut fields = vec![
                ("name", Text),
                ("mesh/corners", List),
                ("mesh/positions", List),
                ("mesh/sigma_lo", List),
                ("mesh/sigma_hi", List),
                ("mesh/bend", List),
                ("mesh/middle", List),
                ("mesh/radius", List),
                ("world/text", Text),
                ("world/rho", Number),
                ("world/k", Whole),
                ("corner_edges", List),
                ("faces/sigma", List),
                ("faces/sigma_hi", List),
                ("rule", Table),
                ("colors/floor", List),
                ("colors/outline", List),
                ("colors/share", Number),
                ("colors/palette", List),
                ("colors/paints", Any),
                ("settings/focal", Number),
                ("settings/half_width", Number),
                ("settings/outline", Number),
                ("settings/radius", Number),
                ("settings/min_bar_px", Number),
                ("settings/window", Number),
                ("settings/fade", List),
                ("constants/tunables", List),
                ("constants/measures", List),
                ("constants/cell_reach", Number),
                ("constants/coarse_coef", Number),
                ("constants/box_corner", Number),
                ("constants/cover_share", Number),
                ("constants/split_ahead", Number),
                ("constants/split_tile", Number),
                ("constants/split_ratio", Number),
                ("constants/stale_height", Number),
                ("constants/fade_grain", Number),
                ("constants/fade_steps", Number),
                ("constants/push_step", Number),
                ("constants/recenter_units", Number),
                ("constants/recenter_heights", Number),
                ("camera", Any),
            ];
            if data.pointer("/rule/name").is_some() {
                fields.extend([
                    ("rule/name", Text),
                    ("motif/style", Text),
                    ("motif/half_width", Number),
                    ("motif/outline", Number),
                    ("faces/clip", Flag),
                    ("faces/shapes", List),
                    ("faces/shape_of", List),
                    ("faces/tile_sets", List),
                    ("faces/tiles_of", List),
                    ("faces/middle", List),
                    ("faces/radius", List),
                ]);
            } else {
                fields.extend([
                    ("rule/kinds", List),
                    ("rule/orient", List),
                    ("rule/middles", List),
                    ("rule/radii", List),
                    ("bars/outlined", List),
                    ("bars/cores", Any),
                    ("pieces", List),
                ]);
            }
            fields
        }
        "sphere" => vec![("rho", Number), ("world", Text), ("camera", List)],
        "fractal" => vec![
            ("endless/factor", Number),
            ("endless/step", Number),
            ("endless/axes", List),
            ("endless/fractal/cell", Number),
            ("endless/fractal/kept", List),
            ("endless/fractal/open", List),
            ("endless/fractal/palette", List),
            ("endless/fractal/window", Number),
            ("endless/fractal/finest", Number),
            ("endless/fractal/margin", Number),
            ("endless/fractal/closed", List),
            ("endless/fractal/middle", List),
            ("camera", List),
            ("shapes/closed/positions", List),
            ("shapes/closed/faces", List),
            ("shapes/closed/tints", List),
            ("shapes/middle/positions", List),
            ("shapes/middle/faces", List),
            ("shapes/middle/tints", List),
        ],
        "mandelbrot" => vec![("name", Text), ("camera", List), ("units", Number), ("center", List)],
        "earth" => vec![("name", Text), ("camera", List), ("tiles", Text)],
        "scene" => vec![
            ("name", Text),
            ("colors/outline", List),
            ("colors/background", List),
            ("camera", List),
            ("objects", Table),
            ("order", List),
            ("triangles", Text),
            ("glb", Text),
        ],
        _ => panic!("no map kind {kind}"),
    }
}

/// A map file's kind by its name's suffix, as godot/main.gd picks its node
fn kind_of(name: &str) -> &'static str {
    [".scene.json", ".earth.json", ".mandelbrot.json", ".sphere.json", ".fractal.json"]
        .iter()
        .find(|suffix| name.ends_with(*suffix))
        .map_or("surface", |suffix| suffix.split('.').nth(1).unwrap())
}

#[test]
fn every_map_kind_has_its_required_fields_and_flies() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/maps");
    let mut kinds = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if !name.ends_with(".json") {
            continue;
        }
        let data: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let kind = kind_of(&name);
        kinds.insert(kind);
        for (field, want) in required(kind, &data) {
            let value = data.pointer(&format!("/{field}"));
            assert!(value.is_some_and(|v| is(v, want)), "{name}: {field} missing or not {want:?}");
        }
        // Every map kind here comes with its flight; a scene's flight is a scene's, every other kind's whole world is
        // the one object there is (Live's surface)
        let scene = data.get("scene").filter(|s| s.is_object()).cloned();
        assert!(scene.is_some(), "{name}: no scene settings");
        let rig = data.get("rig").cloned().unwrap_or(Value::Null);
        let mut live = Live::new(scene, rig, configs(data.get("configs")), kind != "scene");
        assert!(live.flight.is_ok(), "{name}: {:?}", live.flight.as_ref().err());
        if let Some(config) = data.get("config").filter(|c| c.is_object()) {
            live.apply_config(config);
            assert!(live.flight.is_ok(), "{name} with its config: {:?}", live.flight.as_ref().err());
        }
        if let Some(default) = configs(data.get("configs")).default {
            live.apply_config(&default);
            assert!(live.flight.is_ok(), "{name} with the default config: {:?}", live.flight.as_ref().err());
        }
        // A surface map's flight never loops at the scene's limits nor holds them (its loops are the host's)
        if kind != "scene" {
            let features = &live.flight.as_ref().unwrap().features;
            assert!(!features.loop_on && !features.hold_limits, "{name}: the scene's loop on a map that loops itself");
        }
    }
    let all = ["earth", "fractal", "mandelbrot", "scene", "sphere", "surface"];
    assert!(all.iter().all(|k| kinds.contains(k)), "a map of every kind: {kinds:?}");
}
