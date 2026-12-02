//! A substitution map's levels: its surface (Surface), a level's children and the tiles kept near a point, the
//! frames' lattice (Lattice) and its corners near a point or given, roots placed, and a level's tiles kept for
//! the bars a point is in (LevelTiles).

use super::*;

/// `level::children`: the next level's tiles from a level's, by the rule of that name.
#[pyfunction]
#[allow(clippy::type_complexity)]
pub(crate) fn level_children<'py>(
    py: Python<'py>,
    rule_name: &str,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)>
{
    let parent = level::Tiles {
        face: numbers::<i64>(face, "face", "int64")?,
        kind: numbers::<i8>(kind, "kind", "int8")?,
        rot: numbers::<i8>(rot, "rot", "int8")?,
        mirror: numbers::<u8>(mirror, "mirror", "bytes")?.into_iter().map(|m| m != 0).collect(),
        coef: numbers::<i64>(coef, "coef", "int64")?,
    };
    let made = py
        .detach(|| match rule::Rule::shared(rule_name) {
            Some(rule) => level::children(rule, &parent).map_err(|error| error.0),
            None => Err(format!("no rule named {rule_name}")),
        })
        .map_err(PyValueError::new_err)?;
    Ok((
        bytearray_of(py, &made.face, i64::to_ne_bytes)?,
        bytearray_of(py, &made.kind, i8::to_ne_bytes)?,
        bytearray_of(py, &made.rot, i8::to_ne_bytes)?,
        bytearray_of(py, &made.mirror, |m: bool| [m as u8])?,
        bytearray_of(py, &made.coef, i64::to_ne_bytes)?,
    ))
}

/// A map's surface as the engine holds it: its chart (flat or twisted faces), its substitution rule, and the rule's
/// frame on each face. Made once from the map's arrays, then handed to the calls that work on its levels.
#[pyclass(frozen)]
pub(crate) struct Surface {
    /// (None: a map whose chart isn't flat, for the calls that need none)
    pub(crate) chart: Option<chart::Bilinear>,
    pub(crate) frames: keep::Frames,
    pub(crate) rule: &'static rule::Rule,
}

