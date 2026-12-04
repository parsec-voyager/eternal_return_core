//! A tile's content decoded (the add-on's tiles3d.decode_content()): a binary glTF (glb, or 3D Tiles 1.0's b3dm around
//! one) as its center (ECEF, float64 meters) and, per part (a glTF primitive), its vertices in float32 meters from
//! the center, texture coordinates, triangles and texture's pixels with their smaller copies (mipmaps), ready for a
//! host's GPU. Made on the loader's threads.
//!
//! Google's tiles (seen 2026-12): one mesh of one primitive, POSITION float32 and TEXCOORD_0 float32, indices uint8
//! or uint16, a 256 x 256 baseline JPEG, KHR_materials_unlit, the node's matrix the y-up turn and the tile's ECEF
//! place, asset.copyright the data's providers. Draco-compressed primitives (KHR_draco_mesh_compression) aren't read:
//! Google serves its tiles decoded.

use crate::geo::{IDENTITY, M4, V3, length, matrix_from_columns, multiply, sub, transform_point};
use serde_json::Value;

/// glTF is y-up, 3D Tiles z-up: a glTF's (x, y, z) is the tile's (x, -z, y) (3D Tiles' "glTF transforms")
const Y_UP: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// A texture: RGBA8, rows top down, its width and height, then each smaller copy after it (halved down to 1 x 1)
#[derive(Debug, Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub positions: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub pixels: Option<Pixels>,
}

#[derive(Debug, Clone)]
pub struct Content {
    pub center: V3,
    pub radius: f64,
    pub parts: Vec<Part>,
    pub copyright: String,
}

impl Content {
    /// Bytes of it kept: the vertices and triangles (here and on the GPU) and the textures
    pub fn bytes(&self) -> usize {
        self.parts
            .iter()
            .map(|p| 2 * (p.positions.len() * 12 + p.triangles.len() * 12) + p.uv.len() * 8 + p.pixels.as_ref().map_or(0, |x| x.rgba.len()))
            .sum()
    }
}

/// The most elements an accessor may claim (Google's tiles have a few thousand vertices)
const MOST_ELEMENTS: usize = 1 << 24;

fn u32_at(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "a glTF cut short".to_string())
}

/// A binary glTF's JSON and binary chunk; b3dm unwrapped first, with its RTC_CENTER
fn read_glb(data: &[u8]) -> Result<(Value, &[u8], Option<V3>), String> {
    let mut view = data;
    let mut rtc = None;
    if view.get(..4) == Some(b"b3dm") {
        let length = u32_at(view, 8)? as usize;
        let (ft_json, ft_bin, bt_json, bt_bin) =
            (u32_at(view, 12)? as usize, u32_at(view, 16)? as usize, u32_at(view, 20)? as usize, u32_at(view, 24)? as usize);
        if ft_json > 0 {
            let table: Value = serde_json::from_slice(view.get(28..28 + ft_json).ok_or("a b3dm cut short")?)
                .map_err(|e| format!("a b3dm's feature table: {e}"))?;
            rtc = table.get("RTC_CENTER").and_then(|c| Some([c.get(0)?.as_f64()?, c.get(1)?.as_f64()?, c.get(2)?.as_f64()?]));
        }
        view = view.get(28 + ft_json + ft_bin + bt_json + bt_bin..length.min(view.len())).ok_or("a b3dm cut short")?;
    }
    if view.get(..4) != Some(b"glTF") || u32_at(view, 4)? != 2 {
        return Err("not a glTF 2 binary".into());
    }
    let length = (u32_at(view, 8)? as usize).min(view.len());
    let (mut offset, mut gltf, mut binary): (usize, Option<Value>, &[u8]) = (12, None, &[]);
    while offset + 8 <= length {
        let (chunk_length, chunk_type) = (u32_at(view, offset)? as usize, u32_at(view, offset + 4)?);
        let chunk = view.get(offset + 8..offset + 8 + chunk_length).ok_or("a glTF chunk cut short")?;
        match chunk_type {
            0x4E4F534A => gltf = Some(serde_json::from_slice(chunk).map_err(|e| format!("a glTF's JSON: {e}"))?),
            0x004E4942 => binary = chunk,
            _ => {}
        }
        offset += 8 + chunk_length;
    }
    let gltf = gltf.ok_or("a glTF without JSON")?;
    if rtc.is_none() {
        rtc = gltf
            .pointer("/extensions/CESIUM_RTC/center")
            .and_then(|c| Some([c.get(0)?.as_f64()?, c.get(1)?.as_f64()?, c.get(2)?.as_f64()?]));
    }
    Ok((gltf, binary, rtc))
}

