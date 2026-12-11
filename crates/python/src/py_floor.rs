//! The floor's tick in the core: the frames' builds due, the floor's decisions and records, its measures, the
//! cells floor (CellMotif, CellGiants, CellFloor), a mesh's lattice near a point, the frames' lay-out, the shared
//! motion and the view's reach.

use super::*;

/// `frames::due`: the 3D frames' builds due in a tick. tick: (h, q, soon, velocity, speed, facing, descent, n, margin,
/// build, ahead, first, in_view, wait, cost_cells, cost_whole); tunables: (ink, refresh, view_reach, urgency_time,
/// lead_most, loops_stale); levels: [(level, size, early or None, first_radius, built or None)], built: (level, n,
/// radius, center, up, cell, offset, scale). Returns [(priority, level, radius, led, at or None)], the most worth first.
#[pyfunction]
pub(crate) fn frames_due<'py>(
    py: Python<'py>,
    tick: &Bound<'py, PyAny>,
    tunables: &Bound<'py, PyAny>,
    levels: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let t = |k: usize| tick.get_item(k);
    let f = |k: usize| -> PyResult<f64> { t(k)?.extract::<f64>() };
    let tick = frames::Tick {
        h: f(0)?,
        q: floats::<3>(&t(1)?, "q")?,
        soon: floats::<3>(&t(2)?, "soon")?,
        velocity: floats::<3>(&t(3)?, "velocity")?,
        speed: f(4)?,
        facing: f(5)?,
        descent: f(6)?,
        n: t(7)?.extract()?,
        margin: f(8)?,
        build: f(9)?,
        ahead: f(10)?,
        first: t(11)?.extract()?,
        in_view: t(12)?.extract()?,
        wait: f(13)?,
        cost_cells: f(14)?,
        cost_whole: f(15)?,
    };
    let u = |k: usize| -> PyResult<f64> { tunables.get_item(k)?.extract::<f64>() };
    let tunables = frames::Tunables {
        ink: u(0)?,
        refresh: u(1)?,
        view_reach: u(2)?,
        urgency_time: u(3)?,
        lead_most: u(4)?,
        loops_stale: tunables.get_item(5)?.extract()?,
    };
    let mut found = Vec::new();
    for item in levels.try_iter()? {
        let item = item?;
        let early = item.get_item(2)?;
        let built = item.get_item(4)?;
        let built = if built.is_none() {
            None
        } else {
            let b = |k: usize| built.get_item(k);
            Some(frames::Built {
                level: b(0)?.extract()?,
                n: b(1)?.extract()?,
                radius: b(2)?.extract()?,
                center: floats::<3>(&b(3)?, "a build's center")?,
                up: floats::<3>(&b(4)?, "a build's up")?,
                cell: b(5)?.extract()?,
                offset: floats::<3>(&b(6)?, "a build's offset")?,
                scale: b(7)?.extract()?,
            })
        };
        found.push(frames::Level {
            level: item.get_item(0)?.extract()?,
            size: item.get_item(1)?.extract()?,
            early: if early.is_none() { None } else { Some(early.extract()?) },
            first_radius: item.get_item(3)?.extract()?,
            built,
        });
    }
    // (Python's lock kept: once a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let due = frames::due(&tick, &tunables, &found);
    let answer = pyo3::types::PyList::empty(py);
    for d in due {
        let at = d.at.map(|a| (a[0], a[1], a[2]));
        answer.append((d.priority, d.level, d.radius, d.led, at))?;
    }
    Ok(answer.into_any())
}

/// A floor level's record as a tuple: (center (3), camera (3) or None, scale, window, shown, coarse, cover, empty,
/// split_height or None, holds or None, urgent or None, faces)
pub(crate) fn settle_record(value: &Bound<'_, PyAny>) -> PyResult<settle::Record> {
    let item = |k: usize| value.get_item(k);
    let optional = |k: usize| -> PyResult<Option<f64>> {
        let x = item(k)?;
        if x.is_none() { Ok(None) } else { Ok(Some(x.extract::<f64>()?)) }
    };
    let camera = item(1)?;
    Ok(settle::Record {
        center: floats::<3>(&item(0)?, "a record's center")?,
        camera: if camera.is_none() { None } else { Some(floats::<3>(&camera, "a record's camera")?) },
        scale: item(2)?.extract()?,
        window: item(3)?.extract()?,
        shown: item(4)?.extract()?,
        coarse: item(5)?.extract()?,
        cover: item(6)?.extract()?,
        empty: item(7)?.extract()?,
        split_height: optional(8)?,
        holds: optional(9)?,
        urgent: optional(10)?,
        faces: item(11)?.extract()?,
    })
}

/// `settle::decide`: a floor's tick in flight, its decisions. tick: (height, foot, foot_soon, camera_soon, velocity,
/// speed, flown, descent, floor_wait, sight, sight_ahead, radius, tile0, px0, finest, plain, drawable, shrink and
/// outline_within (lists, a level each from drawable to finest), fade (a list), min_bar_px, cost_coarse, cost_plain);
/// tunables: (fade_steps, fade_grain, fade_hold, ink, urgent_share, refresh, view_reach, urgency_time, build_slack,
/// overbuilt, split_follow, write_faces and, if given, dive_lead: none is 0); drawn: [(d, has_object, record)]; ready: [(d, record)]; jobs: the levels with builds
/// under way. Returns (actions: ("write", d, shown), ("drop", d), ("recolor", d, shown), ("ask", d, shown, coarse,
/// priority, urgent, center, reach), ("free", d), ("cancel", d); wanted: [(d, shown, coarse)] finest first; covered).
/// The tick as floor_decide() takes it (its docstring has the order)
pub(crate) fn settle_tick(tick: &Bound<'_, PyAny>) -> PyResult<settle::Tick> {
    let t = |k: usize| tick.get_item(k);
    let f = |k: usize| -> PyResult<f64> { t(k)?.extract::<f64>() };
    let (drawable, finest) = (t(16)?.extract::<i64>()?, t(14)?.extract::<i64>()?);
    let tick = settle::Tick {
        height: f(0)?,
        foot: floats::<3>(&t(1)?, "foot")?,
        foot_soon: floats::<3>(&t(2)?, "foot_soon")?,
        camera_soon: floats::<3>(&t(3)?, "camera_soon")?,
        velocity: floats::<3>(&t(4)?, "velocity")?,
        speed: f(5)?,
        flown: f(6)?,
        descent: f(7)?,
        floor_wait: f(8)?,
        sight: f(9)?,
        sight_ahead: f(10)?,
        radius: f(11)?,
        tile0: f(12)?,
        px0: f(13)?,
        finest,
        plain: t(15)?.extract()?,
        drawable,
        first_level: drawable,
        shrink: t(17)?.extract()?,
        outline_within: t(18)?.extract()?,
        fade: t(19)?.extract()?,
        min_bar_px: f(20)?,
        cost_coarse: f(21)?,
        cost_plain: f(22)?,
    };
    if finest >= drawable && (tick.shrink.len() as i64) < finest - drawable + 1 || tick.outline_within.len() != tick.shrink.len() {
        return Err(PyValueError::new_err("shrink and outline_within: a level each from drawable to finest"));
    }
    Ok(tick)
}