#[pymethods]
impl Surface {
    /// positions: float64, three a vertex. sides: each face's corner count (int64); corners: every face's vertices
    /// in a row (int64). ev_x, ev_y, sigma, sigma_hi: float64, one a face. q_ev_x, q_ev_y: a pair of fractions a
    /// face (a + b sqrt 5). For a rule whose tiles are cut to their faces: polygon (each face's corners, four whole
    /// numbers each), side_normals (float64, 8 a face) and side_lengths (float64, 4 a face); else None.
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (rule_name, positions, sides, corners, ev_x, ev_y, sigma, sigma_hi, q_ev_x, q_ev_y, polygon=None, side_normals=None, side_lengths=None, flat=true))]
    pub(crate) fn new(
        rule_name: &str,
        positions: &Bound<'_, PyAny>,
        sides: &Bound<'_, PyAny>,
        corners: &Bound<'_, PyAny>,
        ev_x: &Bound<'_, PyAny>,
        ev_y: &Bound<'_, PyAny>,
        sigma: &Bound<'_, PyAny>,
        sigma_hi: &Bound<'_, PyAny>,
        q_ev_x: &Bound<'_, PyAny>,
        q_ev_y: &Bound<'_, PyAny>,
        polygon: Option<&Bound<'_, PyAny>>,
        side_normals: Option<&Bound<'_, PyAny>>,
        side_lengths: Option<&Bound<'_, PyAny>>,
        flat: bool,
    ) -> PyResult<Self> {
        let rule = rule::Rule::shared(rule_name).ok_or_else(|| PyValueError::new_err(format!("no rule named {rule_name}")))?;
        let points: Vec<[f64; 3]> = numbers::<f64>(positions, "positions", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        let (sides, loops) = (numbers::<i64>(sides, "sides", "int64")?, numbers::<i64>(corners, "corners", "int64")?);
        let mut faces = Vec::with_capacity(sides.len());
        let mut at = 0usize;
        for &count in &sides {
            let end = at + count.max(0) as usize;
            let face = loops.get(at..end).ok_or_else(|| PyValueError::new_err("corners is shorter than sides says"))?;
            faces.push(face.iter().map(|&v| v.max(0) as usize).collect::<Vec<usize>>());
            at = end;
        }
        // (the faces as flat patches, unless the map's chart is another kind: then only the calls that need no chart)
        let chart = if flat { Some(chart::Bilinear::new(&points, &faces).map_err(|error| PyValueError::new_err(error.0))?) } else { None };
        let count = faces.len();
        let per_face = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<f64>> {
            let found = numbers::<f64>(value, name, "float64")?;
            if found.len() == count { Ok(found) } else { Err(PyValueError::new_err(format!("{name}: {} numbers for {count} faces", found.len()))) }
        };
        let pairs = |value: &Bound<'_, PyAny>| -> PyResult<Vec<Q5>> { value.try_iter()?.map(|item| q5(&item?)).collect() };
        let mut frames = keep::Frames {
            clip: polygon.is_some(),
            ev_x: per_face(ev_x, "ev_x")?,
            ev_y: per_face(ev_y, "ev_y")?,
            q_ev_x: pairs(q_ev_x)?,
            q_ev_y: pairs(q_ev_y)?,
            sigma: per_face(sigma, "sigma")?,
            sigma_hi: per_face(sigma_hi, "sigma_hi")?,
            polygon: Vec::new(),
            side_normals: Vec::new(),
            side_lengths: Vec::new(),
        };
        if frames.q_ev_x.len() != count || frames.q_ev_y.len() != count {
            return Err(PyValueError::new_err("q_ev_x and q_ev_y must have a pair a face"));
        }
        if let (Some(polygon), Some(normals), Some(lengths)) = (polygon, side_normals, side_lengths) {
            for face in polygon.try_iter()? {
                frames.polygon.push(face?.try_iter()?.map(|corner| element(&corner?)).collect::<PyResult<Vec<_>>>()?);
            }
            let (normals, lengths) = (numbers::<f64>(normals, "side_normals", "float64")?, numbers::<f64>(lengths, "side_lengths", "float64")?);
            if frames.polygon.len() != count || normals.len() != 8 * count || lengths.len() != 4 * count {
                return Err(PyValueError::new_err("polygon, side_normals and side_lengths must cover every face"));
            }
            frames.side_normals = normals.chunks_exact(8).map(|n| [[n[0], n[1]], [n[2], n[3]], [n[4], n[5]], [n[6], n[7]]]).collect();
            frames.side_lengths = lengths.chunks_exact(4).map(|l| [l[0], l[1], l[2], l[3]]).collect();
        } else if polygon.is_some() {
            return Err(PyValueError::new_err("a polygon needs side_normals and side_lengths"));
        }
        Ok(Surface { chart, frames, rule })
    }

    /// How many faces.
    pub(crate) fn __len__(&self) -> usize {
        self.frames.ev_y.len()
    }

    /// Whether the faces are flat patches worked out here (else only the calls that need no chart can be asked).
    #[getter]
    pub(crate) fn flat(&self) -> bool {
        self.chart.is_some()
    }
}

