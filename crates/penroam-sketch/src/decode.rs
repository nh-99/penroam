//! The stroke decoder: pen tokens to points.
//!
//! Each pen token is a walk on a grid of `grid`-sized steps: the eight compass moves (tokens
//! 0 to 7), pen down and pen up (8, 9), and merged runs of moves (10 up, each the walk of two
//! earlier tokens). The decoder replays the walk, collects the points while the pen is down,
//! and then improves each stroke the way the training data's own tooling did: a 3-point
//! average, then the curve the walk stands for. That curve finds the corners (points further
//! than half a grid step from the straight line between their neighbours), rounds the stretches
//! between sharp turns with four Chaikin passes and resamples each stretch so the stroke keeps
//! its point count. A walk that returns to its start becomes a closed curve.
//!
//! This is a port of `decode` in the model's Python reference and has to agree with it to
//! rounding error; the tests compare against its output. Arithmetic is `f64` throughout, as
//! there, and only the final result is narrowed to `f32`. Coordinates are in the model's
//! units: the longer side of a drawing is about 1, y points down, and the first pen-down is
//! near the middle. [`Drawing::from_strokes`] normalises that for placing on a page.

use crate::manifest::{SketchError, SketchSpec};

/// The eight compass moves, in the order of tokens 0 to 7.
const DIRECTIONS: [(i64, i64); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Each token's path on the grid, from the merge table.
#[derive(Debug, Clone)]
pub struct Walks {
    /// First token that is not a pen move (padding).
    pad: usize,
    /// For every token, the positions after each of its moves relative to where it starts.
    paths: Vec<Vec<(i64, i64)>>,
}

impl Walks {
    /// Builds the walks of tokens `0..pad` from a validated sketch spec.
    pub fn new(spec: &SketchSpec) -> Result<Walks, SketchError> {
        let n = 10 + spec.merges.len();
        // moves[t]: the unit moves of token t (not yet summed)
        let mut moves: Vec<Vec<(i64, i64)>> = vec![Vec::new(); n];
        for (i, d) in DIRECTIONS.iter().enumerate() {
            moves[i] = vec![*d];
        }
        for [a, b, c] in &spec.merges {
            let (a, b, c) = (*a as usize, *b as usize, *c as usize);
            if a >= c || b >= c || c >= n {
                return Err(SketchError::Manifest("bad merge table".into()));
            }
            let joined: Vec<(i64, i64)> = moves[a].iter().chain(&moves[b]).copied().collect();
            moves[c] = joined;
        }
        let paths = moves
            .into_iter()
            .map(|m| {
                let (mut x, mut y) = (0, 0);
                m.into_iter()
                    .map(|(dx, dy)| {
                        x += dx;
                        y += dy;
                        (x, y)
                    })
                    .collect()
            })
            .collect();
        Ok(Walks { pad: n, paths })
    }
}

type P = [f64; 2];

/// Pen tokens to strokes in the model's units. Tokens at or past the padding id (the
/// specials) and negative ones are ignored. A stroke has at least one point.
pub fn decode(tokens: &[i64], walks: &Walks, spec: &SketchSpec) -> Vec<Vec<[f64; 2]>> {
    let (down_token, up_token) = (spec.tokens.down as i64, spec.tokens.up as i64);
    // (x, y) in grid steps, and whether the point belongs to a stroke
    let mut points: Vec<(i64, i64, bool)> = Vec::new();
    let (mut x, mut y, mut down) = (0i64, 0i64, false);
    for &t in tokens {
        if t < 0 || t as usize >= walks.pad {
            continue;
        }
        if t == down_token {
            down = true;
            points.push((x, y, true));
        } else if t == up_token {
            if down {
                points.push((x, y, false));
            }
            down = false;
        } else if let Some(&(lx, ly)) = walks.paths[t as usize].last() {
            if down {
                points.extend(
                    walks.paths[t as usize]
                        .iter()
                        .map(|&(px, py)| (x + px, y + py, true)),
                );
            }
            x += lx;
            y += ly;
        }
    }
    let grid = spec.grid;
    let xy: Vec<P> = points
        .iter()
        .map(|&(x, y, _)| [x as f64 * grid, y as f64 * grid])
        .collect();
    // runs of consecutive pen-down points
    let mut spans = Vec::new();
    let mut i = 0;
    while i < points.len() {
        if points[i].2 {
            let a = i;
            while i < points.len() && points[i].2 {
                i += 1;
            }
            spans.push((a, i));
        } else {
            i += 1;
        }
    }
    spans
        .into_iter()
        .map(|(a, b)| {
            let mut s: Vec<P> = xy[a..b].to_vec();
            if b - a >= 3 {
                // 3-point average of the interior, from the unsmoothed values
                let old = s.clone();
                for k in 1..old.len() - 1 {
                    for d in 0..2 {
                        s[k][d] = (old[k - 1][d] + old[k][d] + old[k + 1][d]) / 3.0;
                    }
                }
            }
            curve(&s, grid)
        })
        .collect()
}

/// Indices of the points that deviate from the chord of their stretch by more than `tol`,
/// found by recursive splitting at the farthest point (Douglas-Peucker), plus both ends.
fn corners(s: &[P], tol: f64) -> Vec<usize> {
    let mut keep = vec![0, s.len() - 1];
    let mut todo = vec![(0, s.len() - 1)];
    while let Some((i, j)) = todo.pop() {
        if j - i < 2 {
            continue;
        }
        let d = [s[j][0] - s[i][0], s[j][1] - s[i][1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let mut best = (f64::NEG_INFINITY, 0);
        for (k, p) in s[i + 1..j].iter().enumerate() {
            let p = [p[0] - s[i][0], p[1] - s[i][1]];
            let t = if l2 != 0.0 {
                ((p[0] * d[0] + p[1] * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (ex, ey) = (p[0] - t * d[0], p[1] - t * d[1]);
            let far = (ex * ex + ey * ey).sqrt();
            // first maximum, as argmax
            if far > best.0 {
                best = (far, k);
            }
        }
        if best.0 > tol {
            let at = i + 1 + best.1;
            keep.push(at);
            todo.push((i, at));
            todo.push((at, j));
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Corner cutting: `times` passes that replace every segment by its points at a quarter and
/// three quarters. An open curve keeps its end points.
fn chaikin(c: &[P], closed: bool, times: usize) -> Vec<P> {
    let mut c = c.to_vec();
    for _ in 0..times {
        if c.len() < 3 {
            break;
        }
        let segments = if closed { c.len() } else { c.len() - 1 };
        let mut cut = Vec::with_capacity(segments * 2);
        for i in 0..segments {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            cut.push([0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]]);
            cut.push([0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]]);
        }
        if !closed {
            let last = cut.len() - 1;
            cut[0] = c[0];
            cut[last] = c[c.len() - 1];
        }
        c = cut;
    }
    if closed {
        c.push(c[0]);
    }
    c
}

/// Cumulative arc length at every point.
fn lengths(c: &[P]) -> Vec<f64> {
    let mut out = vec![0.0];
    let mut sum = 0.0;
    for w in c.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        sum += (dx * dx + dy * dy).sqrt();
        out.push(sum);
    }
    out
}

/// `n + 1` points evenly spaced along the polyline's length.
fn resample(c: &[P], n: usize) -> Vec<P> {
    let l = lengths(c);
    let total = *l.last().expect("a polyline has points");
    (0..=n)
        .map(|k| {
            let t = total * k as f64 / n as f64;
            // numpy searchsorted(l[1:], t) on the left: the first entry that is >= t
            let i = l[1..].partition_point(|&v| v < t).min(c.len() - 2);
            let span = l[i + 1] - l[i];
            let f = if span > 0.0 {
                ((t - l[i]) / span).min(1.0)
            } else {
                0.0
            };
            [
                c[i][0] + f * (c[i + 1][0] - c[i][0]),
                c[i][1] + f * (c[i + 1][1] - c[i][1]),
            ]
        })
        .collect()
}

/// Whether the path turns back on itself by 120 degrees or more at the joint of `a` and `b`.
fn sharp(a: P, b: P) -> bool {
    let dot = a[0] * b[0] + a[1] * b[1];
    dot <= -0.5 * ((a[0] * a[0] + a[1] * a[1]) * (b[0] * b[0] + b[1] * b[1])).sqrt()
}

/// One stroke's curve (see the module documentation). Returns `s` itself when there is nothing
/// to improve.
fn curve(s: &[P], grid: f64) -> Vec<P> {
    // drop consecutive repeats
    let mut u: Vec<P> = Vec::with_capacity(s.len());
    for p in s {
        if u.last() != Some(p) {
            u.push(*p);
        }
    }
    if grid == 0.0 || u.len() < 3 {
        return s.to_vec();
    }
    let c: Vec<P> = corners(&u, grid / 2.0).into_iter().map(|i| u[i]).collect();
    let m = c.len();
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1]];
    let mut cuts = vec![0];
    for k in 0..m.saturating_sub(2) {
        if sharp(sub(c[k + 1], c[k]), sub(c[k + 2], c[k + 1])) {
            cuts.push(k + 1);
        }
    }
    cuts.push(m - 1);
    let gap = sub(c[m - 1], c[0]);
    let pieces: Vec<Vec<P>> = if m > 4
        && cuts.len() == 2
        && gap[0].hypot(gap[1]) < grid
        && !sharp(sub(c[0], c[m - 2]), sub(c[1], c[0]))
    {
        // a closed outline: round it all the way round
        vec![chaikin(&c[..m - 1], true, 4)]
    } else {
        cuts.windows(2)
            .map(|w| chaikin(&c[w[0]..=w[1]], false, 4))
            .collect()
    };
    let mut ends = Vec::with_capacity(pieces.len());
    let mut acc = 0.0;
    for q in &pieces {
        acc += *lengths(q).last().expect("a piece has points");
        ends.push(acc);
    }
    let total = *ends.last().expect("at least one piece");
    if total == 0.0 {
        return s.to_vec();
    }
    // share the stroke's point budget between the pieces by length, at least one step each
    let budget = s.len() - 1;
    let mut n: Vec<usize> = Vec::with_capacity(pieces.len());
    let mut before = 0.0;
    for e in &ends {
        let upto = (e / total * budget as f64 + 0.5).floor();
        n.push(((upto - before) as i64).max(1) as usize);
        before = upto;
    }
    while n.iter().sum::<usize>() > budget {
        // the first largest, as argmax
        let at = n
            .iter()
            .enumerate()
            .fold(
                (0, 0),
                |best, (i, &v)| if v > best.1 { (i, v) } else { best },
            )
            .0;
        n[at] -= 1;
    }
    let mut out = Vec::with_capacity(s.len());
    for (i, (q, k)) in pieces.iter().zip(&n).enumerate() {
        let r = resample(q, *k);
        out.extend_from_slice(&r[usize::from(i > 0)..]);
    }
    out
}

/// A finished drawing: strokes placed with their top-left corner at the origin and the longer
/// side of the drawing scaled to 1, y down.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// Pen-up separated polylines.
    pub strokes: Vec<Vec<[f32; 2]>>,
    /// Width of the drawing: at most 1, and 1 when it is the longer side.
    pub width: f32,
    /// Height of the drawing: at most 1, and 1 when it is the longer side.
    pub height: f32,
}

impl Drawing {
    /// Normalises strokes in model units: translated so the smallest x and y are 0 and scaled
    /// so the longer side is 1. A drawing without extent (nothing, or a single point) is
    /// translated only.
    pub fn from_strokes(strokes: &[Vec<[f64; 2]>]) -> Drawing {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in strokes.iter().flatten() {
            for d in 0..2 {
                lo[d] = lo[d].min(p[d]);
                hi[d] = hi[d].max(p[d]);
            }
        }
        if lo[0] > hi[0] {
            return Drawing {
                strokes: Vec::new(),
                width: 0.0,
                height: 0.0,
            };
        }
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let longer = w.max(h);
        let scale = if longer > 0.0 { 1.0 / longer } else { 1.0 };
        Drawing {
            strokes: strokes
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|p| {
                            [
                                ((p[0] - lo[0]) * scale) as f32,
                                ((p[1] - lo[1]) * scale) as f32,
                            ]
                        })
                        .collect()
                })
                .collect(),
            width: (w * scale) as f32,
            height: (h * scale) as f32,
        }
    }
}
