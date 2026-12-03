//! A Mandelbrot floor flown in Godot: the node ErMandelbrot paints a flat floor with the Mandelbrot set, per pixel on
//! the GPU, and flies the engine's drone over it (drone::Drone: the core's physics and flight features), the same
//! calls for the fly script as the other maps' nodes. The add-on's mandelbrot.py in Rust (its exact numbers are the
//! engine's mandelbrot module).
//!
//! The floor is the plane z = 0 of the map's axes, the real axis along X and the imaginary along Y. A point p of it is
//!
//!     c = center + units * (p - anchor)
//!
//! kept exactly (the engine's Mapping): the center in fixed point big integers with as many bits as the zoom needs,
//! the anchor a float64 point near the drone, the units (complex units a meter) a mantissa and an exponent. The
//! drone's pose is float64 and auto scale keeps its size in step with its height, so a dive zooms in; the world itself
//! never loops, but whenever the drone's height leaves LOW..HIGH the world is scaled by a power of two about the point
//! below (the drone's pose and the mapping together: the add-on's loop), so the numbers stay near 1 however deep the
//! drone flies.
//!
//! Drawing: each pixel's c is a reference point's plus a small offset. The GPU iterates, in float32, only how far the
//! pixel's orbit is from the reference orbit (perturbation, with Zhuoran's rebasing), and the reference orbit is
//! iterated here exactly, in fixed point with enough bits for the zoom, ORBIT_STEPS a frame, and handed over as a
//! float texture a complex number a texel.
//!
//! Deep down, a pixel's offset from the reference is far smaller than float32's smallest number, about 1e-38: the GPU
//! gets the offsets in units of about the view's size instead (2^scale_exponent), and keeps each pixel's offset from
//! the reference orbit scaled, with an exponent of its own, until it's grown big enough to be a float32 by itself.
//!
//! Left out, all in the add-on: the skip-ahead tables (bilinear approximation), the lower resolution pass with its
//! automatic resolution, the search for a longer-lived reference near the drone (the reference here is the point
//! below the drone, iterated again as the drone leaves it or dives), the rainbow palette, the smooth filaments and
//! the color cycling.

use crate::drone::{DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use crate::map::{Configs, Live, configs, field, floats};
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::mandelbrot::{CENTER_MARGIN, Fixed, Mapping, Orbit, decimal, frexp, needed_bits};
use eternal_return_engine::numbers::ldexp;
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, Camera3D, INode3D, Image, ImageTexture, MeshInstance3D, Node3D, Os, Shader, ShaderMaterial};
use godot::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Instant;

/// Fixed point bits a reference orbit has beyond what the zoom needs (a pixel is about 1/1000 of the view under the
/// drone), which also covers its rounding errors growing along the orbit
const ORBIT_MARGIN: i64 = 64;
/// A reference whose orbit's bits fall within this many of what the zoom needs is replaced at once
const ORBIT_MIN_MARGIN: i64 = 16;
/// Reference orbit iterations a frame
const ORBIT_STEPS: usize = 2000;
/// The reference orbit is a texture this many texels wide, one complex number a texel
const ORBIT_WIDTH: usize = 1024;
/// The fog's per-channel extinction distances, in fog distances: Earth's air
const EXTINCTION: [f64; 3] = [0.349, 0.256, 0.179];
/// Fully fogged beyond this many fog distances (red is down to 1e-4 there), so those pixels skip the set
const FOG_CUTOFF: f64 = 9.0 * 0.349;
/// A reference further than REFERENCE_NEAR drone heights from the point below the drone gives way to one below it if
/// that one lives as long, one further than REFERENCE_REACH to any, and one further than REFERENCE_LIMIT is replaced
/// at once: a pixel's offset from it, in float32, would blur the view
const REFERENCE_NEAR: f64 = 4.0;
const REFERENCE_REACH: f64 = 30.0;
const REFERENCE_LIMIT: f64 = 200.0;
/// Another try for a reference below the drone only once it has zoomed this many times since the last
const RETRY_ZOOM: f64 = 2.0;
/// Offsets are scaled on the GPU while 2^scale_exponent is under 2^SCALED_BELOW (float32 holds down to about 2^-126)
const SCALED_BELOW: i64 = -96;
/// The set is about this wide, for the zoom shown and the iteration limit
const SET_WIDTH: f64 = 3.0;
const MAX_ITERATIONS: usize = 50000;
/// The drone's height is kept between LOW and HIGH map units by scaling the world LOOP times (a dive under LOW) or
/// 1 / LOOP times (a climb over HIGH) about the point below
const LOW: f64 = 1.0;
const HIGH: f64 = 4194304.0;
const LOOP: f64 = 1024.0;
/// How far the lens clip reaches over its clip start (its corners' distance, about): the drone is kept that far over
/// the floor, so the near plane never cuts it
const CLIP_CORNER: f64 = 2.3;
/// The earth palette, in sRGB (as a color picker shows them): ocean from deep to the surf at the coast, shoals (coast
/// finer than a pixel), beach, land
const EARTH_COLORS: [(&str, [u8; 3]); 7] = [
    ("DEEP_OCEAN", [6, 24, 64]),
    ("OCEAN", [16, 62, 132]),
    ("SHALLOW", [32, 156, 190]),
    ("SURF", [128, 214, 214]),
    ("SHOALS", [150, 212, 200]),
    ("BEACH", [222, 204, 160]),
    ("LAND", [58, 104, 44]),
];