fn uint(value: &Value, name: &str) -> Option<usize> {
    value.get(name).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// An accessor's values as f64s, `width` to an element (normalized integers as floats)
fn accessor(gltf: &Value, binary: &[u8], index: usize) -> Result<(Vec<f64>, usize), String> {
    let a = gltf.pointer(&format!("/accessors/{index}")).ok_or("a missing accessor")?;
    let width = match a.get("type").and_then(|t| t.as_str()) {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        Some("VEC4") => 4,
        Some("MAT4") => 16,
        _ => return Err("an accessor of an unknown type".into()),
    };
    let component = uint(a, "componentType").ok_or("an accessor without a component type")?;
    let size = match component {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return Err("an accessor of an unknown component type".into()),
    };
    let count = uint(a, "count").ok_or("an accessor without a count")?;
    // (a count no tile has: a broken file's mustn't be allocated for, nor wrap the sums below)
    if count > MOST_ELEMENTS {
        return Err("an accessor of more elements than any tile has".into());
    }
    let Some(view) = uint(a, "bufferView") else { return Ok((vec![0.0; count * width], width)) };
    let view = gltf.pointer(&format!("/bufferViews/{view}")).ok_or("a missing buffer view")?;
    if uint(view, "buffer").unwrap_or(0) != 0 {
        return Err("a glTF with external buffers".into());
    }
    let start = uint(view, "byteOffset").unwrap_or(0) + uint(a, "byteOffset").unwrap_or(0);
    let stride = uint(view, "byteStride").filter(|s| *s > 0).unwrap_or(size * width);
    let normalized = a.get("normalized").and_then(|n| n.as_bool()).unwrap_or(false);
    let last = stride
        .checked_mul(count.saturating_sub(1))
        .and_then(|x| x.checked_add(start))
        .and_then(|x| x.checked_add(size * width))
        .ok_or("an accessor whose place overflows")?;
    if count > 0 && last > binary.len() {
        return Err("an accessor past its buffer's end".into());
    }
    let mut out = Vec::with_capacity(count * width);
    for i in 0..count {
        for k in 0..width {
            let at = start + i * stride + k * size;
            let b = &binary[at..at + size];
            let x = match component {
                5120 => (b[0] as i8) as f64,
                5121 => b[0] as f64,
                5122 => i16::from_le_bytes([b[0], b[1]]) as f64,
                5123 => u16::from_le_bytes([b[0], b[1]]) as f64,
                5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
            };
            out.push(if normalized {
                match component {
                    5120 => (x / 127.0).max(-1.0),
                    5121 => x / 255.0,
                    5122 => (x / 32767.0).max(-1.0),
                    5123 => x / 65535.0,
                    _ => x,
                }
            } else {
                x
            });
        }
    }
    Ok((out, width))
}

/// A glTF node's local matrix (its matrix, or translation, rotation and scale)
fn node_matrix(node: &Value) -> M4 {
    let list = |name: &str| -> Vec<f64> {
        node.get(name).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default()
    };
    if let Some(m) = matrix_from_columns(&list("matrix")) {
        return m;
    }
    let mut m = IDENTITY;
    let r = list("rotation");
    let (x, y, z, w) = if r.len() == 4 { (r[0], r[1], r[2], r[3]) } else { (0.0, 0.0, 0.0, 1.0) };
    let rotation = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let s = list("scale");
    let scale = if s.len() == 3 { [s[0], s[1], s[2]] } else { [1.0; 3] };
    let t = list("translation");
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = rotation[i][j] * scale[j];
        }
        m[i][3] = t.get(i).copied().unwrap_or(0.0);
    }
    m
}

