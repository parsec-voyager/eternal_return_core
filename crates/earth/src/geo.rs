//! The Earth's shape and small vector arithmetic: tilesets' coordinates are Earth-centered (ECEF: meters, +z the north
//! pole, +x longitude 0), their heights over WGS84's ellipsoid. A host in float64 flies in them as they are: up is the
//! ellipsoid's normal, the way gravity points, and a point's height its distance along it.

pub type V3 = [f64; 3];
/// A 4 x 4 matrix, rows of columns: m[row][column]
pub type M4 = [[f64; 4]; 4];

/// WGS84's ellipsoid
pub const WGS84_A: f64 = 6378137.0;
pub const WGS84_F: f64 = 1.0 / 298.257223563;
pub const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);
/// Its polar radius: the sphere of it is inside the Earth everywhere (the horizon's occluder)
pub const WGS84_B: f64 = WGS84_A * (1.0 - WGS84_F);
/// The Earth's mean radius (IUGG), meters
pub const RADIUS: f64 = 6371008.8;
/// The lowest ground on Earth (the Dead Sea's shore is 430 m below sea level), for the horizon
pub const LOWEST: f64 = -500.0;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn times(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// a made a unit vector (as it is, if it has no length)
pub fn unit(a: V3) -> V3 {
    let l = length(a);
    if l > 0.0 { times(a, 1.0 / l) } else { a }
}

pub const IDENTITY: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

pub fn multiply(a: &M4, b: &M4) -> M4 {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// A point through a matrix
pub fn transform_point(m: &M4, p: V3) -> V3 {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

/// A direction through a matrix (its linear part)
pub fn transform_vector(m: &M4, v: V3) -> V3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// A matrix from glTF's or 3D Tiles' sixteen numbers (column after column)
pub fn matrix_from_columns(values: &[f64]) -> Option<M4> {
    if values.len() != 16 {
        return None;
    }
    let mut m = [[0.0; 4]; 4];
    for (k, x) in values.iter().enumerate() {
        m[k % 4][k / 4] = *x;
    }
    Some(m)
}

/// An ECEF point's geodetic latitude, longitude (radians) and height over WGS84's ellipsoid (meters). The latitude by
/// fixed-point iteration from Bowring's guess, each step e^2 = 0.0067 times closer, so 5 are float64's; the height as
/// r cos(lat) + z sin(lat) - a sqrt(1 - e^2 sin^2(lat)), which doesn't cancel.
pub fn geodetic(p: V3) -> (f64, f64, f64) {
    let [x, y, z] = p;
    let lon = y.atan2(x);
    let r = x.hypot(y);
    let mut lat = z.atan2(r * (1.0 - WGS84_E2));
    for _ in 0..5 {
        let s = lat.sin();
        lat = (z + WGS84_E2 * WGS84_A / (1.0 - WGS84_E2 * s * s).sqrt() * s).atan2(r);
    }
    let (s, c) = lat.sin_cos();
    (lat, lon, r * c + z * s - WGS84_A * (1.0 - WGS84_E2 * s * s).sqrt())
}

/// Geodetic latitude, longitude (radians) and height (meters) as an ECEF point
pub fn ecef(lat: f64, lon: f64, h: f64) -> V3 {
    let s = lat.sin();
    let n = WGS84_A / (1.0 - WGS84_E2 * s * s).sqrt();
    [(n + h) * lat.cos() * lon.cos(), (n + h) * lat.cos() * lon.sin(), (n * (1.0 - WGS84_E2) + h) * s]
}

/// The way up at an ECEF point (the ellipsoid's normal there: a unit vector) and the point's height over the
/// ellipsoid (meters)
pub fn up_and_height(p: V3) -> (V3, f64) {
    let (lat, lon, h) = geodetic(p);
    ([lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()], h)
}

/// Two unit vectors across up, square to each other: with up, a frame (side, other, up) with side x other = up
pub fn across(up: V3) -> (V3, V3) {
    let side = unit(cross(up, if up[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
    (side, cross(up, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geodetic_round_trip() {
        for (lat, lon, h) in [(45.98f64, 7.66f64, 4478.0), (-33.9, 151.2, 0.0), (89.9, -120.0, -430.0), (0.0, 0.0, 4.0e7)] {
            let p = ecef(lat.to_radians(), lon.to_radians(), h);
            let (a, b, c) = geodetic(p);
            assert!((a.to_degrees() - lat).abs() < 1e-9 && (b.to_degrees() - lon).abs() < 1e-9 && (c - h).abs() < 1e-6);
            let (up, height) = up_and_height(p);
            let foot = sub(p, times(up, height));
            assert!(geodetic(foot).2.abs() < 1e-6);
        }
    }
}