/// The tunables as floor_decide() takes them (its docstring has the order)
pub(crate) fn settle_tunables(tunables: &Bound<'_, PyAny>) -> PyResult<settle::Tunables> {
    let u = |k: usize| -> PyResult<f64> { tunables.get_item(k)?.extract::<f64>() };
    Ok(settle::Tunables {
        fade_steps: u(0)?,
        fade_grain: u(1)?,
        fade_hold: u(2)?,
        ink: u(3)?,
        urgent_share: u(4)?,
        refresh: u(5)?,
        view_reach: u(6)?,
        urgency_time: u(7)?,
        build_slack: u(8)?,
        overbuilt: u(9)?,
        split_follow: u(10)?,
        write_faces: tunables.get_item(11)?.extract()?,
        // (a thirteenth, if the host gives one: none leads no rebuild by the dive, as the hosts did before it)
        dive_lead: if tunables.len()? > 12 { tunables.get_item(12)?.extract()? } else { 0.0 },
    })
}

/// floor_decide()'s answer: (actions, wanted, covered) as its docstring has them
pub(crate) fn settle_answer(py: Python<'_>, decided: settle::Decided) -> PyResult<Bound<'_, PyAny>> {
    let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
    let actions = pyo3::types::PyList::empty(py);
    for action in decided.actions {
        let item = match action {
            settle::Action::Write { d, shown } => ("write", d, shown).into_pyobject(py)?.into_any(),
            settle::Action::Drop { d } => ("drop", d).into_pyobject(py)?.into_any(),
            settle::Action::Recolor { d, shown } => ("recolor", d, shown).into_pyobject(py)?.into_any(),
            settle::Action::Ask { d, shown, coarse, priority, urgent, center, reach } => {
                ("ask", d, shown, coarse, priority, urgent, triple(center), reach).into_pyobject(py)?.into_any()
            }
            settle::Action::Free { d } => ("free", d).into_pyobject(py)?.into_any(),
            settle::Action::Cancel { d } => ("cancel", d).into_pyobject(py)?.into_any(),
        };
        actions.append(item)?;
    }
    Ok((actions, decided.wanted, decided.covered).into_pyobject(py)?.into_any())
}

#[pyfunction]
pub(crate) fn floor_decide<'py>(
    py: Python<'py>,
    tick: &Bound<'py, PyAny>,
    tunables: &Bound<'py, PyAny>,
    drawn: &Bound<'py, PyAny>,
    ready: &Bound<'py, PyAny>,
    jobs: Vec<i64>,
) -> PyResult<Bound<'py, PyAny>> {
    let (tick, tunables) = (settle_tick(tick)?, settle_tunables(tunables)?);
    let mut drawn_levels = Vec::new();
    for item in drawn.try_iter()? {
        let item = item?;
        drawn_levels.push((item.get_item(0)?.extract::<i64>()?, item.get_item(1)?.extract::<bool>()?, settle_record(&item.get_item(2)?)?));
    }
    let mut ready_levels = Vec::new();
    for item in ready.try_iter()? {
        let item = item?;
        ready_levels.push((item.get_item(0)?.extract::<i64>()?, settle_record(&item.get_item(1)?)?));
    }
    // (Python's lock kept: once a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let decided = settle::decide(&tick, &tunables, drawn_levels, ready_levels, &jobs);
    settle_answer(py, decided)
}

/// A record as built (records::Built): given_record()'s tuple without the scale, its center and camera in its own
/// world's map units: (center, camera or None, window, shown, coarse, cover, empty, split_height, holds, urgent, faces)
pub(crate) fn built_of(value: &Bound<'_, PyAny>) -> PyResult<records::Built> {
    let item = |k: usize| value.get_item(k);
    let optional = |k: usize| -> PyResult<Option<f64>> {
        let x = item(k)?;
        if x.is_none() { Ok(None) } else { Ok(Some(x.extract::<f64>()?)) }
    };
    let camera = item(1)?;
    Ok(records::Built {
        center: floats::<3>(&item(0)?, "a record's center")?,
        camera: if camera.is_none() { None } else { Some(floats::<3>(&camera, "a record's camera")?) },
        window: item(2)?.extract()?,
        shown: item(3)?.extract()?,
        coarse: item(4)?.extract()?,
        cover: item(5)?.extract()?,
        empty: item(6)?.extract()?,
        split_height: optional(7)?,
        holds: optional(8)?,
        urgent: optional(9)?,
        faces: item(10)?.extract()?,
    })
}

/// A floor's records kept by the core (records::Records): each level drawn and each finished build still to write, in
/// its own world's units with the world's text, placed in today's map when asked (placed(): as given_record() places
/// them) and decided from (decide(): as floor_decide() decides).
#[pyclass(name = "FloorRecords", module = "eternal_return_core._native")]
pub(crate) struct FloorRecords {
    pub(crate) records: Mutex<records::Records>,
    pub(crate) places: Mutex<below::Places>,
}