/// Each mesh the glTF's scene draws, with its node's matrix (glTF coordinates)
fn mesh_instances(gltf: &Value) -> Vec<(M4, &Value)> {
    static EMPTY: Vec<Value> = Vec::new();
    let nodes = gltf.get("nodes").and_then(|n| n.as_array()).unwrap_or(&EMPTY);
    let meshes = gltf.get("meshes").and_then(|n| n.as_array()).unwrap_or(&EMPTY);
    if nodes.is_empty() {
        return meshes.iter().map(|m| (IDENTITY, m)).collect();
    }
    let children = |n: &Value| -> Vec<usize> {
        n.get("children").and_then(|c| c.as_array()).map(|c| c.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default()
    };
    let scene = uint(gltf, "scene").unwrap_or(0);
    let roots: Vec<usize> = match gltf.pointer(&format!("/scenes/{scene}/nodes")).and_then(|n| n.as_array()) {
        Some(list) => list.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect(),
        None => {
            let under: Vec<usize> = nodes.iter().flat_map(children).collect();
            (0..nodes.len()).filter(|i| !under.contains(i)).collect()
        }
    };
    let mut out = Vec::new();
    let mut stack: Vec<(usize, M4)> = roots.into_iter().map(|i| (i, IDENTITY)).collect();
    // (a node met more often than there are nodes is a loop: a broken file)
    let mut met = 0;
    while let Some((i, parent)) = stack.pop() {
        met += 1;
        let Some(node) = nodes.get(i).filter(|_| met <= 4 * nodes.len() + 16) else { continue };
        let matrix = multiply(&parent, &node_matrix(node));
        if let Some(mesh) = uint(node, "mesh").and_then(|m| meshes.get(m)) {
            out.push((matrix, mesh));
        }
        stack.extend(children(node).into_iter().map(|c| (c, matrix)));
    }
    out
}

/// A primitive's base color texture: (its image's bytes, its texture coordinate set, KHR_texture_transform)
fn base_color_image<'a>(gltf: &'a Value, binary: &'a [u8], primitive: &Value) -> Option<(&'a [u8], usize, Option<&'a Value>)> {
    let material = gltf.pointer(&format!("/materials/{}", uint(primitive, "material")?))?;
    let info = material.pointer("/pbrMetallicRoughness/baseColorTexture")?;
    let texture = gltf.pointer(&format!("/textures/{}", uint(info, "index")?))?;
    let image = gltf.pointer(&format!("/images/{}", uint(texture, "source")?))?;
    let view = gltf.pointer(&format!("/bufferViews/{}", uint(image, "bufferView")?))?;
    let start = uint(view, "byteOffset").unwrap_or(0);
    let data = binary.get(start..start.checked_add(uint(view, "byteLength")?)?)?;
    Some((data, uint(info, "texCoord").unwrap_or(0), info.pointer("/extensions/KHR_texture_transform")))
}

/// An image's smaller copies after it: each half the last one's size (at least 1), each pixel its 2 x 2's average
fn with_mipmaps(mut rgba: Vec<u8>, width: u32, height: u32) -> Vec<u8> {
    let (mut w, mut h, mut start) = (width as usize, height as usize, 0usize);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            let (y0, y1) = ((2 * y).min(h - 1), (2 * y + 1).min(h - 1));
            for x in 0..nw {
                let (x0, x1) = ((2 * x).min(w - 1), (2 * x + 1).min(w - 1));
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| rgba[start + (yy * w + xx) * 4 + c] as u32;
                    next.push(((at(x0, y0) + at(x1, y0) + at(x0, y1) + at(x1, y1) + 2) / 4) as u8);
                }
            }
        }
        start = rgba.len();
        rgba.extend_from_slice(&next);
        (w, h) = (nw, nh);
    }
    rgba
}

/// A JPEG's pixels (RGBA8, rows top down) with their smaller copies
pub fn decode_image(data: &[u8]) -> Result<Pixels, String> {
    let Pixels { width, height, rgba } = decode_jpeg(data)?;
    Ok(Pixels { width, height, rgba: with_mipmaps(rgba, width, height) })
}

/// A JPEG's pixels alone (RGBA8, rows top down): a sphere map's planet's tiles (the Godot host's planet.rs), which are
/// drawn without smaller copies, the level of a tile pyramid being picked per pixel instead
pub fn decode_jpeg(data: &[u8]) -> Result<Pixels, String> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(data, options);
    let rgba = decoder.decode().map_err(|e| format!("a tile's texture: {e}"))?;
    let info = decoder.info().ok_or("a tile's texture without a size")?;
    let (width, height) = (info.width as u32, info.height as u32);
    if rgba.len() != (width * height * 4) as usize {
        return Err("a tile's texture of another size than it says".into());
    }
    Ok(Pixels { width, height, rgba })
}

