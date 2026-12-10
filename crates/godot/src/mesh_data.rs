//! A mesh laid out as Godot's renderer keeps it (the surface data RenderingServer.mesh_get_surface() hands back: its
//! format, its vertex, attribute and index bytes, its bounds), made on any thread and handed to Godot as it is.
//! ArrayMesh.add_surface_from_arrays() makes the same bytes from Godot's arrays on the frame's thread, vertex by vertex:
//! for a smooth map's level (some 300,000 corners) that was 9 to 17 ms of a frame on this Mac (more on a headset's
//! slower cores), where uploading the bytes themselves is a sixth of it. Laid out here, on the builds' threads, the
//! frame's thread only copies and uploads them.
//!
//! A mesh is cut into surfaces of at most CHUNK corners (its polygons whole), so that its indices are 16-bit and so
//! that a big mesh can be uploaded a surface at a time over several frames (Upload).
//!
//! The layout is Godot 4's current one (ARRAY_FLAG_FORMAT_VERSION_2): the vertex buffer the corners' positions (three
//! floats each), then each corner's normal and tangent (two 16-bit octahedral pairs: Godot always stores a tangent
//! with a normal, a default one if it's given none); the attribute buffer each corner's color (four bytes); the
//! indices 16-bit up to 65,536 corners. check() holds it against Godot's own conversion.

use godot::classes::mesh::{ArrayFormat, PrimitiveType};
use godot::classes::{ArrayMesh, RenderingServer};
use godot::prelude::*;

/// The most corners a surface has: as many as 16-bit indices reach (Godot's renderer takes them up to 65,536)
pub const CHUNK: usize = 65536;

/// What every surface here holds: positions, normals (and so tangents), colors and indices, in the current layout
fn format() -> u64 {
    (ArrayFormat::VERTEX | ArrayFormat::NORMAL | ArrayFormat::TANGENT | ArrayFormat::COLOR | ArrayFormat::INDEX).ord()
        | godot::classes::rendering_server::ArrayFormat::FLAG_FORMAT_CURRENT_VERSION.ord()
}

/// A mesh's corners, normals, colors and triangles as they're added (indices from its surface's first corner), and
/// where each surface starts (its first corner and index), laid out by finish()
pub struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[u16; 4]>,
    colors: Vec<[u8; 4]>,
    indices: Vec<u16>,
    starts: Vec<(usize, usize)>,
    /// The most corners a surface is given
    chunk: usize,
}

/// One surface's bytes as Godot keeps them (copied into Godot's arrays on the frame's thread: gdext won't make them
/// on another without its experimental threads)
pub struct Surface {
    vertex: Vec<u8>,
    attribute: Vec<u8>,
    index: Vec<u8>,
    vertices: usize,
    indices: usize,
    aabb: Aabb,
}

/// A mesh's surfaces (none: an empty mesh)
pub struct MeshData {
    pub surfaces: Vec<Surface>,
}

/// Godot's Vector3::octahedron_encode(): a direction folded onto the octahedron and flattened, each coordinate 0 to 1
fn octahedron(n: [f32; 3]) -> [f32; 2] {
    let l = n[0].abs() + n[1].abs() + n[2].abs();
    let n = [n[0] / l, n[1] / l, n[2] / l];
    let sign = |x: f32| if x >= 0.0 { 1.0 } else { -1.0 };
    let o = if n[2] >= 0.0 { [n[0], n[1]] } else { [(1.0 - n[1].abs()) * sign(n[0]), (1.0 - n[0].abs()) * sign(n[1])] };
    [o[0] * 0.5 + 0.5, o[1] * 0.5 + 0.5]
}

/// A 0-to-1 coordinate as Godot stores it in 16 bits (truncated, as its conversion casts it)
fn unorm16(x: f32) -> u16 {
    (x * 65535.0).clamp(0.0, 65535.0) as u16
}

/// Godot's Vector3::normalized()
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let l = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if l == 0.0 {
        return [0.0; 3];
    }
    let l = l.sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