impl FloorRecords {
    /// Runs f on the records with today's world (here, its text) on a mesh (MeshTopology) and its chart (a
    /// SmoothChart, or None for the mesh's own flat one); the chart's needs come back as needed() has them
    #[allow(clippy::type_complexity)]
    pub(crate) fn with<'py>(
        &self,
        py: Python<'py>,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        f: impl FnOnce(&mut records::Records, &mut below::Places, &mesh::Mesh, &chart::Chart, &below::World) -> Result<Bound<'py, PyAny>, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let topology = topology.get();
        let handle = match chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let here = here.borrow();
        let mut records = self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?;
        let mut places = self.places.lock().map_err(|_| PyValueError::new_err("the places' lock was poisoned"))?;
        match f(&mut records, &mut places, &topology.mesh, &handle, &here.world) {
            Ok(answer) => Ok(answer),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

#[pymethods]
impl FloorRecords {
    #[new]
    pub(crate) fn new() -> Self {
        FloorRecords { records: Mutex::new(records::Records::default()), places: Mutex::new(below::Places::default()) }
    }

    /// Level d drawn (with an object or not), built in the world of that text: built_of()'s tuple
    pub(crate) fn set_drawn(&self, d: i64, has_object: bool, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.set_drawn(d, has_object, world, built);
        Ok(())
    }

    /// Level d drawn no more
    pub(crate) fn forget_drawn(&self, d: i64) -> PyResult<()> {
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.forget_drawn(d);
        Ok(())
    }

    /// Level d's build finished, still to write, built in the world of that text: built_of()'s tuple
    pub(crate) fn set_ready(&self, d: i64, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.set_ready(d, world, built);
        Ok(())
    }

    /// Level d's finished build written or let go
    pub(crate) fn forget_ready(&self, d: i64) -> PyResult<()> {
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.forget_ready(d);
        Ok(())
    }

    /// (levels drawn, builds waiting to be written)
    pub(crate) fn counts(&self) -> PyResult<(usize, usize)> {
        Ok(self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.counts())
    }

    /// Every record placed in today's map (records::Records::placed(): here_text and here, today's world as text and
    /// SurfaceWorld; a mesh whose faces split k x k): ([(d, has_object, record)], [(d, record)]), each record as
    /// given_record() has it; or what the chart needs first
    #[pyo3(signature = (here_text, here, topology, chart, k))]
    pub(crate) fn placed<'py>(
        &self,
        py: Python<'py>,
        here_text: &str,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, topology, chart, |records, places, mesh, chart, world| {
            let (drawn, ready) = records.placed(places, mesh, chart, k, here_text, world)?;
            let tuple = |r: settle::Record| {
                let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
                ((triple(r.center), r.camera.map(triple), r.scale, r.window, r.shown, r.coarse), (r.cover, r.empty, r.split_height, r.holds, r.urgent, r.faces))
            };
            let drawn: Vec<_> = drawn.into_iter().map(|(d, has_object, r)| (d, has_object, tuple(r))).collect();
            let ready: Vec<_> = ready.into_iter().map(|(d, r)| (d, tuple(r))).collect();
            (drawn, ready).into_pyobject(py).map(|x| x.into_any()).map_err(|e| smooth::Stop::Bad(e.to_string()))
        })
    }

    /// The floor's tick decided from the records kept (records::Records::decide()): floor_decide()'s tick, tunables
    /// and jobs, today's world as placed() takes it; floor_decide()'s answer, or what the chart needs first
    #[pyo3(signature = (here_text, here, topology, chart, k, tick, tunables, jobs))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn decide<'py>(
        &self,
        py: Python<'py>,
        here_text: &str,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
        tick: &Bound<'py, PyAny>,
        tunables: &Bound<'py, PyAny>,
        jobs: Vec<i64>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (tick, tunables) = (settle_tick(tick)?, settle_tunables(tunables)?);
        self.with(py, here, topology, chart, |records, places, mesh, chart, world| {
            let decided = records.decide(places, mesh, chart, k, here_text, world, &tick, &tunables, &jobs)?;
            settle_answer(py, decided).map_err(|e| smooth::Stop::Bad(e.to_string()))
        })
    }
}

/// A floor's settings as floor_measure() and CellFloor take them: (focal, bar, outline, radius, min_bar_px, sight,
/// fade band, fade grain, fade steps)
pub(crate) fn tick_settings(settings: &Bound<'_, PyAny>) -> PyResult<tick::Settings> {
    let g = |k: usize| -> PyResult<f64> { settings.get_item(k)?.extract::<f64>() };
    Ok(tick::Settings {
        focal: g(0)?,
        bar: g(1)?,
        outline: g(2)?,
        radius: g(3)?,
        min_bar_px: g(4)?,
        sight: g(5)?,
        fade: settings.get_item(6)?.extract()?,
        fade_grain: g(7)?,
        fade_steps: g(8)?,
    })
}

