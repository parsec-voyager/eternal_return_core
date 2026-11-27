//! Polynomial patches: the pieces a smooth chart's faces are made of, and the arithmetic done on them most.
//!
//! A patch is a polynomial in two parameters with a point for each coefficient, `sum C[a][b] u^a v^b`, kept as a
//! flat array of `n * n * 3` numbers (`n` its order: 4 for a bicubic B-spline patch, 5 for a quartic box-spline's).
//! An *expansion* is the same thing in offsets from a point of the patch, in a lattice's steps.
//!
//! These are the inner loops of a smooth map's builds (a level's points, a tile's steps from its base) and of its
//! tick (the point below the drone): sums of a few dozen products each, done for every point of every level.

pub type V3 = [f64; 3];

/// A patch's shape doesn't fit its numbers, or the points' arrays don't fit each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadShape(pub String);

fn check(what: &str, got: usize, wanted: usize) -> Result<(), BadShape> {
    if got == wanted { Ok(()) } else { Err(BadShape(format!("{what}: {got} numbers where {wanted} are wanted"))) }
}

/// k (k - 1) ... (k - d + 1): the factor a power's d-th derivative brings down.
fn falling(k: usize, d: usize) -> f64 {
    (0..d).map(|i| (k - i) as f64).product()
}

/// `(d/dt)^derivative` of `(1, t, t^2, ...)`, `order` of them.
pub fn powers(t: f64, derivative: usize, order: usize) -> Vec<f64> {
    let mut out = vec![0.0; order];
    // t^(k - derivative), built up, times the factor the derivative brings down
    let mut power = 1.0;
    for k in derivative..order {
        out[k] = falling(k, derivative) * power;
        power *= t;
    }
    out
}

fn patch_at(c: &[f64], n: usize, a: usize, b: usize) -> &[f64] {
    &c[(a * n + b) * 3..(a * n + b) * 3 + 3]
}

/// `(d/du)^a (d/dv)^b` of patches at points: `sum pu[i] pv[j] C[i][j]` with `pu`, `pv` the points' powers'
/// derivatives. `c` is one patch for every point (`n * n * 3` numbers) or each point's own (as many patches as
/// points); `u` and `v` the points' parameters. Three numbers a point.
pub fn values(c: &[f64], n: usize, u: &[f64], v: &[f64], a: usize, b: usize) -> Result<Vec<f64>, BadShape> {
    let size = n * n * 3;
    check("v", v.len(), u.len())?;
    let own = c.len() != size;
    if own {
        check("the patches", c.len(), u.len() * size)?;
    }
    let mut out = Vec::with_capacity(u.len() * 3);
    for q in 0..u.len() {
        let patch = if own { &c[q * size..(q + 1) * size] } else { c };
        out.extend_from_slice(&value(patch, n, u[q], v[q], a, b));
    }
    Ok(out)
}

/// `(d/du)^a (d/dv)^b` of one patch (`n * n * 3` numbers) at one point.
pub fn value(patch: &[f64], n: usize, u: f64, v: f64, a: usize, b: usize) -> V3 {
    let (pu, pv) = (powers(u, a, n), powers(v, b, n));
    let mut point = [0.0; 3];
    for j in 0..n {
        // The patch's column j at this u, then its share at this v
        let mut by_b = [0.0; 3];
        for i in 0..n {
            let coefficient = patch_at(patch, n, i, j);
            for k in 0..3 {
                by_b[k] += pu[i] * coefficient[k];
            }
        }
        for k in 0..3 {
            point[k] += pv[j] * by_b[k];
        }
    }
    point
}

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64).round()
}