/// A normal and the tangent Godot gives a corner without one (the normal crossed with itself turned, sign +1), as
/// its conversion encodes them (octahedral, the tangent's sign in its second coordinate)
fn normal_tangent(n: Vector3) -> [u16; 4] {
    let normal = octahedron([n.x, n.y, n.z]);
    let u = normalized([n.x, n.y, n.z]);
    let a = [n.z, -n.x, n.y];
    let t = normalized([a[1] * u[2] - a[2] * u[1], a[2] * u[0] - a[0] * u[2], a[0] * u[1] - a[1] * u[0]]);
    let mut tangent = octahedron(t);
    tangent[1] = tangent[1].max(1.0 / 32767.0) * 0.5 + 0.5;
    [unorm16(normal[0]), unorm16(normal[1]), unorm16(tangent[0]), unorm16(tangent[1])]
}

/// A color as Godot stores it: four bytes, each truncated
fn rgba8(c: Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a].map(|x| (x as f64 * 255.0).clamp(0.0, 255.0) as u8)
}

impl Default for MeshBuilder {
    fn default() -> MeshBuilder {
        MeshBuilder::with_capacity(0)
    }
}

impl MeshBuilder {
    pub fn with_capacity(corners: usize) -> MeshBuilder {
        MeshBuilder {
            positions: Vec::with_capacity(corners),
            normals: Vec::with_capacity(corners),
            colors: Vec::with_capacity(corners),
            indices: Vec::with_capacity(3 * corners),
            starts: vec![(0, 0)],
            chunk: CHUNK,
        }
    }

    /// A builder whose surfaces have at most so many corners (CHUNK at most): a mesh uploaded a surface a tick (Upload)
    /// takes a tick's time by its surfaces' size
    pub fn chunked(corners: usize) -> MeshBuilder {
        MeshBuilder { chunk: corners.min(CHUNK), ..MeshBuilder::default() }
    }

    /// A flat polygon: its corners, one normal and color for them all, fanned into triangles from its first corner;
    /// in a surface of its own if it would take the last one past the builder's chunk of corners (CHUNK unless chunked())
    pub fn polygon(&mut self, corners: impl IntoIterator<Item = [f32; 3]>, normal: Vector3, color: Color) {
        let first = self.positions.len();
        self.positions.extend(corners);
        let size = self.positions.len() - first;
        let mut start = self.starts.last().expect("a surface").0;
        if self.positions.len() - start > self.chunk && first > start {
            self.starts.push((first, self.indices.len()));
            start = first;
        }
        let (normal, color) = (normal_tangent(normal), rgba8(color));
        self.normals.resize(self.positions.len(), normal);
        self.colors.resize(self.positions.len(), color);
        let at = (first - start) as u16;
        for i in 1..size.saturating_sub(1) as u16 {
            self.indices.extend([at, at + i, at + i + 1]);
        }
    }

    /// The triangles added so far
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// The mesh's surfaces' bytes (those with triangles)
    pub fn finish(self) -> MeshData {
        let mut surfaces = Vec::with_capacity(self.starts.len());
        for (s, &(first, first_index)) in self.starts.iter().enumerate() {
            let (end, end_index) = self.starts.get(s + 1).copied().unwrap_or((self.positions.len(), self.indices.len()));
            if end_index == first_index {
                continue;
            }
            let (positions, normals) = (&self.positions[first..end], &self.normals[first..end]);
            let mut vertex = Vec::with_capacity(20 * positions.len());
            for x in positions.iter().flatten() {
                vertex.extend(x.to_le_bytes());
            }
            for x in normals.iter().flatten() {
                vertex.extend(x.to_le_bytes());
            }
            let attribute: Vec<u8> = self.colors[first..end].iter().flatten().copied().collect();
            let index: Vec<u8> = self.indices[first_index..end_index].iter().flat_map(|i| i.to_le_bytes()).collect();
            // The bounds as Godot's conversion grows them, corner by corner
            let mut aabb = Aabb::new(Vector3::new(positions[0][0], positions[0][1], positions[0][2]), Vector3::ZERO);
            for p in &positions[1..] {
                let (begin, end) = (aabb.position, aabb.position + aabb.size);
                let begin = Vector3::new(begin.x.min(p[0]), begin.y.min(p[1]), begin.z.min(p[2]));
                let end = Vector3::new(end.x.max(p[0]), end.y.max(p[1]), end.z.max(p[2]));
                aabb = Aabb::new(begin, end - begin);
            }
            let (vertices, indices) = (positions.len(), end_index - first_index);
            surfaces.push(Surface { vertex, attribute, index, vertices, indices, aabb });
        }
        MeshData { surfaces }
    }
}