/// The floor's material (the add-on's FRAGMENT_SOURCE): the mesh is in camera heights about the point below the
/// camera, so a vertex is its floor point's offset. The palette's colors (linear) and the fog's constants are put
/// before it (shader_code()). Offsets come in units of a power of two about the view's size under the drone
/// (2^scale_exponent), so the values handed over are ordinary numbers at any depth. A pixel's own offset is
/// 2^scale_exponent times them: deep down that's far below float32's smallest numbers, so the loop keeps it scaled,
/// with an exponent of its own, until it's grown into a float32 (the add-on's scaled offsets).
const SHADER: &str = "
const int ORBIT_WIDTH = 1024;
// Escaping beyond this radius (squared) rather than 2 makes the smooth iteration count smooth
const float BAILOUT = 1.0e6;
uniform sampler2D orbit : filter_nearest, repeat_disable;
uniform vec2 camera_from_reference;
uniform float units_per_height = 1.0;
uniform int scale_exponent = 0;
uniform float pixel_ref = 0.001;
uniform int max_iterations = 200;
uniform int min_iterations = 200;
uniform float iterations_per_decade = 250.0;
uniform int orbit_length = 1;
uniform float fog_heights = 1000.0;
uniform vec3 fog_color;
varying vec2 floor_offset;