/// Patches' points at `(ur + small du, vr + small dv)` from their points at `(ur, vr)`, over `small`: `c` holds
/// `ur.len()` patches, and `du`, `dv` each patch's `per` offsets in a row. Three numbers an offset.
///
/// By each patch's Taylor expansion about `(ur, vr)`, `T[a][b] = sum over i >= a, j >= b of C[i][j] binom(i, a)
/// ur^(i - a) binom(j, b) vr^(j - b)`, then the sum over `a + b >= 1` of `du^a dv^b small^(a + b - 1) T[a][b]`:
/// never a division by `small`, which a level deep enough makes subnormal or 0.
pub fn taylor_steps(
    c: &[f64], n: usize, ur: &[f64], vr: &[f64], du: &[f64], dv: &[f64], per: usize, small: f64,
) -> Result<Vec<f64>, BadShape> {
    let (m, size) = (ur.len(), n * n * 3);
    check("vr", vr.len(), m)?;
    check("the patches", c.len(), m * size)?;
    check("du", du.len(), m * per)?;
    check("dv", dv.len(), m * per)?;
    let mut out = Vec::with_capacity(m * per * 3);
    let mut by_i = vec![0.0; size];
    let mut taylor = vec![0.0; size];
    for t in 0..m {
        let patch = &c[t * size..(t + 1) * size];
        // The powers of ur and vr the shifts take
        let (pu, pv) = (powers(ur[t], 0, n), powers(vr[t], 0, n));
        by_i.fill(0.0);
        for a in 0..n {
            for i in a..n {
                let shift = binomial(i, a) * pu[i - a];
                for j in 0..n {
                    for k in 0..3 {
                        by_i[(a * n + j) * 3 + k] += shift * patch[(i * n + j) * 3 + k];
                    }
                }
            }
        }
        taylor.fill(0.0);
        for a in 0..n {
            for b in 0..n {
                for j in b..n {
                    let shift = binomial(j, b) * pv[j - b];
                    for k in 0..3 {
                        taylor[(a * n + b) * 3 + k] += shift * by_i[(a * n + j) * 3 + k];
                    }
                }
            }
        }
        for q in t * per..(t + 1) * per {
            let (fu, fv) = (du[q], dv[q]);
            // du^a small^(a - 1) (a >= 1), dv^b small^b, and dv^b small^(b - 1) (b >= 1)
            let mut step = [0.0; 3];
            let mut u_power = fu;
            for a in 1..n {
                let mut v_power = 1.0;
                let mut by_a = [0.0; 3];
                for b in 0..n {
                    for k in 0..3 {
                        by_a[k] += v_power * taylor[(a * n + b) * 3 + k];
                    }
                    v_power = v_power * fv * small;
                }
                for k in 0..3 {
                    step[k] += u_power * by_a[k];
                }
                u_power = u_power * fu * small;
            }
            let mut v_power = fv;
            for b in 1..n {
                for k in 0..3 {
                    step[k] += v_power * taylor[b * 3 + k];
                }
                v_power = v_power * fv * small;
            }
            out.extend_from_slice(&step);
        }
    }
    Ok(out)
}

/// An expansion as rows of points, for the small sums below.
fn expansion(e: &[f64], n: usize) -> Result<(), BadShape> {
    check("the expansion", e.len(), n * n * 3)
}

/// `(1, t, t^2, ...)` and its first and second derivatives.
fn powers3(t: f64, n: usize) -> [Vec<f64>; 3] {
    [powers(t, 0, n), powers(t, 1, n), powers(t, 2, n)]
}

