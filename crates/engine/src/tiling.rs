//! Convex polygons as padded corner arrays: cut by half planes, and the cut that keeps their depth right near the
//! camera.
//!
//! A batch of polygons is one flat array of `n * width * d` numbers: `n` polygons, each given `width` corners of
//! `d` coordinates, of which only its first `count` are its own (the rest is padding, and may hold anything). A
//! corner's first three coordinates are its place; any after them are carried along and interpolated with it.

/// A batch of convex polygons (see the module's notes on the layout).
#[derive(Debug, Clone, PartialEq)]
pub struct Polygons {
    pub points: Vec<f64>,
    pub counts: Vec<i64>,
    pub width: usize,
    pub d: usize,
}

/// Why a batch can't be read: its arrays don't fit the shape it claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadShape(pub String);

impl Polygons {
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// The arrays must be as long as the shape says, corners must have a place (`d >= 3`), and no polygon may claim
    /// more corners than it has room for.
    pub fn validate(&self) -> Result<(), BadShape> {
        if self.d < 3 {
            return Err(BadShape(format!("corners need at least 3 coordinates, got {}", self.d)));
        }
        let wanted = self.counts.len().checked_mul(self.width).and_then(|x| x.checked_mul(self.d));
        if wanted != Some(self.points.len()) {
            return Err(BadShape(format!(
                "{} polygons of {} corners of {} coordinates need {:?} numbers, got {}",
                self.counts.len(), self.width, self.d, wanted, self.points.len()
            )));
        }
        if let Some(bad) = self.counts.iter().find(|&&c| c < 0 || c as usize > self.width) {
            return Err(BadShape(format!("a polygon claims {bad} corners of {}", self.width)));
        }
        Ok(())
    }

    /// The arrays must be as long as the shape says, and no polygon may claim more corners than it has room for
    /// (corners of any number of coordinates: a cut by half planes needs no place).
    fn fits(&self) -> Result<(), BadShape> {
        let wanted = self.counts.len().checked_mul(self.width).and_then(|x| x.checked_mul(self.d));
        if wanted != Some(self.points.len()) {
            return Err(BadShape(format!(
                "{} polygons of {} corners of {} coordinates need {:?} numbers, got {}",
                self.counts.len(), self.width, self.d, wanted, self.points.len()
            )));
        }
        if let Some(bad) = self.counts.iter().find(|&&c| c < 0 || c as usize > self.width) {
            return Err(BadShape(format!("a polygon claims {bad} corners of {}", self.width)));
        }
        Ok(())
    }

    fn row(&self, i: usize) -> &[f64] {
        &self.points[i * self.width * self.d..(i + 1) * self.width * self.d]
    }
}