vec2 cmul(vec2 a, vec2 b) {
    return vec2(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

vec2 orbit_at(int m) {
    return texelFetch(orbit, ivec2(m % ORBIT_WIDTH, m / ORBIT_WIDTH), 0).xy;
}

// An offset's size, measured without squaring it: the GPU flushes numbers under about 1e-38 to 0, so the squares of
// an offset under about 1e-19 vanish
float max_part(vec2 v) {
    return max(abs(v.x), abs(v.y));
}

// 2^e exactly, from its bits, for the exponents a float32 has
float power_of_two(int e) {
    return intBitsToFloat((clamp(e, -126, 127) + 127) << 23);
}

// v 2^e (ldexp), in two steps, so neither factor leaves float32's range while the result is in it. Results under
// float32's smallest numbers are 0, as the GPU would flush them.
vec2 shifted(vec2 v, int e) {
    if (e < -252) {
        return vec2(0.0);
    }
    int first = min(e, 252) / 2;
    return v * power_of_two(first) * power_of_two(min(e, 252) - first);
}

void vertex() {
    // (the map's X is Godot's, its Y Godot's -Z)
    floor_offset = vec2(VERTEX.x, -VERTEX.z);
}

void fragment() {
    // Where this pixel's floor point is, from the camera, in camera heights; only its distance decides the fog
    float far = sqrt(1.0 + dot(floor_offset, floor_offset));
    vec3 transmission = exp(-far / (fog_heights * EXTINCTION));

    // This pixel's c, from the reference point's, in units of 2^scale_exponent (about the view's size under the
    // drone), so it's an ordinary number at any depth
    vec2 dc = camera_from_reference + floor_offset * units_per_height;
    // A pixel covers this much of the complex plane, in the same units. Derivatives before any branching: they're
    // undefined where neighboring pixels take different branches.
    float pixel = length(fwidth(floor_offset)) * units_per_height;
    // The iterations this pixel needs: the limit under the drone, where a pixel covers the least of the set
    // (pixel_ref), less iterations_per_decade for every factor of 10 more it covers. Far away, a pixel covers a
    // stretch of the set whose finer detail it can't show anyway.
    int cap = clamp(max_iterations - int(iterations_per_decade * log(max(pixel / pixel_ref, 1.0)) / log(10.0)),
                    min(min_iterations, max_iterations), max_iterations);

    int n = 0;
    float r2 = 0.0;
    bool escaped = false;
    if (far < fog_heights * FOG_CUTOFF) {
        // The pixel's z minus the reference orbit's, d, in one of two forms. Deep down it starts far below float32's
        // smallest numbers, so it's kept scaled: d = ds 2^(scale_exponent + k), ds renormalized as it grows. Once d
        // fits a float32 by itself it's kept as d. (Squared, a scaled d's square is far smaller still and, under
        // float32's smallest, rightly nothing.)
        bool scaled = scale_exponent < SCALED_BELOW;
        vec2 ds = vec2(0.0);
        int k = 0;
        vec2 d = vec2(0.0);
        vec2 dc_plain = shifted(dc, scale_exponent);
        vec2 ref_z = vec2(0.0);    // the reference orbit's z at m
        vec2 z = vec2(0.0);
        int m = 0;
        while (n < cap) {
            if (scaled) {
                ds = 2.0 * cmul(ref_z, ds) + shifted(cmul(ds, ds), scale_exponent + k) + shifted(dc, -k);
                if (dot(ds, ds) > 1.8e19) {
                    ds = shifted(ds, -32);
                    k += 32;
                }
                // Big enough to be a float32 by itself
                if (scale_exponent + k >= SCALED_BELOW) {
                    d = shifted(ds, scale_exponent + k);
                    scaled = false;
                }
            } else {
                d = 2.0 * cmul(ref_z, d) + cmul(d, d) + dc_plain;
            }
            m += 1;
            n += 1;
            ref_z = orbit_at(m);
            vec2 d_now = scaled ? shifted(ds, scale_exponent + k) : d;
            z = ref_z + d_now;
            r2 = dot(z, z);
            if (r2 > BAILOUT) {
                escaped = true;
                break;
            }
            // Rebasing (Zhuoran): once the pixel's orbit is closer to 0 than to the reference's, follow it from the
            // start of the reference orbit instead, where its z is 0, so d stays small next to it. Also at the
            // reference orbit's end, if it escaped before this pixel. Compared by their bigger parts, which tiny
            // offsets keep (both squares would be 0, and the pixel never rebased).
            if (max_part(z) < max_part(d_now) || m >= orbit_length - 1) {
                d = z;
                scaled = false;
                m = 0;
                ref_z = vec2(0.0);
            }
        }
    }

    // The smooth iteration count, continuous from band to band. n counts the iteration that escaped, so it's
    // n - log2(log2 |z|).
    float nu = escaped ? float(n) - log2(0.5 * log(r2) / log(2.0)) : 0.0;
    // Near the set the iteration count climbs steeply: many iterations across a pixel means filaments finer than it
    float filaments = smoothstep(1.0, 6.0, fwidth(nu));
    // An inside pixel next to escaped ones is most likely a sample that happened to land on a long-lived point among
    // filaments finer than a pixel
    bool inside = !escaped;
    float inside_edge = min(1.0, fwidth(inside ? 1.0 : 0.0));

    // The set is land, the rest ocean: deep far from the coast, shallow near it. How far from the coast, in camera
    // heights: about 1 / (ln 2 times how fast the smooth iteration count climbs across the floor), the distance
    // estimate, so the shallows keep their size next to the drone at every depth.
    float coast = (pixel / units_per_height) / max(0.6931472 * fwidth(nu), 1.0e-30);
    float sea = clamp((log2(coast) + 9.0) / 9.0, 0.0, 1.0);
    vec3 shade = mix(SURF, SHALLOW, smoothstep(0.0, 0.25, sea));
    shade = mix(shade, OCEAN, smoothstep(0.2, 0.65, sea));
    shade = mix(shade, DEEP_OCEAN, smoothstep(0.55, 1.0, sea));
    // Coast finer than a pixel: the set's filaments, as thin as can be, in water as shallow as it gets, so shoals
    shade = mix(shade, SHOALS, filaments);
    if (inside) {
        shade = mix(LAND, BEACH, inside_edge);
    }
    ALBEDO = shade * transmission + fog_color * (1.0 - transmission);
}
";

/// An sRGB channel, 0 to 1, as linear light
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear light as an sRGB channel
fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// The floor's shader: Godot's modes (the colors as they are, both sides), the palette's colors as linear constants
/// and the fog's, then SHADER
fn shader_code() -> String {
    let mut code = String::from("shader_type spatial;\nrender_mode unshaded, cull_disabled;\n");
    for (name, rgb) in EARTH_COLORS {
        let [r, g, b] = rgb.map(|c| srgb_to_linear(c as f64 / 255.0));
        code += &format!("const vec3 {name} = vec3({r:.7}, {g:.7}, {b:.7});\n");
    }
    let [r, g, b] = EXTINCTION;
    code += &format!("const vec3 EXTINCTION = vec3({r:.7}, {g:.7}, {b:.7});\nconst float FOG_CUTOFF = {FOG_CUTOFF:.7};\n");
    code += &format!("const int SCALED_BELOW = {SCALED_BELOW};\n");
    code + SHADER
}

// ----- reference orbits -----

/// A finished reference orbit: its exact c, how long it is and whether it escaped, and its values' texture
struct Reference {
    c: Fixed,
    length: usize,
    escaped: bool,
    texture: Option<Gd<ImageTexture>>,
}

impl Reference {
    fn new(job: Orbit) -> Reference {
        let length = job.values.len();
        let rows = length.div_ceil(ORBIT_WIDTH);
        let mut values: Vec<f32> = job.values.iter().flat_map(|z| [z[0] as f32, z[1] as f32]).collect();
        values.resize(2 * rows * ORBIT_WIDTH, 0.0);
        let bytes: Vec<u8> = values.iter().flat_map(|x| x.to_le_bytes()).collect();
        let texture = Image::create_from_data(ORBIT_WIDTH as i32, rows as i32, false, Format::RGF, &PackedByteArray::from(bytes.as_slice()))
            .and_then(|image| ImageTexture::create_from_image(&image));
        Reference { c: job.c, length, escaped: job.escaped, texture }
    }
}

/// The floor around the camera, in camera heights (the add-on's ring_mesh()): a fan right below it, then rings sqrt(2)
/// apart out to 2^24 heights, past any clip end. Each triangle spans less than a factor of sqrt(2) in distance from
/// the camera, so float32 interpolates the floor point closely everywhere; one big quad, its corners kilometers away,
/// would blur the pattern under the drone.
fn ring_mesh() -> Gd<ArrayMesh> {
    const SEGMENTS: usize = 96;
    let mut vertices = vec![Vector3::ZERO];
    let radii: Vec<f64> = (-12..=48).map(|k| 2f64.powf(k as f64 / 2.0)).collect();
    for r in &radii {
        for i in 0..SEGMENTS {
            let angle = std::f64::consts::TAU * i as f64 / SEGMENTS as f64;
            vertices.push(godot_axes([r * angle.cos(), r * angle.sin(), 0.0]));
        }
    }
    let mut indices: Vec<i32> = Vec::new();
    for i in 0..SEGMENTS {
        indices.extend([0, 1 + i as i32, 1 + ((i + 1) % SEGMENTS) as i32]);
    }
    for k in 0..radii.len() - 1 {
        let (inner, outer) = ((1 + k * SEGMENTS) as i32, (1 + (k + 1) * SEGMENTS) as i32);
        for i in 0..SEGMENTS as i32 {
            let j = (i + 1) % SEGMENTS as i32;
            indices.extend([inner + i, outer + i, outer + j, inner + i, outer + j, inner + j]);
        }
    }
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &PackedVector3Array::from(vertices.as_slice()).to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &PackedInt32Array::from(indices.as_slice()).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct ErMandelbrot {
    /// The map's file (its .mandelbrot.json)
    #[export]
    map_path: GString,
    name: String,
    mapping: Option<Mapping>,
    /// The iteration limit under the drone at a zoom of 1, and how many more for every factor of 10 of zoom
    iterations: usize,
    iterations_per_decade: f64,
    max_iterations: usize,
    /// How far you see at scale 1 (drone meters), and the fog's color (linear)
    fog: f64,
    fog_color: [f64; 3],
    reference: Option<Reference>,
    /// The next reference's orbit, being iterated
    job: Option<Orbit>,
    /// The units a height the last reference below the drone was tried at and not taken
    tried: Option<f64>,
    /// A test's --over=<re>,<im>: the drone is held over that c (moved across the floor onto it every frame)
    over: Option<Fixed>,
    floor: Option<Gd<MeshInstance3D>>,
    material: Option<Gd<ShaderMaterial>>,
    config: Option<Value>,
    config_frame: Configs,
    live: Live,
    host_clip_start: Option<f64>,
    drone: Drone,
    zoom_log10: f64,
    loops: i64,
    orbits: u64,
    spent: f64,
    ticks: u64,
    base: Base<Node3D>,
}

/// What the drone flies over, for the core's features: the floor, the plane z = 0
struct Around {
    /// How near the floor the drone may come (world units)
    keep: f64,
}

impl Surroundings for Around {
    /// The floor from p: the point straight below, which everything measures to (zoom scales about it too)
    fn measure(&mut self, p: V3) -> Option<Target> {
        let below = [p[0], p[1], 0.0];
        Some(Target { origin: below, nearest: Some(below), surface_only: true, rotation: [1.0, 0.0, 0.0, 0.0], selection: 1 })
    }

    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        (a[2] > 0.0 && b[2] <= 0.0).then_some((a[2], b[2]))
    }

    /// The drone no lower than keep over the floor: kept off a point far under where it is, by that much more
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        let under = 2.0 * p[2].abs() + self.keep;
        Some(([p[0], p[1], -under], under + self.keep))
    }
}

#[godot_api]
impl INode3D for ErMandelbrot {
    fn init(base: Base<Node3D>) -> Self {
        ErMandelbrot {
            map_path: GString::new(),
            name: String::new(),
            mapping: None,
            iterations: 200,
            iterations_per_decade: 250.0,
            max_iterations: 200,
            fog: 23000.0,
            fog_color: [0.114, 0.352, 0.913],
            reference: None,
            job: None,
            tried: None,
            over: None,
            floor: None,
            material: None,
            config: None,
            config_frame: configs(None),
            live: Live::none(),
            host_clip_start: None,
            drone: Drone::default(),
            zoom_log10: 0.0,
            loops: 0,
            orbits: 0,
            spent: 0.0,
            ticks: 0,
            base,
        }
    }

    fn ready(&mut self) {
        if let Err(error) = self.load() {
            godot_error!("ErMandelbrot: {error}");
        }
    }

    fn process(&mut self, _delta: f64) {
        let began = Instant::now();
        self.hold_over();
        self.keep_in_range();
        self.update_reference();
        self.draw();
        self.spent += began.elapsed().as_secs_f64();
        self.ticks += 1;
    }
}

impl ErMandelbrot {
    fn load(&mut self) -> Result<(), String> {
        let path = self.map_path.to_string();
        let text = String::from_utf8(crate::read_file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        self.name = field(&data, "name")?.as_str().unwrap_or("mandelbrot").to_string();
        let camera: V3 = floats(&data, "camera")?.try_into().map_err(|_| "the camera: not three numbers")?;
        if !(camera[2] > 0.0) {
            return Err("the camera isn't over the floor".into());
        }
        let units = field(&data, "units")?.as_f64().filter(|u| *u > 0.0 && u.is_finite()).ok_or("the units a meter")?;
        // The center as decimal strings, exact to their last digit: bits for all of them, and for the zoom
        let center = field(&data, "center")?;
        let part = |i: usize| center.get(i).and_then(|x| x.as_str()).ok_or("the center: two decimal strings");
        let (re, im) = (part(0)?, part(1)?);
        let (mantissa, exponent) = frexp(units);
        let bits = (CENTER_MARGIN + ((-units.log2()).ceil() as i64).max(0)).max(4 * re.len().max(im.len()) as i64 + 64);
        self.mapping = Some(Mapping {
            center: Fixed { re: decimal(re, bits)?, im: decimal(im, bits)?, bits },
            anchor: [0.0, 0.0],
            mantissa,
            exponent,
        });
        let number = |name: &str, default: f64| data.get(name).and_then(|x| x.as_f64()).unwrap_or(default);
        self.iterations = (number("iterations", 200.0) as usize).clamp(1, MAX_ITERATIONS);
        self.iterations_per_decade = number("iterations_per_decade", 250.0).max(0.0);
        self.fog = number("fog_distance", 23000.0);
        if let Some(color) = data.get("fog_color").and_then(|c| Some([c.get(0)?.as_f64()?, c.get(1)?.as_f64()?, c.get(2)?.as_f64()?])) {
            self.fog_color = color;
        }
        // A test's --over=<re>,<im> (decimals): the drone held over that c however it flies, so a dive stays on it
        for argument in Os::singleton().get_cmdline_user_args().as_slice() {
            if let Some((re, im)) = argument.to_string().strip_prefix("--over=").and_then(|pair| pair.split_once(',').map(|(a, b)| (a.to_string(), b.to_string()))) {
                let bits = 4 * re.len().max(im.len()) as i64 + 512;
                self.over = Some(Fixed { re: decimal(&re, bits)?, im: decimal(&im, bits)?, bits });
            }
        }
        self.config = data.get("config").filter(|c| c.is_object()).cloned();
        self.config_frame = configs(data.get("configs"));
        let scene = data.get("scene").filter(|s| s.is_object()).cloned();
        self.live = Live::new(scene, data.get("rig").cloned().unwrap_or(Value::Null), configs(data.get("configs")), true);
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErMandelbrot: no drone to fly ({problem}): free flight only");
        }
        // The drone sized for its height: DRONE_HEIGHT of its meters over the floor (auto scale keeps it there)
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, camera[2] / DRONE_HEIGHT);
        self.drone.set_host_clip_start(self.host_clip_start);
        let mut shader = Shader::new_gd();
        shader.set_code(&shader_code());
        let mut material = ShaderMaterial::new_gd();
        material.set_shader(&shader);
        let c = self.fog_color;
        material.set_shader_parameter("fog_color", &Vector3::new(c[0] as f32, c[1] as f32, c[2] as f32).to_variant());
        let mut floor = MeshInstance3D::new_alloc();
        floor.set_mesh(&ring_mesh());
        floor.set_material_override(&material);
        floor.set_cast_shadows_setting(godot::classes::geometry_instance_3d::ShadowCastingSetting::OFF);
        floor.set_name("floor");
        self.base_mut().add_child(&floor);
        (self.floor, self.material) = (Some(floor), Some(material));
        godot_print!("ErMandelbrot: {} (center {re} {im}i, {units:e} a meter, drone {:.0} m over it)", self.name, camera[2]);
        Ok(())
    }

    /// A test's --over: the drone moved across the floor onto the c it's held over (the exact difference, a float in
    /// meters at any depth)
    fn hold_over(&mut self) {
        let (Some(over), Some(mapping)) = (self.over.as_ref(), self.mapping.as_ref()) else { return };
        let p = self.drone.pose.position;
        let off = over.minus_scaled(&mapping.c_at([p[0], p[1]]), mapping.exponent);
        let moved = [off[0] / mapping.mantissa, off[1] / mapping.mantissa, 0.0];
        if moved.iter().all(|x| x.is_finite()) && moved != [0.0; 3] {
            self.drone.moved(moved);
        }
    }

    /// The drone's height kept between LOW and HIGH: the world scaled by a power of two about the point below, which
    /// lands on the origin (the drone's pose and the mapping together, so the view's the same)
    fn keep_in_range(&mut self) {
        let Some(mapping) = self.mapping.as_mut() else { return };
        let p = self.drone.pose.position;
        let s = if p[2] > 0.0 && p[2] < LOW {
            LOOP
        } else if p[2] > HIGH {
            1.0 / LOOP
        } else {
            return;
        };
        self.drone.rescale(s, [-s * p[0], -s * p[1], 0.0]);
        mapping.scale(s, [p[0], p[1]], [0.0, 0.0]);
        self.loops += if s > 1.0 { 1 } else { -1 };
    }

    /// A reference kept near the point below the drone (the add-on's Floor.update() and update_reference(), without
    /// its search: the candidate is always the point below itself)
    fn update_reference(&mut self) {
        let Some(mapping) = self.mapping.as_ref() else { return };
        let p = self.drone.shown().position;
        if !(p[2] > 0.0) {
            return;
        }
        let log2_uph = mapping.log2_units() + p[2].log2();
        let units_per_height = 2f64.powf(log2_uph);
        self.zoom_log10 = (SET_WIDTH / 2.0).log10() - log2_uph * std::f64::consts::LOG10_2;
        self.max_iterations =
            ((self.iterations as f64 + self.iterations_per_decade * self.zoom_log10.max(0.0)) as usize).min(MAX_ITERATIONS);
        let below = mapping.c_at([p[0], p[1]]);
        let precision = needed_bits(log2_uph) + ORBIT_MARGIN;
        // An orbit good for a decade more of zoom, so a dive asks for another only every decade
        let limit = (self.max_iterations + self.iterations_per_decade as usize).min(MAX_ITERATIONS);
        let state = self.reference.as_ref().map(|reference| {
            let from = below.minus_scaled(&reference.c, 0);
            let reach = from[0].hypot(from[1]) / units_per_height;
            (reach, reference.c.bits - needed_bits(log2_uph), reference.escaped, reference.length)
        });
        let replace_now = match state {
            None => true,
            Some((reach, left, ..)) => reach > REFERENCE_LIMIT || left < ORBIT_MIN_MARGIN,
        };
        if replace_now {
            // Iterated all at once: there's nothing to draw by until it's there
            let mut job = Orbit::new(&below, precision, limit);
            job.step(MAX_ITERATIONS + 2);
            self.reference = Some(Reference::new(job));
            (self.job, self.tried) = (None, None);
            self.orbits += 1;
            return;
        }
        let Some((reach, left, escaped, length)) = state else { return };
        // Too far, too short for the iterations the zoom needs now, or running low on bits: replaced as soon as the
        // next one is ready
        let needed = reach > REFERENCE_REACH || left < ORBIT_MARGIN / 2 || (!escaped && length - 1 < self.max_iterations);
        if let Some(job) = self.job.as_mut() {
            if job.step(ORBIT_STEPS) {
                let candidate = Reference::new(self.job.take().expect("the job"));
                if needed || candidate.length >= length {
                    self.reference = Some(candidate);
                    self.tried = None;
                    self.orbits += 1;
                } else {
                    self.tried = Some(units_per_height);
                }
            }
            return;
        }
        // Off to the side of the drone, a reference gives way to the point below if that one lives as long: tried
        // again only once the zoom has changed (where it didn't live as long, it won't a little further on either)
        let retry = self.tried.is_none_or(|u| !(1.0 / RETRY_ZOOM < units_per_height / u && units_per_height / u < RETRY_ZOOM));
        if needed || (reach > REFERENCE_NEAR && retry) {
            self.job = Some(Orbit::new(&below, precision, limit));
        }
    }

    /// The floor placed under the camera shown and its shader's values for this frame
    fn draw(&mut self) {
        let (Some(mapping), Some(reference)) = (self.mapping.as_ref(), self.reference.as_ref()) else { return };
        let pose = self.drone.shown();
        let height = pose.position[2];
        // What a pixel right under the camera covers (the least any does): the camera height times a pixel's angle,
        // along both axes as fwidth() measures it
        let pixel_angle = self.pixel_angle().unwrap_or(0.001);
        let (Some(floor), Some(material)) = (self.floor.as_mut(), self.material.as_mut()) else { return };
        floor.set_visible(height > 0.0);
        if !(height > 0.0) {
            return;
        }
        // The mesh is in camera heights about the point below the camera, which stays at the origin
        floor.set_position(godot_axes([0.0, 0.0, -height]));
        floor.set_scale(Vector3::ONE * height as f32);
        // Offsets go to the GPU in units of 2^exponent, about the view's size under the drone
        let exponent = (mapping.log2_units() + height.log2()).floor() as i64;
        let units_scaled = ldexp(mapping.mantissa * height, mapping.exponent - exponent);
        let here = mapping.c_at([pose.position[0], pose.position[1]]);
        let from_reference = here.minus_scaled(&reference.c, exponent);
        let mut set = |name: &str, value: Variant| material.set_shader_parameter(name, &value);
        set("camera_from_reference", Vector2::new(from_reference[0] as f32, from_reference[1] as f32).to_variant());
        set("units_per_height", (units_scaled as f32).to_variant());
        set("scale_exponent", (exponent.clamp(-(1 << 30), 1 << 30) as i32).to_variant());
        set("pixel_ref", ((std::f64::consts::SQRT_2 * pixel_angle * units_scaled) as f32).to_variant());
        set("max_iterations", (self.max_iterations as i32).to_variant());
        set("min_iterations", (self.iterations as i32).to_variant());
        set("iterations_per_decade", (self.iterations_per_decade as f32).to_variant());
        set("orbit_length", (reference.length as i32).to_variant());
        set("fog_heights", ((self.fog * pose.scale / height) as f32).to_variant());
        if let Some(texture) = reference.texture.as_ref() {
            set("orbit", texture.to_variant());
        }
    }

    /// The angle a pixel of the view spans at its middle (radians), from the camera drawn from
    fn pixel_angle(&self) -> Option<f64> {
        let viewport = self.base().get_viewport()?;
        let camera: Gd<Camera3D> = viewport.get_camera_3d()?;
        let size = viewport.get_visible_rect().size;
        let half = (0.5 * camera.get_fov() as f64).to_radians().tan();
        // (fly.gd keeps the lens's width: the field of view is across)
        let across = camera.get_keep_aspect_mode() == godot::classes::camera_3d::KeepAspect::WIDTH;
        let pixels = if across { size.x } else { size.y } as f64;
        (pixels >= 1.0).then(|| 2.0 * half / pixels)
    }

    /// A frame of dt: the drone flown by the raw axes and the keyboard's overrides (Drone::frame()) over the floor
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        let Ok(flight) = self.live.flight.as_ref() else { return };
        let mut around = Around { keep: self.drone.features.clip_start * CLIP_CORNER };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }
}

