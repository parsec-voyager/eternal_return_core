//! A smooth chart in the core (SmoothChart: a subdivision surface's trees, asked for what they lack) and a
//! level's bars on it or a flat chart (level_bars()).

use super::*;

// ----- a smooth chart -----

/// A smooth chart for points in floats (`smooth::Smooth`): made once from the chart's arrays, then given the trees'
/// shapes and roots as its evaluations ask for them.
#[pyclass(frozen)]
pub(crate) struct SmoothChart {
    pub(crate) chart: smooth::Smooth,
}

/// A motif's bars as `bars::Bars` borrows them: (kind, mirror, polygons, counts, codes, width, span, probe).
pub(crate) struct OwnedBars {
    pub(crate) kind: i64,
    pub(crate) mirror: bool,
    pub(crate) polygons: Vec<f64>,
    pub(crate) counts: Vec<i64>,
    pub(crate) codes: Vec<i8>,
    pub(crate) width: usize,
    pub(crate) span: f64,
    pub(crate) probe: Vec<usize>,
}

pub(crate) fn bars_of(motif: &Bound<'_, PyAny>) -> PyResult<Vec<OwnedBars>> {
    let mut out = Vec::new();
    for item in motif.try_iter()? {
        let item = item?;
        let probe = numbers::<i64>(&item.get_item(7)?, "probe", "int64")?;
        if probe.iter().any(|&q| q < 0) {
            return Err(PyValueError::new_err("a probe corner before the first"));
        }
        out.push(OwnedBars {
            kind: item.get_item(0)?.extract()?,
            mirror: item.get_item(1)?.extract()?,
            polygons: numbers::<f64>(&item.get_item(2)?, "polygons", "float64")?,
            counts: numbers::<i64>(&item.get_item(3)?, "counts", "int64")?,
            codes: numbers::<i8>(&item.get_item(4)?, "codes", "int8")?,
            width: item.get_item(5)?.extract()?,
            span: item.get_item(6)?.extract()?,
            probe: probe.iter().map(|&q| q as usize).collect(),
        });
    }
    Ok(out)
}

