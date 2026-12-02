//! A surface map's mesh (MeshTopology) and world (SurfaceWorld): the point below, a cells map's cells and floor,
//! a mesh's floor, a giant level's pieces on a mesh's lattice or a substitution map's ring, and the bar a point
//! is in.

use super::*;

// ----- a mesh's lattice -----

/// A mesh of quads and triangles as its lattice sees it (`mesh::Mesh`): made once from each face's corners (a list of
/// vertex number tuples) and its chart's bounds, sigma_lo, sigma_hi and bend (float64, one a face). For the point
/// below (surface_below), also each face's ball (middle, three a face, and radius, float64) and its search polynomial
/// (search_order and search_patches: order x order x 3 float64 a face) for a smooth chart, or the vertices' positions
/// (float64, three a vertex) for a flat one, whose own patches it searches.
#[pyclass(frozen)]
pub(crate) struct MeshTopology {
    pub(crate) mesh: mesh::Mesh,
    pub(crate) flat: Option<chart::Bilinear>,
    pub(crate) search: Option<below::Search>,
}

#[pymethods]
impl MeshTopology {
    #[new]
    #[pyo3(signature = (faces, sigma_lo, sigma_hi, bend, positions=None, middle=None, radius=None, search_order=0, search_patches=None))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        faces: Vec<Vec<usize>>,
        sigma_lo: &Bound<'_, PyAny>,
        sigma_hi: &Bound<'_, PyAny>,
        bend: &Bound<'_, PyAny>,
        positions: Option<&Bound<'_, PyAny>>,
        middle: Option<&Bound<'_, PyAny>>,
        radius: Option<&Bound<'_, PyAny>>,
        search_order: usize,
        search_patches: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let (lo, hi, bend) = (numbers::<f64>(sigma_lo, "sigma_lo", "float64")?, numbers::<f64>(sigma_hi, "sigma_hi", "float64")?,
                              numbers::<f64>(bend, "bend", "float64")?);
        let triples = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> {
            Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
        };
        let flat = match positions {
            Some(positions) => Some(chart::Bilinear::new(&triples(positions, "positions")?, &faces).map_err(|error| PyValueError::new_err(format!("{error:?}")))?),
            None => None,
        };
        let search = match (middle, radius) {
            (Some(middle), Some(radius)) => {
                let patches = search_patches.map(|p| numbers::<f64>(p, "search_patches", "float64")).transpose()?;
                let (middle, radius) = (triples(middle, "middle")?, numbers::<f64>(radius, "radius", "float64")?);
                if middle.len() != faces.len() || radius.len() != faces.len()
                    || patches.as_ref().is_some_and(|p| p.len() != faces.len() * search_order * search_order * 3) {
                    return Err(PyValueError::new_err("a search that doesn't fit the mesh's faces"));
                }
                Some(below::Search { middle, radius, order: search_order, patches })
            }
            _ => None,
        };
        let mesh = mesh::Mesh::new(faces, lo, hi, bend).map_err(|error| PyValueError::new_err(error.0))?;
        Ok(MeshTopology { mesh, flat, search })
    }

    pub(crate) fn __len__(&self) -> usize {
        self.mesh.len()
    }
}

/// A world (`below::World`): n cells across a face at its level (a whole number of any size), rho map units a unit,
/// its anchor (face, U, V); its anchor's exact point and the bases' offsets from it kept as the walks find them.
#[pyclass(frozen)]
pub(crate) struct SurfaceWorld {
    pub(crate) world: below::World,
}

#[pymethods]
impl SurfaceWorld {
    #[new]
    pub(crate) fn new(n: &Bound<'_, PyAny>, rho: f64, face: usize, u: &Bound<'_, PyAny>, v: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(SurfaceWorld { world: below::World::new(big(n)?, rho, face, big(u)?, big(v)?) })
    }