#[godot_api]
impl ErMandelbrot {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (ErSurfaceMap.fly_controls())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
    }

    /// Free flight: the camera moved by delta (Godot's axes, meters), then a frame of dt with the controls at rest
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        self.drone.moved(map_axes(delta));
        self.fly_frame(&[], &BTreeMap::new(), dt);
    }

    /// The click pressed: the floor is all there is to select, its scaling config applied again
    #[func]
    fn select_center(&mut self) {
        if let Some(config) = self.config.clone() {
            self.live.apply_config(&config);
        }
    }

    /// The click let go: the floor stays selected
    #[func]
    fn click_released(&mut self) {}

    #[func]
    fn selected_name(&self) -> GString {
        GString::from(self.name.as_str())
    }

    /// The camera's horizontal field of view (degrees: the scene's lens), 0 if none
    #[func]
    fn fov(&self) -> f64 {
        self.live.flight.as_ref().ok().and_then(|f| f.fov).unwrap_or(0.0)
    }

    #[func]
    fn click_axis(&self) -> i64 {
        self.live.flight.as_ref().ok().and_then(|f| f.click).unwrap_or(-1)
    }

    #[func]
    fn click_pressed(&self, raw: f64) -> bool {
        let Ok(f) = self.live.flight.as_ref() else { return false };
        eternal_return_core::features::control_position(raw, f.click_invert, true, f.click_centered, f.click_deadzone)
            > 0.5
    }

    /// How far the camera is over the floor (map units)
    #[func]
    fn height(&self) -> f64 {
        self.drone.shown().position[2]
    }

    /// The drone's size: map units a drone meter (its shown pose's scale)
    #[func]
    fn drone_scale(&self) -> f64 {
        self.drone.shown().scale
    }

    #[func]
    fn clip_start(&self) -> f64 {
        self.drone.shown_clip().0
    }

    /// The host's clip start (drone meters, Godot's own), in place of the scene's
    #[func]
    fn set_clip_start(&mut self, drone_meters: f64) {
        self.host_clip_start = (drone_meters > 0.0).then_some(drone_meters);
        self.drone.set_host_clip_start(self.host_clip_start);
    }

    #[func]
    fn clip_end(&self) -> f64 {
        self.drone.shown_clip().1
    }

    /// The way up (Godot's axes)
    #[func]
    fn up(&self) -> Vector3 {
        godot_axes([0.0, 0.0, 1.0])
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

    /// The sky's color: the fog's, which the floor fades into toward its horizon
    #[func]
    fn background(&self) -> Color {
        let [r, g, b] = self.fog_color.map(|c| linear_to_srgb(c) as f32);
        Color::from_rgba(r, g, b, 1.0)
    }

    #[func]
    fn settings_json(&self) -> GString {
        GString::from(
            if self.live.settings.is_null() { String::new() } else { self.live.settings.to_string() }.as_str(),
        )
    }

    #[func]
    fn defaults_json(&self) -> GString {
        GString::from(self.live.defaults().map(|d| d.to_string()).unwrap_or_default().as_str())
    }

    #[func]
    fn fill_settings(&mut self, defaults: GString) {
        if let Ok(defaults) = serde_json::from_str(&defaults.to_string()) {
            self.live.fill(&defaults);
        }
    }

    #[func]
    fn set_setting(&mut self, group: GString, prop: GString, value: GString) -> GString {
        let result = serde_json::from_str(&value.to_string())
            .map_err(|e| e.to_string())
            .and_then(|v| self.live.set(&group.to_string(), &prop.to_string(), v));
        GString::from(result.err().unwrap_or_default().as_str())
    }

    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the point below
    #[func]
    fn horizon_down(&self) -> Vector3 {
        self.horizon_down_from(Vector3::ZERO)
    }

    /// The horizon's down from the camera moved by eyes (map units, Godot's axes: the headset's eyes off the drone's
    /// camera)
    #[func]
    fn horizon_down_from(&self, eyes: Vector3) -> Vector3 {
        let Ok(flight) = self.live.flight.as_ref() else { return Vector3::ZERO };
        let e = map_axes(eyes);
        let p = self.drone.shown().position;
        let below = [p[0] + e[0], p[1] + e[1], 0.0];
        self.drone.horizon_down(flight, &flight.features, Some((below, Some(below))), e).map_or(Vector3::ZERO, godot_axes)
    }

    /// The drone's velocity (Godot's axes, drone meters a second): the HUD's velocity marker
    #[func]
    fn velocity(&self) -> Vector3 {
        godot_axes(self.drone.velocity())
    }

    /// No sky of its own: the background's color (the floor's shader fogs itself)
    #[func]
    fn sky(&self) -> VarDictionary {
        VarDictionary::new()
    }

    /// How far you see at the drone's size (map units)
    #[func]
    fn fog_distance(&self) -> f64 {
        self.fog * self.drone.shown().scale
    }

    #[func]
    fn readouts(&self) -> GString {
        GString::from(self.live.flight.as_ref().map(|f| self.drone.readouts(f)).unwrap_or_default().as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let reference = self.reference.as_ref().map_or(String::from("no reference"), |r| {
            format!("reference {} long{} at {} bits", r.length, if r.escaped { " (escaped)" } else { "" }, r.c.bits)
        });
        GString::from(
            format!(
                "zoom 1e{:.1}, {} iterations, {reference}, {} orbits{}, {} loops, height {:.3e}, drone x{:.3e}, tick {:.2} ms",
                self.zoom_log10,
                self.max_iterations,
                self.orbits,
                if self.job.is_some() { " (one under way)" } else { "" },
                self.loops,
                self.drone.pose.position[2],
                self.drone.pose.scale,
                ms
            )
            .as_str(),
        )
    }

    #[func]
    fn trace(&self) -> GString {
        let c = self.drone.shown().position;
        GString::from(format!("camera ({:.6e}, {:.6e}, {:.6e}) x{:.4e}", c[0], c[1], c[2], self.drone.pose.scale).as_str())
    }

    /// The zoom (log10): how many times smaller than the whole set the view under the drone is
    #[func]
    fn zoom(&self) -> f64 {
        self.zoom_log10
    }
}
