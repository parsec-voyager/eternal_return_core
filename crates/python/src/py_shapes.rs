//! Polygons and patches: the tiling's cuts near the camera and by half planes, a mesh's face topology, and a
//! smooth chart's polynomial patches' values, steps, derivatives and nearest points.

use super::*;

/// `tiling::split_near` on `count` polygons of `width` corners of `d` coordinates: `points` (float64, count * width
/// * d of them) and `counts` (int64). Returns (points, width, counts, rows) of the pieces: bytearrays of float64
/// and int64, the pieces' own width, and for each piece the polygon it's a piece of.
#[pyfunction]
pub(crate) fn split_near<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    width: usize,
    d: usize,
    middle: &Bound<'py, PyAny>,
    tile: f64,
    ratio: f64,
) -> PyResult<(Bound<'py, PyByteArray>, usize, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let polygons = tiling::Polygons {
        points: numbers::<f64>(points, "points", "float64")?,
        counts: numbers::<i64>(counts, "counts", "int64")?,
        width,
        d,
    };
    let middle = floats::<3>(middle, "middle")?;
    let (pieces, rows) = py
        .detach(|| tiling::split_near(&polygons, middle, tile, ratio))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &pieces.points, f64::to_ne_bytes)?,
        pieces.width,
        bytearray_of(py, &pieces.counts, i64::to_ne_bytes)?,
        bytearray_of(py, &rows, i64::to_ne_bytes)?,
    ))
}

/// tiling::split_near_flat(): polygons given flat (corners in a row, float64; sizes, int64), the pieces answered
/// so: (corners, sizes, rows), each a bytearray.
#[pyfunction]
#[allow(clippy::type_complexity)]
pub(crate) fn split_near_flat<'py>(
    py: Python<'py>,
    corners: &Bound<'py, PyAny>,
    sizes: &Bound<'py, PyAny>,
    d: usize,
    middle: &Bound<'py, PyAny>,
    tile: f64,
    ratio: f64,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let corners = numbers::<f64>(corners, "corners", "float64")?;
    let sizes = numbers::<i64>(sizes, "sizes", "int64")?;
    let middle = floats::<3>(middle, "middle")?;
    let (pieces, piece_sizes, rows) = py
        .detach(|| tiling::split_near_flat(&corners, &sizes, d, middle, tile, ratio))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &pieces, f64::to_ne_bytes)?,
        bytearray_of(py, &piece_sizes, i64::to_ne_bytes)?,
        bytearray_of(py, &rows, i64::to_ne_bytes)?,
    ))
}

/// tiling::face_topology(): a mesh's faces as Blender takes them, from each polygon's corner count (sizes, int64),
/// fanned or not: (corner_vert, face_starts, edges (two corners each), corner_edge), each a bytearray of int32.
#[pyfunction]
#[allow(clippy::type_complexity)]
pub(crate) fn face_topology<'py>(
    py: Python<'py>,
    sizes: &Bound<'py, PyAny>,
    fan: bool,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let sizes = numbers::<i64>(sizes, "sizes", "int64")?;
    let found = py.detach(|| tiling::face_topology(&sizes, fan)).map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &found.corner_vert, i32::to_ne_bytes)?,
        bytearray_of(py, &found.face_starts, i32::to_ne_bytes)?,
        bytearray_of(py, &found.edges, i32::to_ne_bytes)?,
        bytearray_of(py, &found.corner_edge, i32::to_ne_bytes)?,
    ))
}

/// `tiling::clip_half_planes` on `count` polygons of `width` corners of `d` coordinates: `points` (float64),
/// `counts` (int64), each polygon's `normals` (float64, d numbers) and `offsets` (float64). Returns (points, width,
/// counts) of what's left of each: bytearrays of float64 and int64, and their own width.
#[pyfunction]
pub(crate) fn clip_half_planes<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    width: usize,
    d: usize,
    normals: &Bound<'py, PyAny>,
    offsets: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyByteArray>, usize, Bound<'py, PyByteArray>)> {
    let polygons = tiling::Polygons {
        points: numbers::<f64>(points, "points", "float64")?,
        counts: numbers::<i64>(counts, "counts", "int64")?,
        width,
        d,
    };
    let normals = numbers::<f64>(normals, "normals", "float64")?;
    let offsets = numbers::<f64>(offsets, "offsets", "float64")?;
    let pieces = py
        .detach(|| tiling::clip_half_planes(&polygons, &normals, &offsets))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((bytearray_of(py, &pieces.points, f64::to_ne_bytes)?, pieces.width, bytearray_of(py, &pieces.counts, i64::to_ne_bytes)?))
}