/// An expansion at the offset `d`: its value (less its constant term) and its derivatives up to the second,
/// `D[i][j] = d^(i + j) / du^i dv^j`.
pub fn derivatives(e: &[f64], n: usize, d: [f64; 2]) -> Result<[[V3; 3]; 3], BadShape> {
    expansion(e, n)?;
    let (pu, pv) = (powers3(d[0], n), powers3(d[1], n));
    let mut out = [[[0.0; 3]; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for a in 0..n {
                for b in 0..n {
                    if a + b == 0 {
                        continue;
                    }
                    let weight = pu[i][a] * pv[j][b];
                    if weight != 0.0 {
                        let coefficient = patch_at(e, n, a, b);
                        for k in 0..3 {
                            out[i][j][k] += weight * coefficient[k];
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

/// An expansion at the offset `d` (less its constant term), or its derivative `(d/du)^du (d/dv)^dv`.
pub fn evaluate(e: &[f64], n: usize, d: [f64; 2], du: usize, dv: usize) -> Result<V3, BadShape> {
    expansion(e, n)?;
    let (pu, pv) = (powers(d[0], du, n), powers(d[1], dv, n));
    let mut total = [0.0; 3];
    for a in du..n {
        for b in dv..n {
            if a + b == 0 {
                continue;
            }
            let weight = pu[a] * pv[b];
            if weight != 0.0 {
                let coefficient = patch_at(e, n, a, b);
                for k in 0..3 {
                    total[k] += weight * coefficient[k];
                }
            }
        }
    }
    Ok(total)
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The most steps a nearest point is looked for in.
pub const NEWTON_STEPS: usize = 12;

/// The shortest least-squares answer to a symmetric 2 x 2 system that may be singular.
fn least_squares_2(g: [[f64; 2]; 2], rhs: [f64; 2]) -> [f64; 2] {
    let (a, b, c) = (g[0][0], g[0][1], g[1][1]);
    let (mean, gap) = ((a + c) / 2.0, (((a - c) / 2.0).powi(2) + b * b).sqrt());
    let (big, small) = (mean + gap, mean - gap);
    if big.abs().max(small.abs()) == 0.0 {
        return [0.0, 0.0];
    }
    let cut = 2.0 * f64::EPSILON * big.abs().max(small.abs());
    // Its eigenvectors: (b, lambda - a), or the axes where it's diagonal already
    let vector = |lambda: f64| {
        let v = if b.abs() > 0.0 { [b, lambda - a] } else if (lambda - a).abs() <= (lambda - c).abs() { [1.0, 0.0] } else { [0.0, 1.0] };
        let length = (v[0] * v[0] + v[1] * v[1]).sqrt();
        [v[0] / length, v[1] / length]
    };
    let mut x = [0.0, 0.0];
    for lambda in [big, small] {
        if lambda.abs() > cut {
            let v = vector(lambda);
            let along = (v[0] * rhs[0] + v[1] * rhs[1]) / lambda;
            x = [x[0] + along * v[0], x[1] + along * v[1]];
        }
    }
    x
}

/// The offset nearest `r` on an expansion's whole patch: Newton's steps from `d` (Gauss-Newton's when the full
/// step wouldn't descend).
pub fn newton(e: &[f64], n: usize, r: V3, d: [f64; 2]) -> Result<[f64; 2], BadShape> {
    let mut d = d;
    for _ in 0..NEWTON_STEPS {
        let at = derivatives(e, n, d)?;
        let off = [at[0][0][0] - r[0], at[0][0][1] - r[1], at[0][0][2] - r[2]];
        let (u, v) = (at[1][0], at[0][1]);
        let (uu, uv, vv) = (at[2][0], at[1][1], at[0][2]);
        let g = [dot(u, off), dot(v, off)];
        let gram = [[dot(u, u), dot(u, v)], [dot(u, v), dot(v, v)]];
        let h = [[gram[0][0] + dot(uu, off), gram[0][1] + dot(uv, off)], [gram[1][0] + dot(uv, off), gram[1][1] + dot(vv, off)]];
        let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
        let mut step = None;
        if det > 0.0 && h[0][0] > 0.0 {
            let s = [-(h[1][1] * g[0] - h[0][1] * g[1]) / det, -(h[0][0] * g[1] - h[1][0] * g[0]) / det];
            if s[0].is_finite() && s[1].is_finite() {
                step = Some(s);
            }
        }
        let step = step.unwrap_or_else(|| {
            let s = least_squares_2(gram, g);
            [-s[0], -s[1]]
        });
        d = [d[0] + step[0], d[1] + step[1]];
        if !(step[0].abs() > 1e-15 * (1.0 + d[0].abs()) || step[1].abs() > 1e-15 * (1.0 + d[1].abs())) {
            break;
        }
    }
    Ok(d)
}

/// The point nearest `r` along a line of offsets, `origin + t direction` with `t` within `[low, high]`: its `t`,
/// by Newton's steps from `t`.
pub fn side_newton(
    e: &[f64], n: usize, r: V3, origin: [f64; 2], direction: [f64; 2], low: f64, high: f64, t: f64,
) -> Result<f64, BadShape> {
    let [du, dv] = direction;
    let mut t = t;
    for _ in 0..NEWTON_STEPS {
        let at = derivatives(e, n, [origin[0] + t * du, origin[1] + t * dv])?;
        let off = [at[0][0][0] - r[0], at[0][0][1] - r[1], at[0][0][2] - r[2]];
        let first = [0, 1, 2].map(|k| du * at[1][0][k] + dv * at[0][1][k]);
        let second = [0, 1, 2].map(|k| du * du * at[2][0][k] + 2.0 * du * dv * at[1][1][k] + dv * dv * at[0][2][k]);
        let (g, h) = (dot(first, off), dot(first, first) + dot(second, off));
        let step = if h > 0.0 { -g / h } else { -g / dot(first, first).max(1e-300) };
        let new = (t + step).max(low).min(high);
        if !((new - t).abs() > 1e-15 * (1.0 + t.abs())) {
            return Ok(new);
        }
        t = new;
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patch with numbers that are easy to follow: C[a][b] = (a + 1, b + 2, a b + 1).
    fn patch(n: usize) -> Vec<f64> {
        (0..n).flat_map(|a| (0..n).flat_map(move |b| [(a + 1) as f64, (b + 2) as f64, (a * b + 1) as f64])).collect()
    }

    fn slow(c: &[f64], n: usize, u: f64, v: f64) -> V3 {
        let mut out = [0.0; 3];
        for a in 0..n {
            for b in 0..n {
                for k in 0..3 {
                    out[k] += c[(a * n + b) * 3 + k] * u.powi(a as i32) * v.powi(b as i32);
                }
            }
        }
        out
    }

    #[test]
    fn values_and_their_derivatives() {
        for n in [4, 5] {
            let c = patch(n);
            let (u, v) = (0.3, -0.7);
            let got = values(&c, n, &[u], &[v], 0, 0).unwrap();
            let wanted = slow(&c, n, u, v);
            assert!((0..3).all(|k| (got[k] - wanted[k]).abs() < 1e-12));
            // The derivative in u, against a small difference
            let h = 1e-6;
            let slope = values(&c, n, &[u], &[v], 1, 0).unwrap();
            let (ahead, behind) = (slow(&c, n, u + h, v), slow(&c, n, u - h, v));
            assert!((0..3).all(|k| (slope[k] - (ahead[k] - behind[k]) / (2.0 * h)).abs() < 1e-6));
        }
    }

    #[test]
    fn taylor_steps_are_differences_over_small() {
        for n in [4, 5] {
            let c = patch(n);
            let (ur, vr, small) = (0.4, 0.2, 1.0 / 64.0);
            let (du, dv) = ([1.0, -2.0, 0.5], [0.5, 3.0, -1.5]);
            let got = taylor_steps(&c, n, &[ur], &[vr], &du, &dv, 3, small).unwrap();
            let base = slow(&c, n, ur, vr);
            for q in 0..3 {
                let end = slow(&c, n, ur + small * du[q], vr + small * dv[q]);
                assert!((0..3).all(|k| (got[q * 3 + k] - (end[k] - base[k]) / small).abs() < 1e-9));
            }
        }
    }

    #[test]
    fn newton_finds_the_point_it_was_given() {
        let n = 4;
        let c = patch(n);
        let target = [0.21, -0.13];
        let r = evaluate(&c, n, target, 0, 0).unwrap();
        let found = newton(&c, n, r, [0.0, 0.0]).unwrap();
        assert!((found[0] - target[0]).abs() < 1e-9 && (found[1] - target[1]).abs() < 1e-9, "{found:?}");
        // And along a line through it
        let t = side_newton(&c, n, r, [0.0, 0.0], target, -5.0, 5.0, 0.3).unwrap();
        assert!((t - 1.0).abs() < 1e-9, "{t}");
    }

    #[test]
    fn shapes_are_checked() {
        assert!(values(&[0.0; 47], 4, &[0.0], &[0.0], 0, 0).is_err());
        assert!(taylor_steps(&[0.0; 48], 4, &[0.0], &[0.0], &[0.0; 2], &[0.0; 3], 2, 1.0).is_err());
        assert!(derivatives(&[0.0; 10], 4, [0.0, 0.0]).is_err());
    }
}
