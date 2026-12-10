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
//! iterated here exactly, in fixed point with enough bits for the zoom, ORBIT_STEPS a frame or as many as fit
//! ORBIT_BUDGET of the frame's thread, and handed over as a
//! float texture a complex number a texel. A search keeps looking for a longer-lived reference near the drone,
//! SEARCH_STEPS a frame, iterating its candidates as offsets from the current reference (the engine's References: the
//! add-on's, frame for frame). A reference taken is drawn by a few frames later, once its texture and skip-ahead tables
//! are made, a piece a frame (the add-on makes them all in the frame it's taken: a few milliseconds of a long orbit's);
//! the one before is drawn until then, the same picture.
//!
//! The map's colors, its settings as the add-on's: palette "earth" (the set is land, the rest ocean, shallow near the
//! coast and deep far from it) or "rainbow" (bands of color by iteration count, color_density cycles an iteration,
//! moving color_speed palettes a second); filament_glow the rainbow's color for filaments and bands finer than a pixel,
//! from its gray (0) to white (1); smooth_filaments telling those filaments by the distance estimate (smooth, more
//! work an iteration) rather than by how fast the iteration count climbs across a pixel, down to zooms of about 1e28.
//! Each palette and way of telling filaments is a shader of its own, so a pixel does only its own work.
//!
//! Deep down, a pixel's offset from the reference is far smaller than float32's smallest number, about 1e-38: the GPU
//! gets the offsets in units of about the view's size instead (2^scale_exponent), and keeps each pixel's offset from
//! the reference orbit scaled, with an exponent of its own, until it's grown big enough to be a float32 by itself.
//! And the deeper, the more iterations a pixel needs: while a pixel's offset is tiny next to the reference orbit,
//! advancing it is all but linear, so many iterations combine into one jump, which the GPU takes from tables
//! (skip-ahead, the engine's skip_tables()). The tables' float64 offsets run out at a zoom of about 1e300.
//!
//! The set is worked out at a share of the view's pixels (the map's "resolution", lowered while frames miss the
//! display's refresh: AutoResolution) in a viewport of its own and scaled up to the view on the floor's own mesh, so
//! its depth is the floor's. The picture is put on the floor by the floor's own points (where the pass's camera saw
//! each), so a headset's two eyes share one pass, taken from between them through a lens wide enough for both.
//!
//! Left out: the add-on's info line in the view's corner (show_info), whose numbers are the readout's stats here, without
//! its frame time or its word past float64's range (a zoom of about 1e300: climb back up). The map's own settings are
//! the map file's; the settings panel doesn't show them.
//!
//! The floor is selected as a surface map's is (map::Selection): a click whose ray meets it within the clip end selects
//! it, one at the sky lets go of it, and so does letting go of the click with Auto Deselect; let go, nothing is
//! measured (no auto scale, tidal lock, gravity toward it or horizon level with it) and the drone flies free at its
//! size, still held over the floor (Around's floor). The world's scaling by powers of two goes on either way: it's by
//! the drone's height, not its scale, and relabels the world without moving the drone.
//!
//! A follower (the spectator view) takes a pilot's world (the mapping), pose, look and selection each frame
//! (flight_state(), follow()), flies nothing and never scales its world itself; its reference orbits are its own.

use crate::drone::GodotDrone;
use crate::drone::{self, DRONE_HEIGHT, Drone, godot_axes, map_axes, overrides};
use crate::earth::{HEADSET_HALF_HEIGHT, HEADSET_TANGENTS};
use crate::map::{Live, Selection, configs, field, floats, ray_meets};
use dashu::integer::IBig;
use eternal_return_core::features::{Surroundings, Target};
use eternal_return_engine::chart::V3;
use eternal_return_engine::mandelbrot::{
    CENTER_MARGIN, Fixed, Handover, MAX_ITERATIONS, Mapping, ORBIT_STEPS, Orbit, References, SKIP_WIDTH, SkipTables, decimal,
    frexp,
    skip_tables,
};
use eternal_return_engine::numbers::ldexp;
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::camera_3d::KeepAspect;
use godot::classes::environment::BgMode;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{
    ArrayMesh, Camera3D, Environment, INode3D, Image, ImageTexture, MeshInstance3D, Node3D, Os, RenderingServer, Shader,
    ShaderMaterial, SubViewport, XrServer,
};
use godot::prelude::*;
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The reference orbit is a texture this many texels wide, one complex number a texel
const ORBIT_WIDTH: usize = 1024;
/// The fog's per-channel extinction distances, in fog distances: Earth's air
const EXTINCTION: [f64; 3] = [0.349, 0.256, 0.179];
/// Fully fogged beyond this many fog distances (red is down to 1e-4 there), so those pixels skip the set
const FOG_CUTOFF: f64 = 9.0 * 0.349;
/// Offsets are scaled on the GPU while 2^scale_exponent is under 2^SCALED_BELOW (float32 holds down to about 2^-126)
const SCALED_BELOW: i64 = -96;
/// Skip-ahead's tables hold for offsets of the pixel's c from the reference's up to SKIP_NEAR drone heights (the floor
/// near the camera, where iteration counts are highest), with room for the view to zoom out twice as far before
/// they're rebuilt
const SKIP_NEAR: f64 = 40.0;
/// Auto resolution (the add-on's auto_resolution.py). A frame slower than MISSED_FRAME missed the display's refresh
/// (it took two, 33 ms at 60 Hz; flight jitters a few ms around 16.7 without missing any). MISSED_TO_LOWER of the last
/// RECENT_FRAMES lower the resolution a step (a lone hitch doesn't), and FAST_FRAMES_TO_RAISE in a row without a miss
/// raise it a step. A step up that turns out too slow doubles the wait before trying it again (up to
/// MAX_RAISE_WAIT), so a resolution on the edge doesn't pulse. Frames further apart than IN_FLIGHT seconds aren't
/// frames in a row.
const MISSED_FRAME: f64 = 0.025;
const RECENT_FRAMES: usize = 12;
const MISSED_TO_LOWER: usize = 2;
const FAST_FRAMES_TO_RAISE: usize = 60;
const MAX_RAISE_WAIT: usize = 480;
const RESOLUTION_STEP: f64 = 0.05;
const MIN_RESOLUTION: f64 = 0.2;
const IN_FLIGHT: f64 = 0.1;
/// The set is about this wide, for the zoom shown and the iteration limit
const SET_WIDTH: f64 = 3.0;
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
/// before it, and which palette and way of telling filaments it draws (RAINBOW, SMOOTH_FILAMENTS: shader_code()).
/// Offsets come in units of a power of two about the view's size under the drone (2^scale_exponent), so the values
/// handed over are ordinary numbers at any depth. A pixel's own offset is 2^scale_exponent times them: deep down
/// that's far below float32's smallest numbers, so the loop keeps it scaled, with an exponent of its own, until it's
/// grown into a float32 (the add-on's scaled offsets).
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
// Skip-ahead's tables (the engine's skip_tables()): a jump's factors A and B, and log2 of the radius it holds within
uniform sampler2D skip_ab : filter_nearest, repeat_disable;
uniform sampler2D skip_log_r : filter_nearest, repeat_disable;
uniform int skip_levels = 0;
uniform int skip_count = 0;
uniform int skip_span = 0;
uniform float skip_c_max2 = 0.0;
uniform float skip_max_log_r = -1.0e30;
uniform float fog_heights = 1000.0;
uniform vec3 fog_color;
// The rainbow's: color cycles an iteration, where in its cycle the palette is now, and the color of filaments and
// bands finer than a pixel (its gray, 0, to white, 1)
uniform float color_density = 0.03;
uniform float color_phase = 0.0;
uniform float filament_glow = 1.0;
varying vec2 floor_offset;

