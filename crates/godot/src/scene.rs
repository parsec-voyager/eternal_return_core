//! A Blender scene of objects flown in Godot: the node ErScene loads what the add-on's tools/export_scene.py wrote
//! (the meshes as glTF, each object's place and color, the triangles, the scene's flight) and flies the engine's drone
//! through it (drone::Drone: the core's physics and flight features) as ErSurfaceMap flies a map's, the same calls for
//! the fly script.
//!
//! The objects hang under one stage node, each placed about a base point in f64; the stage moves about the camera every
//! frame, and the base moves to the camera only when it's gone REBASE clip starts from it (the objects placed again
//! then), so a frame writes one transform however many objects there are, and a tiny object stays steady beside one
//! 10^15 times its size. The nearest geometry (auto scale's, tidal lock's and gravity's with their Mesh settings) is
//! the triangles' nearest point (closest::Triangles), and a step through a surface is the first triangle a ray along it
//! hits (stop at surface). Auto scale measures to the selected object: its origin, or with the scene's Mesh setting
//! its surface (here, the nearest geometry); orbit and zoom turn and scale about its origin; the click selects what the
//! view points at (the first triangle a ray from the camera hits). Each object takes its color (the palette's for its size's power of two) with
//! dark outlines. The drone stops SURFACE_FLOOR of an object's size off its surface: a mesh's corners are float32 in
//! its own units, so a face of an object 10^15 across can't be drawn a hair from the camera (nearer, the screen went
//! black).

use crate::drone::GodotDrone;
use crate::drone::{Drone, godot_axes, map_axes, overrides};
use crate::map::{Configs, Live, Sky, color, configs, field, floats, sky};
use eternal_return_core::Quat;
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::closest::Triangles;
use godot::classes::file_access::ModeFlags;
use godot::classes::{
    ArrayMesh, DirAccess, FileAccess, GltfDocument, GltfState, INode3D, ImporterMesh, MeshInstance3D, Node, Node3D,
    PackedScene, ResourceLoader, ResourceSaver, Shader, ShaderMaterial,
};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Instant;

/// Select Nearest: how often the nearest object is looked for (s), and how much nearer than the selected one another has
/// to be to take over (a share of its distance), as the add-on's (flight.py's NEAREST_EVERY, NEAREST_MARGIN)
const NEAREST_EVERY: f64 = 0.1;
const NEAREST_MARGIN: f64 = 0.1;

/// How near the drone comes to a surface, in its object's sizes: float32 corners are about 6e-8 of the object's size
/// apart at worst, so a face this near is still drawn where it is
const SURFACE_FLOOR: f64 = 1e-5;

/// The objects are placed again about the camera when it's this many clip starts from where they were placed about:
/// the stage's offset (float32, good to 6e-8 of itself) is then never more than a ten-thousandth of a clip start off
const REBASE: f64 = 1e3;

/// The objects' material: the object's color (Blender's Solid mode's, as the export has it), a little metallic and
/// glossy, a little of its own light, both sides (flown inside an object, its inside shows, shaded: Blender's Solid mode,
/// no backface culling); the headset's fog in it (the Godot project's fog.gdshaderinc). The render modes as a
/// StandardMaterial3D's (Godot's defaults for a shader differ: up to 14 levels darker or lighter on some faces)
/// OBJECT lit by a MatCap instead (look.gdshaderinc's er_look_with(): unshaded, the color times the MatCap's diffuse
/// layer plus its specular one, the sun's term where the scene has a sun), its normal toward the camera (a flat
/// face's already is)
fn looked_object() -> String {
    OBJECT
        .replacen("render_mode ", "render_mode unshaded, ", 1)
        .replacen(
            "#include \"res://fog.gdshaderinc\"",
            "#include \"res://fog.gdshaderinc\"\n#include \"res://look.gdshaderinc\"\nuniform sampler2D matcap_diffuse : filter_linear, repeat_disable;\nuniform sampler2D matcap_shine : filter_linear, repeat_disable;\nuniform float matcap_specular = 0.0;",
            1,
        )
        .replacen(
            "    ALBEDO = object_color.rgb * fog.tint;",
            "    ALBEDO = er_look_with(object_color.rgb, (flat_faces || FRONT_FACING) ? NORMAL : -NORMAL, VERTEX, INV_VIEW_MATRIX, matcap_diffuse, matcap_shine, matcap_specular) * fog.tint;",
            1,
        )
}

