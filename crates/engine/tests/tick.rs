//! A floor's tick measured ([`eternal_return_engine::tick`]): a cells map's level sizes rounded as the add-on rounds
//! them, a tick on the cube worked out by hand, and a world deep enough that levels are measured from a deeper one.
//! (Held to the bit against the add-on's FloorTick._take() in flight by its tools/probes/measure_check.py: four
//! flights over a cells map and the Penrose rule's, every tick.)

use dashu::integer::IBig;
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::tick::{Settings, Shrink, Under, measure};

fn cube() -> Mesh {
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    Mesh::new(faces, vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap()
}

fn settings() -> Settings {
    Settings { focal: 1000.0, bar: 0.01, outline: 1.0, radius: 12.0, min_bar_px: 0.3, sight: 100.0, fade: vec![], fade_grain: 32.0, fade_steps: 8.0 }
}

#[test]
fn a_cells_maps_sizes_rounded_as_the_add_on_rounds_them() {
    // Python's float(3 ** e) and float(Fraction(1, 3 ** -e)): correctly rounded
    let three = Shrink::Cells(3);
    for (e, want) in [(1, 3.0), (-1, 0.3333333333333333), (40, 1.2157665459056929e19), (-40, 8.225263339969959e-20), (600, 1.873927703884794e286), (-600, 5.336385165377108e-287)] {
        assert_eq!(three.shrink_float(0, e), want, "3^{e}");
    }
    assert_eq!(three.shrink_float(0, 700), f64::INFINITY, "past a float's range");
    assert_eq!(three.shrink_float(700, 0), 0.0, "under it");
}

#[test]
fn a_tick_on_the_cube() {
    // 10 levels of 2 on the unit cube (every face 1 across), the drone half a unit over face 0's middle, flying at
    // (3, 4, 0) a second, half a second's flight ahead, climbing two log units a second
    let mesh = cube();
    let (i, j) = (IBig::from(512), IBig::from(512));
    let under = Under { face: 0, base: (&i, &j), d: [0.0, 0.0], height: -0.5, foot: [0.5, 0.5, 0.0] };
    let m = measure(&mesh, &[1.0; 8], &IBig::from(1024), 10, 1.0, Shrink::Cells(2), &under, [0.5, 0.5, -0.5], [3.0, 4.0, 0.0], 0.5, 2.0, settings());
    assert_eq!((m.r, m.tile0, m.height, m.foot), (0, 1024.0, 0.5, [0.5, 0.5, 0.0]), "level 0's tile a face, 2^10 cells");
    // Bars 1000 px a unit times 0.01 times 1024 over 0.5 high; the finest drawn 0.3 px: 2^16.06 times finer
    assert_eq!((m.px0, m.finest), (20480.0, 17));
    // Plain while 12 tiles fit in 100: 2^6.94; drawable down to tiles of a million sights (none so big)
    assert_eq!((m.plain, m.drawable), (7, 0));
    assert_eq!((m.speed, m.foot_soon, m.camera_soon), (5.0, [2.0, 2.5, 0.0], [2.0, 2.5, -0.5]));
    assert_eq!(m.sight_ahead, 271.8281828459045, "the sight e times on, climbing");
    assert_eq!((m.shrink(3), m.outline_within(3), m.fade_steps(3)), (0.125, 640.0, 8.0), "no fade band: every step shown");
}

#[test]
fn a_deep_world_measured_from_a_deeper_level() {
    // 600 levels: level 0's tile 2^600 units, past BIG_TILE: measured from level 168, whose tiles are 2^432 (about
    // e^300: LOG_ROOM)
    let mesh = cube();
    let n = IBig::from(2).pow(600);
    let (i, j) = (&n >> 1, &n >> 1);
    let under = Under { face: 0, base: (&i, &j), d: [0.0, 0.0], height: 1.0, foot: [0.0; 3] };
    let m = measure(&mesh, &[1.0; 8], &n, 600, 1.0, Shrink::Cells(2), &under, [0.0; 3], [0.0; 3], 0.0, 0.0, settings());
    assert_eq!((m.r, m.tile0), (168, 2f64.powi(432)));
    assert_eq!((m.shrink(168), m.shrink(170)), (1.0, 0.25), "sizes in level r's");
}