/// `tick::measure`: a floor's tick measured (the add-on's FloorTick._take() up to the giant levels' edge), on a mesh
/// (MeshTopology) with each vertex's tile edge (corner_edges: the add-on's surface_substitution.corner_edges()), a world
/// of n cells across a face (levels of them; its map's rho), the levels shrinking as shrink says (a cells map's k, or a
/// substitution rule's name), the point below as under (face, I, J, (d0, d1), height, foot: the world's Below), the
/// camera, velocity, flown and descent, and settings (focal, bar, outline, radius, min_bar_px, sight, fade band,
/// fade grain, fade steps). Returns (r, tile0, px0, height, foot, speed, foot_soon, camera_soon, sight, sight_ahead,
/// finest, plain, drawable, then each level's shrink, outline reach and fade steps from level lo to the finest).
#[pyfunction]
#[pyo3(signature = (topology, corner_edges, n, levels, rho, shrink, under, camera, velocity, flown, descent, settings, lo))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn floor_measure<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    corner_edges: Vec<f64>,
    n: &Bound<'py, PyAny>,
    levels: i64,
    rho: f64,
    shrink: &Bound<'py, PyAny>,
    under: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    velocity: &Bound<'py, PyAny>,
    flown: f64,
    descent: f64,
    settings: &Bound<'py, PyAny>,
    lo: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let shrink = if let Ok(k) = shrink.extract::<i64>() {
        tick::Shrink::Cells(k)
    } else {
        let name: String = shrink.extract()?;
        tick::Shrink::Rule(rule::Rule::shared(&name).ok_or_else(|| PyValueError::new_err(format!("no rule named {name}")))?)
    };
    let mesh = &topology.get().mesh;
    let (i, j) = (big(&under.get_item(1)?)?, big(&under.get_item(2)?)?);
    let under = tick::Under {
        face: under.get_item(0)?.extract()?,
        base: (&i, &j),
        d: floats::<2>(&under.get_item(3)?, "d")?,
        height: under.get_item(4)?.extract()?,
        foot: floats::<3>(&under.get_item(5)?, "foot")?,
    };
    if under.face >= mesh.len() || mesh.face_corners(under.face).iter().any(|&v| v >= corner_edges.len()) {
        return Err(PyValueError::new_err("a face or a corner the mesh or corner_edges hasn't"));
    }
    let settings = tick_settings(settings)?;
    let m = tick::measure(mesh, &corner_edges, &big(n)?, levels, rho, shrink, &under, floats::<3>(camera, "camera")?, floats::<3>(velocity, "velocity")?, flown, descent, settings);
    let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
    let range = lo..=m.finest;
    let per = (range.clone().map(|d| m.shrink(d)).collect::<Vec<_>>(), range.clone().map(|d| m.outline_within(d)).collect::<Vec<_>>(), range.map(|d| m.fade_steps(d)).collect::<Vec<_>>());
    Ok((
        (m.r, m.tile0, m.px0, m.height, triple(m.foot), m.speed, triple(m.foot_soon), triple(m.camera_soon)),
        (m.sight, m.sight_ahead, m.finest, m.plain, m.drawable),
        per,
    )
        .into_pyobject(py)?
        .into_any())
}

/// A cells map's motif kept in the core (inside::CellMotif), made once: from [(kind, polygons, width, counts, edges,
/// paints)], each kind's pieces as numpy arrays (polygons float64, width corners a piece, flattened; counts, edges
/// and paints int64, one a piece)
#[pyclass(name = "CellMotif", module = "eternal_return_core._native", frozen)]
pub(crate) struct CellMotif {
    pub(crate) motif: inside::CellMotif,
}

#[pymethods]
impl CellMotif {
    #[new]
    pub(crate) fn new(kinds: &Bound<'_, PyAny>) -> PyResult<Self> {
        let mut motif = inside::CellMotif::default();
        for item in kinds.try_iter()? {
            let item = item?;
            let kind: i64 = item.get_item(0)?.extract()?;
            let width: usize = item.get_item(2)?.extract()?;
            let bars = inside::Bars {
                polygons: numbers::<f64>(&item.get_item(1)?, "polygons", "float64")?,
                reversed: Vec::new(),
                width,
                counts: numbers::<i64>(&item.get_item(3)?, "counts", "int64")?,
                edges: numbers::<i64>(&item.get_item(4)?, "edges", "int64")?.into_iter().map(|e| e != 0).collect(),
            };
            let paints = numbers::<i64>(&item.get_item(5)?, "paints", "int64")?;
            let pieces = bars.counts.len();
            if bars.polygons.len() != pieces * width * 2 || bars.edges.len() != pieces || paints.len() != pieces
                || bars.counts.iter().any(|&c| c < 3 || c as usize > width)
            {
                return Err(PyValueError::new_err("a kind's pieces don't fit their width, counts, edges and paints"));
            }
            motif.bars.insert(kind, bars);
            motif.paints.insert(kind, paints);
        }
        Ok(CellMotif { motif })
    }
}

/// `inside::cell`: whether the point below is in one of a cells map's level's pieces (the add-on's
/// surface_cells.inside()), its motif a CellMotif: on a world of n cells across a face (levels of them, k x k a level;
/// rho), level `level`, the point's face's sides, its base (I, J) and d, the face's sigma. Returns (None or (strip,
/// paint), clearance).
#[pyfunction]
#[pyo3(signature = (motif, n, levels, k, rho, level, sides, i, j, d, sigma))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn cell_inside(
    motif: &Bound<'_, CellMotif>,
    n: &Bound<'_, PyAny>,
    levels: i64,
    k: i64,
    rho: f64,
    level: i64,
    sides: usize,
    i: &Bound<'_, PyAny>,
    j: &Bound<'_, PyAny>,
    d: &Bound<'_, PyAny>,
    sigma: f64,
) -> PyResult<(Option<(bool, i64)>, f64)> {
    if k < 2 || level < 0 {
        return Err(PyValueError::new_err("k under 2 or a level under 0"));
    }
    let (i, j) = (big(i)?, big(j)?);
    Ok(inside::cell(&big(n)?, levels, k, rho, level, sides, (&i, &j), floats::<2>(d, "d")?, sigma, &motif.get().motif))
}

/// A cells map's giant levels kept by the core (giants::Giants): their answers and the last tint walk. Each call takes
/// the tick's here: (today's world's text, its SurfaceWorld, levels, k, the MeshTopology, its chart (a SmoothChart or
/// None for the mesh's flat one), the face below, its sides and sigma, the base's I and J, d (two floats), the foot
/// (map units), the sight, the map's CellMotif); the chart's needs come back as needed() has them.
#[pyclass(name = "CellGiants", module = "eternal_return_core._native")]
pub(crate) struct CellGiants {
    pub(crate) giants: Mutex<(giants::Giants, below::Places)>,
}