const OBJECT: &str = "shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_disabled, diffuse_burley, specular_schlick_ggx;
#include \"res://fog.gdshaderinc\"
uniform vec4 object_color : source_color;
uniform float glow = 0.18;
// A flat-shaded object: each face's own normal (from how the position changes across the pixel), toward the camera:
// its coarser levels of detail share the full mesh's vertices, whose normals are other faces'
uniform bool flat_faces = false;
void fragment() {
    if (flat_faces) {
        vec3 face = normalize(cross(dFdx(VERTEX), dFdy(VERTEX)));
        NORMAL = dot(face, VERTEX) > 0.0 ? -face : face;
    }
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = object_color.rgb * fog.tint;
    METALLIC = 0.25;
    ROUGHNESS = 0.45;
    EMISSION = object_color.rgb * glow * fog.tint;
    FOG = fog.fog;
}
";

/// The outlines: each object's back faces drawn again a few pixels wider, unlit, a hair behind the object's own faces;
/// the headset's fog in them
const OUTLINE: &str = "shader_type spatial;
render_mode unshaded, cull_front;
#include \"res://fog.gdshaderinc\"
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
    // A hair behind the object's own faces (Godot's depth is reversed: smaller is farther), which are drawn from both
    // sides: inside an object, its inner faces show, as in Blender's Solid mode, not this shell's black back faces
    clip.z *= 0.999;
    POSITION = clip;
}
void fragment() {
    ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
    ALBEDO = color.rgb * fog.tint;
    FOG = fog.fog;
}
";

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErScene {
    /// The exported scene (its .scene.json)
    #[export]
    map_path: GString,
    name: String,
    /// The stage the objects hang under, each object's node and its place (Blender's world units and axes, f64), and
    /// the point they're placed about
    stage: Option<Gd<Node3D>>,
    objects: Vec<(Gd<Node3D>, V3)>,
    origin: Option<V3>,
    triangles: Option<Triangles>,
    /// Each triangle's object (its place in `sizes`), and each object's size, origin (world units) and name
    owners: Vec<usize>,
    sizes: Vec<f64>,
    origins: Vec<V3>,
    rotations: Vec<Quat>,
    names: Vec<String>,
    /// The selected object, and which selection it is (another starts auto scale over)
    selected: Option<usize>,
    selection: u64,
    /// Select Nearest: the time until it looks for the nearest object again (s)
    nearest_wait: f64,
    /// Each object's triangles (where they start in the file, how many), scaling config and the object a click on it
    /// selects instead (its scaling target); the selected object's own triangles (its surface: the Mesh settings, stop
    /// at surface); the scene's default config and configs' frame; a selection the scene pins
    ranges: Vec<(usize, usize)>,
    configs: Vec<Option<Value>>,
    targets: Vec<Option<usize>>,
    own: Option<Triangles>,
    config_frame: Configs,
    pinned: Option<usize>,
    /// The flight's settings as they are now and the flight from them
    live: Live,
    /// The host's clip start (drone meters; None: the scene's: set_clip_start())
    host_clip_start: Option<f64>,
    drone: Drone,
    /// Whether the scene follows a pilot's flight (follow(): the spectator view): nothing flies the drone here
    following: bool,
    /// The nearest geometry to the camera shown: its point, how far, and its object's size
    nearest: Option<(V3, f64, f64)>,
    background: Color,
    /// The scene's sky and fog (None: the background color)
    sky: Option<Sky>,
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
            stage: None,
            objects: Vec::new(),
            origin: None,
            triangles: None,
            owners: Vec::new(),
            sizes: Vec::new(),
            origins: Vec::new(),
            rotations: Vec::new(),
            names: Vec::new(),
            selected: None,
            selection: 0,
            nearest_wait: 0.0,
            ranges: Vec::new(),
            configs: Vec::new(),
            targets: Vec::new(),
            own: None,
            config_frame: configs(None),
            pinned: None,
            live: Live::none(),
            host_clip_start: None,
            drone: Drone::default(),
            following: false,
            nearest: None,
            background: Color::from_rgba(0.0, 0.0, 0.0, 1.0),
            sky: None,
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
        let shown = self.drone.shown();
        self.nearest = self.nearest_at(shown.position);
        let reach = REBASE * self.drone.features.clip_start;
        let far = |a: V3, b: V3| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        // Placed again when far, or when the distance isn't a number at all
        if self.origin.is_none_or(|o| far(o, shown.position) > reach || far(o, shown.position).is_nan()) {
            let origin = shown.position;
            for (node, at) in self.objects.iter_mut() {
                node.set_position(godot_axes([at[0] - origin[0], at[1] - origin[1], at[2] - origin[2]]));
            }
            self.origin = Some(origin);
        }
        if let (Some(stage), Some(o)) = (self.stage.as_mut(), self.origin) {
            stage.set_position(godot_axes([
                o[0] - shown.position[0],
                o[1] - shown.position[1],
                o[2] - shown.position[2],
            ]));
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

/// The angle (degrees) under which a mesh's corners at one place count as one for its levels of detail (Godot's
/// importer's own)
const LOD_MERGE_ANGLE: f32 = 60.0;

/// A mesh's levels of detail, as Godot's importer makes them (the glTF read at run time has none): coarser index lists
/// over the same vertices, the one drawn chosen by how many pixels its error would be on the screen, so the same at
/// every scale; a far object a few triangles. Its flat faces stay flat only by the shader's own normals (flat_faces).
fn add_lods(instance: &mut Gd<MeshInstance3D>) {
    let Some(mesh) = instance.get_mesh().and_then(|m| m.try_cast::<ArrayMesh>().ok()) else { return };
    let mut importer = ImporterMesh::new_gd();
    for s in 0..mesh.get_surface_count() {
        let arrays = mesh.surface_get_arrays(s);
        importer
            .add_surface_ex(mesh.surface_get_primitive_type(s), &arrays)
            .material(mesh.surface_get_material(s).as_ref())
            .name(&mesh.surface_get_name(s))
            .flags(mesh.surface_get_format(s).ord())
            .done();
    }
    importer.generate_lods(LOD_MERGE_ANGLE, 0.0, &VarArray::new());
    if let Some(with) = importer.get_mesh() {
        instance.set_mesh(&with);
    }
}

/// Where the maps' meshes with their levels of detail are kept (making them took the headset 12.6 s for
/// vr_drone_simple's 4.3M triangles, each time it loaded)
const MESH_CACHE: &str = "user://map_meshes";

/// The map's meshes (a node each, by its object's name) with their levels of detail: from the cache, else read from
/// its glTF, the levels made (add_lods) and the whole cached (the one before of this map removed). The cached file is
/// named for the glTF's length and the scene file's text: a new export makes it again. Also whether it was cached.
fn meshes(name: &str, glb: &str, text: &str) -> Result<(Gd<Node>, bool), String> {
    // FNV-1a over the scene file's text: the same text, the same name on every device and run
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    // (opened for its length: FileAccess::get_size is -1 for a file packed in the headset's APK)
    let length = FileAccess::open(glb, ModeFlags::READ).map_or(0, |f| f.get_length());
    let file = format!("{name}.{length}.{hash:016x}.scn");
    let cache = format!("{MESH_CACHE}/{file}");
    if FileAccess::file_exists(&cache) {
        let scene = ResourceLoader::singleton().load(&cache).and_then(|r| r.try_cast::<PackedScene>().ok());
        if let Some(root) = scene.and_then(|s| s.instantiate()) {
            return Ok((root, true));
        }
        godot_warn!("ErScene: {cache} unreadable: the meshes made again");
    }
    let mut document = GltfDocument::new_gd();
    let state = GltfState::new_gd();
    let error = document.append_from_file(glb, &state);
    if error != godot::global::Error::OK {
        return Err(format!("{glb}: {error:?}"));
    }
    let root = document.generate_scene(&state).ok_or("the glTF made no scene")?;
    let mut stack: Vec<Gd<Node>> = vec![root.clone()];
    while let Some(node) = stack.pop() {
        stack.extend(node.get_children().iter_shared());
        if let Ok(mut mesh) = node.try_cast::<MeshInstance3D>() {
            add_lods(&mut mesh);
        }
    }
    let mut packed = PackedScene::new_gd();
    let saved = if packed.pack(&root) == godot::global::Error::OK {
        DirAccess::make_dir_recursive_absolute(MESH_CACHE);
        for old in DirAccess::get_files_at(MESH_CACHE).as_slice() {
            if old.to_string().starts_with(&format!("{name}.")) {
                DirAccess::remove_absolute(&format!("{MESH_CACHE}/{old}"));
            }
        }
        ResourceSaver::singleton().save_ex(&packed).path(&cache).done()
    } else {
        godot::global::Error::FAILED
    };
    if saved != godot::global::Error::OK {
        godot_warn!("ErScene: the meshes not cached ({cache}: {saved:?})");
    }
    Ok((root, false))
}

/// What the drone flies through, for the core's features: the triangles (each one's object; the selected object's
/// own), the objects' sizes, origins and rotations, and the selected object
struct Around<'a> {
    triangles: &'a Triangles,
    own: Option<&'a Triangles>,
    owners: &'a [usize],
    sizes: &'a [f64],
    origins: &'a [V3],
    rotations: &'a [Quat],
    selected: Option<usize>,
    selection: u64,
}

impl Surroundings for Around<'_> {
    /// The selected object from p: its origin and rotation, and the nearest point of its own surface (the add-on's
    /// mesh mode measures to the selected object's mesh); None with nothing selected
    fn measure(&mut self, p: V3) -> Option<Target> {
        let o = self.selected?;
        Some(Target {
            origin: self.origins[o],
            nearest: self.own.and_then(|t| t.nearest(p)).map(|(point, _)| point),
            surface_only: false,
            rotation: self.rotations[o],
            selection: self.selection,
        })
    }

    /// The first face of the selected object the move from a to b passes through (the add-on ray casts its mesh): the
    /// signed distances of a and b from its plane, if they lie on its two sides
    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        let own = self.own?;
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let (along, t) = own.ray(a, d)?;
        if along > 1.0 {
            return None;
        }
        let [p, q, r] = own.triangle(t);
        let (u, v) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length == 0.0 {
            return None;
        }
        let side = |x: V3| ((x[0] - p[0]) * n[0] + (x[1] - p[1]) * n[1] + (x[2] - p[2]) * n[2]) / length;
        let (s, e) = (side(a), side(b));
        ((s > 0.0 && e <= 0.0) || (s < 0.0 && e >= 0.0)).then_some((s, e))
    }

    /// SURFACE_FLOOR of the nearest object's size off its surface, selected or not: float32 corners can't draw a face
    /// nearer
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        let (point, _, t) = self.triangles.nearest_triangle(p)?;
        let size = self.owners.get(t).and_then(|&o| self.sizes.get(o)).copied().unwrap_or(0.0);
        Some((point, size * SURFACE_FLOOR))
    }
}