/// A tile's glTF (glb or b3dm) as Content; transform: its node's in the tileset, if it has one
pub fn decode_content(data: &[u8], transform: Option<&M4>) -> Result<Content, String> {
    let (gltf, binary, rtc) = read_glb(data)?;
    let mut outer = transform.copied().unwrap_or(IDENTITY);
    if let Some(rtc) = rtc {
        let mut moved = IDENTITY;
        for k in 0..3 {
            moved[k][3] = rtc[k];
        }
        outer = multiply(&outer, &moved);
    }
    let outer = multiply(&outer, &Y_UP);
    let copyright = gltf.pointer("/asset/copyright").and_then(|c| c.as_str()).unwrap_or("").to_string();
    // Each piece: its points (ECEF), texture coordinates, triangles and image
    let mut pieces: Vec<(Vec<V3>, Vec<[f32; 2]>, Vec<[u32; 3]>, Option<&[u8]>)> = Vec::new();
    for (matrix, mesh) in mesh_instances(&gltf) {
        let m = multiply(&outer, &matrix);
        for primitive in mesh.get("primitives").and_then(|p| p.as_array()).into_iter().flatten() {
            let Some(position) = primitive.pointer("/attributes/POSITION").and_then(|p| p.as_u64()) else { continue };
            if uint(primitive, "mode").unwrap_or(4) != 4 {
                continue;
            }
            if primitive.pointer("/extensions/KHR_draco_mesh_compression").is_some() {
                return Err("a Draco-compressed tile (not read)".into());
            }
            let image = base_color_image(&gltf, binary, primitive);
            let (values, width) = accessor(&gltf, binary, position as usize)?;
            if width != 3 {
                return Err("positions that aren't three numbers each".into());
            }
            let points: Vec<V3> = values.chunks_exact(3).map(|p| transform_point(&m, [p[0], p[1], p[2]])).collect();
            let uv_name = format!("/attributes/TEXCOORD_{}", image.map_or(0, |i| i.1));
            let mut uv: Vec<[f32; 2]> = match primitive.pointer(&uv_name).and_then(|u| u.as_u64()) {
                Some(index) => {
                    let (values, width) = accessor(&gltf, binary, index as usize)?;
                    if width != 2 {
                        return Err("texture coordinates that aren't two numbers each".into());
                    }
                    values.chunks_exact(2).map(|t| [t[0] as f32, t[1] as f32]).collect()
                }
                None => vec![[0.0, 0.0]; points.len()],
            };
            if uv.len() != points.len() {
                return Err("as many texture coordinates as points, it should be".into());
            }
            if let Some(t) = image.and_then(|i| i.2) {
                let pair = |name: &str, d: [f64; 2]| -> [f64; 2] {
                    t.get(name).and_then(|v| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])).unwrap_or(d)
                };
                let (scale, offset) = (pair("scale", [1.0, 1.0]), pair("offset", [0.0, 0.0]));
                let (s, c) = t.get("rotation").and_then(|r| r.as_f64()).unwrap_or(0.0).sin_cos();
                for q in uv.iter_mut() {
                    let (u, v) = (q[0] as f64 * scale[0], q[1] as f64 * scale[1]);
                    *q = [(c * u + s * v + offset[0]) as f32, (-s * u + c * v + offset[1]) as f32];
                }
            }
            let indices: Vec<u32> = match uint(primitive, "indices") {
                Some(index) => accessor(&gltf, binary, index)?.0.into_iter().map(|x| x as u32).collect(),
                None => (0..points.len() as u32).collect(),
            };
            if indices.iter().any(|i| *i as usize >= points.len()) {
                return Err("a triangle's corner past the points".into());
            }
            let triangles = indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
            pieces.push((points, uv, triangles, image.map(|i| i.0)));
        }
    }
    let (mut least, mut most) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in pieces.iter().flat_map(|piece| piece.0.iter()) {
        for k in 0..3 {
            least[k] = least[k].min(p[k]);
            most[k] = most[k].max(p[k]);
        }
    }
    if !least[0].is_finite() {
        return Ok(Content { center: [0.0; 3], radius: 0.0, parts: Vec::new(), copyright });
    }
    let center = [0.5 * (least[0] + most[0]), 0.5 * (least[1] + most[1]), 0.5 * (least[2] + most[2])];
    let radius = pieces.iter().flat_map(|piece| piece.0.iter()).map(|p| length(sub(*p, center))).fold(0.0, f64::max);
    let mut parts = Vec::with_capacity(pieces.len());
    for (points, uv, triangles, image) in pieces {
        if triangles.is_empty() {
            continue;
        }
        let positions = points.iter().map(|p| [(p[0] - center[0]) as f32, (p[1] - center[1]) as f32, (p[2] - center[2]) as f32]).collect();
        let pixels = image.map(decode_image).transpose()?;
        parts.push(Part { positions, uv, triangles, pixels });
    }
    Ok(Content { center, radius, parts, copyright })
}

