//! A Blender scene of objects flown in Godot: the node ErScene loads what the add-on's tools/export_scene.py wrote
//! (the meshes as glTF, each object's place and color, the triangles, the scene's flight) and flies the engine's drone
//! through it as ErSurfaceMap flies a map's (the same calls for the fly script). Every object is drawn about the camera,
//! its place worked out in f64 each frame (the camera at the origin: a tiny object steady beside one 10^15 times its
//! size), and the nearest geometry (auto scale's size, gravity's way down) is the triangles' nearest point
//! (closest::Triangles). Each object takes its color (the palette's for its size's power of two) with dark outlines.

use crate::drone::{Drone, godot_axes, map_axes};
use crate::map::{Flight, color, field, flight, floats};
use crate::{CLIP_RATIO, NEAR_SHARE};
use eternal_return_engine::chart::V3;
use eternal_return_engine::closest::Triangles;
use godot::classes::base_material_3d::Feature;
use godot::classes::{GltfDocument, GltfState, INode3D, MeshInstance3D, Node, Node3D, Shader, ShaderMaterial, StandardMaterial3D};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Instant;

/// The outlines: each object's back faces drawn again a few pixels wider, unlit
const OUTLINE: &str = "shader_type spatial;
render_mode unshaded, cull_front;
uniform vec4 color : source_color = vec4(0.0, 0.0, 0.0, 1.0);
uniform float width = 1.5;
void vertex() {
    vec4 clip = PROJECTION_MATRIX * MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
    vec3 normal = normalize((MODELVIEW_MATRIX * vec4(NORMAL, 0.0)).xyz);
    vec2 offset = (PROJECTION_MATRIX * vec4(normal, 0.0)).xy;
    float length_ = length(offset);
    if (length_ > 0.0) {
        clip.xy += offset / length_ * width * 2.0 / VIEWPORT_SIZE * clip.w;
    }
    POSITION = clip;
}
void fragment() {
    ALBEDO = color.rgb;
}
";

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErScene {
    /// The exported scene (its .scene.json)
    #[export]
    map_path: GString,
    name: String,
    /// Each object's node and its place (Blender's world units and axes, f64)
    objects: Vec<(Gd<Node3D>, V3)>,
    triangles: Option<Triangles>,
    flight: Result<Flight, String>,
    drone: Drone,
    camera: V3,
    nearest: Option<(V3, f64)>,
    background: Color,
    spent: f64,
    ticks: u64,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for ErScene {
    fn init(base: Base<Node3D>) -> Self {
        ErScene {
            map_path: GString::new(),
            name: String::new(),
            objects: Vec::new(),
            triangles: None,
            flight: Err("not loaded".into()),
            drone: Drone::default(),
            camera: [0.0; 3],
            nearest: None,
            background: Color::from_rgba(0.0, 0.0, 0.0, 1.0),
            spent: 0.0,
            ticks: 0,
            base,
        }
    }

    fn ready(&mut self) {
        if let Err(error) = self.load() {
            godot_error!("ErScene: {error}");
        }
    }

    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        self.nearest = self.triangles.as_ref().and_then(|t| t.nearest(self.camera));
        for (node, at) in self.objects.iter_mut() {
            node.set_position(godot_axes([at[0] - self.camera[0], at[1] - self.camera[1], at[2] - self.camera[2]]));
        }
        self.spent += began.elapsed().as_secs_f64();
        self.ticks += 1;
    }
}

/// A Godot node's name for an exported object's (Godot's importer turns the characters a node name can't have, as
/// Blender's ".001", into "_")
fn node_name(name: &str) -> String {
    name.chars().map(|c| if matches!(c, '.' | ':' | '@' | '/' | '"' | '%') { '_' } else { c }).collect()
}