vec2 cmul(vec2 a, vec2 b) {
    return vec2(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

vec2 orbit_at(int m) {
    return texelFetch(orbit, ivec2(m % ORBIT_WIDTH, m / ORBIT_WIDTH), 0).xy;
}

// An offset's size, measured without squaring it: the GPU flushes numbers under about 1e-38 to 0, so the squares of
// an offset under about 1e-19 vanish (length() of one is 0, its log2 -infinity, under every skip-ahead radius: every
// jump would be taken, wrong, in a square of floor around the reference)
float max_part(vec2 v) {
    return max(abs(v.x), abs(v.y));
}

// log2 |v|, from its bigger part
float log2_size(vec2 v) {
    float big = max_part(v);
    if (big == 0.0) {
        return -1.0e30;
    }
    vec2 unit = v / big;
    return log2(big) + 0.5 * log2(dot(unit, unit));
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
#if SMOOTH_FILAMENTS
    float edge = 1.0e9;        // the distance from the set, in pixels
#endif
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
#if SMOOTH_FILAMENTS
        vec2 dz = vec2(0.0);       // dz/dc, for the distance estimate (not scaled)
#endif
        int m = 0;
        // Skip-ahead's tables hold for offsets from the reference up to their c_max (near the camera). A pixel stops
        // trying once its offset is past every jump's radius, until it's rebased.
        bool skip = skip_levels > 0 && dot(dc, dc) <= skip_c_max2;
        while (n < cap) {
            int steps = 0;
            if (skip && m > 0) {
                // log2 of the offset's size (unscaled), what the tables' radii are kept as: only worked out here, as
                // the plain iterations at an orbit's end are most of the work
                float log_size = scaled ? log2_size(ds) + float(scale_exponent + k) : log2_size(d);
                // The biggest jump of 2, 4, 8, ... iterations from m whose table entry holds for an offset this size,
                // within the iterations left. Jumps of 2^j start at m = 1 + i 2^j, so only those up to the trailing
                // zeros of m - 1 start here. A jump is d -> A d + B dc, on whichever form the offset is in.
                int first = m - 1;
                int jump = skip_levels - 1;
                if (first > 0) {
                    int zeros = 0;
                    while (((first >> zeros) & 1) == 0) {
                        zeros++;
                    }
                    jump = min(jump, zeros);
                }
                while (jump >= 1 && steps == 0) {
                    int entry = first >> jump;
                    if (entry < (skip_count >> jump) && (1 << jump) <= cap - n) {
                        int i = skip_span - (skip_span >> jump) + entry;
                        ivec2 at = ivec2(i % SKIP_WIDTH, i / SKIP_WIDTH);
                        if (log_size < texelFetch(skip_log_r, at, 0).x) {
                            vec4 ab = texelFetch(skip_ab, at, 0);
                            if (scaled) {
                                // A jump's A can be up to 1e30: ds brought down to about 1 first, so the product fits
                                // a float32, and again after. Measured by its bigger part, not length(), whose
                                // squares overflow a float32 past 1e19.
                                int down = max(0, int(floor(log2(max(max_part(ds), 1.0e-30)))));
                                ds = shifted(ds, -down);
                                k += down;
                                ds = cmul(ab.xy, ds) + cmul(ab.zw, shifted(dc, -k));
                                down = max(0, int(floor(log2(max(max_part(ds), 1.0e-30)))));
                                ds = shifted(ds, -down);
                                k += down;
                            } else {
                                // B dc in dc's units first: dc itself is under float32's smallest numbers deep down
                                // (the GPU makes those 0), but B can be big enough to make B dc count
                                d = cmul(ab.xy, d) + shifted(cmul(ab.zw, dc), scale_exponent);
                            }
#if SMOOTH_FILAMENTS
                            dz = cmul(ab.xy, dz) + ab.zw;
#endif
                            steps = 1 << jump;
                        }
                    }
                    jump -= 1;
                }
                skip = steps > 0 || log_size < skip_max_log_r;
            }
            if (steps == 0) {
#if SMOOTH_FILAMENTS
                dz = 2.0 * cmul(z, dz) + vec2(1.0, 0.0);
#endif
                if (scaled) {
                    ds = 2.0 * cmul(ref_z, ds) + shifted(cmul(ds, ds), scale_exponent + k) + shifted(dc, -k);
                } else {
                    d = 2.0 * cmul(ref_z, d) + cmul(d, d) + dc_plain;
                }
                steps = 1;
            }
            if (scaled && dot(ds, ds) > 1.8e19) {
                ds = shifted(ds, -32);
                k += 32;
            }
            // Big enough to be a float32 by itself
            if (scaled && scale_exponent + k >= SCALED_BELOW) {
                d = shifted(ds, scale_exponent + k);
                scaled = false;
            }
            m += steps;
            n += steps;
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
                skip = skip_levels > 0 && dot(dc, dc) <= skip_c_max2;
            }
        }
#if SMOOTH_FILAMENTS
        // The distance estimate, in pixels: dz/dc overflows a float32 deep down, past which filaments are told by
        // how fast the iteration count climbs, as without it
        if (escaped && scale_exponent >= SCALED_BELOW) {
            float pixel_unscaled = pixel * exp2(float(scale_exponent));
            edge = 0.5 * sqrt(r2) * log(r2) / max(length(dz), 1.0e-30) / max(pixel_unscaled, 1.0e-37);
        }
#endif
    }

    // The smooth iteration count, continuous from band to band. n counts the iteration that escaped, so it's
    // n - log2(log2 |z|).
    float nu = escaped ? float(n) - log2(0.5 * log(r2) / log(2.0)) : 0.0;
#if RAINBOW
    // Where in the palette's cycle, and how many color bands a pixel spans (derivatives before any branching)
    float t = nu * color_density + color_phase;
    float bands = fwidth(t);
#endif
    // Near the set the iteration count climbs steeply: many iterations across a pixel means filaments finer than it
#if SMOOTH_FILAMENTS
    float filaments = scale_exponent >= SCALED_BELOW ? exp(-edge) : smoothstep(1.0, 6.0, fwidth(nu));
#else
    float filaments = smoothstep(1.0, 6.0, fwidth(nu));
#endif
    // An inside pixel next to escaped ones is most likely a sample that happened to land on a long-lived point among
    // filaments finer than a pixel
    bool inside = !escaped;
    float inside_edge = min(1.0, fwidth(inside ? 1.0 : 0.0));

#if RAINBOW
    vec3 fine = vec3(0.5 + 0.5 * filament_glow);
    vec3 shade;
    if (inside) {
        shade = mix(INSIDE, fine, inside_edge);
    } else {
        shade = 0.5 + 0.5 * cos(6.2831853 * (t + vec3(0.0, 0.33, 0.67)));
        // Color bands and filaments finer than a pixel would flicker as noise: they fade to one color instead, the
        // palette's gray average or white (filament_glow)
        shade = mix(shade, fine, max(smoothstep(0.3, 1.0, bands), filaments));
    }
#else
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
#endif
    ALBEDO = shade * transmission + fog_color * (1.0 - transmission);
}
";

/// Scales the floor, worked out at a lower resolution in a viewport of its own, up to the view: on the same rings, so
/// the depth is the floor's and whatever else is drawn (the HUD) sorts against it as ever. Each point of the floor
/// takes the picture's color where the pass's camera saw that point (low_from_floor: the floor's mesh to the pass's
/// clip space), not where it is on the screen: the floor is a plane, so the picture fits it from any eye, and a
/// headset's two eyes share one pass. The viewport's picture is linear light (its use_hdr_2d), filtered between its
/// pixels.
const COMPOSITE_SHADER: &str = "
shader_type spatial;
render_mode unshaded, cull_disabled;
uniform sampler2D low : filter_linear, repeat_disable;
uniform mat4 low_from_floor;
varying vec4 low_clip;

void vertex() {
    low_clip = low_from_floor * vec4(VERTEX, 1.0);
}

void fragment() {
    // (a picture's rows run down, clip space's up)
    ALBEDO = texture(low, vec2(low_clip.x, -low_clip.y) / low_clip.w * 0.5 + 0.5).rgb;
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

/// The floor's shader: Godot's modes (the colors as they are, both sides), which palette (the rainbow's or the
/// earth's) and way of telling filaments (the distance estimate's or the iteration count's) it draws, the palette's
/// colors as linear constants and the fog's, then SHADER
fn shader_code(look: Look) -> String {
    let mut code = String::from("shader_type spatial;\nrender_mode unshaded, cull_disabled;\n");
    code += &format!("#define RAINBOW {}\n#define SMOOTH_FILAMENTS {}\n", look.rainbow as i32, look.smooth_filaments as i32);
    code += "const vec3 INSIDE = vec3(0.0, 0.0, 0.0);\n";
    for (name, rgb) in EARTH_COLORS {
        let [r, g, b] = rgb.map(|c| srgb_to_linear(c as f64 / 255.0));
        code += &format!("const vec3 {name} = vec3({r:.7}, {g:.7}, {b:.7});\n");
    }
    let [r, g, b] = EXTINCTION;
    code += &format!("const vec3 EXTINCTION = vec3({r:.7}, {g:.7}, {b:.7});\nconst float FOG_CUTOFF = {FOG_CUTOFF:.7};\n");
    code += &format!("const int SCALED_BELOW = {SCALED_BELOW};\nconst int SKIP_WIDTH = {SKIP_WIDTH};\n");
    code + SHADER
}

/// Which of the floor's shaders draws it: the palette (the rainbow's, or the earth's), and how filaments finer than a
/// pixel are told (by the distance estimate, or by how fast the iteration count climbs)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    rainbow: bool,
    smooth_filaments: bool,
}

// ----- reference orbits -----