/// A binary glTF of one textureless mesh (for tests and synthetic tilesets): its points about `center` (ECEF, the
/// node's matrix carrying the y-up turn and the center as Google's does), its triangles
pub fn encode_glb(center: V3, points: &[V3], triangles: &[[u32; 3]], copyright: &str) -> Vec<u8> {
    let mut binary: Vec<u8> = Vec::new();
    for t in triangles {
        for i in t {
            binary.extend_from_slice(&(*i as u16).to_le_bytes());
        }
    }
    while binary.len() % 4 != 0 {
        binary.push(0);
    }
    let positions_at = binary.len();
    for p in points {
        // As Google's: the points in the tile's own axes, which the node's matrix turns y-up (and the 3D Tiles' own
        // turn back) and moves to the center
        let d = sub(*p, center);
        for x in d {
            binary.extend_from_slice(&(x as f32).to_le_bytes());
        }
    }
    let uv_at = binary.len();
    for k in 0..points.len() {
        for x in [(k % 2) as f32, ((k / 2) % 2) as f32] {
            binary.extend_from_slice(&x.to_le_bytes());
        }
    }
    let gltf = serde_json::json!({
        "asset": {"version": "2.0", "copyright": copyright},
        "accessors": [
            {"bufferView": 0, "componentType": 5123, "count": triangles.len() * 3, "type": "SCALAR"},
            {"bufferView": 1, "componentType": 5126, "count": points.len(), "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": points.len(), "type": "VEC2"}],
        "bufferViews": [
            {"buffer": 0, "byteLength": triangles.len() * 6},
            {"buffer": 0, "byteOffset": positions_at, "byteLength": points.len() * 12},
            {"buffer": 0, "byteOffset": uv_at, "byteLength": points.len() * 8}],
        "buffers": [{"byteLength": binary.len()}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 1, "TEXCOORD_0": 2}, "indices": 0, "mode": 4}]}],
        "nodes": [{"matrix": [1, 0, 0, 0, 0, 0, -1, 0, 0, 1, 0, 0, center[0], center[2], -center[1], 1], "mesh": 0}],
        "scene": 0,
        "scenes": [{"nodes": [0]}],
    });
    let mut json = serde_json::to_vec(&gltf).unwrap_or_default();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut out = Vec::with_capacity(28 + json.len() + binary.len());
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((28 + json.len() + binary.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&(binary.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&binary);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glb_round_trip() {
        let center = [4.0e6, 3.0e6, 4.0e6];
        let points = [[4.0e6, 3.0e6, 4.0e6 + 10.0], [4.0e6 + 100.0, 3.0e6, 4.0e6], [4.0e6, 3.0e6 + 50.0, 4.0e6 - 10.0]];
        let content = decode_content(&encode_glb(center, &points, &[[0, 1, 2]], "Test; Someone"), None).unwrap();
        assert_eq!(content.copyright, "Test; Someone");
        assert_eq!(content.parts.len(), 1);
        let part = &content.parts[0];
        assert_eq!(part.triangles, vec![[0, 1, 2]]);
        for (p, q) in points.iter().zip(&part.positions) {
            for k in 0..3 {
                assert!((content.center[k] + q[k] as f64 - p[k]).abs() < 1e-3);
            }
        }
        assert!(part.pixels.is_none());
    }

    #[test]
    fn mipmaps() {
        let rgba = with_mipmaps(vec![100; 4 * 4 * 2], 4, 2);
        // 4 x 2, 2 x 1, 1 x 1
        assert_eq!(rgba.len(), 4 * (8 + 2 + 1));
        assert!(rgba.iter().all(|x| *x == 100));
    }
}