impl Surface {
    /// The surface as Godot's renderer takes it (RenderingServer.mesh_add_surface()'s dictionary), its bytes copied
    /// into Godot's arrays
    pub fn dictionary(&self) -> VarDictionary {
        let mut surface = VarDictionary::new();
        surface.set("format", format() as i64);
        surface.set("primitive", PrimitiveType::TRIANGLES.ord() as i64);
        surface.set("vertex_data", &PackedByteArray::from(self.vertex.as_slice()).to_variant());
        surface.set("vertex_count", self.vertices as i64);
        surface.set("attribute_data", &PackedByteArray::from(self.attribute.as_slice()).to_variant());
        surface.set("index_data", &PackedByteArray::from(self.index.as_slice()).to_variant());
        surface.set("index_count", self.indices as i64);
        surface.set("aabb", self.aabb);
        surface.set("uv_scale", Vector4::ZERO);
        surface
    }
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.surfaces.is_empty()
    }

    /// The triangles in it
    pub fn triangles(&self) -> usize {
        self.surfaces.iter().map(|s| s.indices / 3).sum()
    }

    /// An ArrayMesh of it, all at once (on the frame's thread): its bytes copied into Godot's arrays and given to the
    /// mesh as a saved mesh's surfaces are (its _surfaces), so the mesh knows its surfaces and bounds as if it had
    /// made them
    pub fn mesh(&self) -> Gd<ArrayMesh> {
        let mut mesh = ArrayMesh::new_gd();
        if !self.is_empty() {
            let surfaces: VarArray = self.surfaces.iter().map(|s| s.dictionary().to_variant()).collect();
            mesh.set("_surfaces", &surfaces.to_variant());
        }
        mesh
    }
}

/// A mesh uploaded a surface at a time (on the frame's thread, a few surfaces a frame: a smooth map's level is several
/// surfaces, and uploaded whole it took 2 to 13 ms of a frame on this Mac, the GPU busy): each straight into the
/// renderer's mesh behind an ArrayMesh, which draws it all once it's given to a node (the renderer's mesh knows its
/// surfaces and bounds, which is what's drawn and culled; the ArrayMesh's own list stays empty)
pub struct Upload {
    data: MeshData,
    mesh: Gd<ArrayMesh>,
    next: usize,
}

impl Upload {
    /// The ArrayMesh carries its triangles as metadata ("triangles"): its own list of surfaces stays empty, so a
    /// test counting what's drawn (tests/draw_counts.gd) reads them there, not back from the GPU
    pub fn new(data: MeshData) -> Upload {
        let mut mesh = ArrayMesh::new_gd();
        mesh.set_meta("triangles", &(data.triangles() as i64).to_variant());
        Upload { data, mesh, next: 0 }
    }

    /// Its next surface uploaded: its corners (none if it's all there), and the time (s) its bytes took to copy into
    /// Godot's arrays and the renderer took to take them
    pub fn step(&mut self) -> (usize, f64, f64) {
        let Some(surface) = self.data.surfaces.get(self.next) else { return (0, 0.0, 0.0) };
        let began = std::time::Instant::now();
        let dictionary = surface.dictionary();
        let copied = began.elapsed().as_secs_f64();
        RenderingServer::singleton().mesh_add_surface(self.mesh.get_rid(), &dictionary);
        self.next += 1;
        (surface.vertices, copied, began.elapsed().as_secs_f64() - copied)
    }

    /// The corners still to upload
    pub fn waiting(&self) -> usize {
        self.data.surfaces[self.next.min(self.data.surfaces.len())..].iter().map(|s| s.vertices).sum()
    }