impl ErScene {
    fn load(&mut self) -> Result<(), String> {
        let path = godot::classes::ProjectSettings::singleton().globalize_path(&self.map_path).to_string();
        let folder = std::path::Path::new(&path).parent().ok_or("a scene path without a folder")?.to_path_buf();
        let data: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?).map_err(|e| format!("{path}: {e}"))?;
        self.name = field(&data, "name")?.as_str().unwrap_or("scene").to_string();
        let colors = field(&data, "colors")?;
        let (outline, background) = (color(field(colors, "outline")?)?, color(field(colors, "background")?)?);
        self.background = Color::from_rgba(background[0], background[1], background[2], background[3]);
        self.camera = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        self.flight = match data.get("flight") {
            None | Some(Value::Null) => Err("none exported".to_string()),
            Some(f) => flight(f),
        };
        if let Err(problem) = &self.flight {
            godot_warn!("ErScene: no drone to fly ({problem}): free flight only");
        }
        self.drone = Drone::new(self.flight.as_ref().ok());
        // The objects: their places and colors by their Godot names
        let mut wanted: BTreeMap<String, (V3, [f32; 4])> = BTreeMap::new();
        for (name, entry) in field(&data, "objects")?.as_object().ok_or("objects: not a table")? {
            let at: V3 = floats(entry, "location")?.try_into().map_err(|_| format!("{name}: a location not three numbers"))?;
            wanted.insert(node_name(name), (at, color(field(entry, "color")?)?));
        }
        // The triangles, every three corners nine f64s
        let bytes = std::fs::read(folder.join(field(&data, "triangles")?.as_str().ok_or("the triangles' file")?)).map_err(|e| format!("the triangles: {e}"))?;
        let values: Vec<f64> = bytes.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().expect("8 bytes"))).collect();
        let triangles: Vec<[V3; 3]> = values.chunks_exact(9).map(|t| [[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]]).collect();
        self.triangles = Some(Triangles::new(triangles));
        // The meshes
        let glb = folder.join(field(&data, "glb")?.as_str().ok_or("the glTF's file")?);
        let mut document = GltfDocument::new_gd();
        let state = GltfState::new_gd();
        let error = document.append_from_file(glb.to_string_lossy().as_ref(), &state);
        if error != godot::global::Error::OK {
            return Err(format!("{}: {error:?}", glb.display()));
        }
        let root = document.generate_scene(&state).ok_or("the glTF made no scene")?;
        self.base_mut().add_child(&root);
        let mut outline_material = ShaderMaterial::new_gd();
        let mut shader = Shader::new_gd();
        shader.set_code(OUTLINE);
        outline_material.set_shader(&shader);
        outline_material.set_shader_parameter("color", &Color::from_rgba(outline[0], outline[1], outline[2], outline[3]).to_variant());
        let mut found = 0;
        let mut stack: Vec<Gd<Node>> = vec![root];
        while let Some(node) = stack.pop() {
            for child in node.get_children().iter_shared() {
                stack.push(child);
            }
            let Ok(mut mesh) = node.clone().try_cast::<MeshInstance3D>() else { continue };
            // The object's node: the mesh's own, or its parent's if that's the one named for it
            let own = mesh.get_name().to_string();
            let parent = mesh.get_parent().and_then(|p| p.try_cast::<Node3D>().ok());
            let (placed, entry) = match (wanted.get(&own), parent.as_ref().and_then(|p| wanted.get(&p.get_name().to_string()).map(|e| (p.clone(), e)))) {
                (Some(entry), _) => (mesh.clone().upcast::<Node3D>(), *entry),
                (None, Some((p, entry))) => (p, *entry),
                _ => continue,
            };
            let (at, c) = entry;
            let mut material = StandardMaterial3D::new_gd();
            material.set_albedo(Color::from_rgba(c[0], c[1], c[2], c[3]));
            material.set_metallic(0.25);
            material.set_roughness(0.45);
            material.set_feature(Feature::EMISSION, true);
            material.set_emission(Color::from_rgba(c[0], c[1], c[2], 1.0));
            material.set_emission_energy_multiplier(0.18);
            material.set_next_pass(&outline_material);
            mesh.set_material_override(&material);
            self.objects.push((placed, at));
            found += 1;
        }
        godot_print!("ErScene: {} ({found} objects of {}, {} triangles)", self.name, wanted.len(), self.triangles.as_ref().map_or(0, |t| t.len()));
        Ok(())
    }

    fn height_now(&self) -> f64 {
        self.nearest.map_or(1.0, |(_, d)| d.max(1e-300))
    }
}

#[godot_api]
impl ErScene {
    /// The camera moved by delta (Godot's axes, world units)
    #[func]
    fn fly(&mut self, delta: Vector3) {
        let d = map_axes(delta);
        self.camera = [self.camera[0] + d[0], self.camera[1] + d[1], self.camera[2] + d[2]];
    }

    /// The drone flown by its sticks for dt (ErSurfaceMap.fly_sticks()), the nearest geometry its surface
    #[func]
    fn fly_sticks(&mut self, throttle: f64, yaw: f64, pitch: f64, roll: f64, dt: f64) {
        let (Ok(flight), Some((point, _))) = (self.flight.as_ref(), self.nearest) else { return };
        let away = [self.camera[0] - point[0], self.camera[1] - point[1], self.camera[2] - point[2]];
        let height = self.height_now();
        let step = self.drone.fly(flight, [throttle, yaw, pitch, roll], dt, away, height);
        for k in 0..3 {
            self.camera[k] += step[k];
        }
    }

    /// How far the camera is from the nearest geometry (world units)
    #[func]
    fn height(&self) -> f64 {
        self.height_now()
    }

    #[func]
    fn clip_start(&self) -> f64 {
        self.height_now() * NEAR_SHARE
    }

    #[func]
    fn clip_end(&self) -> f64 {
        self.height_now() * NEAR_SHARE * CLIP_RATIO
    }

    /// Away from the nearest geometry (Godot's axes); zero before the first frame
    #[func]
    fn up(&self) -> Vector3 {
        let Some((point, d)) = self.nearest else { return Vector3::ZERO };
        if d <= 0.0 || d.is_nan() {
            return Vector3::ZERO;
        }
        godot_axes([(self.camera[0] - point[0]) / d, (self.camera[1] - point[1]) / d, (self.camera[2] - point[2]) / d])
    }

    #[func]
    fn stick_axis(&self, stick: GString) -> i64 {
        crate::stick_index(&stick.to_string()).and_then(|i| self.flight.as_ref().ok()?.axes[i]).unwrap_or(-1)
    }

    #[func]
    fn stick_inverted(&self, stick: GString) -> bool {
        crate::stick_index(&stick.to_string()).and_then(|i| Some(self.flight.as_ref().ok()?.invert[i])).unwrap_or(false)
    }

    #[func]
    fn has_flight(&self) -> bool {
        self.flight.is_ok()
    }

    #[func]
    fn camera_basis(&self) -> Basis {
        self.drone.camera_basis(self.flight.as_ref().ok())
    }

    /// The scene's background color
    #[func]
    fn background(&self) -> Color {
        self.background
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        GString::from(format!("nearest geometry {:.3e} away, {} objects, tick {:.2} ms", self.height_now(), self.objects.len(), ms).as_str())
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.camera;
        GString::from(format!("camera ({:.6}, {:.6}, {:.6}) nearest {:.4e}", c[0], c[1], c[2], self.height_now()).as_str())
    }
}