impl CellGiants {
    pub(crate) fn with<'py, T: IntoPyObject<'py>>(
        &self,
        py: Python<'py>,
        here: &Bound<'py, PyAny>,
        f: impl FnOnce(&mut giants::Giants, &mut below::Places, &giants::Here) -> Result<T, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let item = |k: usize| here.get_item(k);
        let text: String = item(0)?.extract()?;
        let world = item(1)?.cast_into::<SurfaceWorld>()?;
        let topology = item(4)?.cast_into::<MeshTopology>()?;
        let chart_item = item(5)?;
        let smooth_chart = if chart_item.is_none() { None } else { Some(chart_item.cast_into::<SmoothChart>()?) };
        let motif = item(14)?.cast_into::<CellMotif>()?;
        let topology = topology.get();
        let handle = match &smooth_chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let (i, j) = (big(&item(9)?)?, big(&item(10)?)?);
        let world = world.borrow();
        let face: usize = item(6)?.extract()?;
        if face >= topology.mesh.len() {
            return Err(PyValueError::new_err("a face the mesh hasn't"));
        }
        let at = giants::Here {
            text: &text,
            world: &world.world,
            levels: item(2)?.extract()?,
            k: item(3)?.extract()?,
            mesh: &topology.mesh,
            chart: &handle,
            face,
            sides: item(7)?.extract()?,
            sigma: item(8)?.extract()?,
            base: (&i, &j),
            d: floats::<2>(&item(11)?, "d")?,
            foot: floats::<3>(&item(12)?, "foot")?,
            sight: item(13)?.extract()?,
            motif: &motif.get().motif,
        };
        if at.k < 2 {
            return Err(PyValueError::new_err("k under 2"));
        }
        let mut kept = self.giants.lock().map_err(|_| PyValueError::new_err("the giants' lock was poisoned"))?;
        let (giants, places) = &mut *kept;
        match f(giants, places, &at) {
            Ok(answer) => answer.into_bound_py_any(py),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

#[pymethods]
impl CellGiants {
    #[new]
    pub(crate) fn new() -> Self {
        CellGiants { giants: Mutex::new((giants::Giants::default(), below::Places::default())) }
    }

    /// Giant level d's answer (giants::Giants::answer()): (None or (strip, paint), how far past the sight its nearest
    /// edge is)
    pub(crate) fn answer<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, d: i64) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.answer(places, at, d))
    }

    /// The coarsest level drawn from drawable (giants::Giants::edge()), drawn: the levels drawn now
    pub(crate) fn edge<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, drawable: i64, drawn: Vec<i64>) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.edge(places, at, drawable, |d| drawn.contains(&d)))
    }

    /// The tint (giants::Giants::tint()): None, or (the level it's from, (strip, paint))
    pub(crate) fn tint<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, top: i64) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.tint(places, at, top))
    }
}

/// A cells map's floor kept by the core (cell_floor::CellFloor), made once a map with each mesh vertex's tile edge
/// (the add-on's corner_edges()), its CellMotif and its Motion (shared with its 3D frames). Each call that works on today's map takes it as map: (the world's
/// text, its SurfaceWorld, levels, k, the MeshTopology, its chart (a SmoothChart, or None for the mesh's flat one), the
/// face below, its sides and sigma, the base's I and J, d (two floats), the drone's height and foot (the mesh's
/// units)); the chart's needs come back as needed() has them, nothing changed.
#[pyclass(name = "CellFloor", module = "eternal_return_core._native")]
pub(crate) struct CellFloor {
    pub(crate) floor: Mutex<cell_floor::CellFloor>,
    pub(crate) corner_edges: Vec<f64>,
    pub(crate) motif: Py<CellMotif>,
    pub(crate) motion: Py<PyMotion>,
}

impl CellFloor {
    pub(crate) fn with_map<'py>(
        &self,
        py: Python<'py>,
        map: &Bound<'py, PyAny>,
        f: impl FnOnce(&mut cell_floor::CellFloor, &cell_floor::Map) -> Result<Bound<'py, PyAny>, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let item = |k: usize| map.get_item(k);
        let text: String = item(0)?.extract()?;
        let world = item(1)?.cast_into::<SurfaceWorld>()?;
        let topology = item(4)?.cast_into::<MeshTopology>()?;
        let chart_item = item(5)?;
        let smooth_chart = if chart_item.is_none() { None } else { Some(chart_item.cast_into::<SmoothChart>()?) };
        let topology = topology.get();
        let handle = match &smooth_chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let (i, j) = (big(&item(9)?)?, big(&item(10)?)?);
        let world = world.borrow();
        let face: usize = item(6)?.extract()?;
        if face >= topology.mesh.len() || topology.mesh.face_corners(face).iter().any(|&v| v >= self.corner_edges.len()) {
            return Err(PyValueError::new_err("a face or a corner the mesh or corner_edges hasn't"));
        }
        let motif = self.motif.bind(py).get();
        let at = cell_floor::Map {
            text: &text,
            world: &world.world,
            levels: item(2)?.extract()?,
            k: item(3)?.extract()?,
            mesh: &topology.mesh,
            chart: &handle,
            corner_edges: &self.corner_edges,
            motif: &motif.motif,
            face,
            sides: item(7)?.extract()?,
            sigma: item(8)?.extract()?,
            base: (&i, &j),
            d: floats::<2>(&item(11)?, "d")?,
            height: item(12)?.extract()?,
            foot: floats::<3>(&item(13)?, "foot")?,
        };
        if at.k < 2 {
            return Err(PyValueError::new_err("k under 2"));
        }
        let mut floor = self.floor.lock().map_err(|_| PyValueError::new_err("the floor's lock was poisoned"))?;
        match f(&mut floor, &at) {
            Ok(answer) => Ok(answer),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    pub(crate) fn lock(&self) -> PyResult<std::sync::MutexGuard<'_, cell_floor::CellFloor>> {
        self.floor.lock().map_err(|_| PyValueError::new_err("the floor's lock was poisoned"))
    }
}

/// A Python error as a Stop, inside a call that answers with what the chart needs
pub(crate) fn bad(error: PyErr) -> smooth::Stop {
    smooth::Stop::Bad(error.to_string())
}

#[pymethods]
impl CellFloor {
    #[new]
    pub(crate) fn new(corner_edges: Vec<f64>, motif: Py<CellMotif>, motion: Py<PyMotion>) -> Self {
        CellFloor { floor: Mutex::new(cell_floor::CellFloor::default()), corner_edges, motif, motion }
    }

