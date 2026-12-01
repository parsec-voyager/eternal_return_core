//! A floor's records, kept by the engine: each level drawn (and whether it has an object) and each finished build
//! still to write, in the map units of the world it was built in, placed in today's map when the tick asks (where each
//! world is in this one's: World::place_of(), worked out once a world while today's stays). The add-on keeps them in
//! its floor's state and placed each record itself (surface_substitution.placed(), given_record()); a host without
//! Python has the engine keep them.

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::mesh::Mesh;
use crate::settle::{self, Record};
use crate::smooth::Stop;
use std::collections::BTreeMap;

/// A level's record as built: its middle and the camera its outlines were cut for (its world's map units), its window
/// (its own units), how much of its colors it shows, whether it was built coarse, whether a bar holds its whole
/// window, whether it came out empty, the heights it's due again below (split, holds, urgent; its world's units) and
/// how many faces it has. settle::Record without the placing.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub center: V3,
    pub camera: Option<V3>,
    pub window: f64,
    pub shown: f64,
    pub coarse: bool,
    pub cover: bool,
    pub empty: bool,
    pub split_height: Option<f64>,
    pub holds: Option<f64>,
    pub urgent: Option<f64>,
    pub faces: i64,
}

/// Where each world is in today's: (offset, scale), by its text
type Places = BTreeMap<String, (V3, f64)>;

/// The levels drawn and the finished builds still to write, each with its world's text
#[derive(Debug, Default)]
pub struct Records {
    drawn: BTreeMap<i64, (bool, String, Built)>,
    ready: BTreeMap<i64, (String, Built)>,
    /// Today's world's text and where every record's world is in it
    places: Option<(String, Places)>,
}

impl Records {
    /// Level d drawn (with an object or not), built in the world of that text
    pub fn set_drawn(&mut self, d: i64, has_object: bool, world: &str, built: Built) {
        self.drawn.insert(d, (has_object, world.to_owned(), built));
    }

    /// Level d drawn no more
    pub fn forget_drawn(&mut self, d: i64) {
        self.drawn.remove(&d);
    }

    /// Level d's build finished, still to write: built in the world of that text
    pub fn set_ready(&mut self, d: i64, world: &str, built: Built) {
        self.ready.insert(d, (world.to_owned(), built));
    }

    /// Level d's finished build written or let go
    pub fn forget_ready(&mut self, d: i64) {
        self.ready.remove(&d);
    }

    /// How many levels are drawn and how many builds wait to be written
    pub fn counts(&self) -> (usize, usize) {
        (self.drawn.len(), self.ready.len())
    }

    /// Every record placed in today's map (here, its text; on a mesh whose faces split k x k a level, and its chart):
    /// the levels drawn as (d, has_object, record) and the builds to write as (d, record), each level's least first, as
    /// settle::decide() takes them. Each world's place is kept while today's stays; a world's text the mesh can't
    /// place is an error (Stop::Bad), and the chart's needs come back first (Stop::Need).
    #[allow(clippy::type_complexity)]
    pub fn placed(&mut self, mesh: &Mesh, chart: &Chart, k: i64, here_text: &str, here: &World) -> Result<(Vec<(i64, bool, Record)>, Vec<(i64, Record)>), Stop> {
        if self.places.as_ref().is_none_or(|(text, _)| text != here_text) {
            self.places = Some((here_text.to_owned(), Places::new()));
        }
        let places = &mut self.places.as_mut().expect("made above").1;
        let levels = || -> Result<i64, Stop> {
            here_text.split_whitespace().next().and_then(|w| w.parse().ok()).ok_or_else(|| Stop::Bad(format!("a world's text: {here_text}")))
        };
        let worlds = self.drawn.values().map(|(_, world, _)| world).chain(self.ready.values().map(|(world, _)| world));
        for world in worlds {
            if places.contains_key(world) {
                continue;
            }
            let (then, other) = World::from_text(world, here.rho, k, mesh).ok_or_else(|| Stop::Bad(format!("a world's text: {world}")))?;
            places.insert(world.clone(), here.place_of(chart, &other, k, levels()?, then)?);
        }
        let place = |world: &String, built: &Built| -> Record {
            let (offset, scale) = places[world];
            let at = |p: V3| [offset[0] + scale * p[0], offset[1] + scale * p[1], offset[2] + scale * p[2]];
            Record {
                center: at(built.center),
                camera: built.camera.map(at),
                scale,
                window: built.window,
                shown: built.shown,
                coarse: built.coarse,
                cover: built.cover,
                empty: built.empty,
                split_height: built.split_height,
                holds: built.holds,
                urgent: built.urgent,
                faces: built.faces,
            }
        };
        let drawn = self.drawn.iter().map(|(&d, (has_object, world, built))| (d, *has_object, place(world, built))).collect();
        let ready = self.ready.iter().map(|(&d, (world, built))| (d, place(world, built))).collect();
        Ok((drawn, ready))
    }

    /// The floor's tick decided from the records kept (placed()), as settle::decide() decides it
    #[allow(clippy::too_many_arguments)]
    pub fn decide(&mut self, mesh: &Mesh, chart: &Chart, k: i64, here_text: &str, here: &World, tick: &settle::Tick, tunables: &settle::Tunables, jobs: &[i64]) -> Result<settle::Decided, Stop> {
        let (drawn, ready) = self.placed(mesh, chart, k, here_text, here)?;
        Ok(settle::decide(tick, tunables, drawn, ready, jobs))
    }
}