/// `keep::keep_near`: the rows of a level's tiles that come within `window` of the point below.
///
/// The level: d, scale, its tiles' arrays (as `level_children` takes them) and rel (float64, two a tile); roots: a
/// list of (face, (four whole numbers), None or (x, y, z, u_r, v_r)). The world: n, rho, and its anchor's exact
/// point ((three whole numbers), denominator). centers: deep down, a list of (face, (xa, xb), (ya, yb), extra).
/// chart: the map's SmoothChart if its chart is smooth (the surface's own, flat one, without). Returns (rows as a
/// bytearray of int64, the window covered, the roots placed on the way as (face, x, y, z, u_r, v_r), whether no
/// tile was the level's own to begin with); or, on a smooth chart, what it needs first (a tuple that starts with its
/// name: given it, ask again).
#[pyfunction]
#[pyo3(signature = (surface, d, scale, face, kind, rot, mirror, coef, rel, roots, n, rho, anchor, centers, window, center, chart=None))]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn level_keep_near<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    scale: f64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
    centers: &Bound<'py, PyAny>,
    window: f64,
    center: &Bound<'py, PyAny>,
    chart: Option<&Bound<'py, SmoothChart>>,
) -> PyResult<Bound<'py, PyAny>> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let rel: Vec<[f64; 2]> = numbers::<f64>(rel, "rel", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let level_roots = level_roots_of(roots)?;
    let world = world_of(n, rho, anchor)?;
    let mut seen = BTreeMap::new();
    for item in centers.try_iter()? {
        let item = item?;
        seen.insert(
            item.get_item(0)?.extract::<i64>()?,
            keep::Center { x: q5(&item.get_item(1)?)?, y: q5(&item.get_item(2)?)?, extra: item.get_item(3)?.extract()? },
        );
    }
    let center = floats::<3>(center, "center")?;
    let surface = surface.get();
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let found = py.detach(|| {
        let mut level = keep::Level { d, scale, tiles: &tiles, rel: &rel, roots: level_roots };
        keep::keep_near(surface.rule, &handle, &surface.frames, &world, &mut level, &seen, window, center).map(|kept| (kept, level.roots))
    });
    match found {
        Ok((kept, level_roots)) => {
            let placed = placed_of(&kept.placed, &level_roots);
            let rows: Vec<i64> = kept.rows.iter().map(|&row| row as i64).collect();
            Ok((bytearray_of(py, &rows, i64::to_ne_bytes)?, kept.window, placed, kept.none_its_own).into_pyobject(py)?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// A level's tiles from its arrays (as `level_children` takes them).
pub(crate) fn tiles_of(face: &Bound<'_, PyAny>, kind: &Bound<'_, PyAny>, rot: &Bound<'_, PyAny>, mirror: &Bound<'_, PyAny>, coef: &Bound<'_, PyAny>) -> PyResult<level::Tiles> {
    Ok(level::Tiles {
        face: numbers::<i64>(face, "face", "int64")?,
        kind: numbers::<i8>(kind, "kind", "int8")?,
        rot: numbers::<i8>(rot, "rot", "int8")?,
        mirror: numbers::<u8>(mirror, "mirror", "bytes")?.into_iter().map(|m| m != 0).collect(),
        coef: numbers::<i64>(coef, "coef", "int64")?,
    })
}

/// A level's roots: a list of (face, (four whole numbers), None or (x, y, z, u_r, v_r)).
pub(crate) fn level_roots_of(roots: &Bound<'_, PyAny>) -> PyResult<BTreeMap<i64, keep::Root>> {
    let mut found = BTreeMap::new();
    for item in roots.try_iter()? {
        let item = item?;
        let placed = item.get_item(2)?;
        let placed = if placed.is_none() {
            None
        } else {
            let p = floats::<5>(&placed, "a root's place")?;
            Some(([p[0], p[1], p[2]], p[3], p[4]))
        };
        found.insert(item.get_item(0)?.extract::<i64>()?, keep::Root { tau: element(&item.get_item(1)?)?, placed });
    }
    Ok(found)
}

/// The roots placed on the way, as they go back: (face, x, y, z, u_r, v_r).
pub(crate) fn placed_of(faces: &[i64], roots: &BTreeMap<i64, keep::Root>) -> Vec<(i64, f64, f64, f64, f64, f64)> {
    faces.iter().filter_map(|f| roots.get(f).and_then(|root| root.placed).map(|(p, ur, vr)| (*f, p[0], p[1], p[2], ur, vr))).collect()
}

/// Whole numbers in rows of a fixed width.
pub(crate) fn rows_of<const N: usize>(value: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<[i64; N]>> {
    let flat = numbers::<i64>(value, name, "int64")?;
    if flat.len() % N != 0 {
        return Err(PyValueError::new_err(format!("{name}: {} numbers, not rows of {N}", flat.len())));
    }
    Ok(flat.chunks_exact(N).map(|row| std::array::from_fn(|i| row[i])).collect())
}

/// A map's mesh as a level's corners and edges need it (`near::Mesh`): made once from the map's arrays.
#[pyclass(frozen)]
pub(crate) struct Lattice {
    pub(crate) mesh: near::Mesh,
}

#[pymethods]
impl Lattice {
    /// A rhomb mesh's. corners: each pose's corners A, B, C (int64, 12 a pose, poses in (kind, rot, mirror) order);
    /// legs: each pose's two legs' directions; side_edge (4 a face), side_forward (bytes, 4 a face), edges (2 an
    /// edge), edge_home, vertex_home, and k2 (each face's A' direction, 4 or 2): int64. quick (true unless given):
    /// see `near::Rhombs::quick`.
    #[staticmethod]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (corners, legs, side_edge, side_forward, edges, edge_home, vertex_home, k2, quick=true))]
    pub(crate) fn rhombs(
        corners: &Bound<'_, PyAny>,
        legs: &Bound<'_, PyAny>,
        side_edge: &Bound<'_, PyAny>,
        side_forward: &Bound<'_, PyAny>,
        edges: &Bound<'_, PyAny>,
        edge_home: &Bound<'_, PyAny>,
        vertex_home: &Bound<'_, PyAny>,
        k2: &Bound<'_, PyAny>,
        quick: bool,
    ) -> PyResult<Self> {
        let corners = rows_of::<12>(corners, "corners")?;
        let mesh = near::Rhombs {
            corners: corners.iter().map(|c| [[c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]], [c[8], c[9], c[10], c[11]]]).collect(),
            legs: rows_of::<2>(legs, "legs")?,
            side_edge: rows_of::<4>(side_edge, "side_edge")?,
            side_forward: numbers::<u8>(side_forward, "side_forward", "bytes")?.chunks_exact(4).map(|f| [f[0] != 0, f[1] != 0, f[2] != 0, f[3] != 0]).collect(),
            edges: rows_of::<2>(edges, "edges")?,
            edge_home: numbers::<i64>(edge_home, "edge_home", "int64")?,
            vertex_home: numbers::<i64>(vertex_home, "vertex_home", "int64")?,
            k2: numbers::<i64>(k2, "k2", "int64")?,
            quick,
        };
        if mesh.side_edge.len() != mesh.k2.len() || mesh.side_forward.len() != mesh.k2.len() || mesh.corners.len() != mesh.legs.len() {
            return Err(PyValueError::new_err("a rhomb mesh's arrays don't fit each other"));
        }
        if mesh.k2.iter().any(|k| *k != 2 && *k != 4) || mesh.side_edge.iter().flatten().any(|&e| e < 0 || e as usize >= mesh.edges.len()) {
            return Err(PyValueError::new_err("a rhomb mesh's sides name edges or turns it hasn't"));
        }
        Ok(Lattice { mesh: near::Mesh::Rhombs(mesh) })
    }

    /// A girih mesh's. width: the most corners a tile has; corners: each pose's (int64, 4 width a pose);
    /// directions: each pose's sides' (int64, width a pose); count: each kind's corners; group, turn, sides: int64,
    /// one a face; labels: each face's first corner's (four whole numbers); crossing: a list of (face, side, the
    /// face across, turn, (four whole numbers)); glued: bytes, one a face.
    #[staticmethod]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn girih(
        width: usize,
        corners: &Bound<'_, PyAny>,
        directions: &Bound<'_, PyAny>,
        count: &Bound<'_, PyAny>,
        group: &Bound<'_, PyAny>,
        turn: &Bound<'_, PyAny>,
        labels: &Bound<'_, PyAny>,
        crossing: &Bound<'_, PyAny>,
        glued: &Bound<'_, PyAny>,
        sides: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        if width == 0 {
            return Err(PyValueError::new_err("a girih mesh's tiles have corners"));
        }
        let flat = rows_of::<4>(corners, "corners")?;
        let mut found = std::collections::HashMap::new();
        for item in crossing.try_iter()? {
            let item = item?;
            found.insert(
                (item.get_item(0)?.extract::<i64>()?, item.get_item(1)?.extract::<usize>()?),
                (item.get_item(2)?.extract::<i64>()?, item.get_item(3)?.extract::<i64>()?, element(&item.get_item(4)?)?),
            );
        }
        let mesh = near::Girih {
            width,
            corners: flat.chunks(width).map(|pose| pose.to_vec()).collect(),
            directions: numbers::<i64>(directions, "directions", "int64")?.chunks(width).map(|pose| pose.to_vec()).collect(),
            count: numbers::<i64>(count, "count", "int64")?.into_iter().map(|c| c.max(0) as usize).collect(),
            group: numbers::<i64>(group, "group", "int64")?,
            turn: numbers::<i64>(turn, "turn", "int64")?,
            label: labels.try_iter()?.map(|label| element(&label?)).collect::<PyResult<Vec<_>>>()?,
            crossing: found,
            glued: numbers::<u8>(glued, "glued", "bytes")?.into_iter().map(|g| g != 0).collect(),
            sides: numbers::<i64>(sides, "sides", "int64")?.into_iter().map(|s| s.clamp(0, 4) as usize).collect(),
        };
        let faces = mesh.group.len();
        if mesh.turn.len() != faces || mesh.label.len() != faces || mesh.glued.len() != faces || mesh.sides.len() != faces {
            return Err(PyValueError::new_err("a girih mesh's arrays don't fit each other"));
        }
        if mesh.corners.len() != mesh.directions.len() || mesh.count.iter().any(|&c| c > width) || mesh.directions.iter().any(|d| d.len() != width) {
            return Err(PyValueError::new_err("a girih mesh's tiles' tables don't fit each other"));
        }
        if mesh.crossing.values().any(|(g, _k, _c)| *g < 0 || *g as usize >= faces) {
            return Err(PyValueError::new_err("a girih mesh's gluings name faces it hasn't"));
        }
        Ok(Lattice { mesh: near::Mesh::Girih(mesh) })
    }
}

/// `near::lattice_near`: a level's corners and edges whose tiles come within reach of center.
///
/// The level and the world as `level_keep_near` takes them. Returns bytearrays: places and normals (float64, three
/// a corner), slopes (float64), copy_face, copy_rel (four a corner) and home (int64), edges (int64, two an edge),
/// neighbors (int64, width a corner); then width, and the roots placed on the way as (face, x, y, z, u_r, v_r).
/// chart: the map's SmoothChart if its chart is smooth (the surface's own, flat one, without); on it, the answer may
/// be what it needs first (a tuple that starts with its name: given it, ask again).
#[pyfunction]
#[pyo3(signature = (surface, lattice, d, scale, face, kind, rot, mirror, coef, rel, roots, n, rho, anchor, center, reach, chart=None))]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn level_lattice_near<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    lattice: &Bound<'py, Lattice>,
    d: i64,
    scale: f64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
    center: &Bound<'py, PyAny>,
    reach: f64,
    chart: Option<&Bound<'py, SmoothChart>>,
) -> PyResult<Bound<'py, PyAny>> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let rel: Vec<[f64; 2]> = numbers::<f64>(rel, "rel", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let (level_roots, world) = (level_roots_of(roots)?, world_of(n, rho, anchor)?);
    let center = floats::<3>(center, "center")?;
    let (surface, lattice) = (surface.get(), lattice.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let found = py.detach(|| {
        let mut level = keep::Level { d, scale, tiles: &tiles, rel: &rel, roots: level_roots };
        near::lattice_near(surface.rule, &handle, &surface.frames, &lattice.mesh, &world, &mut level, center, reach).map(|found| (found, level.roots))
    });
    match found {
        Ok((found, level_roots)) => {
            Ok((near_arrays(py, &found)?, found.width, placed_of(&found.placed, &level_roots)).into_pyobject(py)?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `near::lattice_given`: [`level_lattice_near`]'s corners and edges of the tiles rows (int64) of a level, their
/// copies' places and normals given (float64, three a copy: every corner of every one of those tiles in order, a
/// girih mesh's padding too): for a map whose chart isn't flat. The level as `level_keep_near` takes it, less its
/// rel; roots: a list of (face, (four whole numbers)). Returns the same bytearrays and the width.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn level_lattice_given<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    lattice: &Bound<'py, Lattice>,
    d: i64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    rows: &Bound<'py, PyAny>,
    places: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
) -> PyResult<(Vec<Bound<'py, PyByteArray>>, usize)> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let level_roots: BTreeMap<i64, keep::Root> = roots_of(roots)?.into_iter().map(|(f, tau)| (f, keep::Root { tau, placed: None })).collect();
    let rows = numbers::<i64>(rows, "rows", "int64")?.into_iter().map(|row| usize::try_from(row).map_err(|_| PyValueError::new_err("a tile's row below 0"))).collect::<PyResult<Vec<_>>>()?;
    let points = |value: &Bound<'py, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> { Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect()) };
    let (places, normals) = (points(places, "places")?, points(normals, "normals")?);
    let (surface, lattice) = (surface.get(), lattice.get());
    let found = py
        .detach(|| {
            let level = keep::Level { d, scale: 1.0, tiles: &tiles, rel: &[], roots: level_roots };
            near::lattice_given(surface.rule, &surface.frames, &lattice.mesh, &level, &rows, &places, &normals)
        })
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((near_arrays(py, &found)?, found.width))
}

/// A Near's arrays as they go back: places and normals (float64, three a corner), slopes (float64), copy_face,
/// copy_rel (four a corner) and home (int64), edges (int64, two an edge), neighbors (int64, width a corner).
pub(crate) fn near_arrays<'py>(py: Python<'py>, found: &near::Near) -> PyResult<Vec<Bound<'py, PyByteArray>>> {
    Ok(vec![
        bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?,
        bytearray_of(py, &found.normals.concat(), f64::to_ne_bytes)?,
        bytearray_of(py, &found.slopes, f64::to_ne_bytes)?,
        bytearray_of(py, &found.copy_face, i64::to_ne_bytes)?,
        bytearray_of(py, &found.copy_rel.concat(), i64::to_ne_bytes)?,
        bytearray_of(py, &found.home, i64::to_ne_bytes)?,
        bytearray_of(py, &found.edges.concat(), i64::to_ne_bytes)?,
        bytearray_of(py, &found.neighbors, i64::to_ne_bytes)?,
    ])
}

/// A surface's flat chart, for the calls that work its faces' points out themselves.
pub(crate) fn flat_chart(surface: &Surface) -> PyResult<&chart::Bilinear> {
    surface.chart.as_ref().ok_or_else(|| PyValueError::new_err("this surface's chart isn't flat: its points aren't worked out here"))
}

/// Roots as the engine takes them: a list of (face, (four whole numbers)).
pub(crate) fn roots_of(roots: &Bound<'_, PyAny>) -> PyResult<Vec<(i64, [IBig; 4])>> {
    roots
        .try_iter()?
        .map(|item| {
            let item = item?;
            Ok((item.get_item(0)?.extract::<i64>()?, element(&item.get_item(1)?)?))
        })
        .collect()
}

/// A world as the engine takes it: n, rho and the anchor's exact point ((three whole numbers), denominator).
pub(crate) fn world_of(n: i64, rho: f64, anchor: &Bound<'_, PyAny>) -> PyResult<keep::World> {
    let point = anchor.get_item(0)?;
    Ok(keep::World {
        n,
        rho,
        anchor: ExactPoint { x: vec![big(&point.get_item(0)?)?, big(&point.get_item(1)?)?, big(&point.get_item(2)?)?], d: big(&anchor.get_item(1)?)? },
    })
}

/// `keep::place_roots`: roots of level d (a list of (face, (four whole numbers))) placed in the world (n, rho, its
/// anchor's exact point): a bytearray of float64, five a root (x, y, z, u_r, v_r).
#[pyfunction]
pub(crate) fn level_place_roots<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyByteArray>> {
    let (roots, world) = (roots_of(roots)?, world_of(n, rho, anchor)?);
    let surface = surface.get();
    let chart = flat_chart(surface)?;
    let placed = py
        .detach(|| keep::place_roots(surface.rule, chart, &surface.frames, &world, d, &roots))
        .map_err(|error| PyValueError::new_err(error.0))?;
    let flat: Vec<f64> = placed.iter().flat_map(|(p, ur, vr)| [p[0], p[1], p[2], *ur, *vr]).collect();
    bytearray_of(py, &flat, f64::to_ne_bytes)
}

/// `keep::side_offsets`: for roots of level d (a list of (face, (four whole numbers))) of a rule whose tiles are cut
/// to their faces, each one's face's sides' distances from it: a bytearray of float64, four a root.
#[pyfunction]
pub(crate) fn level_side_offsets<'py>(py: Python<'py>, surface: &Bound<'py, Surface>, d: i64, roots: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyByteArray>> {
    let roots = roots_of(roots)?;
    let surface = surface.get();
    let offsets = py.detach(|| keep::side_offsets(surface.rule, &surface.frames, d, &roots)).map_err(|error| PyValueError::new_err(error.0))?;
    bytearray_of(py, &offsets.concat(), f64::to_ne_bytes)
}

/// `keep::from_point`: a point of the mesh's units (three ints or Fractions: the camera) from a ring point of level
/// d on face f (four whole numbers: its root and its place from it, added), in the level's units, as three floats.
#[pyfunction]
pub(crate) fn level_from_point<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    face: i64,
    z: &Bound<'py, PyAny>,
    point: &Bound<'py, PyAny>,
) -> PyResult<(f64, f64, f64)> {
    let z = element(z)?;
    let point = [rational(&point.get_item(0)?)?, rational(&point.get_item(1)?)?, rational(&point.get_item(2)?)?];
    let surface = surface.get();
    let chart = flat_chart(surface)?;
    let found = py
        .detach(|| keep::from_point(surface.rule, chart, &surface.frames, d, face, &z, &point))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((found[0], found[1], found[2]))
}