/// A reference orbit as the GPU draws by it: its exact c and length (the engine's reference may have moved on to the
/// next while the next's textures are made), its values' texture, and its skip-ahead tables, with the tables for another
/// scale being made
struct Drawn {
    c: Fixed,
    length: usize,
    texture: Option<Gd<ImageTexture>>,
    skip: Option<Skip>,
    making: Option<Making>,
}

/// Skip-ahead tables being made a piece a frame (worked out, their factors' texture, their radii's), drawn by once
/// whole: each piece of a long orbit's takes up to a millisecond or so, all of them at once a few
struct Making {
    log2_units_per_height: f64,
    c_max: f64,
    tables: Option<Option<SkipTables>>,
    ab: Option<Option<Gd<ImageTexture>>>,
}

/// What a call of Drawn::update_skip() did
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tables {
    /// Nothing: the tables are for this scale (or near enough)
    Kept,
    /// A piece made, more to come
    Making,
    /// The last piece made: the new tables are drawn by from now
    Made,
}

/// A reference's skip-ahead tables (the engine's skip_tables()) as textures: for offsets of c up to c_max, made at a
/// view's scale. No levels where the orbit is too short for any, or past float64's range.
struct Skip {
    log2_units_per_height: f64,
    c_max: f64,
    levels: usize,
    count: usize,
    span: usize,
    max_log_r: f64,
    ab: Option<Gd<ImageTexture>>,
    log_r: Option<Gd<ImageTexture>>,
}

/// Floats as a texture, width across
fn float_texture(values: &[f32], width: usize, format: Format) -> Option<Gd<ImageTexture>> {
    let channels = match format {
        Format::RF => 1,
        Format::RGF => 2,
        _ => 4,
    };
    let bytes: Vec<u8> = values.iter().flat_map(|x| x.to_le_bytes()).collect();
    let rows = values.len() / (channels * width);
    Image::create_from_data(width as i32, rows as i32, false, format, &PackedByteArray::from(bytes.as_slice()))
        .and_then(|image| ImageTexture::create_from_image(&image))
}

impl Drawn {
    fn new(orbit: &Orbit) -> Drawn {
        let rows = orbit.values.len().div_ceil(ORBIT_WIDTH);
        let mut values: Vec<f32> = orbit.values.iter().flat_map(|z| [z[0] as f32, z[1] as f32]).collect();
        values.resize(2 * rows * ORBIT_WIDTH, 0.0);
        let texture = float_texture(&values, ORBIT_WIDTH, Format::RGF);
        Drawn { c: orbit.c.clone(), length: orbit.values.len(), texture, skip: None, making: None }
    }

    /// Skip-ahead tables for the orbit (its own values), for offsets up to SKIP_NEAR heights at twice this view's scale,
    /// remade once the view has zoomed a factor of 2 either way (zoomed in, they'd hold, but jump less than they
    /// could): a piece a call, or all of them at once. Until they're whole the old ones are drawn by, which hold for
    /// offsets up to their own c_max (a pixel further out only skips less).
    fn update_skip(&mut self, orbit: &[[f64; 2]], log2_units_per_height: f64, at_once: bool) -> Tables {
        let near = |log2: f64| (log2_units_per_height - log2).abs() < 1.0;
        if self.skip.as_ref().is_some_and(|skip| near(skip.log2_units_per_height)) {
            self.making = None;
            return Tables::Kept;
        }
        if !self.making.as_ref().is_some_and(|making| near(making.log2_units_per_height)) {
            let c_max = 2.0 * SKIP_NEAR * 2f64.powf(log2_units_per_height);
            self.making = Some(Making { log2_units_per_height, c_max, tables: None, ab: None });
        }
        let making = self.making.as_mut().expect("the tables being made");
        loop {
            match (&making.tables, &making.ab) {
                (None, _) => {
                    let c_max = making.c_max;
                    making.tables = Some(if c_max > 0.0 { skip_tables(orbit, c_max) } else { None });
                }
                (Some(Some(tables)), None) => making.ab = Some(float_texture(&tables.ab, SKIP_WIDTH, Format::RGBAF)),
                (Some(tables), ab) => {
                    let (log2_units_per_height, c_max) = (making.log2_units_per_height, making.c_max);
                    self.skip = Some(match (tables, ab) {
                        (Some(tables), Some(ab)) => Skip {
                            log2_units_per_height,
                            c_max,
                            levels: tables.levels,
                            count: tables.count,
                            span: tables.span,
                            max_log_r: tables.max_log_r,
                            ab: ab.clone(),
                            log_r: float_texture(&tables.log_r, SKIP_WIDTH, Format::RF),
                        },
                        _ => Skip { log2_units_per_height, c_max, levels: 0, count: 0, span: 0, max_log_r: -1.0e30, ab: None, log_r: None },
                    });
                    self.making = None;
                    return Tables::Made;
                }
            }
            if !at_once {
                return Tables::Making;
            }
        }
    }
}

/// The share of the view's pixels, across and down, the floor is worked out at (the add-on's AutoResolution): it drops
/// a step while frames miss the display's refresh and comes back up once they've kept up for a while
struct AutoResolution {
    /// A multiple of RESOLUTION_STEP, up to the setting
    resolution: Option<f64>,
    fast_frames: usize,
    recent_missed: VecDeque<bool>,
    raise_wait: usize,
    /// The last step was up, so slowing down now means it was one too far
    raised: bool,
    last_draw: Option<Instant>,
}

impl AutoResolution {
    fn new() -> AutoResolution {
        AutoResolution {
            resolution: None,
            fast_frames: 0,
            recent_missed: VecDeque::new(),
            raise_wait: FAST_FRAMES_TO_RAISE,
            raised: false,
            last_draw: None,
        }
    }

    /// The resolution to draw at now. top: the setting (the most it may draw at), on: whether it adjusts itself
    fn current(&mut self, top: f64, on: bool) -> f64 {
        let top = top.clamp(MIN_RESOLUTION, 1.0);
        if !on {
            return top;
        }
        if self.resolution.is_none_or(|resolution| resolution > top) {
            self.resolution = Some(top);
        }
        self.resolution.unwrap_or(top)
    }

    /// As a frame draws: only frames drawn one after another, as in flight, change the resolution
    fn drawn(&mut self, top: f64, on: bool) {
        let now = Instant::now();
        if let Some(last) = self.last_draw {
            let interval = (now - last).as_secs_f64();
            if interval < IN_FLIGHT && on {
                self.adjust(interval, top);
            }
        }
        self.last_draw = Some(now);
    }

    fn adjust(&mut self, interval: f64, top: f64) {
        let top = top.clamp(MIN_RESOLUTION, 1.0);
        let current = self.current(top, true);
        let missed = interval > MISSED_FRAME;
        if self.recent_missed.len() == RECENT_FRAMES {
            self.recent_missed.pop_front();
        }
        self.recent_missed.push_back(missed);
        self.fast_frames = if missed { 0 } else { self.fast_frames + 1 };
        if self.recent_missed.iter().filter(|missed| **missed).count() >= MISSED_TO_LOWER && current > MIN_RESOLUTION {
            let lower = ((current - RESOLUTION_STEP) / RESOLUTION_STEP).round() * RESOLUTION_STEP;
            self.resolution = Some(lower.max(MIN_RESOLUTION));
            self.raise_wait = if self.raised { (self.raise_wait * 2).min(MAX_RAISE_WAIT) } else { FAST_FRAMES_TO_RAISE };
            self.raised = false;
            self.recent_missed.clear();
            self.fast_frames = 0;
        } else if self.fast_frames >= self.raise_wait && current < top {
            self.resolution = Some((current + RESOLUTION_STEP).min(top));
            self.raised = true;
            self.fast_frames = 0;
        }
    }
}

/// A view's lens: the tangents of its half angles across and up, and its pixels to a unit of tangent
struct Lens {
    across: f64,
    up: f64,
    pixels: f64,
}

/// The lower resolution pass's picture for a frame: its pixels, and the tangent of the half angle it spans upward
/// (its shape gives the one across)
struct Pass {
    size: Vector2i,
    up: f64,
}