    /// A tick (cell_floor::CellFloor::tick()): the map, the camera (map units), the settings (floor_measure()'s), the
    /// tunables (floor_decide()'s), the time now and when the finished builds were collected, whether it's a start and
    /// whether there are workers, and the builds finished since: [(d, world text, record as built_of() takes it, the
    /// seconds it ran or None)], a failed one (d, None, None, None). Returns "start" (the host builds here and now), or
    /// floor_decide()'s answer, the actions already done to the records.
    #[pyo3(signature = (map, camera, settings, tunables, now, collected_at, start, workers, finished))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick<'py>(
        &self,
        py: Python<'py>,
        map: &Bound<'py, PyAny>,
        camera: &Bound<'py, PyAny>,
        settings: &Bound<'py, PyAny>,
        tunables: &Bound<'py, PyAny>,
        now: f64,
        collected_at: f64,
        start: bool,
        workers: bool,
        finished: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (camera, settings, tunables) = (floats::<3>(camera, "camera")?, tick_settings(settings)?, settle_tunables(tunables)?);
        let mut done = Vec::new();
        for item in finished.try_iter()? {
            let item = item?;
            let d: i64 = item.get_item(0)?.extract()?;
            let world = item.get_item(1)?;
            done.push(if world.is_none() {
                cell_floor::Finished::Failed { d }
            } else {
                let ran = item.get_item(3)?;
                cell_floor::Finished::Built {
                    d,
                    world: world.extract()?,
                    built: built_of(&item.get_item(2)?)?,
                    ran: if ran.is_none() { None } else { Some(ran.extract()?) },
                }
            });
        }
        let motion = self.motion.bind(py).get().motion.clone();
        let mut motion = motion.lock().map_err(|_| PyValueError::new_err("the motion's lock was poisoned"))?;
        self.with_map(py, map, |floor, at| match floor.tick(&mut motion, at, camera, settings, &tunables, now, collected_at, start, workers, done)? {
            cell_floor::Ticked::Start => "start".into_bound_py_any(py).map_err(bad),
            cell_floor::Ticked::Flight(decided) => settle_answer(py, decided).map_err(bad),
        })
    }

    /// After the tick's writes and builds (cell_floor::CellFloor::finish()): the map, the levels wanted ((d, shown,
    /// coarse), finest first) and whether a coarse level's bar holds the view. Returns (places: [(d, middle, scale)],
    /// tint: None or (level, (strip, paint)), the levels with objects finest first).
    pub(crate) fn finish<'py>(&self, py: Python<'py>, map: &Bound<'py, PyAny>, wanted: Vec<(i64, f64, bool)>, covered: bool) -> PyResult<Bound<'py, PyAny>> {
        self.with_map(py, map, |floor, at| {
            let done = floor.finish(at, &wanted, covered)?;
            let places: Vec<(i64, (f64, f64, f64), f64)> = done.places.into_iter().map(|(d, c, scale)| (d, (c[0], c[1], c[2]), scale)).collect();
            (places, done.tint, done.pushed).into_bound_py_any(py).map_err(bad)
        })
    }

    /// A build asked of the workers: level d, asked at (s), priority, center (map units), its world's text, coarse,
    /// urgent
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn submitted(&self, d: i64, asked: f64, priority: f64, center: &Bound<'_, PyAny>, world: String, coarse: bool, urgent: bool) -> PyResult<()> {
        let center = floats::<3>(center, "center")?;
        self.lock()?.submitted(d, cell_floor::Job { asked, priority, center, world, coarse, urgent });
        Ok(())
    }

    /// A build still waiting rated again: its priority, and urgent if either is
    pub(crate) fn rerated(&self, d: i64, priority: f64, urgent: bool) -> PyResult<()> {
        self.lock()?.rerated(d, priority, urgent);
        Ok(())
    }

    /// Level d's build no longer under way (done here and now, or let go by the host)
    pub(crate) fn forget_job(&self, d: i64) -> PyResult<()> {
        self.lock()?.forget_job(d);
        Ok(())
    }

    /// Level d drawn as the host wrote it (a start's builds here and now): FloorRecords.set_drawn()'s
    pub(crate) fn set_drawn(&self, d: i64, has_object: bool, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.lock()?.records.set_drawn(d, has_object, world, built);
        Ok(())
    }

    /// Level d drawn no more
    pub(crate) fn forget_drawn(&self, d: i64) -> PyResult<()> {
        self.lock()?.records.forget_drawn(d);
        Ok(())
    }

    /// Level d's finished build kept to write: FloorRecords.set_ready()'s
    pub(crate) fn set_ready(&self, d: i64, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.lock()?.records.set_ready(d, world, built);
        Ok(())
    }

    /// Level d's finished build written or let go
    pub(crate) fn forget_ready(&self, d: i64) -> PyResult<()> {
        self.lock()?.records.forget_ready(d);
        Ok(())
    }

    /// The floor's state: (each level drawn as (d, has an object, its world's text, shown), the levels with builds to
    /// write, each job as (d, asked, priority, center, world text, coarse, urgent))
    #[allow(clippy::type_complexity)]
    pub(crate) fn summary(&self) -> PyResult<(Vec<(i64, bool, String, f64)>, Vec<i64>, Vec<(i64, f64, f64, (f64, f64, f64), String, bool, bool)>)> {
        let floor = self.lock()?;
        let (drawn, ready) = floor.records.summary();
        let jobs = floor.jobs.iter().map(|(d, j)| (*d, j.asked, j.priority, (j.center[0], j.center[1], j.center[2]), j.world.clone(), j.coarse, j.urgent)).collect();
        Ok((drawn, ready, jobs))
    }
}

/// A key as the add-on's tuples have it: (kind, a, b, c), the kind 0 a vertex, 1 an edge, 2 a point inside a face.
pub(crate) fn key_of(key: &Bound<'_, PyAny>) -> PyResult<mesh::Key> {
    let kind: i64 = key.get_item(0)?.extract()?;
    let a: usize = key.get_item(1)?.extract()?;
    Ok(match kind {
        0 => mesh::Key::Vertex(a),
        1 => mesh::Key::Edge(a, big(&key.get_item(2)?)?),
        2 => mesh::Key::Face(a, big(&key.get_item(2)?)?, big(&key.get_item(3)?)?),
        _ => return Err(PyValueError::new_err(format!("a key of kind {kind}"))),
    })
}