/// Each polygon cut to `normal . p <= offset`, by its own normal (`d` numbers, all the corners' coordinates) and
/// offset: its corners in order, and where an edge crosses the plane a new corner on it, every coordinate
/// interpolated. The pieces are as wide as the one with the most corners (one at least); past a piece's count,
/// zeros. A polygon cut away whole has no corners left.
///
/// The arithmetic is the add-on's numpy's, to the bit: a corner's side is its coordinates' products summed in
/// order, less the offset (numpy's own order up to seven coordinates: from eight it sums in blocks, and the last
/// bit may differ); a corner that isn't a number is on neither side.
pub fn clip_half_planes(polygons: &Polygons, normals: &[f64], offsets: &[f64]) -> Result<Polygons, BadShape> {
    polygons.fits()?;
    let (n, width, d) = (polygons.len(), polygons.width, polygons.d);
    if normals.len() != n * d || offsets.len() != n {
        return Err(BadShape(format!("{n} polygons of {d} coordinates need {} normals' numbers and {n} offsets, got {} and {}", n * d, normals.len(), offsets.len())));
    }
    if n == 0 {
        return Ok(polygons.clone());
    }
    let mut corners: Vec<f64> = Vec::with_capacity(polygons.points.len() + n * d);
    let mut counts = Vec::with_capacity(n);
    let mut widest = 1;
    for i in 0..n {
        let (row, normal, offset) = (polygons.row(i), &normals[i * d..(i + 1) * d], offsets[i]);
        let own = polygons.counts[i] as usize;
        let past = |corner: &[f64]| corner.iter().zip(normal).fold(0.0, |sum, (c, n)| sum + c * n) - offset;
        let mut count = 0;
        for k in 0..own {
            let corner = &row[k * d..(k + 1) * d];
            let j = (k + own - 1) % own;
            let previous = &row[j * d..(j + 1) * d];
            let (f, g) = (past(corner), past(previous));
            let (inside, was_inside) = (f <= 0.0, g <= 0.0);
            if inside != was_inside {
                let t = g / (g - f);
                corners.extend(previous.iter().zip(corner).map(|(&p, &c)| p + t * (c - p)));
                count += 1;
            }
            if inside {
                corners.extend_from_slice(corner);
                count += 1;
            }
        }
        widest = widest.max(count);
        counts.push(count as i64);
    }
    let mut points = vec![0.0; n * widest * d];
    let mut at = 0;
    for (i, &count) in counts.iter().enumerate() {
        let own = count as usize * d;
        points[i * widest * d..i * widest * d + own].copy_from_slice(&corners[at..at + own]);
        at += own;
    }
    Ok(Polygons { points, counts, width: widest, d })
}