/// The headset's render target's size (an eye's pixels), while the view is a headset's
fn headset_size() -> Option<Vector2> {
    XrServer::singleton().find_interface("OpenXR").filter(|xr| xr.is_initialized()).map(|xr| xr.get_render_target_size())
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

/// A mapping as a flight state writes it (the floor's world), exactly: the center's fixed point integers in hexadecimal
/// and their bits (a digit for every four bits, written in time linear in them, where decimal digits would be worked
/// out: the center is as many digits as the zoom is deep), the anchor and the units' mantissa as drone::exact() writes
/// floats, and the units' exponent
fn world_of(mapping: &Mapping) -> Value {
    let c = &mapping.center;
    serde_json::json!({
        "center": [format!("{:x}", c.re), format!("{:x}", c.im)], "bits": c.bits,
        "anchor": mapping.anchor.map(drone::exact), "mantissa": drone::exact(mapping.mantissa),
        "exponent": mapping.exponent,
    })
}

/// A world as world_of() writes it, read back: the mapping, exactly, or what's wrong with it
fn mapping_of(world: &Value) -> Result<Mapping, String> {
    let part = |i: usize| -> Result<IBig, String> {
        let text = world.get("center").and_then(|c| c.get(i)).and_then(|x| x.as_str());
        let text = text.ok_or("the center: not two numbers")?;
        IBig::from_str_radix(text, 16).map_err(|_| format!("the center: {text} isn't a number"))
    };
    let whole = |key: &str| world.get(key).and_then(|x| x.as_i64()).ok_or_else(|| format!("{key}: not a whole number"));
    let (bits, exponent) = (whole("bits")?, whole("exponent")?);
    let anchor: [f64; 2] = drone::floats(world, "anchor")?;
    let mantissa = drone::float(world, "mantissa")?;
    if !(0.5..1.0).contains(&mantissa) || !(0..1 << 24).contains(&bits) || !anchor.iter().all(|x| x.is_finite()) {
        return Err(format!("units {mantissa} 2^{exponent}, {bits} bits, about {anchor:?}"));
    }
    Ok(Mapping { center: Fixed { re: part(0)?, im: part(1)?, bits }, anchor, mantissa, exponent })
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
    /// The reference, the next one being iterated and the search for a better one (the engine's); the reference drawn
    /// by, and the next one's drawing while it's made
    references: References,
    drawn: Option<Drawn>,
    next: Option<Next>,
    /// A test's --over=<re>,<im>: the drone is held over that c (moved across the floor onto it every frame)
    over: Option<Fixed>,
    floor: Option<Gd<MeshInstance3D>>,
    material: Option<Gd<ShaderMaterial>>,
    /// The palette and the way filaments are told (the map's "palette" and "smooth_filaments"), the shader drawn with
    /// now, and each one made so far
    look: Look,
    shown_look: Option<Look>,
    shaders: Vec<(Look, Gd<Shader>)>,
    /// The rainbow's color cycles an iteration and palettes a second, and the color of what's finer than a pixel
    /// (the map's "color_density", "color_speed" and "filament_glow")
    color_density: f64,
    color_speed: f64,
    filament_glow: f64,
    /// Jump many iterations at once while a pixel's orbit stays close to the reference's (the map's "skip_ahead")
    skip_ahead: bool,
    log2_units_per_height: f64,
    /// The share of the view's pixels, across and down, the set is worked out at and scaled up from (the map's
    /// "resolution"), lowered while frames miss the display's refresh ("auto_resolution")
    resolution: f64,
    auto_resolution: bool,
    auto: AutoResolution,
    /// The resolution this frame draws at, its lower resolution pass if it has one, and whether the pass is on
    drawn_resolution: f64,
    pass: Option<Pass>,
    low_on: bool,
    /// A test's: the pass taken through a lens of these tangents (across, up) from a camera this far off the view's
    /// (camera heights, the camera's axes), as a headset's pass is off its eyes
    low_lens: Option<(f64, f64, Vector3)>,
    /// The lower resolution pass: a viewport with a world of its own, where a camera like the view's sees the floor
    /// alone, and the material that scales its picture up to the view
    low: Option<Gd<SubViewport>>,
    low_camera: Option<Gd<Camera3D>>,
    low_floor: Option<Gd<MeshInstance3D>>,
    composite: Option<Gd<ShaderMaterial>>,
    /// A test's: the drone held where it is, so the same view is drawn every frame; and the references held as they
    /// are (no search, no orbit iterated), so a hand-over comes when it's let go
    frozen: bool,
    references_held: bool,
    /// Whether the floor is selected, and the configs a click and letting go of it apply
    selected: Selection,
    live: Live,
    host_clip_start: Option<f64>,
    drone: Drone,
    /// Whether the floor follows a pilot's flight (follow(): the spectator view): its world (the mapping), the drone's
    /// pose and the look are the pilot's; nothing flies or moves the drone here, the world never scales on its own and
    /// a click selects nothing. Its references are its own, searched for and iterated within its own budget.
    following: bool,
    /// The clock the rainbow's colors last moved by (seconds since 1970, the add-on's time.time()): this host's, or a
    /// follower's pilot's, so the colors at a moment are the pilot's
    clock: f64,
    /// The world as a flight state writes it (world_of()), made the first time a state asks for it after the mapping
    /// changed (a loop, or a follower's pilot's): the center is as many digits as the zoom is deep, and the mapping
    /// changes only every three decades of zoom
    world_state: OnceCell<Value>,
    zoom_log10: f64,
    loops: i64,
    /// What the references did (Counts), and the worst times a frame of each kind took
    counts: Counts,
    worst: Worst,
    /// How many steps of the next reference's orbit a frame iterates now (ORBIT_BUDGET's worth, ORBIT_STEPS at most)
    orbit_steps: usize,
    spent: f64,
    ticks: u64,
    base: Base<Node3D>,
}

/// The next reference's drawing, made a piece a frame after it's taken (the frame it's taken iterated its orbit's last
/// steps): its orbit's texture, then its skip-ahead tables a piece a frame (from a copy of its values: the engine may
/// take another meanwhile); drawn by from the frame it's whole, the reference before drawn until then (it still holds:
/// one that doesn't is replaced at once). One taken meanwhile is made next, so the drawing keeps up however often
/// references are taken.
enum Next {
    Wanted,
    Making { drawn: Drawn, values: Vec<[f64; 2]>, then: bool },
}

/// What the references did so far: references made at once (the first, and any too far or imprecise to keep),
/// finished orbits taken and dropped, searches begun and their finds, and references drawn by (each new drawing)
#[derive(Default)]
struct Counts {
    replaced: u64,
    taken: u64,
    dropped: u64,
    searches: u64,
    found: u64,
    drawn: u64,
}

/// The time the frame's thread spent on a kind of frame: the worst (seconds), how many there were, how many took over a
/// millisecond
#[derive(Default, Clone, Copy)]
struct Timing {
    worst: f64,
    frames: u64,
    over: u64,
}

impl Timing {
    fn add(&mut self, seconds: f64) {
        (self.worst, self.frames, self.over) = (self.worst.max(seconds), self.frames + 1, self.over + u64::from(seconds > 0.001));
    }
}

/// The frame's thread's time a frame for the next reference's orbit (s), and the fewest steps a frame iterates
/// whatever they take (an orbit of 100,000 steps still lands within 17 s)
const ORBIT_BUDGET: f64 = 0.0005;
const ORBIT_STEPS_LEAST: usize = 100;

/// The frame's thread's time on the floor: whole ticks, and of the references' a frame that searched, one that
/// iterated the next orbit (with its last steps, when it was taken or dropped), one that made a reference at once
/// (after the first: the add-on iterates it all at once), one that made a piece of the next reference's drawing, one
/// that made a piece of the tables for a new scale, and one that changed the look (its shader made the first time)
#[derive(Default)]
struct Worst {
    tick: Timing,
    search: Timing,
    orbit: Timing,
    replaced: Timing,
    next: Timing,
    tables: Timing,
    look: Timing,
}

/// What the drone flies over, for the core's features: the floor, the plane z = 0, and whether it's selected
struct Around {
    /// How near the floor the drone may come (world units)
    keep: f64,
    selected: bool,
}

impl Surroundings for Around {
    /// The floor from p, while it's selected (let go, nothing): the point straight below, which everything measures to
    /// (zoom scales about it too)
    fn measure(&mut self, p: V3) -> Option<Target> {
        if !self.selected {
            return None;
        }
        let below = [p[0], p[1], 0.0];
        Some(Target { origin: below, nearest: Some(below), surface_only: true, rotation: [1.0, 0.0, 0.0, 0.0], selection: 1 })
    }

    fn crossing(&mut self, a: V3, b: V3) -> Option<(f64, f64)> {
        (a[2] > 0.0 && b[2] <= 0.0).then_some((a[2], b[2]))
    }

    /// The drone no lower than keep over the floor while it's selected (let go, the drone flies through it, as
    /// through a surface map's floor): kept off a point far under where it is, by that much more
    fn floor(&mut self, p: V3) -> Option<(V3, f64)> {
        if !self.selected {
            return None;
        }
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
            references: References::default(),
            drawn: None,
            next: None,
            over: None,
            floor: None,
            material: None,
            look: Look { rainbow: false, smooth_filaments: false },
            shown_look: None,
            shaders: Vec::new(),
            color_density: 0.03,
            color_speed: 0.0,
            filament_glow: 1.0,
            skip_ahead: true,
            log2_units_per_height: 0.0,
            resolution: 0.5,
            auto_resolution: true,
            auto: AutoResolution::new(),
            drawn_resolution: 1.0,
            pass: None,
            low_on: false,
            low_lens: None,
            low: None,
            low_camera: None,
            low_floor: None,
            composite: None,
            frozen: false,
            references_held: false,
            selected: Selection::new(&Value::Null),
            live: Live::none(),
            host_clip_start: None,
            drone: Drone::default(),
            following: false,
            clock: 0.0,
            world_state: OnceCell::new(),
            zoom_log10: 0.0,
            loops: 0,
            counts: Counts::default(),
            worst: Worst::default(),
            orbit_steps: ORBIT_STEPS,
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
        self.show_look();
        self.draw();
        self.place_low();
        let spent = began.elapsed().as_secs_f64();
        self.spent += spent;
        // (the first ticks make the first reference, all at once, before anything is drawn: the map's load)
        if self.ticks >= 10 {
            self.worst.tick.add(spent);
        }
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
        self.resolution = number("resolution", 0.5);
        let flag = |name: &str, default: bool| data.get(name).and_then(|x| x.as_bool()).unwrap_or(default);
        (self.skip_ahead, self.auto_resolution) = (flag("skip_ahead", true), flag("auto_resolution", true));
        // The colors, as the add-on's settings and its DEFAULTS: any palette but "earth" is the rainbow
        let palette = data.get("palette").and_then(|p| p.as_str()).unwrap_or("earth");
        self.look = Look { rainbow: palette != "earth", smooth_filaments: flag("smooth_filaments", false) };
        self.color_density = number("color_density", 0.03);
        self.color_speed = number("color_speed", 0.0);
        self.filament_glow = number("filament_glow", 1.0);
        if let Some(color) = data.get("fog_color").and_then(|c| Some([c.get(0)?.as_f64()?, c.get(1)?.as_f64()?, c.get(2)?.as_f64()?])) {
            self.fog_color = color;
        }
        // A test's --over=<re>,<im> (decimals): the drone held over that c however it flies, so a dive stays on it
        for argument in Os::singleton().get_cmdline_user_args().as_slice() {
            if let Some((re, im)) = argument.to_string().strip_prefix("--over=").and_then(|pair| pair.split_once(',').map(|(a, b)| (a.to_string(), b.to_string()))) {
                let bits = 4 * re.len().max(im.len()) as i64 + 512;
                self.over = Some(Fixed { re: decimal(&re, bits)?, im: decimal(&im, bits)?, bits });
            }
            // A test's --resolution=<share> (as set, not adjusted) and --skip-ahead=<0 or 1>
            let argument = argument.to_string();
            if let Some(share) = argument.strip_prefix("--resolution=").and_then(|x| x.parse::<f64>().ok()) {
                (self.resolution, self.auto_resolution) = (share, false);
            }
            if let Some(on) = argument.strip_prefix("--skip-ahead=") {
                self.skip_ahead = on != "0";
            }
        }
        // (selected, as its flight was exported)
        self.selected = Selection::new(&data);
        let mut scene = data.get("scene").filter(|s| s.is_object()).cloned();
        // The floor's own settings, a group among the scene's (the panel's Mandelbrot section changes them as it does
        // the flight's: set_setting()); the resolution a percentage there, as the panel's Detail
        if let Some(groups) = scene.as_mut().and_then(|s| s.as_object_mut()) {
            groups.insert(
                "mandelbrot".into(),
                serde_json::json!({
                    "palette": if self.look.rainbow { "rainbow" } else { "earth" },
                    "color_density": self.color_density,
                    "color_speed": self.color_speed,
                    "filament_glow": self.filament_glow,
                    "smooth_filaments": self.look.smooth_filaments,
                    "resolution": 100.0 * self.resolution,
                    "auto_resolution": self.auto_resolution,
                    "skip_ahead": self.skip_ahead,
                }),
            );
        }
        self.live = Live::new(scene, data.get("rig").cloned().unwrap_or(Value::Null), configs(data.get("configs")), true);
        if let Err(problem) = &self.live.flight {
            godot_warn!("ErMandelbrot: no drone to fly ({problem}): free flight only");
        }
        // The drone sized for its height: DRONE_HEIGHT of its meters over the floor (auto scale keeps it there)
        self.drone = Drone::new(self.live.flight.as_ref().ok(), camera, camera[2] / DRONE_HEIGHT);
        self.drone.set_host_clip_start(self.host_clip_start);
        // (its shader the look's: show_look())
        let material = ShaderMaterial::new_gd();
        let mesh = ring_mesh();
        let mut floor = MeshInstance3D::new_alloc();
        floor.set_mesh(&mesh);
        floor.set_material_override(&material);
        floor.set_cast_shadows_setting(godot::classes::geometry_instance_3d::ShadowCastingSetting::OFF);
        floor.set_name("floor");
        self.base_mut().add_child(&floor);
        // The lower resolution pass: the floor alone in a world of its own, on the fog's color (all the floor's
        // horizon is), seen by a camera kept like the view's (sync_low()), drawn only while the pass is on
        let mut low = SubViewport::new_alloc();
        low.set_name("low");
        low.set_use_own_world_3d(true);
        low.set_use_hdr_2d(true);
        low.set_update_mode(UpdateMode::DISABLED);
        let mut environment = Environment::new_gd();
        environment.set_background(BgMode::COLOR);
        environment.set_bg_color(self.background());
        let mut eye = Camera3D::new_alloc();
        eye.set_environment(&environment);
        let mut low_floor = MeshInstance3D::new_alloc();
        low_floor.set_mesh(&mesh);
        low_floor.set_material_override(&material);
        low.add_child(&eye);
        low.add_child(&low_floor);
        self.base_mut().add_child(&low);
        eye.set_current(true);
        let mut composite_shader = Shader::new_gd();
        composite_shader.set_code(COMPOSITE_SHADER);
        let mut composite = ShaderMaterial::new_gd();
        composite.set_shader(&composite_shader);
        if let Some(picture) = low.get_texture() {
            composite.set_shader_parameter("low", &picture.to_variant());
        }
        // The pass's camera follows the view's once every node has moved it, right before the frame is drawn
        let follow = self.base().callable("sync_low");
        RenderingServer::singleton().connect("frame_pre_draw", &follow);
        (self.floor, self.material) = (Some(floor), Some(material));
        (self.low, self.low_camera, self.low_floor, self.composite) = (Some(low), Some(eye), Some(low_floor), Some(composite));
        self.show_look();
        godot_print!("ErMandelbrot: {} (center {re} {im}i, {units:e} a meter, drone {:.0} m over it)", self.name, camera[2]);
        Ok(())
    }

    /// A test's --over: the drone moved across the floor onto the c it's held over (the exact difference, a float in
    /// meters at any depth). A follower's drone is its pilot's: never moved here.
    fn hold_over(&mut self) {
        let (Some(over), Some(mapping)) = (self.over.as_ref(), self.mapping.as_ref()) else { return };
        if self.following {
            return;
        }
        let p = self.drone.pose.position;
        let off = over.minus_scaled(&mapping.c_at([p[0], p[1]]), mapping.exponent);
        let moved = [off[0] / mapping.mantissa, off[1] / mapping.mantissa, 0.0];
        // (not by less than a trillionth of its height: held still, the drone was moved every frame by the rounding of
        // the c under it, and a held flight's states were never the same twice)
        if moved.iter().all(|x| x.is_finite()) && moved[0].hypot(moved[1]) > 1e-12 * p[2].abs() {
            self.drone.moved(moved);
        }
    }

    /// The drone's height kept between LOW and HIGH: the world scaled by a power of two about the point below, which
    /// lands on the origin (the drone's pose and the mapping together, so the view's the same). A follower's world is
    /// its pilot's alone: it never scales on its own.
    fn keep_in_range(&mut self) {
        if self.following {
            return;
        }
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
        self.world_state = OnceCell::new();
        self.loops += if s > 1.0 { 1 } else { -1 };
    }

    /// The reference kept near the point below the drone, and a longer-lived one searched for near it (the add-on's
    /// Floor.update(): the engine's References, frame for frame). The frame's thread does a piece of work a frame: a
    /// chunk of the search or of the next orbit, then once that's taken its texture, then its skip-ahead tables a
    /// piece a frame (Next), the reference before drawn by until the new one's drawing is whole, so no frame draws by
    /// half of each. One made at once (the first, or one replacing a reference that can't be drawn by any more) is
    /// drawn by at once, its tables made in the same frame, as the add-on's.
    fn update_reference(&mut self) {
        let Some(mapping) = self.mapping.as_ref() else { return };
        let p = self.drone.shown().position;
        if !(p[2] > 0.0) {
            return;
        }
        let log2_uph = mapping.log2_units() + p[2].log2();
        self.log2_units_per_height = log2_uph;
        self.zoom_log10 = (SET_WIDTH / 2.0).log10() - log2_uph * std::f64::consts::LOG10_2;
        self.max_iterations =
            ((self.iterations as f64 + self.iterations_per_decade * self.zoom_log10.max(0.0)) as usize).min(MAX_ITERATIONS);
        // The add-on's units a height: the units a meter times the height, none past float64's range (where it stops
        // keeping the reference)
        let units_per_height = ldexp(mapping.mantissa, mapping.exponent) * p[2];
        if !(units_per_height > 0.0 && units_per_height.is_finite()) || (self.references_held && self.drawn.is_some()) {
            return;
        }
        let below = mapping.c_at([p[0], p[1]]);
        let began = Instant::now();
        let (had_search, had_job) = (self.references.search.is_some(), self.references.job.is_some());
        let orbit_before = self.references.job.as_ref().map(|job| job.values.len());
        let change = self.references.update_stepping(&below, units_per_height, self.max_iterations, self.orbit_steps);
        // The next orbit's steps a frame kept to ORBIT_BUDGET of the frame's thread, by what this frame's took (the
        // add-on's ORBIT_STEPS at most: a step costs with the orbit's bits, and a headset's cores are several times
        // slower)
        if let (Some(before), Some(after)) = (orbit_before, self.references.job.as_ref().map(|job| job.values.len()))
            && after > before
        {
            let fits = (after - before) as f64 * ORBIT_BUDGET / began.elapsed().as_secs_f64().max(1e-9);
            self.orbit_steps = ((0.5 * (self.orbit_steps as f64 + fits)) as usize).clamp(ORBIT_STEPS_LEAST, ORBIT_STEPS);
        }
        let Some(reference) = self.references.reference.as_ref() else { return };
        let (searching, job) = (self.references.search.is_some(), self.references.job.is_some());
        let (counts, worst) = (&mut self.counts, &mut self.worst);
        match change {
            Some(Handover::Replaced) => {
                let mut drawn = Drawn::new(reference);
                if self.skip_ahead {
                    drawn.update_skip(&reference.values, log2_uph, true);
                }
                (self.drawn, self.next) = (Some(drawn), None);
                if counts.replaced > 0 {
                    worst.replaced.add(began.elapsed().as_secs_f64());
                }
                (counts.replaced, counts.drawn) = (counts.replaced + 1, counts.drawn + 1);
                return;
            }
            Some(Handover::Taken) => {
                // (this frame iterated its orbit's last steps: its drawing begins next frame, or once the one under
                // way is drawn)
                match self.next.as_mut() {
                    Some(Next::Making { then, .. }) => *then = true,
                    _ => self.next = Some(Next::Wanted),
                }
                counts.taken += 1;
                worst.orbit.add(began.elapsed().as_secs_f64());
                return;
            }
            None if had_job => {
                counts.dropped += u64::from(!job);
                worst.orbit.add(began.elapsed().as_secs_f64());
            }
            None if had_search || searching || job => {
                // (a search begun and done in one frame leaves only its orbit)
                counts.searches += u64::from(!had_search);
                counts.found += u64::from(job);
                worst.search.add(began.elapsed().as_secs_f64());
            }
            None => {}
        }
        // A piece of the next reference's drawing, or else of the tables for a new scale
        let piece = Instant::now();
        match self.next.take() {
            Some(Next::Wanted) => {
                let (drawn, values) = (Drawn::new(reference), reference.values.clone());
                self.next = Some(Next::Making { drawn, values, then: false });
                worst.next.add(piece.elapsed().as_secs_f64());
            }
            Some(Next::Making { mut drawn, values, then }) => {
                if !self.skip_ahead || drawn.update_skip(&values, log2_uph, false) != Tables::Making {
                    (self.drawn, counts.drawn) = (Some(drawn), counts.drawn + 1);
                    self.next = then.then_some(Next::Wanted);
                } else {
                    self.next = Some(Next::Making { drawn, values, then });
                }
                worst.next.add(piece.elapsed().as_secs_f64());
            }
            None => {
                if self.skip_ahead
                    && let Some(drawn) = self.drawn.as_mut()
                    && drawn.update_skip(&reference.values, log2_uph, false) != Tables::Kept
                {
                    worst.tables.add(piece.elapsed().as_secs_f64());
                }
            }
        }
    }

    /// The shader for the palette and filaments set put on the floor's material (both passes draw with it), made the
    /// first time it's wanted
    fn show_look(&mut self) {
        if self.shown_look == Some(self.look) {
            return;
        }
        let (look, began) = (self.look, Instant::now());
        let shader = match self.shaders.iter().find(|(made, _)| *made == look) {
            Some((_, shader)) => shader.clone(),
            None => {
                let mut shader = Shader::new_gd();
                shader.set_code(&shader_code(look));
                self.shaders.push((look, shader.clone()));
                shader
            }
        };
        if let Some(material) = self.material.as_mut() {
            material.set_shader(&shader);
            let c = self.fog_color;
            material.set_shader_parameter("fog_color", &Vector3::new(c[0] as f32, c[1] as f32, c[2] as f32).to_variant());
        }
        // (the map's own look, at its load, isn't a change)
        if self.shown_look.is_some() {
            self.worst.look.add(began.elapsed().as_secs_f64());
        }
        self.shown_look = Some(look);
    }

    /// The floor placed under the camera shown and its shader's values for this frame
    fn draw(&mut self) {
        let (Some(mapping), Some(drawn)) = (self.mapping.as_ref(), self.drawn.as_ref()) else { return };
        let pose = self.drone.shown();
        let height = pose.position[2];
        let resolution = self.auto.current(self.resolution, self.auto_resolution);
        self.auto.drawn(self.resolution, self.auto_resolution);
        self.drawn_resolution = resolution;
        // The pass's picture: the view's lens (or a test's) at a share of its pixels
        let lens = self.lens();
        self.pass = lens.as_ref().filter(|_| resolution < 1.0 && height > 0.0).map(|lens| {
            let (across, up) = self.low_lens.map_or((lens.across, lens.up), |(across, up, _)| (across, up));
            let pixels = |tangent: f64| ((2.0 * tangent * lens.pixels * resolution).round() as i32).clamp(1, 8192);
            Pass { size: Vector2i::new(pixels(across), pixels(up)), up }
        });
        // What a pixel right under the camera covers (the least any does): the camera height times a pixel's angle
        // (the pass's, if the floor is drawn through it), along both axes as fwidth() measures it
        let pixel_angle = match (self.pass.as_ref(), lens.as_ref()) {
            (Some(pass), _) => 2.0 * pass.up / pass.size.y as f64,
            (None, Some(lens)) => 1.0 / lens.pixels,
            (None, None) => 0.001,
        };
        let skip_ahead = self.skip_ahead;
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
        let from_reference = here.minus_scaled(&drawn.c, exponent);
        let mut set = |name: &str, value: Variant| material.set_shader_parameter(name, &value);
        set("camera_from_reference", Vector2::new(from_reference[0] as f32, from_reference[1] as f32).to_variant());
        set("units_per_height", (units_scaled as f32).to_variant());
        set("scale_exponent", (exponent.clamp(-(1 << 30), 1 << 30) as i32).to_variant());
        set("pixel_ref", ((std::f64::consts::SQRT_2 * pixel_angle * units_scaled) as f32).to_variant());
        set("max_iterations", (self.max_iterations as i32).to_variant());
        set("min_iterations", (self.iterations as i32).to_variant());
        set("iterations_per_decade", (self.iterations_per_decade as f32).to_variant());
        set("orbit_length", (drawn.length as i32).to_variant());
        let skip = drawn.skip.as_ref().filter(|skip| skip_ahead && skip.levels > 0);
        set("skip_levels", (skip.map_or(0, |skip| skip.levels) as i32).to_variant());
        if let Some((skip, ab, log_r)) = skip.and_then(|skip| Some((skip, skip.ab.as_ref()?, skip.log_r.as_ref()?))) {
            set("skip_count", (skip.count as i32).to_variant());
            set("skip_span", (skip.span as i32).to_variant());
            set("skip_c_max2", (ldexp(skip.c_max, -exponent).powi(2) as f32).to_variant());
            set("skip_max_log_r", (skip.max_log_r as f32).to_variant());
            set("skip_ab", ab.to_variant());
            set("skip_log_r", log_r.to_variant());
        }
        set("fog_heights", ((self.fog * pose.scale * self.drone.lens_clip() / height) as f32).to_variant());
        if let Some(texture) = drawn.texture.as_ref() {
            set("orbit", texture.to_variant());
        }
        // The rainbow's: where in its cycle the palette is now, by the clock as the add-on's (time.time()); a
        // follower's by its pilot's (follow()), so its colors are the pilot's at the same moment of the flight
        if !self.following {
            self.clock = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64());
        }
        set("color_phase", ((self.clock * self.color_speed).rem_euclid(1.0) as f32).to_variant());
        set("color_density", (self.color_density as f32).to_variant());
        set("filament_glow", (self.filament_glow as f32).to_variant());
    }

    /// The lower resolution pass turned on or off for this frame, its viewport sized for its picture
    fn place_low(&mut self) {
        let (Some(low), Some(floor), Some(material), Some(composite)) =
            (self.low.as_mut(), self.floor.as_mut(), self.material.as_ref(), self.composite.as_ref())
        else {
            return;
        };
        let on = self.pass.is_some();
        if on != self.low_on {
            floor.set_material_override(if on { composite } else { material });
            low.set_update_mode(if on { UpdateMode::ALWAYS } else { UpdateMode::DISABLED });
            self.low_on = on;
        }
        if let Some(pass) = self.pass.as_ref().filter(|pass| low.get_size() != pass.size) {
            low.set_size(pass.size);
        }
    }

    /// The lens of the view drawn to. A headset's: wide enough for both eyes' sides (and the head free to turn a
    /// little), its eye's pixels over the tangents they span (both as the Earth's view() takes them).
    fn lens(&self) -> Option<Lens> {
        if let Some(size) = headset_size() {
            let (across, up) = HEADSET_TANGENTS;
            return (size.y >= 1.0).then(|| Lens { across, up, pixels: 0.5 * size.y as f64 / HEADSET_HALF_HEIGHT });
        }
        let viewport = self.base().get_viewport()?;
        let camera: Gd<Camera3D> = viewport.get_camera_3d()?;
        let size = viewport.get_visible_rect().size;
        if !(size.x >= 1.0 && size.y >= 1.0) {
            return None;
        }
        let (half, aspect) = ((0.5 * camera.get_fov() as f64).to_radians().tan(), (size.x / size.y) as f64);
        // (fly.gd keeps the lens's width: the field of view is across)
        let (across, up) = if camera.get_keep_aspect_mode() == KeepAspect::WIDTH { (half, half / aspect) } else { (half * aspect, half) };
        Some(Lens { across, up, pixels: 0.5 * size.y as f64 / up })
    }

    /// A frame of dt: Select Nearest's selection, then the drone flown by the raw axes and the keyboard's overrides
    /// (Drone::frame()) over the floor
    fn fly_frame(&mut self, axes: &[f64], keys: &BTreeMap<String, f64>, dt: f64) {
        self.selected.nearest(&mut self.live);
        let Ok(flight) = self.live.flight.as_ref() else { return };
        let mut around = Around { keep: self.drone.features.clip_start * CLIP_CORNER, selected: self.selected.on };
        self.drone.frame(flight, &flight.features, axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
    }

    /// What the floor's colors are drawn by besides the pose and the world (the panel's Mandelbrot section but its
    /// resolution and skip-ahead, which are each host's own to keep its frame rate by): the palette, its filaments,
    /// and its cycling: color cycles an iteration, palettes a second, and while the rainbow moves the clock it last
    /// moved by (draw()). Still colors have no clock (null), so a state held still is the same text frame after frame.
    fn look_state(&self) -> Value {
        let moving = self.look.rainbow && self.color_speed != 0.0;
        serde_json::json!({
            "palette": if self.look.rainbow { "rainbow" } else { "earth" },
            "smooth_filaments": self.look.smooth_filaments, "filament_glow": drone::exact(self.filament_glow),
            "color_density": drone::exact(self.color_density), "color_speed": drone::exact(self.color_speed),
            "clock": moving.then(|| drone::exact(self.clock)),
        })
    }

    /// follow(), its errors as text
    fn follow_state(&mut self, text: &str) -> Result<(), String> {
        let state = drone::read_state(text, "mandelbrot", &self.name)?;
        let world = state.get("world").filter(|w| w.is_object()).ok_or("no world")?;
        // (read only when it's another, at the pilot's loops: the state's text of it is compared as it is, and a
        // center thousands of digits long isn't read every frame)
        if self.world_state.get() != Some(world) {
            let mapping = mapping_of(world).map_err(|e| format!("a world unread: {e}"))?;
            self.world_state = OnceCell::from(world_of(&mapping));
            self.mapping = Some(mapping);
        }
        self.drone.follow(state.get("drone").ok_or("no drone")?)?;
        let look = state.get("look").filter(|l| l.is_object()).ok_or("no look")?;
        let palette = look.get("palette").and_then(|p| p.as_str()).ok_or("look: no palette")?;
        let smooth = look.get("smooth_filaments").and_then(|s| s.as_bool()).ok_or("look: no smooth_filaments")?;
        self.look = Look { rainbow: palette != "earth", smooth_filaments: smooth };
        self.filament_glow = drone::float(look, "filament_glow")?;
        self.color_density = drone::float(look, "color_density")?;
        self.color_speed = drone::float(look, "color_speed")?;
        // (no clock: the colors are still, at any clock)
        if look.get("clock").is_some_and(|c| !c.is_null()) {
            self.clock = drone::float(look, "clock")?;
        }
        self.following = true;
        self.selected.follow(&mut self.live, &state);
        Ok(())
    }
}

#[godot_api]
impl ErMandelbrot {
    /// The drone flown for dt by the controller's raw axes and the keyboard's overrides (ErSurfaceMap.fly_controls());
    /// a follower's never (follow())
    #[func]
    fn fly_controls(&mut self, axes: PackedFloat64Array, keys: VarDictionary, dt: f64) {
        if !self.frozen && !self.following {
            self.fly_frame(axes.as_slice(), &overrides(&keys), dt);
        }
    }

    /// Free flight: the camera moved by delta (Godot's axes, meters), then a frame of dt with the controls at rest
    #[func]
    fn fly(&mut self, delta: Vector3, dt: f64) {
        if !self.frozen && !self.following {
            self.drone.moved(map_axes(delta));
            self.fly_frame(&[], &BTreeMap::new(), dt);
        }
    }

    /// The flight as drawn now, for a follower (the spectator view): one line of JSON (drone::flight_state()'s frame),
    /// its world the mapping from the drone's space to the set (world_of(): exact, written out only when it changes),
    /// its selection the map's name while the floor is selected, and beside the frame the look its colors were drawn by
    /// (look_state())
    #[func]
    fn flight_state(&self) -> GString {
        let Some(mapping) = self.mapping.as_ref() else { return GString::new() };
        let world = self.world_state.get_or_init(|| world_of(mapping)).clone();
        let selected = self.selected.name(&self.name);
        let mut state = drone::state_frame("mandelbrot", &self.name, &self.drone, world, selected);
        state["look"] = self.look_state();
        GString::from(state.to_string().as_str())
    }

    /// The floor made to follow a pilot's flight state (flight_state()'s, the pilot's each frame): "" if it's taken,
    /// else what's wrong with it. In the pilot's world (the mapping, read only when it's another), the drone held at
    /// the pilot's pose (drone::Drone::follow()), with the pilot's look and clock, so the colors at a moment are the
    /// pilot's, and the floor selected as the pilot's is (its scaling config applied as a click applies it); from then
    /// on nothing flies the drone here and the world never scales on its own. The references are this host's: searched
    /// for round the point below as ever, the next orbit iterated within this host's budget.
    #[func]
    fn follow(&mut self, state: GString) -> GString {
        GString::from(self.follow_state(&state.to_string()).err().unwrap_or_default().as_str())
    }

    /// Right before a frame is drawn (the rendering server's frame_pre_draw), once every node has moved the view's
    /// camera: the lower resolution pass's camera put where the view's is (a headset's: its head), with the pass's
    /// lens, the pass's floor where the view's is, and the composite told where the pass's camera sees each point of
    /// the floor. Straight to the rendering server: the nodes' own transforms would only reach it a frame late from
    /// here.
    #[func]
    fn sync_low(&mut self) {
        if !self.low_on {
            return;
        }
        let Some(camera) = self.base().get_viewport().and_then(|viewport| viewport.get_camera_3d()) else { return };
        let (Some(pass), Some(eye), Some(floor), Some(low_floor), Some(composite)) =
            (self.pass.as_ref(), self.low_camera.as_mut(), self.floor.as_ref(), self.low_floor.as_ref(), self.composite.as_mut())
        else {
            return;
        };
        // (the viewport's shape gives the lens its width)
        eye.set_keep_aspect_mode(KeepAspect::HEIGHT);
        eye.set_fov((2.0 * pass.up.atan()).to_degrees() as f32);
        eye.set_near(camera.get_near());
        eye.set_far(camera.get_far());
        let on_floor = floor.get_global_transform();
        let mut from = camera.get_global_transform();
        if let Some((.., aside)) = self.low_lens {
            from.origin += from.basis * aside * on_floor.basis.col_a().length();
        }
        let mut server = RenderingServer::singleton();
        server.camera_set_transform(eye.get_camera_rid(), from);
        server.instance_set_transform(low_floor.get_instance(), on_floor);
        let low_from_floor = eye.get_camera_projection() * Projection::from(from.affine_inverse() * on_floor);
        composite.set_shader_parameter("low_from_floor", &low_from_floor.to_variant());
    }

    /// The share of the view's pixels the floor is worked out at (1: every pixel, no pass), and whether it adjusts
    /// itself to the frame rate under that
    #[func]
    fn set_resolution(&mut self, share: f64, auto: bool) {
        (self.resolution, self.auto_resolution) = (share, auto);
    }

    #[func]
    fn set_skip_ahead(&mut self, on: bool) {
        self.skip_ahead = on;
    }

    /// One of the floor's own settings (the settings' "mandelbrot" group) taken up as it is now: only the one that
    /// changed, so what a test's arguments set stays (--resolution=, --skip-ahead=)
    fn apply_own(&mut self, prop: &str) {
        let Some(own) = self.live.settings.get("mandelbrot").cloned() else { return };
        let number = |name: &str, now: f64| own.get(name).and_then(|x| x.as_f64()).unwrap_or(now);
        let flag = |name: &str, now: bool| own.get(name).and_then(|x| x.as_bool()).unwrap_or(now);
        match prop {
            "palette" => self.look.rainbow = own.get("palette").and_then(|p| p.as_str()).is_some_and(|p| p != "earth"),
            "color_density" => self.color_density = number("color_density", self.color_density),
            "color_speed" => self.color_speed = number("color_speed", self.color_speed),
            "filament_glow" => self.filament_glow = number("filament_glow", self.filament_glow),
            "smooth_filaments" => self.look.smooth_filaments = flag("smooth_filaments", self.look.smooth_filaments),
            "resolution" => self.resolution = (number("resolution", 100.0 * self.resolution) / 100.0).clamp(0.05, 1.0),
            "auto_resolution" => self.auto_resolution = flag("auto_resolution", self.auto_resolution),
            "skip_ahead" => self.skip_ahead = flag("skip_ahead", self.skip_ahead),
            _ => {}
        }
    }

    /// The palette ("earth", or any other name for the rainbow, as the add-on's setting)
    #[func]
    fn set_palette(&mut self, palette: GString) {
        self.look.rainbow = palette.to_string() != "earth";
    }

    /// The rainbow's color of filaments and bands finer than a pixel (its gray, 0, to white, 1), and whether filaments
    /// are told by the distance estimate
    #[func]
    fn set_filaments(&mut self, glow: f64, smooth: bool) {
        (self.filament_glow, self.look.smooth_filaments) = (glow, smooth);
    }

    /// The rainbow's color cycles an iteration and palettes a second
    #[func]
    fn set_colors(&mut self, density: f64, speed: f64) {
        (self.color_density, self.color_speed) = (density, speed);
    }

    /// The references as they are (a test's): what they've done (each count), what's under way (the next reference's
    /// drawing being made among it), the reference's length and bits, and for each kind of frame (Worst) the worst
    /// time it took (ms), how many there were and how many took over a millisecond
    #[func]
    fn reference_state(&self) -> VarDictionary {
        let mut state = VarDictionary::new();
        let r = &self.references;
        let (c, w) = (&self.counts, &self.worst);
        for (name, count) in [("replaced", c.replaced), ("taken", c.taken), ("dropped", c.dropped), ("searches", c.searches), ("found", c.found), ("drawn", c.drawn)] {
            state.set(name, count as i64);
        }
        state.set("searching", r.search.is_some());
        state.set("job", r.job.is_some());
        state.set("making", self.next.is_some());
        state.set("job_needed", r.job_needed);
        if let Some(reference) = r.reference.as_ref() {
            state.set("length", reference.values.len() as i64);
            state.set("escaped", reference.escaped);
            state.set("bits", reference.c.bits);
        }
        for (name, timing) in [("tick", w.tick), ("search", w.search), ("orbit", w.orbit), ("replaced", w.replaced), ("next", w.next), ("tables", w.tables), ("look", w.look)] {
            state.set(format!("worst_{name}_ms").as_str(), 1000.0 * timing.worst);
            state.set(format!("{name}_frames").as_str(), timing.frames as i64);
            state.set(format!("{name}_over_1ms").as_str(), timing.over as i64);
        }
        state
    }

    /// A test's: the lower resolution pass taken through a lens of its own (the tangents of its half angles across and
    /// up) from a camera aside of the view's (camera heights, along the camera's axes), as a headset's pass is taken
    /// from between its eyes; tangents of 0 for the view's own lens again
    #[func]
    fn set_low_lens(&mut self, across: f64, up: f64, aside: Vector3) {
        self.low_lens = (across > 0.0 && up > 0.0).then_some((across, up, aside));
    }

    /// A test's: the drone held where it is (true), so every frame draws the same view
    #[func]
    fn set_frozen(&mut self, on: bool) {
        self.frozen = on;
    }

    /// A test's: the references held as they are (true: no search, no orbit iterated, the reference drawn by kept),
    /// so the frame a hand-over comes in is known
    #[func]
    fn set_references_held(&mut self, on: bool) {
        self.references_held = on;
    }

    /// The click pressed (the add-on's click()): the floor selected if the view points at it (a ray from the camera,
    /// sphere traced by the height over it, meets it within the clip end), its scaling config applied again; at the
    /// sky, nothing selected. A follower's selection is its pilot's (follow()): nothing.
    #[func]
    fn select_center(&mut self) {
        let Ok(flight) = self.live.flight.as_ref() else { return };
        if self.following {
            return;
        }
        let (from, way) = (self.drone.shown().position, self.drone.view(Some(flight)));
        let hit = ray_meets(from, way, self.drone.features.clip_end, |p| Some(p[2]));
        self.selected.click(&mut self.live, hit);
    }

    /// The click let go (the add-on's click(), released): with Auto Deselect, the floor let go and the scene's default
    /// config applied; a follower's, nothing
    #[func]
    fn click_released(&mut self) {
        if !self.following {
            self.selected.release(&mut self.live);
        }
    }

    /// The selected object's name: the map's while the floor is selected, else ""
    #[func]
    fn selected_name(&self) -> GString {
        GString::from(self.selected.name(&self.name).unwrap_or_default())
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
        if result.is_ok() && group.to_string() == "mandelbrot" {
            self.apply_own(&prop.to_string());
        }
        GString::from(result.err().unwrap_or_default().as_str())
    }

    #[func]
    fn hud(&self) -> VarDictionary {
        self.live.flight.as_ref().map(|f| crate::drone::hud_dictionary(f, &f.features, &self.drone)).unwrap_or_default()
    }

    /// What the HUD's horizon is level with (Godot's axes; zero while hidden): the point below, else with the floor let
    /// go the drone's gravity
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
        let target = self.selected.on.then_some((below, Some(below)));
        self.drone.horizon_down(flight, &flight.features, target, e).map_or(Vector3::ZERO, godot_axes)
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
        self.drone.fog_distance(self.fog)
    }

    #[func]
    fn readouts(&self) -> GString {
        GString::from(self.live.flight.as_ref().map(|f| self.drone.readouts(f)).unwrap_or_default().as_str())
    }

    #[func]
    fn stats(&self) -> GString {
        let ms = if self.ticks > 0 { 1000.0 * self.spent / self.ticks as f64 } else { 0.0 };
        let reference = self.references.reference.as_ref().map_or(String::from("no reference"), |r| {
            format!("reference {} long{} at {} bits", r.values.len(), if r.escaped { " (escaped)" } else { "" }, r.c.bits)
        });
        let c = &self.counts;
        let under_way = match (self.references.search.is_some(), self.references.job.is_some()) {
            (true, _) => " (searching)",
            (_, true) => " (one under way)",
            _ => "",
        };
        GString::from(
            format!(
                "zoom 1e{:.1}, {} iterations, {}{}, resolution {:.2}{}, skip-ahead {}, {reference}, {} orbits ({} at once, {} taken of {} searches){under_way}, {} loops, height {:.3e}, drone x{:.3e}, tick {:.2} ms, worst tick {:.2} ms",
                self.zoom_log10,
                self.max_iterations,
                if self.look.rainbow { "rainbow" } else { "earth" },
                if self.look.smooth_filaments { " smooth" } else { "" },
                self.drawn_resolution,
                if self.auto_resolution { " auto" } else { "" },
                self.drawn.as_ref().and_then(|d| d.skip.as_ref()).filter(|_| self.skip_ahead).map_or(String::from("off"), |s| format!("{} levels", s.levels)),
                c.replaced + c.taken,
                c.replaced,
                c.taken,
                c.searches,
                self.loops,
                self.drone.pose.position[2],
                self.drone.pose.scale,
                ms,
                1000.0 * self.worst.tick.worst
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