/// A level's tiles kept in the core with the rule's turns, middles and reaches, and their middles put in a grid by
/// face (inside::Index): made once a level, for bar_at_tiles(). The tiles as bar_at() takes them. (Frozen: never
/// changed once made, read without a borrow while Python's lock is let go.)
#[pyclass(frozen, module = "eternal_return_core._native")]
pub(crate) struct LevelTiles {
    pub(crate) face: Vec<i64>,
    pub(crate) rel: Vec<f64>,
    pub(crate) rot: Vec<i64>,
    pub(crate) mirror: Vec<i64>,
    pub(crate) kind: Vec<i64>,
    pub(crate) orient: Vec<f64>,
    pub(crate) middles: Vec<f64>,
    pub(crate) radii: Vec<f64>,
    pub(crate) reach: f64,
    pub(crate) index: inside::Index,
}

#[pymethods]
impl LevelTiles {
    #[new]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        face: &Bound<'_, PyAny>,
        rel: &Bound<'_, PyAny>,
        rot: &Bound<'_, PyAny>,
        mirror: &Bound<'_, PyAny>,
        kind: &Bound<'_, PyAny>,
        orient: &Bound<'_, PyAny>,
        middles: &Bound<'_, PyAny>,
        radii: &Bound<'_, PyAny>,
        reach: f64,
    ) -> PyResult<Self> {
        let (face, rel, rot, mirror, kind) = (
            numbers::<i64>(face, "face", "int64")?,
            numbers::<f64>(rel, "rel", "float64")?,
            numbers::<i64>(rot, "rot", "int64")?,
            numbers::<i64>(mirror, "mirror", "int64")?,
            numbers::<i64>(kind, "kind", "int64")?,
        );
        let (orient, middles, radii) = (
            numbers::<f64>(orient, "orient", "float64")?,
            numbers::<f64>(middles, "middles", "float64")?,
            numbers::<f64>(radii, "radii", "float64")?,
        );
        let n = face.len();
        let rots = orient.len() / 8;
        if rel.len() != 2 * n || rot.len() != n || mirror.len() != n || kind.len() != n {
            return Err(PyValueError::new_err("the tiles' arrays must be as long as face (rel twice)"));
        }
        if orient.len() != 8 * rots || rot.iter().any(|&r| r < 0 || r as usize >= rots) || mirror.iter().any(|&m| m != 0 && m != 1)
            || kind.iter().any(|&k| k < 0 || 2 * k as usize + 1 >= middles.len() || k as usize >= radii.len())
        {
            return Err(PyValueError::new_err("a tile's turn, mirror or kind isn't the rule's"));
        }
        let index = inside::Index::new(&inside::Rule { orient: &orient, middles: &middles, radii: &radii, kinds: &[], reach });
        Ok(LevelTiles { face, rel, rot, mirror, kind, orient, middles, radii, reach, index })
    }
}

/// `inside::bar_indexed`: bar_at() on a level's tiles kept in the core (LevelTiles): the face f, the point, per and
/// clearance, the rule's kinds and the motif's bars as bar_at() takes them. The same answer as bar_at()'s.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn bar_at_tiles<'py>(
    tiles: &Bound<'py, LevelTiles>,
    f: i64,
    here: &Bound<'py, PyAny>,
    per: f64,
    clearance: f64,
    kinds: Vec<i64>,
    bars: &Bound<'py, PyAny>,
) -> PyResult<(Option<bool>, f64)> {
    let here = floats::<2>(here, "here")?;
    let kind_bars = motif_bars(bars)?;
    let kept = tiles.get();
    let level = inside::Tiles { face: &kept.face, rel: &kept.rel, rot: &kept.rot, mirror: &kept.mirror, kind: &kept.kind };
    let rule = inside::Rule { orient: &kept.orient, middles: &kept.middles, radii: &kept.radii, kinds: &kinds, reach: kept.reach };
    // (Python's lock kept: asked in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    Ok(inside::bar_indexed(&kept.index, &level, f, here, per, clearance, &rule, &kind_bars))
}