    /// The mesh, once it's all uploaded (None if it's empty)
    pub fn finished(&self) -> Option<Option<Gd<ArrayMesh>>> {
        (self.next >= self.data.surfaces.len()).then(|| (!self.data.is_empty()).then(|| self.mesh.clone()))
    }

    pub fn triangles(&self) -> usize {
        self.data.triangles()
    }
}

/// One big mesh made the way Godot's own ArrayMesh makes them (add_surface_from_arrays) and dropped, once, before any
/// surface is handed to the renderer directly (Upload): until one has been, each direct upload waits on the renderer
/// for about a frame (15 ms measured on a 60 Hz screen, whatever the surface's size; under 2 ms after), which a
/// dive's level a tick turned into a missed frame each. Found by measuring, not from Godot's source: a mesh of
/// PRIME_QUADS quads made that way is enough and lasts the flight; a single triangle made that way isn't, nor is a
/// mesh as big handed over directly, nor reading one back. (So most likely the renderer's memory for buffers that
/// size, set up by the first that asks in one piece: not known.)
const PRIME_QUADS: usize = 40_000;

pub fn prime() {
    static PRIMED: std::sync::Once = std::sync::Once::new();
    PRIMED.call_once(|| {
        let (mut vertices, mut indices) = (Vec::with_capacity(4 * PRIME_QUADS), Vec::with_capacity(6 * PRIME_QUADS));
        for quad in 0..PRIME_QUADS {
            let (x, first) = (quad as f32, 4 * quad as i32);
            vertices.extend([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(a, b)| Vector3::new(x + a, b, 0.0)));
            indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
        let normals = vec![Vector3::new(0.0, 0.0, 1.0); vertices.len()];
        let colors = vec![Color::from_rgba(1.0, 1.0, 1.0, 1.0); vertices.len()];
        drop(crate::array_mesh(vertices, normals, colors, indices));
    });
}

/// This layout held against Godot's own conversion (tests/dive_cost.gd prints it): polygons of 3 to 8 corners with
/// normals every way and colors of every shade, as a mesh of one surface (a few thousand corners) and of several (over
/// CHUNK), each made both ways and their surfaces' bytes compared (the several's surfaces end to end against Godot's
/// one, their 16-bit indices from each surface's first corner against its 32-bit ones). "" if they're the same, else
/// what differs. A normal's or tangent's 16-bit coordinate a unit apart is counted, not failed: Godot's build may fuse
/// its float steps (a multiply and add in one) where Rust doesn't.
pub fn check() -> String {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut out = Vec::new();
    let mut near = 0usize;
    let mut server = RenderingServer::singleton();
    let bytes = |d: &VarDictionary, key: &str| {
        d.get(key).and_then(|v| v.try_to::<PackedByteArray>().ok()).unwrap_or_default().to_vec()
    };
    let number = |d: &VarDictionary, key: &str| d.get(key).and_then(|v| v.try_to::<i64>().ok()).unwrap_or(-1);
    for polygons in [1000, 30000] {
        let (mut builder, mut arrays) = (MeshBuilder::default(), (Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        for _ in 0..polygons {
            let size = 3 + (random() * 6.0) as usize;
            let center = [0, 1, 2].map(|_| (random() * 200.0 - 100.0) as f32);
            let corners: Vec<[f32; 3]> =
                (0..size).map(|_| [0, 1, 2].map(|a| center[a] + (random() * 2.0 - 1.0) as f32)).collect();
            let n = normalized([0, 1, 2].map(|_| (random() * 2.0 - 1.0) as f32));
            let normal = Vector3::new(n[0], n[1], n[2]);
            let color = Color::from_rgba(random() as f32, random() as f32, random() as f32, 1.0);
            let (vertices, normals, colors, indices) = &mut arrays;
            let first = vertices.len() as i32;
            for c in &corners {
                vertices.push(Vector3::new(c[0], c[1], c[2]));
                normals.push(normal);
                colors.push(color);
            }
            for i in 1..size as i32 - 1 {
                indices.extend([first, first + i, first + i + 1]);
            }
            builder.polygon(corners, normal, color);
        }
        let theirs = crate::array_mesh(arrays.0, arrays.1, arrays.2, arrays.3);
        let theirs = server.mesh_get_surface(theirs.get_rid(), 0);
        let (vertices, wide) = (number(&theirs, "vertex_count") as usize, vertices_over(&theirs));
        let ours = builder.finish().mesh();
        let count = server.mesh_get_surface_count(ours.get_rid()) as usize;
        let mine: Vec<VarDictionary> = (0..count).map(|s| server.mesh_get_surface(ours.get_rid(), s as i32)).collect();
        if count != vertices.div_ceil(CHUNK).max(1) && wide {
            out.push(format!("{polygons} polygons: {count} surfaces for {vertices} corners"));
        }
        // Each surface's format, and the whole's corners and indices
        if mine.iter().any(|m| number(m, "format") != number(&theirs, "format")) {
            let (ours, godots) = (number(&mine[0], "format"), number(&theirs, "format"));
            out.push(format!("{polygons} polygons: format {ours} (Godot's {godots})"));
        }
        let total = |key: &str| mine.iter().map(|m| number(m, key)).sum::<i64>();
        for key in ["vertex_count", "index_count"] {
            if total(key) != number(&theirs, key) {
                out.push(format!("{polygons} polygons: {key} {} (Godot's {})", total(key), number(&theirs, key)));
            }
        }
        // The surfaces end to end: positions, normals and tangents, colors, indices (from the whole's first corner)
        let (mut positions, mut normals, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for m in &mine {
            let (vertex, n) = (bytes(m, "vertex_data"), number(m, "vertex_count") as usize);
            let offset = positions.len() / 12;
            positions.extend_from_slice(&vertex[..12 * n]);
            normals.extend_from_slice(&vertex[12 * n..]);
            colors.extend(bytes(m, "attribute_data"));
            let surface_indices = bytes(m, "index_data");
            indices.extend(surface_indices.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32 + offset as u32));
        }
        let vertex = bytes(&theirs, "vertex_data");
        if vertex.len() != positions.len() + normals.len() || vertex[..positions.len()] != positions[..] {
            out.push(format!("{polygons} polygons: positions differ"));
        } else {
            let pairs = |x: &[u8]| x.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as i32).collect::<Vec<_>>();
            let (a, b) = (pairs(&vertex[positions.len()..]), pairs(&normals));
            let far = a.iter().zip(&b).filter(|(x, y)| (*x - *y).abs() > 1).count();
            near += a.iter().zip(&b).filter(|(x, y)| (*x - *y).abs() == 1).count();
            if far > 0 {
                out.push(format!("{polygons} polygons: {far} normal or tangent coordinates differ by more than a unit"));
            }
        }
        if bytes(&theirs, "attribute_data") != colors {
            out.push(format!("{polygons} polygons: colors differ"));
        }
        let theirs_indices: Vec<u32> = if wide {
            bytes(&theirs, "index_data").chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        } else {
            bytes(&theirs, "index_data").chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect()
        };
        if theirs_indices != indices {
            out.push(format!("{polygons} polygons: indices differ"));
        }
        // One surface's bounds against Godot's (the several's together)
        let aabb = |d: &VarDictionary| d.get("aabb").and_then(|v| v.try_to::<Aabb>().ok());
        let joined = mine.iter().filter_map(aabb).reduce(|a, b| a.merge(b));
        if let (Some(x), Some(y)) = (aabb(&theirs), joined)
            && ((x.position - y.position).length() > 1e-3 || (x.size - y.size).length() > 1e-3)
        {
            out.push(format!("{polygons} polygons: bounds {y:?} (Godot's {x:?})"));
        }
    }
    if out.is_empty() && near > 0 {
        godot_print!("mesh_data::check(): {near} normal or tangent coordinates a unit from Godot's");
    }
    out.join("; ")
}

/// Whether Godot gave a surface 32-bit indices (over 65,536 corners)
fn vertices_over(surface: &VarDictionary) -> bool {
    surface.get("vertex_count").and_then(|v| v.try_to::<i64>().ok()).is_some_and(|n| n as usize > CHUNK)
}