// Polynomial patches (a smooth chart's pieces): arrays of float64 in, a bytearray of float64 out, three numbers a
// point. A patch is n * n * 3 numbers, its coefficient of u^a v^b at [a][b].

/// `patch::values`: `(d/du)^a (d/dv)^b` of patches at the points `(u, v)`; `c` one patch for all of them or each
/// point's own.
#[pyfunction]
pub(crate) fn patch_values<'py>(
    py: Python<'py>,
    c: &Bound<'py, PyAny>,
    n: usize,
    u: &Bound<'py, PyAny>,
    v: &Bound<'py, PyAny>,
    a: usize,
    b: usize,
) -> PyResult<Bound<'py, PyByteArray>> {
    let (c, u, v) = (numbers::<f64>(c, "c", "float64")?, numbers::<f64>(u, "u", "float64")?, numbers::<f64>(v, "v", "float64")?);
    let out = py.detach(|| patch::values(&c, n, &u, &v, a, b)).map_err(bad_shape)?;
    floats_out(py, &out)
}

/// `patch::taylor_steps`: each patch's points at `(ur + small du, vr + small dv)` from its point at `(ur, vr)`, over
/// `small`; `du` and `dv` hold `per` offsets for each patch.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn patch_taylor_steps<'py>(
    py: Python<'py>,
    c: &Bound<'py, PyAny>,
    n: usize,
    ur: &Bound<'py, PyAny>,
    vr: &Bound<'py, PyAny>,
    du: &Bound<'py, PyAny>,
    dv: &Bound<'py, PyAny>,
    per: usize,
    small: f64,
) -> PyResult<Bound<'py, PyByteArray>> {
    let c = numbers::<f64>(c, "c", "float64")?;
    let (ur, vr) = (numbers::<f64>(ur, "ur", "float64")?, numbers::<f64>(vr, "vr", "float64")?);
    let (du, dv) = (numbers::<f64>(du, "du", "float64")?, numbers::<f64>(dv, "dv", "float64")?);
    let out = py.detach(|| patch::taylor_steps(&c, n, &ur, &vr, &du, &dv, per, small)).map_err(bad_shape)?;
    floats_out(py, &out)
}

/// `patch::derivatives`: an expansion's value (less its constant term) and derivatives up to the second at the
/// offset `(d0, d1)`, as 27 numbers: `[i][j][k]` for `d^(i + j) / du^i dv^j`'s coordinate k.
#[pyfunction]
pub(crate) fn patch_derivatives<'py>(py: Python<'py>, e: &Bound<'py, PyAny>, n: usize, d0: f64, d1: f64) -> PyResult<Bound<'py, PyByteArray>> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let at = patch::derivatives(&e, n, [d0, d1]).map_err(bad_shape)?;
    let flat: Vec<f64> = at.iter().flatten().flatten().copied().collect();
    floats_out(py, &flat)
}

/// `patch::evaluate`: an expansion at the offset `(d0, d1)` (less its constant term), or its derivative.
#[pyfunction]
pub(crate) fn patch_evaluate(e: &Bound<'_, PyAny>, n: usize, d0: f64, d1: f64, du: usize, dv: usize) -> PyResult<(f64, f64, f64)> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let at = patch::evaluate(&e, n, [d0, d1], du, dv).map_err(bad_shape)?;
    Ok((at[0], at[1], at[2]))
}

/// `patch::newton`: the offset nearest `r` on an expansion's whole patch, from `(d0, d1)`.
#[pyfunction]
pub(crate) fn patch_newton(e: &Bound<'_, PyAny>, n: usize, r: &Bound<'_, PyAny>, d0: f64, d1: f64) -> PyResult<(f64, f64)> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let d = patch::newton(&e, n, floats::<3>(r, "r")?, [d0, d1]).map_err(bad_shape)?;
    Ok((d[0], d[1]))
}

/// `patch::side_newton`: the `t` of the point nearest `r` along the offsets `origin + t direction`, `t` within
/// `[low, high]`, from `t`.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn patch_side_newton(
    e: &Bound<'_, PyAny>,
    n: usize,
    r: &Bound<'_, PyAny>,
    origin: &Bound<'_, PyAny>,
    direction: &Bound<'_, PyAny>,
    low: f64,
    high: f64,
    t: f64,
) -> PyResult<f64> {
    let e = numbers::<f64>(e, "e", "float64")?;
    patch::side_newton(&e, n, floats::<3>(r, "r")?, floats::<2>(origin, "origin")?, floats::<2>(direction, "direction")?, low, high, t)
        .map_err(bad_shape)
}

// A level's tiles (surface_substitution.Level's arrays): face int64, kind and rot int8, mirror as bytes (0 or 1),
// coef int64 (four a tile); the same five back, as bytearrays.