    /// `below::World::place_of`: where another world's map is in this one's (the add-on's surface.transform()):
    /// ((x, y, z), scale), on a mesh (MeshTopology) and its chart (a SmoothChart, or None for the mesh's flat one),
    /// k and each world's levels (n); or what the chart needs first
    #[pyo3(signature = (other, topology, chart, k, levels, other_levels))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn place_of<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
        levels: i64,
        other_levels: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let topology = topology.get();
        let handle = match chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let other = other.borrow();
        match self.world.place_of(&handle, &other.world, k, levels, other_levels) {
            Ok((offset, scale)) => Ok(((offset[0], offset[1], offset[2]), scale).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

/// `below::below`: the point of the surface nearest map point p (three floats, map units from the anchor's point), on
/// a mesh (MeshTopology made with its search) in a world (SurfaceWorld), its chart a SmoothChart or (None) the mesh's
/// own flat one, walked from the anchor or from start (face, I, J). Returns (face, I, J, d (two floats), the base's
/// offset, the foot (three floats each), the normal (three floats, or None by a border between quads and triangles,
/// where the host takes it), height); None where the chart leaves the search to the host; or what the chart needs
/// first.
#[pyfunction]
#[pyo3(signature = (topology, world, chart, p, start=None))]
pub(crate) fn surface_below<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    p: &Bound<'py, PyAny>,
    start: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let p = floats::<3>(p, "p")?;
    let start = match start {
        Some(start) => Some((start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?)),
        None => None,
    };
    let (topology, world) = (topology.get(), world.get());
    let search = topology.search.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its search"))?;
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    // (Python's lock kept: a dozen of these a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    match below::below(&topology.mesh, &handle, search, &world.world, p, start) {
        Ok(found) => {
            let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
            Ok((found.face, int_out(py, &found.base.0)?, int_out(py, &found.base.1)?, (found.d[0], found.d[1]),
                triple(found.base_offset), triple(found.foot), found.normal.map(triple), found.height)
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(smooth::Stop::NotHere) => Ok(py.None().into_bound(py)),
        Err(error) => Err(stop(error)),
    }
}

/// `cells::cells`: a square or triangle map's cells of a level (m cells across a face, a whole number of any size;
/// scale map units its own unit) near center (map units from the anchor) out to window, each face's grid no more than
/// cap steps either way, the walk starting at start (face, I, J), on a mesh (MeshTopology), its world (SurfaceWorld)
/// and its chart (a SmoothChart, or None for the mesh's flat one). Returns (faces, kinds, coefs: bytearrays of int64,
/// int8 and int64 (two a cell), roots: [(face, I, J, (x, y, z))] in the walk's order, I and J Python ints), or a need
/// (the chart's: answered, and asked again).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, center, window, cap, start))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn surface_cells<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    center: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let center = floats::<3>(center, "center")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let ask = cells::Ask { m: &m, scale, center, window, cap, start };
    match py.detach(|| cells::cells(&topology.mesh, &handle, &world.world, &ask)) {
        Ok(found) => {
            let coefs: Vec<i64> = found.coef.iter().flatten().copied().collect();
            let roots = found
                .roots
                .iter()
                .map(|root| -> PyResult<_> {
                    Ok((root.face, int_out(py, &root.i)?, int_out(py, &root.j)?, (root.place[0], root.place[1], root.place[2])))
                })
                .collect::<PyResult<Vec<_>>>()?;
            Ok((
                bytearray_of(py, &found.face, i64::to_ne_bytes)?,
                bytearray_of(py, &found.kind, i8::to_ne_bytes)?,
                bytearray_of(py, &coefs, i64::to_ne_bytes)?,
                roots,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// A motif's bars as the engine takes them, borrowed from their owned copies
pub(crate) fn borrowed(motif: &[OwnedBars]) -> Vec<bars::Bars<'_>> {
    motif
        .iter()
        .map(|b| bars::Bars { kind: b.kind, mirror: b.mirror, polygons: &b.polygons, counts: &b.counts, codes: &b.codes, width: b.width, span: b.span, probe: &b.probe })
        .collect()
}

/// `cells::floor`: a cells floor level built all in one (the add-on's built_from_cells()): its cells walked as
/// surface_cells() walks them (m, scale, center, window: the build's reach, times the box's corner for a coarse one;
/// cap and start), a coarse one's faces with cells coarse_coef steps or more from their root re-rooted, its bars as
/// level_bars() builds them (each face's sigma, sigma_hi and twist, a face each of the mesh; the rule's kinds, orient,
/// middles and radii; small and unit; the motif's outlined and cores bars; the view: reach, cover_reach, camera,
/// outline_within and height; measures), and those too big for their distance cut near split_middle (split_tile,
/// split_ratio), on a mesh (MeshTopology), its world (SurfaceWorld) and its chart (a SmoothChart, or None for the
/// mesh's flat one). Returns (corners: float32 from center, sizes: int64, codes: int8, lift, split, cover, bends:
/// whether a cell's face bends, left: the cells level_bars left, int64), or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, center, window, cap, start, coarse, coarse_coef, sigma, sigma_hi, twist, kinds, orient, middles, radii, small, unit, outlined, cores, reach, cover_reach, camera, outline_within, height, measures, split_middle, split_tile, split_ratio))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn cells_floor<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    center: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
    coarse: bool,
    coarse_coef: i64,
    sigma: &Bound<'py, PyAny>,
    sigma_hi: &Bound<'py, PyAny>,
    twist: &Bound<'py, PyAny>,
    kinds: Vec<i64>,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    small: f64,
    unit: Option<f64>,
    outlined: &Bound<'py, PyAny>,
    cores: Option<Bound<'py, PyAny>>,
    reach: f64,
    cover_reach: Option<f64>,
    camera: Option<Bound<'py, PyAny>>,
    outline_within: f64,
    height: f64,
    measures: (f64, f64, f64, f64, f64, f64),
    split_middle: &Bound<'py, PyAny>,
    split_tile: f64,
    split_ratio: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let center = floats::<3>(center, "center")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let floats_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<f64>(value, name, "float64");
    let (sigma, sigma_hi, twist) = (floats_of(sigma, "sigma")?, floats_of(sigma_hi, "sigma_hi")?, floats_of(twist, "twist")?);
    let (orient, middles, radii) = (floats_of(orient, "orient")?, floats_of(middles, "middles")?, floats_of(radii, "radii")?);
    let outlined = bars_of(outlined)?;
    let cores = match &cores {
        Some(cores) => Some(bars_of(cores)?),
        None => None,
    };
    let (outlined, cores) = (borrowed(&outlined), cores.as_deref().map(borrowed));
    let view = bars::View {
        center,
        window: reach,
        boxed: coarse,
        cover_reach,
        camera: match &camera {
            Some(camera) => Some(floats::<3>(camera, "camera")?),
            None => None,
        },
        outline_within,
        height,
    };
    let measures = bars::Measures {
        bar_flatness: measures.0,
        push_share: measures.1,
        push_step: measures.2,
        push_least_height: measures.3,
        push_least_sin: measures.4,
        split_ahead: measures.5,
    };
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let tables = bars::Tables { kinds: &kinds, rots: orient.len() / 8, orient: &orient, middles: &middles, radii: &radii };
    let level = bars::Level { scale, small, unit };
    let ask = cells::Ask { m: &m, scale, center, window, cap, start };
    let floor = cells::FloorAsk {
        coarse,
        coarse_coef,
        sigma: &sigma,
        sigma_hi: &sigma_hi,
        twist: &twist,
        tables: &tables,
        level: &level,
        outlined: &outlined,
        cores: cores.as_deref(),
        view: &view,
        measures: &measures,
        split_middle: floats::<3>(split_middle, "split_middle")?,
        split_tile,
        split_ratio,
    };
    match py.detach(|| cells::floor(&topology.mesh, &handle, &world.world, &ask, &floor)) {
        Ok(found) => {
            let left: Vec<i64> = found.left.iter().map(|&t| t as i64).collect();
            Ok((
                bytearray_of(py, &found.corners, f32::to_ne_bytes)?,
                bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
                bytearray_of(py, &found.codes, i8::to_ne_bytes)?,
                found.lift,
                found.split,
                found.cover,
                found.bends,
                bytearray_of(py, &left, i64::to_ne_bytes)?,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `giant::giant_level`: a giant level's pieces on a mesh's lattice (m cells across a face), worked out for the camera
/// exactly and cut to the window: each piece's kind (int64: 0 a vertex piece, 1 an edge piece), its keys (the add-on's
/// tuples, every piece's in a row) and how many (counts, int64), the camera (three floats, units from the anchor's
/// point), a vertex piece's foot (vertex top, low and plan reach: its stretch) and the window (map units), on a mesh
/// (MeshTopology), its world (SurfaceWorld), its chart (a SmoothChart, or None for the mesh's flat one) and the pieces'
/// shape (PiecesShape); float_within (map units): a piece is worked out in floats where they'd put it no further off
/// than that (0, the default: every piece exactly). Returns what giant_pieces does: (corners, sizes, index, row), or a
/// need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, shape, m, kinds, keys, counts, camera, foot, window, float_within=0.0))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn giant_level<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    shape: &Bound<'py, PiecesShape>,
    m: &Bound<'py, PyAny>,
    kinds: &Bound<'py, PyAny>,
    keys: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    foot: &Bound<'py, PyAny>,
    window: f64,
    float_within: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let (kinds, counts) = (numbers::<i64>(kinds, "kinds", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    if kinds.len() != counts.len() || counts.iter().any(|&c| c < 1) {
        return Err(PyValueError::new_err("a count for each piece, of a key or more"));
    }
    let mut all = Vec::new();
    for key in keys.try_iter()? {
        all.push(key_of(&key?)?);
    }
    if counts.iter().sum::<i64>() as usize != all.len() {
        return Err(PyValueError::new_err(format!("{} keys for counts adding up to {}", all.len(), counts.iter().sum::<i64>())));
    }
    let mut pieces = Vec::with_capacity(kinds.len());
    let mut rest = all.into_iter();
    for (&kind, &count) in kinds.iter().zip(&counts) {
        pieces.push((kind, rest.by_ref().take(count as usize).collect::<Vec<_>>()));
    }
    let camera = floats::<3>(camera, "camera")?;
    let foot = floats::<3>(foot, "foot")?;
    let solids = layout::Solids { vertex_top: foot[0], vertex_low: foot[1], vertex_plan: foot[2], edge_top: 0.0, meet: 0.0 };
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let shape = &shape.get().shape;
    let asked = giant::Asked { m: &m, pieces: &pieces, camera, foot: &solids, window, float_within };
    match py.detach(|| giant::giant_level(&topology.mesh, &handle, &world.world, shape, &asked)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.index, i64::to_ne_bytes)?,
            bytearray_of(py, &found.row, i64::to_ne_bytes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `floor::floor`: a surface map's plain floor near the camera, its level m cells across a face (a whole number of any
/// size; scale map units its own unit), the camera (three floats, units from the anchor's point), the window (map
/// units), each face's grid no more than cap steps either way, the walk starting at start (face, I, J), the drone's
/// height (map units) and the floor's limits (the most cells, the flatness, the most splits), on a mesh
/// (MeshTopology), its world (SurfaceWorld) and its chart (a SmoothChart, or None for the mesh's flat one). Returns
/// (corners, sizes, faces: bytearrays of float64, int64 and int64, whether any cell split), or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, camera, window, cap, start, height, most_cells, flatness, splits))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn surface_floor<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    camera: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
    height: f64,
    most_cells: usize,
    flatness: f64,
    splits: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let camera = floats::<3>(camera, "camera")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let ask = floor::FloorAsk { m: &m, scale, camera, window, cap, start, height, most_cells, flatness, splits };
    match py.detach(|| floor::floor(&topology.mesh, &handle, &world.world, &ask)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.faces, i64::to_ne_bytes)?,
            found.split,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `giant::ring_level`: a substitution map's giant level d's pieces worked out for the camera exactly and cut to the
/// window: each face's root ([(face, tau)]), each piece's kind and count (int64), its corners in a row (their faces,
/// int64, and ring offsets from their faces' roots, int64, four each), their normals (float64, three each), a vertex
/// piece's stretch and an edge piece's scales (float64), the camera (three Fractions, the mesh's units), sqrt 5's bits,
/// the window, rho and N, on a surface (Surface) and its chart (a SmoothChart, or None for the surface's flat one).
/// Returns what giant_pieces does, or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (surface, chart, shape, d, roots, kind, counts, faces, rels, normals, stretch, scales, camera, bits, window, rho, n))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn ring_giant_level<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    chart: Option<&Bound<'py, SmoothChart>>,
    shape: &Bound<'py, PiecesShape>,
    d: i64,
    roots: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    faces: &Bound<'py, PyAny>,
    rels: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    stretch: &Bound<'py, PyAny>,
    scales: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    bits: usize,
    window: f64,
    rho: f64,
    n: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut face_roots = BTreeMap::new();
    for item in roots.try_iter()? {
        let item = item?;
        face_roots.insert(item.get_item(0)?.extract::<i64>()?, element(&item.get_item(1)?)?);
    }
    let (kind, counts) = (numbers::<i64>(kind, "kind", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    let (faces, rels) = (numbers::<i64>(faces, "faces", "int64")?, numbers::<i64>(rels, "rels", "int64")?);
    if rels.len() != 4 * faces.len() {
        return Err(PyValueError::new_err(format!("{} corners' faces, {} ring numbers", faces.len(), rels.len())));
    }
    let corners: Vec<(i64, [i64; 4])> = faces.iter().zip(rels.chunks_exact(4)).map(|(&f, r)| (f, [r[0], r[1], r[2], r[3]])).collect();
    let (normals, stretch, scales) = (
        numbers::<f64>(normals, "normals", "float64")?,
        numbers::<f64>(stretch, "stretch", "float64")?,
        numbers::<f64>(scales, "scales", "float64")?,
    );
    let camera = rationals3(camera)?;
    let n = big(n)?;
    let surface = surface.get();
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let shape = &shape.get().shape;
    let asked = giant::RingAsked {
        d, roots: &face_roots, kind: &kind, counts: &counts, corners: &corners, normals: &normals, stretch: &stretch,
        scales: &scales, camera: &camera, bits, window, rho, n: &n,
    };
    match py.detach(|| giant::ring_level(surface.rule, &surface.frames, &handle, shape, &asked)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.index, i64::to_ne_bytes)?,
            bytearray_of(py, &found.row, i64::to_ne_bytes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `inside::bar`: the bar of a level's tiles on face f that a point is in. Tiles as arrays (face, kind, rot, mirror:
/// int64; rel: float64, two a tile), the point (two floats), per and clearance; the rule's orient (float64, rot x
/// mirror x 2 x 2), middles (float64, two a kind), radii (float64), kinds and reach; the motif's bars, [(kind,
/// polygons, reversed (float64, width x 2 a polygon), width, counts (int64), edges (int64: 1 for an outline strip))].
/// Returns (True for an outline strip, False for a bar's core, None for no bar; the clearance).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn bar_at<'py>(
    face: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    f: i64,
    here: &Bound<'py, PyAny>,
    per: f64,
    clearance: f64,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    kinds: Vec<i64>,
    reach: f64,
    bars: &Bound<'py, PyAny>,
) -> PyResult<(Option<bool>, f64)> {
    let (face, rel, rot, mirror, kind) = (
        numbers::<i64>(face, "face", "int64")?,
        numbers::<f64>(rel, "rel", "float64")?,
        numbers::<i64>(rot, "rot", "int64")?,
        numbers::<i64>(mirror, "mirror", "int64")?,
        numbers::<i64>(kind, "kind", "int64")?,
    );
    let n = face.len();
    if rel.len() != 2 * n || rot.len() != n || mirror.len() != n || kind.len() != n {
        return Err(PyValueError::new_err("the tiles' arrays must be as long as face (rel twice)"));
    }
    let here = floats::<2>(here, "here")?;
    let (orient, middles, radii) = (
        numbers::<f64>(orient, "orient", "float64")?,
        numbers::<f64>(middles, "middles", "float64")?,
        numbers::<f64>(radii, "radii", "float64")?,
    );
    let rots = orient.len() / 8;
    if orient.len() != 8 * rots || rot.iter().any(|&r| r < 0 || r as usize >= rots) || mirror.iter().any(|&m| m != 0 && m != 1)
        || kind.iter().any(|&k| k < 0 || 2 * k as usize + 1 >= middles.len() || k as usize >= radii.len())
    {
        return Err(PyValueError::new_err("a tile's turn, mirror or kind isn't the rule's"));
    }
    let kind_bars = motif_bars(bars)?;
    let tiles = inside::Tiles { face: &face, rel: &rel, rot: &rot, mirror: &mirror, kind: &kind };
    let rule = inside::Rule { orient: &orient, middles: &middles, radii: &radii, kinds: &kinds, reach };
    // (Python's lock kept: asked in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    Ok(inside::bar(&tiles, f, here, per, clearance, &rule, &kind_bars))
}

/// A motif's bars per kind as bar_at() takes them: [(kind, polygons, reversed, width, counts, edges)]
pub(crate) fn motif_bars(bars: &Bound<'_, PyAny>) -> PyResult<std::collections::BTreeMap<i64, inside::Bars>> {
    let mut kind_bars = std::collections::BTreeMap::new();
    for item in bars.try_iter()? {
        let item = item?;
        let width: usize = item.get_item(3)?.extract()?;
        let found = inside::Bars {
            polygons: numbers::<f64>(&item.get_item(1)?, "polygons", "float64")?,
            reversed: numbers::<f64>(&item.get_item(2)?, "reversed", "float64")?,
            width,
            counts: numbers::<i64>(&item.get_item(4)?, "counts", "int64")?,
            edges: numbers::<i64>(&item.get_item(5)?, "edges", "int64")?.into_iter().map(|e| e != 0).collect(),
        };
        let polygons = found.counts.len();
        if found.polygons.len() != polygons * width * 2 || found.reversed.len() != found.polygons.len() || found.edges.len() != polygons
            || found.counts.iter().any(|&c| c < 3 || c as usize > width)
        {
            return Err(PyValueError::new_err("a kind's bars don't fit their width and counts"));
        }
        kind_bars.insert(item.get_item(0)?.extract::<i64>()?, found);
    }
    Ok(kind_bars)
}