impl ErScene {
    fn load(&mut self) -> Result<(), String> {
        // Read through Godot's files (crate::read_file(): inside the APK on the Quest), its other files beside it
        let path = self.map_path.to_string();
        let folder = match path.rfind('/') {
            Some(i) => path[..=i].to_string(),
            None => String::new(),
        };
        let text = String::from_utf8(crate::read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        self.name = field(&data, "name")?.as_str().unwrap_or("scene").to_string();
        let colors = field(&data, "colors")?;
        let (outline, background) = (color(field(colors, "outline")?)?, color(field(colors, "background")?)?);
        self.background = Color::from_rgba(background[0], background[1], background[2], background[3]);
        let camera: V3 = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        self.live = Live::new(
            data.get("scene").filter(|s| s.is_object()).cloned(),
            data.get("rig").cloned().unwrap_or(Value::Null),
            configs(data.get("configs")),
            false,
        );
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErScene: no drone to fly ({problem}): free flight only");
        }
        let scale = self.live.flight.as_ref().map_or(1.0, |f| f.drone_scale);
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, scale);
        self.drone.set_host_clip_start(self.host_clip_start);
        // The objects: their places and colors by their Godot names
        let mut wanted: BTreeMap<String, (V3, [f32; 4], bool)> = BTreeMap::new();
        let objects = field(&data, "objects")?.as_object().ok_or("objects: not a table")?;
        for (name, entry) in objects {
            let at: V3 =
                floats(entry, "location")?.try_into().map_err(|_| format!("{name}: a location not three numbers"))?;
            let flat = entry.get("flat").and_then(|f| f.as_bool()).unwrap_or(false);
            wanted.insert(node_name(name), (at, color(field(entry, "color")?)?, flat));
        }
        // Each triangle's object, the objects' triangles in turn as the file has them
        let mut target_names = Vec::new();
        for (k, name) in field(&data, "order")?.as_array().ok_or("order: not a list")?.iter().enumerate() {
            let entry = name.as_str().and_then(|n| objects.get(n)).ok_or("order: an object the scene hasn't")?;
            let count =
                entry.get("triangles").and_then(|c| c.as_u64()).ok_or("an object's count of triangles")? as usize;
            self.sizes.push(entry.get("size").and_then(|s| s.as_f64()).unwrap_or(0.0));
            self.origins.push(floats(entry, "location")?.try_into().map_err(|_| "an object's location")?);
            let rotation: Vec<f64> =
                entry.get("rotation").map(|_| floats(entry, "rotation")).transpose()?.unwrap_or_default();
            self.rotations.push(rotation.try_into().unwrap_or([1.0, 0.0, 0.0, 0.0]));
            self.names.push(name.as_str().unwrap_or("").to_string());
            self.ranges.push((self.owners.len(), count));
            self.owners.extend(std::iter::repeat_n(k, count));
            self.configs.push(entry.get("config").filter(|c| c.is_object()).cloned());
            target_names.push(entry.get("target").and_then(|t| t.as_str()).map(String::from));
        }
        let names = self.names.clone();
        let index = |name: &str| names.iter().position(|n| n == name);
        self.targets = target_names.iter().map(|t| t.as_deref().and_then(index)).collect();
        self.config_frame = configs(data.get("configs"));
        self.sky = data.get("sky").filter(|s| !s.is_null()).and_then(sky);
        self.pinned = self.live.flight.as_ref().ok().and_then(|f| f.pinned.as_deref()).and_then(index);
        // Selected at the start: the one the scene pins, else the export's choice (its config is in the flight already)
        self.selected = self.pinned.or(data.get("selected").and_then(|n| n.as_str()).and_then(index));
        // The triangles, every three corners nine f64s
        let bytes = crate::read_file(&format!("{folder}{}", field(&data, "triangles")?.as_str().ok_or("the triangles' file")?))
            .map_err(|e| format!("the triangles: {e}"))?;
        let values: Vec<f64> = bytes.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b)).collect();
        let triangles: Vec<[V3; 3]> = values
            .as_chunks::<9>()
            .0
            .iter()
            .map(|t| [[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]])
            .collect();
        if triangles.len() != self.owners.len() {
            return Err(format!("{} triangles for objects of {}", triangles.len(), self.owners.len()));
        }
        self.triangles = Some(Triangles::new(triangles));
        self.own = self.own_triangles();
        // The meshes, under the stage
        let glb = format!("{folder}{}", field(&data, "glb")?.as_str().ok_or("the glTF's file")?);
        let lods_started = std::time::Instant::now();
        let (root, cached) = meshes(&self.name, &glb, &text)?;
        let mut stage = Node3D::new_alloc();
        stage.add_child(&root);
        self.base_mut().add_child(&stage);
        self.stage = Some(stage);
        let mut outline_material = ShaderMaterial::new_gd();
        let mut shader = Shader::new_gd();
        shader.set_code(OUTLINE);
        outline_material.set_shader(&shader);
        outline_material.set_shader_parameter(
            "color",
            &Color::from_rgba(outline[0], outline[1], outline[2], outline[3]).to_variant(),
        );
        // The objects' look: the scene's own, as its file's view shows it in Blender (the map's "look": the MatCap of
        // its Solid view, with its specular layer if the view has Specular Highlights; or the Rendered look's of a
        // scene with the fog); a map file that doesn't say is lit as before, as its glTF's materials
        let look = data.get("look").filter(|l| !l.is_null()).and_then(|l| {
            let name = l.get("matcap")?.as_str()?;
            let texture = |path: String| {
                ResourceLoader::singleton().load(&path).and_then(|r| r.try_cast::<godot::classes::Texture2D>().ok())
            };
            let diffuse = texture(format!("res://look/{name}.exr"))?;
            let shine = l.get("specular").and_then(|v| v.as_bool()).unwrap_or(false);
            let shine = if shine { texture(format!("res://look/{name}_specular.exr")) } else { None };
            Some((diffuse, shine))
        });
        if data.get("look").is_some_and(|l| !l.is_null()) && look.is_none() {
            godot_warn!("ErScene {}: its look's MatCap isn't among the project's (res://look): lit as a glTF's materials", self.name);
        }
        let mut object_shader = Shader::new_gd();
        object_shader.set_code(&crate::material_code(&if look.is_some() { looked_object() } else { OBJECT.to_string() }));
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
            let (placed, entry) = match (
                wanted.get(&own),
                parent.as_ref().and_then(|p| wanted.get(&p.get_name().to_string()).map(|e| (p.clone(), e))),
            ) {
                (Some(entry), _) => (mesh.clone().upcast::<Node3D>(), *entry),
                (None, Some((p, entry))) => (p, *entry),
                _ => continue,
            };
            let (at, c, flat) = entry;
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(&object_shader);
            material.set_shader_parameter("object_color", &Color::from_rgba(c[0], c[1], c[2], c[3]).to_variant());
            material.set_shader_parameter("flat_faces", &flat.to_variant());
            if let Some((diffuse, shine)) = &look {
                material.set_shader_parameter("matcap_diffuse", &diffuse.to_variant());
                material.set_shader_parameter("matcap_shine", &shine.as_ref().unwrap_or(diffuse).to_variant());
                material.set_shader_parameter("matcap_specular", &(if shine.is_some() { 1.0f32 } else { 0.0 }).to_variant());
            }
            material.set_next_pass(&outline_material);
            mesh.set_material_override(&material);
            self.objects.push((placed, at));
            found += 1;
        }
        godot_print!(
            "ErScene: {} ({found} objects of {}, {} triangles; the meshes {} in {:.1} s)",
            self.name,
            wanted.len(),
            self.triangles.as_ref().map_or(0, |t| t.len()),
            if cached { "from the cache" } else { "read, levels of detail made and cached" },
            lods_started.elapsed().as_secs_f64()
        );
        Ok(())
    }

    fn height_now(&self) -> f64 {
        self.nearest.map_or(1.0, |(_, d, _)| d.max(1e-300))
    }

    /// The geometry nearest p: its point, how far, and its object's size
    fn nearest_at(&self, p: V3) -> Option<(V3, f64, f64)> {
        let (point, d, t) = self.triangles.as_ref()?.nearest_triangle(p)?;
        Some((point, d, self.owners.get(t).and_then(|&o| self.sizes.get(o)).copied().unwrap_or(0.0)))
    }

    /// A frame of dt: the drone flown by the raw axes and the keyboard's overrides (Drone::frame())
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        if self.following {
            return;
        }
        self.select_nearest(dt);
        let (Ok(flight), Some(triangles)) = (self.live.flight.as_ref(), self.triangles.as_ref()) else { return };
        let mut around = Around {
            triangles,
            own: self.own.as_ref(),
            owners: &self.owners,
            sizes: &self.sizes,
            origins: &self.origins,
            rotations: &self.rotations,
            selected: self.selected,
            selection: self.selection,
        };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }

    /// The selected object's own triangles, searched for its surface (None: nothing selected)
    fn own_triangles(&self) -> Option<Triangles> {
        let (all, (start, count)) = (self.triangles.as_ref()?, *self.ranges.get(self.selected?)?);
        Some(Triangles::new((start..start + count).map(|t| all.triangle(t)).collect()))
    }

    /// Another selection (None: nothing): auto scale starts over, its own triangles found
    fn select(&mut self, selected: Option<usize>) {
        if selected != self.selected {
            self.selected = selected;
            self.selection += 1;
            self.own = self.own_triangles();
        }
    }

    /// Select Nearest (the add-on's select_nearest()): every NEAREST_EVERY s, the object whose surface is nearest the
    /// camera selected as a click on it selects it (its scaling target in its place, its scaling config applied), once
    /// it's NEAREST_MARGIN nearer than the selected object's surface; a selection the scene pins stays
    fn select_nearest(&mut self, dt: f64) {
        if !self.live.flight.as_ref().is_ok_and(|f| f.select_nearest) || self.pinned.is_some() {
            self.nearest_wait = 0.0;
            return;
        }
        self.nearest_wait -= dt;
        if self.nearest_wait > 0.0 {
            return;
        }
        self.nearest_wait = NEAREST_EVERY;
        let c = self.drone.shown().position;
        let Some((_, distance, t)) = self.triangles.as_ref().and_then(|tr| tr.nearest_triangle(c)) else { return };
        let Some(&owner) = self.owners.get(t) else { return };
        let best = self.targets[owner].unwrap_or(owner);
        if Some(best) == self.selected {
            return;
        }
        if let Some((_, held)) = self.own.as_ref().and_then(|own| own.nearest(c))
            && !(distance < (1.0 - NEAREST_MARGIN) * held)
        {
            return;
        }
        self.select(Some(best));
        self.apply_config(self.configs[best].clone());
    }

    /// A scaling config applied to the flight's settings, as the add-on applies one on a click
    fn apply_config(&mut self, config: Option<Value>) {
        if let Some(config) = config {
            self.live.apply_config(&config);
        }
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let state = crate::drone::read_state(text, "scene", &self.name)?;
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        self.following = true;
        let selected = match state.get("selected").and_then(|s| s.as_str()) {
            Some(name) => Some(self.names.iter().position(|n| n == name).ok_or_else(|| format!("no object {name}"))?),
            None => None,
        };
        if selected != self.selected {
            self.select(selected);
            if let Some(o) = selected {
                self.apply_config(self.configs[o].clone());
            }
        }
        Ok(())
    }
}

