//! The 3D frames' solids (PiecesShape) and a giant level's pieces cut to a window round the camera.

use super::*;

/// The 3D parts' solids by kind, for [`giant_pieces`]: `faces`, each (its kind: 0 a vertex piece's, 1 an edge
/// piece's; the piece it's of; its corners, float64, three numbers each), `prisms`, each (its kind, the two axes its
/// polygon is in, the polygon, float64, two numbers a corner, low, high), the height edge pieces meet the vertex
/// pieces at (`meet`) and the vertex pieces' height (`top`).
#[pyclass(frozen)]
pub(crate) struct PiecesShape {
    pub(crate) shape: pieces::Shape,
}

#[pymethods]
impl PiecesShape {
    /// (bend: how its edge pieces' giant ones are bent to follow the floor, as the host's instanced ones are
    /// (pieces::Bend): "curve", "halves", or None for straight)
    #[new]
    #[pyo3(signature = (faces, prisms, meet, top, bend=None))]
    pub(crate) fn new(faces: &Bound<'_, PyAny>, prisms: &Bound<'_, PyAny>, meet: f64, top: f64, bend: Option<&str>) -> PyResult<PiecesShape> {
        let bend = match bend {
            None => None,
            Some("curve") => Some(pieces::Bend::Curve),
            Some("halves") => Some(pieces::Bend::Halves),
            Some(other) => return Err(PyValueError::new_err(format!("a bend there isn't: {other}"))),
        };
        let kind_of = |item: &Bound<'_, PyAny>| -> PyResult<usize> {
            let kind: usize = item.get_item(0)?.extract()?;
            if kind > 1 { Err(PyValueError::new_err("a piece of a kind there isn't")) } else { Ok(kind) }
        };
        let mut shape = pieces::Shape { meet, top, bend, ..Default::default() };
        for item in faces.try_iter()? {
            let item = item?;
            let kind = &mut shape.kinds[kind_of(&item)?];
            kind.index.push(item.get_item(1)?.extract()?);
            kind.faces.push(numbers::<f64>(&item.get_item(2)?, "a face's corners", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect());
        }
        for item in prisms.try_iter()? {
            let item = item?;
            let (a, b): (usize, usize) = (item.get_item(1)?.extract()?, item.get_item(2)?.extract()?);
            if a > 2 || b > 2 || a == b {
                return Err(PyValueError::new_err("a prism's polygon in axes there aren't"));
            }
            let polygon = numbers::<f64>(&item.get_item(3)?, "a prism's polygon", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            shape.kinds[kind_of(&item)?].prisms.push(pieces::Prism { a, b, k: 3 - a - b, polygon, low: item.get_item(4)?.extract()?, high: item.get_item(5)?.extract()? });
        }
        Ok(PiecesShape { shape })
    }
}

/// `pieces::giant_pieces`: a level's giant pieces worked out for the camera and cut to the window (a cube of
/// `window` map units' half side round it). Each piece's `kind`
/// (int64), how many lattice points it stands on (`counts`, int64), those `points` and `normals` in a row (float64,
/// three numbers each: the points from each piece's first, in the level's own units), a vertex piece's `stretch`
/// (float64, NaN for none) and an edge piece's ends' `scales` (float64, two a piece). The camera from each piece's
/// first point: `relative` (float64, three a piece, the level's units) with `scale` (a level unit in map units); or
/// `exact` (three Fractions a piece, the mesh's units) with the level's `unit` in the mesh's (a Fraction), `rho` and
/// `n` (a map unit is rho n of the mesh's). Returns the faces' corners (float64, from the camera, map units), how many
/// each has (int64), the piece of the shape each is of (int64) and the piece among those given (int64): bytearrays.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (shape, kind, counts, points, normals, stretch, scales, window, relative=None, scale=None, exact=None, unit=None, rho=None, n=None))]
pub(crate) fn giant_pieces<'py>(
    py: Python<'py>,
    shape: &Bound<'py, PiecesShape>,
    kind: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    points: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    stretch: &Bound<'py, PyAny>,
    scales: &Bound<'py, PyAny>,
    window: f64,
    relative: Option<Bound<'py, PyAny>>,
    scale: Option<f64>,
    exact: Option<Bound<'py, PyAny>>,
    unit: Option<Bound<'py, PyAny>>,
    rho: Option<f64>,
    n: Option<Bound<'py, PyAny>>,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let (kind, counts) = (numbers::<i64>(kind, "kind", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    let (points, normals) = (numbers::<f64>(points, "points", "float64")?, numbers::<f64>(normals, "normals", "float64")?);
    let (stretch, scales) = (numbers::<f64>(stretch, "stretch", "float64")?, numbers::<f64>(scales, "scales", "float64")?);
    let given = pieces::Given { kind: &kind, counts: &counts, points: &points, normals: &normals, stretch: &stretch, scales: &scales };
    let shape = &shape.get().shape;
    let found = match (&relative, scale, &exact, &unit, rho, &n) {
        (Some(relative), Some(scale), None, None, None, None) => {
            let relative = numbers::<f64>(relative, "relative", "float64")?;
            py.detach(|| pieces::giant_pieces(shape, &given, &pieces::Cameras::Float { relative: &relative, scale }, window))
        }
        (None, None, Some(exact), Some(unit), Some(rho), Some(n)) => {
            let mut places = Vec::new();
            for item in exact.try_iter()? {
                places.push(rationals3(&item?)?);
            }
            let (unit, n) = (rational(unit)?, big(n)?);
            py.detach(|| pieces::giant_pieces(shape, &given, &pieces::Cameras::Exact { relative: &places, unit: &unit, rho, n: &n }, window))
        }
        _ => return Err(PyTypeError::new_err("the camera as relative and scale, or as exact, unit, rho and n")),
    }
    .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
        bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
        bytearray_of(py, &found.index, i64::to_ne_bytes)?,
        bytearray_of(py, &found.row, i64::to_ne_bytes)?,
    ))
}

/// `pieces::split_shells`: faces (`corners`, float64, three numbers each, from the camera; `sizes`, int64) split at
/// the cubes of half side `fine`, 4 `fine`, 16 `fine`... under `window` round the camera. Returns the parts' corners
/// (float64), sizes (int64) and the face each is of (int64): bytearrays.
#[pyfunction]
pub(crate) fn split_shells<'py>(
    py: Python<'py>,
    corners: &Bound<'py, PyAny>,
    sizes: &Bound<'py, PyAny>,
    fine: f64,
    window: f64,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let (corners, sizes) = (numbers::<f64>(corners, "corners", "float64")?, numbers::<i64>(sizes, "sizes", "int64")?);
    let (out, out_sizes, of) = py.detach(|| pieces::split_shells(&corners, &sizes, fine, window)).map_err(|error| PyValueError::new_err(error.0))?;
    Ok((bytearray_of(py, &out, f64::to_ne_bytes)?, bytearray_of(py, &out_sizes, i64::to_ne_bytes)?, bytearray_of(py, &of, i64::to_ne_bytes)?))
}