/// `bars::level_bars`: a floor level's bars. chart: the map's `Surface` (a flat
/// chart) or `SmoothChart`. The tiles' arrays, one row a tile: face, kind, rot (int64), mirror (uint8), rel
/// (float64, 2), their faces' roots' place (3), ur, vr, and their faces' ev_x, ev_y, sigma, sigma_hi, twist (float64);
/// sides: None, or (normals, 8 a tile; offsets, 4). The rule's kinds, orient (8 a turn), middles (2 a kind), radii.
/// outlined, cores (None: outlined for all): [(kind, mirror, polygons, counts, codes, width, span, probe)].
/// measures: (bar flatness, push share, push step, push least height, push least angle's sine, split ahead).
/// boxed: a coarse level's, every bar cut to the box of half side window round the center; with cover_reach, a bar
/// that holds the disk of that radius round the center is looked for.
/// Returns (corners, sizes, codes, lift, split, cover, left): bytearrays of float64, int64, int8; a float; whether
/// any bar was cut into pieces; the code of a bar that holds the view, or None; and the tiles left undrawn (int64
/// rows). A smooth chart that lacks something for it returns what, by name, as its
/// other calls do.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (chart, face, kind, rot, mirror, rel, place, ur, vr, ev_x, ev_y, sigma, sigma_hi, twist, sides, kinds, orient, middles, radii, scale, small, unit, outlined, cores, center, window, camera, outline_within, height, measures, boxed=false, cover_reach=None))]
pub(crate) fn level_bars<'py>(
    py: Python<'py>,
    chart: &Bound<'py, PyAny>,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    place: &Bound<'py, PyAny>,
    ur: &Bound<'py, PyAny>,
    vr: &Bound<'py, PyAny>,
    ev_x: &Bound<'py, PyAny>,
    ev_y: &Bound<'py, PyAny>,
    sigma: &Bound<'py, PyAny>,
    sigma_hi: &Bound<'py, PyAny>,
    twist: &Bound<'py, PyAny>,
    sides: Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
    kinds: Vec<i64>,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    scale: f64,
    small: f64,
    unit: Option<f64>,
    outlined: &Bound<'py, PyAny>,
    cores: Option<Bound<'py, PyAny>>,
    center: &Bound<'py, PyAny>,
    window: f64,
    camera: Option<Bound<'py, PyAny>>,
    outline_within: f64,
    height: f64,
    measures: (f64, f64, f64, f64, f64, f64),
    boxed: bool,
    cover_reach: Option<f64>,
) -> PyResult<Bound<'py, PyAny>> {
    let floats_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<f64>(value, name, "float64");
    let whole_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<i64>(value, name, "int64");
    let (face, kind, rot) = (whole_of(face, "face")?, whole_of(kind, "kind")?, whole_of(rot, "rot")?);
    let mirror = numbers::<u8>(mirror, "mirror", "uint8")?;
    let (rel, place, ur, vr) = (floats_of(rel, "rel")?, floats_of(place, "place")?, floats_of(ur, "ur")?, floats_of(vr, "vr")?);
    let (ev_x, ev_y, sigma_hi, twist) = (floats_of(ev_x, "ev_x")?, floats_of(ev_y, "ev_y")?, floats_of(sigma_hi, "sigma_hi")?, floats_of(twist, "twist")?);
    let sigma = floats_of(sigma, "sigma")?;
    let sides = match &sides {
        Some((normals, offsets)) => Some((floats_of(normals, "side normals")?, floats_of(offsets, "side offsets")?)),
        None => None,
    };
    let (orient, middles, radii) = (floats_of(orient, "orient")?, floats_of(middles, "middles")?, floats_of(radii, "radii")?);
    let outlined = bars_of(outlined)?;
    let cores = match &cores {
        Some(cores) => Some(bars_of(cores)?),
        None => None,
    };
    let view = bars::View {
        center: floats::<3>(center, "center")?,
        window,
        boxed,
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
    if face.iter().any(|&f| f < 0) {
        return Err(PyValueError::new_err("a face before the first"));
    }
    let (flat, smooth) = (chart.cast::<Surface>().ok(), chart.cast::<SmoothChart>().ok());
    let handle = match (&flat, &smooth) {
        (Some(surface), _) => bars::Chart::Flat(flat_chart(surface.get())?),
        (None, Some(chart)) => bars::Chart::Smooth(&chart.get().chart),
        (None, None) => return Err(PyTypeError::new_err("chart must be a Surface or a SmoothChart")),
    };
    if let bars::Chart::Flat(chart) = &handle {
        if face.iter().any(|&f| f as usize >= chart.len()) {
            return Err(PyValueError::new_err("a face the chart hasn't"));
        }
    }
    let (outlined, cores) = (borrowed(&outlined), cores.as_deref().map(borrowed));
    let tiles = bars::Tiles {
        face: &face, kind: &kind, rot: &rot, mirror: &mirror, rel: &rel, place: &place, ur: &ur, vr: &vr, ev_x: &ev_x, ev_y: &ev_y,
        sigma: &sigma, sigma_hi: &sigma_hi, twist: &twist, sides: sides.as_ref().map(|(normals, offsets)| (normals.as_slice(), offsets.as_slice())),
    };
    let tables = bars::Tables { kinds: &kinds, rots: orient.len() / 8, orient: &orient, middles: &middles, radii: &radii };
    let level = bars::Level { scale, small, unit };
    match py.detach(|| bars::level_bars(&handle, &tiles, &tables, &level, &outlined, cores.as_deref(), &view, &measures)) {
        Ok(found) => {
            let left: Vec<i64> = found.left.iter().map(|&t| t as i64).collect();
            Ok((
                bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
                bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
                bytearray_of(py, &found.codes, i8::to_ne_bytes)?,
                found.lift,
                found.split,
                found.cover,
                bytearray_of(py, &left, i64::to_ne_bytes)?,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

pub(crate) fn stop(error: smooth::Stop) -> PyErr {
    match error {
        smooth::Stop::Bad(text) => PyValueError::new_err(text),
        smooth::Stop::NotHere => PyValueError::new_err("a smooth chart's case that isn't worked out here"),
        smooth::Stop::Need(need) => PyValueError::new_err(format!("a smooth chart needs {need:?}")),
    }
}

#[pymethods]
impl SmoothChart {
    /// order: the patches' order; border: whether no split makes some pieces regular; sides: each face's (3 or 4,
    /// int64); regular: bytes, one a face; patches: float64, order x order x 3 a face; side_normal and side_point:
    /// float64, 8 a face; beyond and beyond_side: int64, 4 a face; beyond_map: float64, 24 a face; quad and triangle: each kind's
    /// regular patch as (M: float64, order x order x controls, D), or None. off_corners: where normals are taken
    /// near extraordinary corners (`smooth::OffCorners`), as (corners' (u, v): float64, 8 a face; middles: 2 a face;
    /// nudges: 4 a face), or None. vertex_fix: nearest points near extraordinary corners searched the robust way
    /// (`smooth::Smooth::vertex_fix`: the add-on flies with it); False, exactly as the add-on's Python reference does
    /// (the parity tests).
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (order, border, sides, regular, patches, side_normal, side_point, beyond, beyond_map, beyond_side, quad=None, triangle=None, off_corners=None, vertex_fix=true))]
    pub(crate) fn new(
        order: usize,
        border: bool,
        sides: &Bound<'_, PyAny>,
        regular: &Bound<'_, PyAny>,
        patches: &Bound<'_, PyAny>,
        side_normal: &Bound<'_, PyAny>,
        side_point: &Bound<'_, PyAny>,
        beyond: &Bound<'_, PyAny>,
        beyond_map: &Bound<'_, PyAny>,
        beyond_side: &Bound<'_, PyAny>,
        quad: Option<(Bound<'_, PyAny>, f64)>,
        triangle: Option<(Bound<'_, PyAny>, f64)>,
        off_corners: Option<(Bound<'_, PyAny>, Bound<'_, PyAny>, Bound<'_, PyAny>)>,
        vertex_fix: bool,
    ) -> PyResult<Self> {
        let kinds = numbers::<i64>(sides, "sides", "int64")?
            .into_iter()
            .map(|count| match count {
                4 => Ok(smooth::Kind::Quad),
                3 => Ok(smooth::Kind::Triangle),
                other => Err(PyValueError::new_err(format!("a face of {other} sides"))),
            })
            .collect::<PyResult<Vec<_>>>()?;
        let pairs = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<[[f64; 2]; 4]>> {
            let flat = numbers::<f64>(value, name, "float64")?;
            if flat.len() != 8 * kinds.len() {
                return Err(PyValueError::new_err(format!("{name}: {} numbers for {} faces", flat.len(), kinds.len())));
            }
            Ok(flat.chunks_exact(8).map(|s| [[s[0], s[1]], [s[2], s[3]], [s[4], s[5]], [s[6], s[7]]]).collect())
        };
        let maps = numbers::<f64>(beyond_map, "beyond_map", "float64")?;
        if maps.len() != 24 * kinds.len() {
            return Err(PyValueError::new_err("beyond_map: 24 numbers a face"));
        }
        let sides = smooth::Sides {
            normal: pairs(side_normal, "side_normal")?,
            point: pairs(side_point, "side_point")?,
            beyond: rows_of::<4>(beyond, "beyond")?,
            beyond_side: rows_of::<4>(beyond_side, "beyond_side")?,
            map: maps.chunks_exact(24).map(|m| std::array::from_fn(|k| [[m[6 * k], m[6 * k + 1], m[6 * k + 2]], [m[6 * k + 3], m[6 * k + 4], m[6 * k + 5]]])).collect(),
        };
        let scheme = |found: Option<(Bound<'_, PyAny>, f64)>| -> PyResult<Option<smooth::Patch>> {
            let Some((m, d)) = found else { return Ok(None) };
            let m = numbers::<f64>(&m, "a scheme's patch", "float64")?;
            let controls = m.len() / (order * order).max(1);
            Ok(Some(smooth::Patch { m, d, controls }))
        };
        let regular = numbers::<u8>(regular, "regular", "bytes")?.into_iter().map(|r| r != 0).collect();
        let patches = numbers::<f64>(patches, "patches", "float64")?;
        let off = match off_corners {
            None => None,
            Some((corner, middle, nudge)) => {
                let corner = pairs(&corner, "off_corners' corners")?;
                let middle = numbers::<f64>(&middle, "off_corners' middles", "float64")?;
                let nudge = numbers::<f64>(&nudge, "off_corners' nudges", "float64")?;
                if middle.len() != 2 * kinds.len() || nudge.len() != 4 * kinds.len() {
                    return Err(PyValueError::new_err("off_corners: 2 middles' and 4 nudges' numbers a face"));
                }
                Some(smooth::OffCorners {
                    corner,
                    middle: middle.chunks_exact(2).map(|m| [m[0], m[1]]).collect(),
                    nudge: nudge.chunks_exact(4).map(|n| [n[0], n[1], n[2], n[3]]).collect(),
                })
            }
        };
        let mut chart = smooth::Smooth::new(order, border, kinds, regular, patches, sides, scheme(quad)?, scheme(triangle)?).map_err(stop)?;
        chart.off_corners = off;
        chart.vertex_fix = vertex_fix;
        Ok(SmoothChart { chart })
    }

    /// A new shape (how many points its nodes have, its regular patch's control points or None): its number.
    #[pyo3(signature = (n, control=None))]
    pub(crate) fn add_shape(&self, n: usize, control: Option<Vec<usize>>) -> PyResult<usize> {
        self.chart.add_shape(n, control).map_err(stop)
    }

    /// A shape's child: None (it can't be worked out), or its shape's number and its matrix (float64, the child's
    /// points by the shape's, row by row).
    #[pyo3(signature = (shape, child, to=None, matrix=None))]
    pub(crate) fn set_child(&self, shape: usize, child: usize, to: Option<usize>, matrix: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let found = match (to, matrix) {
            (Some(to), Some(matrix)) => Some((to, numbers::<f64>(matrix, "matrix", "float64")?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a child's shape and matrix come together")),
        };
        self.chart.set_child(shape, child, found).map_err(stop)
    }

    /// A shape's corners' limit masks (float64, its corners by its points).
    pub(crate) fn set_limits(&self, shape: usize, limits: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_limits(shape, numbers::<f64>(limits, "limits", "float64")?).map_err(stop)
    }

    /// An irregular face's root: its shape's number, its points (float64, three each) and which corners are regular.
    pub(crate) fn set_root(&self, face: usize, shape: usize, points: &Bound<'_, PyAny>, corner_regular: Vec<bool>) -> PyResult<()> {
        let points = numbers::<f64>(points, "points", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        self.chart.set_root(face, shape, points, corner_regular).map_err(stop)
    }

    /// `smooth::Smooth::evaluate`: faces' points at (u, v) or their derivatives, one bytearray of float64 (three a
    /// point) for each (du, dv) of wanted. Or, when a tree's part hasn't been given yet, what's needed: ("root",
    /// face), ("child", shape, child) or ("limits", shape): give it and ask again.
    #[pyo3(signature = (faces, u, v, wanted, depth=None))]
    pub(crate) fn evaluate<'py>(
        &self,
        py: Python<'py>,
        faces: &Bound<'py, PyAny>,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        wanted: Vec<(usize, usize)>,
        depth: Option<usize>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (faces, u, v) = (numbers::<i64>(faces, "faces", "int64")?, numbers::<f64>(u, "u", "float64")?, numbers::<f64>(v, "v", "float64")?);
        match py.detach(|| self.chart.evaluate(&faces, &u, &v, &wanted, depth)) {
            Ok(outs) => {
                let arrays = outs.iter().map(|out| bytearray_of(py, out, f64::to_ne_bytes)).collect::<PyResult<Vec<_>>>()?;
                Ok(pyo3::types::PyList::new(py, arrays)?.into_any())
            }
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// A regular face's patch exactly: its coefficients (order x order x 3 whole numbers) times d.
    pub(crate) fn set_patch(&self, face: usize, d: &Bound<'_, PyAny>, c: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_patch(face, big(d)?, bigs(c)?).map_err(stop)
    }

    /// What's at a node of an irregular face's exact tree (path: bytes, the children's numbers from the root): its
    /// patch (d and c, as `set_patch` takes them) if it's a regular piece; else None, and where there are no borders
    /// its corner that's an extraordinary vertex with the vertex's limit point (three ints or Fractions), if any.
    #[pyo3(signature = (face, path, d=None, c=None, corner=None, point=None))]
    pub(crate) fn set_node(
        &self,
        face: usize,
        path: Vec<u8>,
        d: Option<&Bound<'_, PyAny>>,
        c: Option<&Bound<'_, PyAny>>,
        corner: Option<usize>,
        point: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let leaf = match (d, c) {
            (Some(d), Some(c)) => Some((big(d)?, bigs(c)?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a leaf's d and c come together")),
        };
        let corner = match (corner, point) {
            (Some(corner), Some(point)) => Some((corner, rationals3(point)?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a corner and its point come together")),
        };
        self.chart.set_node(face, &path, leaf, corner).map_err(stop)
    }

    /// By a border: the limit point (three ints or Fractions) of a corner of a node of a face's exact tree.
    pub(crate) fn set_corner(&self, face: usize, path: Vec<u8>, corner: usize, point: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_corner(face, &path, corner, rationals3(point)?).map_err(stop)
    }

    /// `smooth::Smooth::exact_point` in fractions: face's point at exact (u, v) (ints or Fractions), as three
    /// (numerator, denominator); or what's needed first (as `evaluate` says it: also ("patch", face), ("node", face,
    /// path) and ("corner", face, path, corner)).
    pub(crate) fn exact_point<'py>(&self, py: Python<'py>, face: usize, u: &Bound<'py, PyAny>, v: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (rational(u)?, rational(v)?);
        match py.detach(|| self.chart.exact_point(face, &u, &v)) {
            Ok(point) => Ok((fraction_out(py, &point[0])?, fraction_out(py, &point[1])?, fraction_out(py, &point[2])?).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::exact_point` in Q(sqrt 5): face's point at exact (u, v), each a pair (a, b) meaning a + b sqrt
    /// 5, as three pairs of (numerator, denominator); or what's needed first.
    pub(crate) fn point_q5<'py>(&self, py: Python<'py>, face: usize, u: &Bound<'py, PyAny>, v: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (q5(u)?, q5(v)?);
        match py.detach(|| self.chart.exact_point(face, &u, &v)) {
            Ok(point) => {
                let pair = |x: &Q5| -> PyResult<_> { Ok((fraction_out(py, &x.a)?, fraction_out(py, &x.b)?)) };
                Ok((pair(&point[0])?, pair(&point[1])?, pair(&point[2])?).into_pyobject(py)?.into_any())
            }
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::offsets`: an irregular face's points (u, v) + h (gi, gj) (u, v, h: ints or Fractions; gi, gj:
    /// float64, offsets in steps) from its point at (u, v), over h: a bytearray of float64, three a point; or what's
    /// needed first.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn offsets<'py>(
        &self,
        py: Python<'py>,
        face: usize,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        h: &Bound<'py, PyAny>,
        gi: &Bound<'py, PyAny>,
        gj: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (u, v, h) = (rational(u)?, rational(v)?, rational(h)?);
        let (gi, gj) = (numbers::<f64>(gi, "gi", "float64")?, numbers::<f64>(gj, "gj", "float64")?);
        match py.detach(|| self.chart.offsets(face, &u, &v, &h, &gi, &gj)) {
            Ok(found) => Ok(bytearray_of(py, &found.concat(), f64::to_ne_bytes)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::step`: faces' points at (ur + small du, vr + small dv) from their points at (ur, vr), over
    /// small: faces int64, ur and vr float64 (one a face), du and dv float64 (per a face, in a row); a bytearray of
    /// float64, three an offset; or what's needed first.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step<'py>(
        &self,
        py: Python<'py>,
        faces: &Bound<'py, PyAny>,
        ur: &Bound<'py, PyAny>,
        vr: &Bound<'py, PyAny>,
        du: &Bound<'py, PyAny>,
        dv: &Bound<'py, PyAny>,
        per: usize,
        small: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let faces = numbers::<i64>(faces, "faces", "int64")?;
        let (ur, vr) = (numbers::<f64>(ur, "ur", "float64")?, numbers::<f64>(vr, "vr", "float64")?);
        let (du, dv) = (numbers::<f64>(du, "du", "float64")?, numbers::<f64>(dv, "dv", "float64")?);
        match py.detach(|| self.chart.step(&faces, &ur, &vr, &du, &dv, per, small, None)) {
            Ok(found) => Ok(bytearray_of(py, &found, f64::to_ne_bytes)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::nearest`: face's point nearest r (three floats: units from its point (I, J) of a level of N
    /// cells across; I, J, N whole numbers of any size), as (d, free, the sides past, the place): two floats, two
    /// floats, a list, three floats. None for a case that isn't worked out here (by a border, where no piece is
    /// regular); or what's needed first.
    pub(crate) fn nearest<'py>(&self, py: Python<'py>, face: usize, i: &Bound<'py, PyAny>, j: &Bound<'py, PyAny>, n: &Bound<'py, PyAny>, r: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (i, j, n) = (big(i)?, big(j)?, big(n)?);
        let r = floats::<3>(r, "r")?;
        match py.detach(|| self.chart.nearest(face, &i, &j, &n, r)) {
            Ok(found) => Ok(((found.d[0], found.d[1]), (found.free[0], found.free[1]), found.past, (found.place[0], found.place[1], found.place[2])).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(smooth::Stop::NotHere) => Ok(py.None().into_bound(py)),
            Err(error) => Err(stop(error)),
        }
    }

    /// Face's point at exact (u, v) in Q(sqrt 5) from an anchor's (its exact point: (three whole numbers),
    /// denominator), times rho 2^n, as three floats (each difference rounded once); or what's needed first.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn exact_offset<'py>(
        &self,
        py: Python<'py>,
        face: usize,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        anchor: &Bound<'py, PyAny>,
        n: i64,
        rho: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (q5(u)?, q5(v)?);
        let world = world_of(n, rho, anchor)?;
        let found = py.detach(|| {
            self.chart.exact_point(face, &u, &v).map(|point| {
                let two_n = RBig::from(IBig::ONE << n.max(0) as usize);
                [0, 1, 2].map(|k| {
                    let at = RBig::from(world.anchor.x[k].clone()) / RBig::from(world.anchor.d.clone());
                    rho * eternal_return_engine::numbers::float_sqrt(&((&point[k].a - at) * &two_n), &(&point[k].b * &two_n), 5, 64)
                })
            })
        });
        match found {
            Ok(place) => Ok((place[0], place[1], place[2]).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

/// What a smooth chart needs before it can answer, as it's told: a tuple that starts with its name.
pub(crate) fn needed<'py>(py: Python<'py>, need: smooth::Need) -> PyResult<Bound<'py, PyAny>> {
    Ok(match need {
        smooth::Need::Root(face) => ("root", face).into_pyobject(py)?.into_any(),
        smooth::Need::Child(shape, child) => ("child", shape, child).into_pyobject(py)?.into_any(),
        smooth::Need::Limits(shape) => ("limits", shape).into_pyobject(py)?.into_any(),
        smooth::Need::Patch(face) => ("patch", face).into_pyobject(py)?.into_any(),
        smooth::Need::Node(face, path) => ("node", face, pyo3::types::PyBytes::new(py, &path)).into_pyobject(py)?.into_any(),
        smooth::Need::Corner(face, path, corner) => ("corner", face, pyo3::types::PyBytes::new(py, &path), corner).into_pyobject(py)?.into_any(),
    })
}

/// A list of Python ints of any size.
pub(crate) fn bigs(values: &Bound<'_, PyAny>) -> PyResult<Vec<IBig>> {
    values.try_iter()?.map(|value| big(&value?)).collect()
}

/// Three Python ints or Fractions.
pub(crate) fn rationals3(values: &Bound<'_, PyAny>) -> PyResult<[RBig; 3]> {
    Ok([rational(&values.get_item(0)?)?, rational(&values.get_item(1)?)?, rational(&values.get_item(2)?)?])
}

/// A whole number of any size as a Python int.
pub(crate) fn int_out<'py>(py: Python<'py>, value: &IBig) -> PyResult<Bound<'py, PyAny>> {
    let (sign, size) = value.clone().into_parts();
    let text = format!("{}{:x}", if sign == dashu::base::Sign::Negative { "-" } else { "" }, size);
    py.import("builtins")?.getattr("int")?.call1((text, 16))
}

/// A fraction as (numerator, denominator), Python ints.
pub(crate) fn fraction_out<'py>(py: Python<'py>, value: &RBig) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    Ok((int_out(py, value.numerator())?, int_out(py, &IBig::from(value.denominator().clone()))?))
}