#[godot_api]
impl ErScene {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (a control's name to its
    /// effect, -1 to 1: ErSurfaceMap.fly_controls())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
    }

    /// Free flight: the camera moved by delta (Godot's axes, world units), then a frame of dt with the controls at rest
    /// (auto scale and stop at surface still at work)
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if self.following {
            return;
        }
        self.drone.moved(map_axes(delta));
        self.fly_frame(&[], &BTreeMap::new(), dt);
    }

    /// The flight as drawn now, for a follower (the spectator view): one line of JSON (drone::flight_state()). A
    /// scene's world never changes (null): its loops are jumps of the drone's pose (the core's, by its scale's limits),
    /// in the pose already, and the stage is placed about wherever the camera is. Besides the pose, what the frame
    /// draws differently by is the selected object: its scaling config (the HUD's horizon and what it's level with)
    #[func]
    fn flight_state(&self) -> GString {
        let selected = self.selected.map(|o| self.names[o].as_str());
        GString::from(crate::drone::flight_state("scene", &self.name, &self.drone, Value::Null, selected).as_str())
    }

    /// The scene made to follow a pilot's flight state (flight_state()'s, each frame): "" if it's taken, else what's
    /// wrong with it. The drone held at the pilot's pose (drone::Drone::follow()), the pilot's object selected as a
    /// click selects it (its scaling config applied; nothing selected, none); from then on nothing flies the drone
    /// here. Auto scale isn't needed: the pose has the pilot's.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// The click pressed (the add-on's click()): the object the view points at selected (the first triangle a ray from
    /// the camera along the view hits; an object's scaling target in its place), its scaling config applied; nothing
    /// hit, nothing selected. A selection the scene pins stays, its config applied again. A follower's selection is its
    /// pilot's (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let (Some(triangles), Ok(flight)) = (self.triangles.as_ref(), self.live.flight.as_ref()) else { return };
        if self.following {
            return;
        }
        let hit = triangles.ray(self.drone.shown().position, self.drone.view(Some(flight)));
        let owner = hit.and_then(|(_, t)| self.owners.get(t).copied());
        let selected = self.pinned.or(owner.map(|o| self.targets[o].unwrap_or(o)));
        self.select(selected);
        if let Some(o) = selected {
            self.apply_config(self.configs[o].clone());
        }
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, nothing selected (unless the scene pins a
    /// selection) and the scene's default config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        if self.live.flight.as_ref().is_ok_and(|f| f.auto_deselect) && !self.following {
            self.select(self.pinned);
            self.apply_config(self.config_frame.default.clone());
        }
    }

    /// The selected object's name ("" for none)
    #[func]
    fn selected_name(&self) -> GString {
        GString::from(self.selected.map_or("", |o| self.names[o].as_str()))
    }

    /// The camera's horizontal field of view (degrees: the scene's lens), 0 if none
    #[func]
    fn fov(&self) -> f64 {
        self.live.flight.as_ref().ok().and_then(|f| f.fov).unwrap_or(0.0)
    }

    /// The click's controller axis, -1 for none
    #[func]
    fn click_axis(&self) -> i64 {
        self.live.flight.as_ref().ok().and_then(|f| f.click).unwrap_or(-1)
    }

    /// The click read from its axis's raw position (-1 to 1) as the scene converts it (inverted, a one-way control's
    /// stick mapped to 0..1, the deadzone cut out): pressed past half
    #[func]
    fn click_pressed(&self, raw: f64) -> bool {
        let Ok(f) = self.live.flight.as_ref() else { return false };
        eternal_return_core::features::control_position(raw, f.click_invert, true, f.click_centered, f.click_deadzone)
            > 0.5
    }

    /// How far the camera is from the nearest geometry (world units)
    #[func]
    fn height(&self) -> f64 {
        self.height_now()
    }

    /// The drone's size: map units a drone meter (its shown pose's scale), what a VR host's world scale follows so a
    /// real meter of head movement is a meter of the drone's
    #[func]
    fn drone_scale(&self) -> f64 {
        self.drone.shown().scale
    }


    /// The view's size: world units a meter of the viewer's (the drone's times its camera's own, the Camera

    /// control's): the host draws the map at one over it

    #[func]

    fn view_scale(&self) -> f64 {

        self.drone.view_scale()

    }

    #[func]
    fn clip_start(&self) -> f64 {
        self.drone.shown_clip().0
    }

    /// The host's clip start (drone meters, Godot's own: main.gd's Clip Start), in place of the scene's: its Clip Start
    /// (Bounded's lower bound) and the clip start now and whenever the drone starts over; the clip end as it is
    #[func]
    fn set_clip_start(&mut self, drone_meters: f64) {
        self.host_clip_start = (drone_meters > 0.0).then_some(drone_meters);
        self.drone.set_host_clip_start(self.host_clip_start);
    }

    #[func]
    fn clip_end(&self) -> f64 {
        self.drone.shown_clip().1
    }

    /// Away from the nearest geometry (Godot's axes); zero before the first frame
    #[func]
    fn up(&self) -> Vector3 {
        let Some((point, d, _)) = self.nearest else { return Vector3::ZERO };
        if d <= 0.0 || d.is_nan() {
            return Vector3::ZERO;
        }
        let c = self.drone.shown().position;
        godot_axes([(c[0] - point[0]) / d, (c[1] - point[1]) / d, (c[2] - point[2]) / d])
    }

    /// The controller axis a control is mapped to (a flight stick or a feature control), -1 for none
    #[func]
    fn stick_axis(&self, stick: GString) -> i64 {
        let Ok(f) = self.live.flight.as_ref() else { return -1 };
        let name = stick.to_string();
        crate::stick_index(&name)
            .and_then(|i| f.axes[i])
            .or_else(|| f.controls.iter().find(|(n, _)| *n == name).and_then(|(_, c)| c.axis))
            .unwrap_or(-1)
    }

    #[func]
    fn has_flight(&self) -> bool {
        self.live.flight.is_ok()
    }

    #[func]
    fn camera_basis(&self) -> Basis {
        self.drone.camera_basis(self.live.flight.as_ref().ok())
    }

    /// The scene's background color
    #[func]
    fn background(&self) -> Color {
        self.background
    }

    /// The flight's settings as they are now (JSON: the scene's settings groups, by the add-on's names; "" for none)
    #[func]
    fn settings_json(&self) -> GString {
        GString::from(
            if self.live.settings.is_null() { String::new() } else { self.live.settings.to_string() }.as_str(),
        )
    }

    /// The map's own settings, as exported (JSON, as settings_json()): what "reset to the map's defaults" goes back to
    #[func]
    fn defaults_json(&self) -> GString {
        GString::from(self.live.defaults().map(|d| d.to_string()).unwrap_or_default().as_str())
    }

    /// Settings the map was exported without, at defaults (JSON, group -> property -> value: the settings schema's);
    /// the map's own are kept (map::Live::fill())
    #[func]
    fn fill_settings(&mut self, defaults: GString) {
        if let Ok(defaults) = serde_json::from_str(&defaults.to_string()) {
            self.live.fill(&defaults);
        }
    }

    /// One setting changed (the settings panel's): group's property prop to value (JSON); "" if it's taken, else why not
    #[func]
    fn set_setting(&mut self, group: GString, prop: GString, value: GString) -> GString {
        let result = serde_json::from_str(&value.to_string())
            .map_err(|e| e.to_string())
            .and_then(|v| self.live.set(&group.to_string(), &prop.to_string(), v));
        GString::from(result.err().unwrap_or_default().as_str())
    }

    /// The HUD's settings (drone::hud_dictionary())
    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the selected object's origin, or its
    /// own surface with Horizon's Mesh, else the drone's gravity
    #[func]
    fn horizon_down(&self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The horizon's down from the camera moved by eyes (world units, Godot's axes: the headset's eyes off the drone's
    /// camera): toward the selected object's origin as the eyes see it (it turns as the head moves about it), or with
    /// Horizon's Mesh to its surface's nearest point to the eyes (the head moving over it moves that point, the horizon
    /// staying square to the surface)
    #[func]
    fn horizon_down_from(&self, eyes: Vector3) -> Vector3 {
        let Ok(flight) = self.live.flight.as_ref() else { return Vector3::ZERO };
        let e = crate::drone::map_axes(eyes);
        let c = self.drone.shown().position;
        let at = [c[0] + e[0], c[1] + e[1], c[2] + e[2]];
        let target =
            self.selected.map(|o| (self.origins[o], self.own.as_ref().and_then(|t| t.nearest(at)).map(|(p, _)| p)));
        self.drone.horizon_down(flight, &flight.features, target, e).map_or(Vector3::ZERO, godot_axes)
    }

    /// The drone's velocity (Godot's axes, drone meters a second): the HUD's velocity marker
    #[func]
    fn velocity(&self) -> Vector3 {
        godot_axes(self.drone.velocity())
    }

    /// The scene's sky and fog for main.gd (empty: the background color)
    #[func]
    fn sky(&self) -> VarDictionary {
        self.sky.as_ref().map(crate::sky_dictionary).unwrap_or_default()
    }

    /// How far the fog's distances reach now (world units): the scene's fog distance at the drone's scale; 0 without
    #[func]
    fn fog_distance(&self) -> f64 {
        self.sky.as_ref().and_then(|s| s.fog.as_ref()).map_or(0.0, |f| self.drone.fog_distance(f.distance))
    }

    /// The HUD's readouts (Altitude, Speed, Scale, Scale Speed: those the scene shows), a line each
    #[func]
    fn readouts(&self) -> GString {
        GString::from(self.live.flight.as_ref().map(|f| self.drone.readouts(f)).unwrap_or_default().as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let mesh = self.live.flight.as_ref().map_or(true, |f| f.features.auto_scale_mesh);
        let on = self.live.flight.as_ref().is_ok_and(|f| f.features.auto_scale);
        let about = match self.selected {
            Some(o) if !on => format!("auto scale off ({} selected)", self.names[o]),
            Some(o) if !mesh => format!("auto scale about {}'s origin", self.names[o]),
            Some(o) => format!("auto scale to the nearest surface ({} selected)", self.names[o]),
            None => "nothing selected".to_string(),
        };
        let f = &self.drone.features;
        GString::from(
            format!(
                "drone x{:.3e}, nearest geometry {:.3e} away, clip {:.2e}..{:.2e}, {about}, tick {:.2} ms",
                self.drone.pose.scale,
                self.height_now(),
                f.clip_start,
                f.clip_end,
                ms
            )
            .as_str(),
        )
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        GString::from(
            format!(
                "camera ({:.6}, {:.6}, {:.6}) x{:.4e} nearest {:.4e}",
                c[0],
                c[1],
                c[2],
                self.drone.pose.scale,
                self.height_now()
            )
            .as_str(),
        )
    }
}