/// `mesh::Mesh::near`: a level's points (m cells across a face, a whole number of any size) near its point center (a
/// key tuple) out to radius cells, on a mesh (MeshTopology) and its chart (a SmoothChart). Returns their keys (kind,
/// a, b, c) as arrays: kinds (int8), a (int64), and b and c as int64 offsets from their face's or edge's least ones,
/// given once each in a dict {(kind, a): (b, c)} of Python ints (a deep level's are past int64, and made one by one,
/// a Python int a key's number, they were most of the call); then places, normals and slopes (float64: three, three
/// and one a point), inner (uint8), neighbors (int64, width a point), the width, edges (int64, two each) and the
/// center's row; or what the chart needs first.
#[pyfunction]
pub(crate) fn mesh_lattice_near<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    chart: &Bound<'py, SmoothChart>,
    m: &Bound<'py, PyAny>,
    center: &Bound<'py, PyAny>,
    radius: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let (m, center) = (big(m)?, key_of(center)?);
    let (topology, chart) = (topology.get(), chart.get());
    let handle = chart::Chart::Smooth(&chart.chart);
    match py.detach(|| topology.mesh.near(&handle, &m, &center, radius)) {
        Ok(found) => {
            let count = found.points.len();
            // A shared point's key whole; one inside a face as its offsets from the face's grid's first point
            let parts: Vec<(i8, usize, IBig, IBig)> = found
                .points
                .iter()
                .map(|point| match point {
                    mesh::Point::Shared(mesh::Key::Vertex(v)) => (0i8, *v, IBig::ZERO, IBig::ZERO),
                    mesh::Point::Shared(mesh::Key::Edge(e, t)) => (1, *e, t.clone(), IBig::ZERO),
                    mesh::Point::Shared(mesh::Key::Face(f, i, j)) => (2, *f, i.clone(), j.clone()),
                    mesh::Point::Inside(f, x, y) => (3, *f, IBig::from(*x), IBig::from(*y)),
                })
                .collect();
            // Each face's and edge's least numbers (a face's: its grid's first point), and every key's from them
            let mut bases: BTreeMap<(i8, usize), (IBig, IBig)> = BTreeMap::new();
            for (f, origin) in found.origins.iter().enumerate() {
                if let Some((i, j)) = origin {
                    bases.insert((2, f), (i.clone(), j.clone()));
                }
            }
            for (kind, first, second, third) in &parts {
                // (A face walked keeps its grid's first point: what its inside points are offsets from)
                if *kind == 3 || (*kind == 2 && found.origins[*first].is_some()) {
                    continue;
                }
                let base = bases.entry((*kind, *first)).or_insert_with(|| (second.clone(), third.clone()));
                if *second < base.0 {
                    base.0 = second.clone();
                }
                if *third < base.1 {
                    base.1 = third.clone();
                }
            }
            let (mut kinds, mut a, mut b, mut c) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
            let offset = |x: &IBig, from: &IBig| i64::try_from(x - from).map_err(|_| PyValueError::new_err("a lattice wider than int64 round its face"));
            for (kind, first, second, third) in &parts {
                kinds.push((*kind).min(2));
                a.push(*first as i64);
                if *kind == 3 {
                    b.push(offset(second, &IBig::ZERO)?);
                    c.push(offset(third, &IBig::ZERO)?);
                } else {
                    let base = &bases[&(*kind, *first)];
                    b.push(offset(second, &base.0)?);
                    c.push(offset(third, &base.1)?);
                }
            }
            let given = PyDict::new(py);
            for ((kind, first), (second, third)) in &bases {
                given.set_item((*kind, *first), (int_out(py, second)?, int_out(py, third)?))?;
            }
            let inner: Vec<u8> = found.inner.iter().map(|&x| x as u8).collect();
            let edges: Vec<i64> = found.edges.iter().flatten().copied().collect();
            Ok(PyTuple::new(py, [
                bytearray_of(py, &kinds, i8::to_ne_bytes)?.into_any(),
                bytearray_of(py, &a, i64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &b, i64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &c, i64::to_ne_bytes)?.into_any(),
                given.into_any(),
                bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.normals.concat(), f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.slopes, f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &inner, u8::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.neighbors, i64::to_ne_bytes)?.into_any(),
                found.width.into_pyobject(py)?.into_any(),
                bytearray_of(py, &edges, i64::to_ne_bytes)?.into_any(),
                found.center_row.into_pyobject(py)?.into_any(),
            ])?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

// ----- the frames' pieces laid out -----

/// `layout::lay_out`: the 3D frames' pieces on lattice points (points and normals float64, three a point; inner
/// int64 rows; neighbors int64, width a point; edges int64, two each; middle a row; slopes float64 or None) for
/// solids with a post's top, lowest point and plan reach, a beam's top and the height beams meet posts at. Returns
/// bytearrays: the posts' sizes, frames (nine each, axes as columns) and places; the middle post's index; and the
/// beams' scales (two each), frames, places, lengths, ups, tops and bends (how far each is bent to follow the floor
/// between its posts, its middle's lift in its own z units: layout::edge_bend()).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn lay_out_pieces<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    inner: &Bound<'py, PyAny>,
    neighbors: &Bound<'py, PyAny>,
    width: usize,
    edges: &Bound<'py, PyAny>,
    middle: usize,
    slopes: Option<&Bound<'py, PyAny>>,
    vertex_top: f64,
    vertex_low: f64,
    vertex_plan: f64,
    edge_top: f64,
    meet: f64,
) -> PyResult<Bound<'py, PyTuple>> {
    let triples = |value: &Bound<'py, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> {
        Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
    };
    let (points, normals) = (triples(points, "points")?, triples(normals, "normals")?);
    let inner: Vec<usize> = numbers::<i64>(inner, "inner", "int64")?.iter().map(|&r| r.max(0) as usize).collect();
    let neighbors = numbers::<i64>(neighbors, "neighbors", "int64")?;
    let edges: Vec<[usize; 2]> = numbers::<i64>(edges, "edges", "int64")?.chunks_exact(2).map(|e| [e[0].max(0) as usize, e[1].max(0) as usize]).collect();
    let slopes = slopes.map(|s| numbers::<f64>(s, "slopes", "float64")).transpose()?;
    let solids = layout::Solids { vertex_top, vertex_low, vertex_plan, edge_top, meet };
    let found = py
        .detach(|| layout::lay_out(&points, &normals, &inner, &neighbors, width, &edges, middle, slopes.as_deref(), &solids))
        .map_err(|error| PyValueError::new_err(error.0))?;
    let flat9 = |rows: &[[f64; 9]]| rows.concat();
    PyTuple::new(py, [
        bytearray_of(py, &found.sizes, f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &flat9(&found.frames), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?.into_any(),
        found.middle.into_pyobject(py)?.into_any(),
        bytearray_of(py, &found.edge_scales.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &flat9(&found.edge_frames), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_places.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_lengths, f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_ups.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_tops, f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_bends, f64::to_ne_bytes)?.into_any(),
    ])
}