/// The smaller of two numbers, NaN if either is: a polygon with a corner that isn't a number is left alone, not
/// cut on a guess.
fn least(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

fn most(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// One polygon being cut: its corners (`count * d` numbers, then whatever padding it came with), the polygon of the
/// batch it's a piece of, and how far it reaches along each of the three axes.
struct Piece {
    corners: Vec<f64>,
    count: usize,
    row: i64,
    low: [f64; 3],
    high: [f64; 3],
}

impl Piece {
    fn new(corners: Vec<f64>, count: usize, row: i64, d: usize) -> Piece {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for corner in corners.chunks_exact(d).take(count) {
            for axis in 0..3 {
                low[axis] = least(low[axis], corner[axis]);
                high[axis] = most(high[axis], corner[axis]);
            }
        }
        Piece { corners, count, row, low, high }
    }

    /// The part on one side of the plane `axis = at`: below it (coordinate <= at), or above. Corners keep their
    /// order, and where an edge crosses the plane a new corner is put on it, every coordinate interpolated.
    fn side(&self, d: usize, axis: usize, at: f64, below: bool) -> Piece {
        // How far past the plane a corner is, on the side being cut away
        let past = |corner: &[f64]| if below { corner[axis] - at } else { -corner[axis] - -at };
        let mut corners = Vec::with_capacity((self.count + 1) * d);
        let mut count = 0;
        for k in 0..self.count {
            let corner = &self.corners[k * d..(k + 1) * d];
            let j = (k + self.count - 1) % self.count;
            let previous = &self.corners[j * d..(j + 1) * d];
            let (f, g) = (past(corner), past(previous));
            let (inside, was_inside) = (f <= 0.0, g <= 0.0);
            if inside != was_inside {
                let t = g / (g - f);
                corners.extend(previous.iter().zip(corner).map(|(&p, &c)| p + t * (c - p)));
                count += 1;
            }
            if inside {
                corners.extend_from_slice(corner);
                count += 1;
            }
        }
        Piece::new(corners, count, self.row, d)
    }
}

/// Polygons that are more than `ratio` times bigger than their distance from `middle` (or than `tile`, near it),
/// cut on the planes at `middle +- tile * 2^k` along each axis, so that each piece is no more than about its
/// distance from the camera across.
///
/// A polygon's depth near the camera is interpolated from its corners, in single precision from its object's
/// middle. One reaching tens of thousands of units off (a coarse level's band holding the whole view, a floor cell
/// a quarter of the window across) has it wrong near the camera by about as much as the finer levels layered on top
/// are apart, and they flicker against each other as the camera moves.
///
/// Returns the pieces and, for each, the polygon of `polygons` it's a piece of. Polygons that needed no cut come
/// first, in their order; then the pieces, in the order the cuts made them (each cut: the untouched pieces, the
/// parts below the plane, the parts above). The pieces' padding is zeros.
pub fn split_near(polygons: &Polygons, middle: [f64; 3], tile: f64, ratio: f64) -> Result<(Polygons, Vec<i64>), BadShape> {
    polygons.validate()?;
    let (n, width, d) = (polygons.len(), polygons.width, polygons.d);
    let unchanged = || Ok((polygons.clone(), (0..n as i64).collect()));
    if n == 0 {
        return unchanged();
    }
    // Which are too big for where they are, and how far those reach from the middle
    let mut big = vec![false; n];
    let mut reach = f64::NEG_INFINITY;
    for i in 0..n {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for corner in polygons.row(i).chunks_exact(d).take(polygons.counts[i] as usize) {
            for axis in 0..3 {
                let place = corner[axis] - middle[axis];
                low[axis] = least(low[axis], place);
                high[axis] = most(high[axis], place);
            }
        }
        let mut extent = f64::NEG_INFINITY;
        let mut bound = f64::NEG_INFINITY;
        for axis in 0..3 {
            extent = most(extent, high[axis] - low[axis]);
            bound = most(bound, most(low[axis], -high[axis]));
        }
        bound = most(tile, bound);
        if extent.is_finite() && extent > ratio * bound {
            big[i] = true;
            for axis in 0..3 {
                reach = most(reach, most(low[axis].abs(), high[axis].abs()));
            }
        }
    }
    if !big.iter().any(|&b| b) {
        return unchanged();
    }
    // The planes: the middle's own, and tile * 2^k either side of it out to the furthest corner. (A tile of 0 or
    // less would never get there: one plane each side then.)
    let mut steps = vec![tile];
    while *steps.last().unwrap() < reach && tile > 0.0 && steps.len() < 4096 {
        steps.push(2.0 * steps.last().unwrap());
    }
    let cuts: Vec<f64> = steps.iter().rev().map(|s| -s).chain([0.0]).chain(steps.iter().copied()).collect();

    let mut work: Vec<Piece> = (0..n)
        .filter(|&i| big[i])
        .map(|i| Piece::new(polygons.row(i).to_vec(), polygons.counts[i] as usize, i as i64, d))
        .collect();
    let mut widest = width;
    for axis in 0..3 {
        for &c in &cuts {
            let at = middle[axis] + c;
            let across = |piece: &Piece| piece.low[axis] < at && piece.high[axis] > at;
            if !work.iter().any(across) {
                continue;
            }
            let (cut, mut kept): (Vec<Piece>, Vec<Piece>) = work.into_iter().partition(across);
            let below: Vec<Piece> = cut.iter().map(|piece| piece.side(d, axis, at, true)).collect();
            let above: Vec<Piece> = cut.iter().map(|piece| piece.side(d, axis, at, false)).collect();
            for piece in below.into_iter().chain(above) {
                widest = widest.max(piece.count).max(1);
                kept.push(piece);
            }
            kept.retain(|piece| piece.count >= 3);
            work = kept;
        }
    }

    let total = big.iter().filter(|&&b| !b).count() + work.len();
    let mut points = Vec::with_capacity(total * widest * d);
    let mut counts = Vec::with_capacity(total);
    let mut rows = Vec::with_capacity(total);
    let mut put = |corners: &[f64], count: i64, row: i64| {
        let own = corners.len().min(widest * d);
        points.extend_from_slice(&corners[..own]);
        points.resize(points.len() + widest * d - own, 0.0);
        counts.push(count);
        rows.push(row);
    };
    for i in (0..n).filter(|&i| !big[i]) {
        put(polygons.row(i), polygons.counts[i], i as i64);
    }
    for piece in &work {
        put(&piece.corners, piece.count as i64, piece.row);
    }
    Ok((Polygons { points, counts, width: widest, d }, rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(low: f64, high: f64) -> Vec<f64> {
        vec![low, low, 0.0, high, low, 0.0, high, high, 0.0, low, high, 0.0]
    }

    fn area(corners: &[f64], count: usize) -> f64 {
        (0..count)
            .map(|k| {
                let (a, b) = (&corners[3 * k..], &corners[3 * ((k + 1) % count)..]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            / 2.0
    }

    #[test]
    fn small_polygons_are_left_alone() {
        let polygons = Polygons { points: square(10.0, 11.0), counts: vec![4], width: 4, d: 3 };
        let (out, rows) = split_near(&polygons, [0.0; 3], 1.0, 4.0).unwrap();
        assert_eq!(out, polygons);
        assert_eq!(rows, vec![0]);
    }

    #[test]
    fn a_big_square_is_cut_small_near_the_middle_and_keeps_its_area() {
        let polygons = Polygons { points: square(-100.0, 100.0), counts: vec![4], width: 4, d: 3 };
        let (out, rows) = split_near(&polygons, [0.0; 3], 1.0, 4.0).unwrap();
        assert!(out.len() > 16);
        assert!(rows.iter().all(|&r| r == 0));
        let mut total = 0.0;
        for i in 0..out.len() {
            let (row, count) = (out.row(i), out.counts[i] as usize);
            assert!(count >= 3);
            total += area(row, count);
            // No piece is far bigger than its distance from the middle
            let xs = row.chunks_exact(3).take(count).map(|c| c[0]);
            let (low, high) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(x), h.max(x)));
            assert!(high - low <= 4.0 * low.abs().max(high.abs()).max(1.0));
        }
        assert!((total - 200.0 * 200.0).abs() < 1e-6);
    }

    #[test]
    fn carried_coordinates_are_interpolated() {
        // A fourth coordinate equal to x stays equal to x on every corner the cuts add
        let mut points = Vec::new();
        for corner in square(-50.0, 50.0).chunks_exact(3) {
            points.extend_from_slice(corner);
            points.push(corner[0]);
        }
        let polygons = Polygons { points, counts: vec![4], width: 4, d: 4 };
        let (out, _) = split_near(&polygons, [0.0; 3], 1.0, 4.0).unwrap();
        for i in 0..out.len() {
            for corner in out.row(i).chunks_exact(4).take(out.counts[i] as usize) {
                assert!((corner[0] - corner[3]).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_square_cut_by_a_half_plane() {
        // x <= 0.25 of the unit square, in two coordinates, beside a triangle wholly outside its own
        let points = vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 2.0, 0.0, 3.0, 0.0, 2.0, 1.0, f64::NAN, f64::NAN];
        let polygons = Polygons { points, counts: vec![4, 3], width: 4, d: 2 };
        let out = clip_half_planes(&polygons, &[1.0, 0.0, 1.0, 0.0], &[0.25, 0.25]).unwrap();
        assert_eq!(out.counts, vec![4, 0]);
        assert_eq!(out.width, 4);
        assert_eq!(&out.points[..8], &[0.0, 0.0, 0.25, 0.0, 0.25, 1.0, 0.0, 1.0]);
        assert!(out.points[8..].iter().all(|&x| x == 0.0));
        // A corner cut off: a pentagon, wider than what came in
        let polygons = Polygons { points: vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0], counts: vec![4], width: 4, d: 2 };
        let out = clip_half_planes(&polygons, &[1.0, 1.0], &[1.5]).unwrap();
        assert_eq!((out.counts[0], out.width), (5, 5));
        assert!(clip_half_planes(&polygons, &[1.0], &[1.5]).is_err());
    }

    #[test]
    fn bad_shapes_are_refused() {
        let polygons = Polygons { points: vec![0.0; 11], counts: vec![4], width: 4, d: 3 };
        assert!(split_near(&polygons, [0.0; 3], 1.0, 4.0).is_err());
        let polygons = Polygons { points: square(0.0, 1.0), counts: vec![5], width: 4, d: 3 };
        assert!(split_near(&polygons, [0.0; 3], 1.0, 4.0).is_err());
    }
}