// ----- the drone's motion over its surface (schedule.Motion) -----

/// `motion::Motion`: a map's drone over its surface for building ahead (the add-on's schedule.Motion and its Costs):
/// velocity(), wait(), travel(), took(), the descent, and the costs' guess() and took() (costs_guess, costs_took). One
/// motion a map, shared: a CellFloor made with it asks it in its ticks, and the map's 3D frames through this handle.
#[pyclass(name = "Motion", module = "eternal_return_core._native", frozen)]
pub(crate) struct PyMotion {
    pub(crate) motion: std::sync::Arc<Mutex<motion::Motion>>,
}

impl PyMotion {
    pub(crate) fn lock(&self) -> PyResult<std::sync::MutexGuard<'_, motion::Motion>> {
        self.motion.lock().map_err(|_| PyValueError::new_err("the motion's lock was poisoned"))
    }
}

#[pymethods]
impl PyMotion {
    #[new]
    pub(crate) fn new() -> Self {
        PyMotion { motion: std::sync::Arc::new(Mutex::new(motion::Motion::default())) }
    }

    /// The point below's velocity (map units of this world a second): world (this world's text), point (its map
    /// units), h, now (s), enabled (builds on worker threads), and placed: where the last point's world's map is in
    /// this one ((offset, scale)), needed only when the last point was another world's (last_world())
    #[pyo3(signature = (world, point, h, now, enabled, placed=None))]
    pub(crate) fn velocity(&self, world: &str, point: &Bound<'_, PyAny>, h: f64, now: f64, enabled: bool, placed: Option<(Bound<'_, PyAny>, f64)>) -> PyResult<(f64, f64, f64)> {
        let point = floats::<3>(point, "point")?;
        let placed = match &placed {
            Some((offset, scale)) => Some((floats::<3>(offset, "offset")?, *scale)),
            None => None,
        };
        let mut motion = self.lock()?;
        if placed.is_none() && motion.last.as_ref().is_some_and(|last| last.world != world) {
            return Err(PyValueError::new_err("the last point was another world's: placed (offset, scale) is needed"));
        }
        let v = motion.velocity(world, point, h, now, enabled, |_last| placed.expect("checked above"));
        Ok((v[0], v[1], v[2]))
    }

    /// The last point asked about: (its world's text, the point), or None
    pub(crate) fn last(&self) -> PyResult<Option<(String, (f64, f64, f64))>> {
        Ok(self.lock()?.last.as_ref().map(|last| (last.world.clone(), (last.point[0], last.point[1], last.point[2]))))
    }

    pub(crate) fn wait(&self, engine: &str) -> PyResult<f64> {
        Ok(self.lock()?.wait(engine))
    }

    pub(crate) fn travel(&self, seconds: f64) -> PyResult<f64> {
        Ok(self.lock()?.travel(seconds))
    }

    pub(crate) fn took(&self, engine: &str, seconds: f64) -> PyResult<()> {
        self.lock()?.took(engine, seconds);
        Ok(())
    }

    #[getter]
    pub(crate) fn descent(&self) -> PyResult<f64> {
        Ok(self.lock()?.descent)
    }

    #[pyo3(signature = (kind, units=1.0, first=motion::COST_FIRST))]
    pub(crate) fn costs_guess(&self, kind: &str, units: f64, first: f64) -> PyResult<f64> {
        Ok(self.lock()?.costs.guess(kind, units, first))
    }

    #[pyo3(signature = (kind, seconds, units=1.0))]
    pub(crate) fn costs_took(&self, kind: &str, seconds: Option<f64>, units: f64) -> PyResult<()> {
        self.lock()?.costs.took(kind, seconds, units);
        Ok(())
    }

    /// The motion taken as another's stands (the add-on's, made before this one): the last point below (None, or
    /// (world text, point, when, relative velocity, height)), each engine's latency, the descent, each kind's cost
    pub(crate) fn seed(
        &self,
        last: Option<(String, (f64, f64, f64), f64, (f64, f64, f64), f64)>,
        latency: BTreeMap<String, f64>,
        descent: f64,
        costs: BTreeMap<String, f64>,
    ) -> PyResult<()> {
        let mut motion = self.lock()?;
        motion.last = last.map(|(world, p, when, r, h)| motion::Last { world, point: [p.0, p.1, p.2], when, relative: [r.0, r.1, r.2], h });
        motion.latency = latency;
        motion.descent = descent;
        motion.costs.per = costs;
        Ok(())
    }
}

// ----- the view's reach -----

/// `view::shown`: which of a level's pieces are shown (points: float64, three a piece, its point its distance is
/// measured from), for a camera at camera with axes (nine floats: right, up and back as columns, row-major), its
/// widened tangents and window, and the level's point below it (center_point, center_up) and near: a bytearray of
/// int16, steps for a piece shown, 0 else.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub(crate) fn view_shown<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    axes: &Bound<'py, PyAny>,
    tangents: (f64, f64),
    window: f64,
    center_point: &Bound<'py, PyAny>,
    center_up: &Bound<'py, PyAny>,
    near: f64,
    steps: i16,
) -> PyResult<Bound<'py, PyByteArray>> {
    let points: Vec<[f64; 3]> = numbers::<f64>(points, "points", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let axes = numbers::<f64>(axes, "axes", "float64")?;
    let axes: [f64; 9] = axes.try_into().map_err(|_| PyValueError::new_err("axes must be nine numbers"))?;
    let reach = view::Reach {
        camera: floats::<3>(camera, "camera")?,
        axes,
        tangents: [tangents.0, tangents.1],
        window,
        center_point: floats::<3>(center_point, "center_point")?,
        center_up: floats::<3>(center_up, "center_up")?,
        near,
    };
    // (Python's lock kept: in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let found = view::shown(&points, &reach, steps);
    bytearray_of(py, &found, i16::to_ne_bytes)
}
