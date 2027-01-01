//! Measures how far every part of the picture moved, to a small fraction of a pixel.
//!
//! Two filters look at fine stripes that run across and along the picture. Each answers with a phase, an angle that turns when the
//! stripes move. How fast the angle turns for one pixel of movement is known from the reference picture, so an angle becomes a distance.
//! Brightness changes the strength of the answer and not its angle, therefore lamps that flicker do little harm.

use crate::clip::Clip;
use crate::fft::{C, Fft, mul};
use crate::video::Job;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

/// Side of a cell in pixels
pub const CELL: usize = 8;
const REACH: usize = 6;
const WAVE: f32 = TAU / 8.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Camera {
    /// Take away what the still background does, when there is one
    #[default]
    Auto,
    /// The phone stood still, take nothing away
    Fixed,
    /// Always take it away
    Moving,
}

#[derive(Clone, Default)]
pub struct Motion {
    pub gw: usize,
    pub gh: usize,
    pub n: usize,
    pub fps: f64,
    /// Movement in pixels, all cells of the first picture first
    pub d: Vec<[f32; 2]>,
    /// How well a cell shows movement: xx, xy, yy
    pub sharp: Vec<[f32; 3]>,
    /// 1 where the measurement explains the picture, near 0 at parts that spin or flash
    pub trust: Vec<f32>,
    /// 1 where nothing moves
    pub still: Vec<f32>,
    /// Movement of the camera for each picture: x, dx/dx, dx/dy, y, dy/dx, dy/dy, with the middle as zero and half the width as one
    pub camera: Vec<[f32; 6]>,
    pub camera_removed: bool,
    /// Whole pixels that the picture jumped, for a look at the shake
    pub shake: f32,
}

struct Kernel {
    even: [f32; 2 * REACH + 1],
    odd: [f32; 2 * REACH + 1],
}

const SOFT: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];

fn kernel() -> Kernel {
    let g: Vec<f32> = (0..=2 * REACH).map(|k| (-0.5 * ((k as f32 - REACH as f32) / 2.6).powi(2)).exp()).collect();
    let wave = |k: usize| (WAVE * (k as f32 - REACH as f32)).cos();
    // No answer to plain brightness
    let lift = g.iter().enumerate().map(|(k, g)| g * wave(k)).sum::<f32>() / g.iter().sum::<f32>();
    let sum: f32 = g.iter().sum::<f32>() * 0.5;
    Kernel { even: std::array::from_fn(|k| g[k] * (wave(k) - lift) / sum), odd: std::array::from_fn(|k| g[k] * (WAVE * (k as f32 - REACH as f32)).sin() / sum) }
}

/// Answers of both filters for one row: across, then along.
struct Row {
    q: [Vec<f32>; 4],
    a: Vec<f32>,
    b: Vec<f32>,
}

impl Row {
    fn new(w: usize) -> Self {
        Self { q: std::array::from_fn(|_| vec![0.0; w]), a: vec![0.0; w + 2 * REACH], b: vec![0.0; w + 2 * REACH] }
    }

    fn run(&mut self, k: &Kernel, img: &[f32], w: usize, h: usize, r: usize) {
        let row = |o: isize| {
            let y = (r as isize + o).clamp(0, h as isize - 1) as usize;
            &img[y * w..(y + 1) * w]
        };
        let pad = |v: &mut [f32]| {
            let (first, last) = (v[REACH], v[REACH + w - 1]);
            v[..REACH].fill(first);
            v[REACH + w..].fill(last);
        };
        let add = |to: &mut [f32], from: &[f32], g: f32| to.iter_mut().zip(from).for_each(|(t, f)| *t += g * f);
        self.a.fill(0.0);
        for (i, g) in SOFT.iter().enumerate() {
            add(&mut self.a[REACH..REACH + w], row(i as isize - 2), *g);
        }
        pad(&mut self.a);
        let [q0, q1, q2, q3] = &mut self.q;
        for q in [&mut *q0, &mut *q1, &mut *q2, &mut *q3] {
            q.fill(0.0);
        }
        for i in 0..=2 * REACH {
            add(q0, &self.a[i..i + w], k.even[i]);
            add(q1, &self.a[i..i + w], k.odd[i]);
        }
        self.a.fill(0.0);
        self.b.fill(0.0);
        for i in 0..=2 * REACH {
            let from = row(i as isize - REACH as isize);
            add(&mut self.a[REACH..REACH + w], from, k.even[i]);
            add(&mut self.b[REACH..REACH + w], from, k.odd[i]);
        }
        pad(&mut self.a);
        pad(&mut self.b);
        for (i, g) in SOFT.iter().enumerate() {
            add(q2, &self.a[REACH - 2 + i..REACH - 2 + i + w], *g);
            add(q3, &self.b[REACH - 2 + i..REACH - 2 + i + w], *g);
        }
    }
}

/// One point of the reference: its answer, how fast the angle turns for a pixel, and how much it counts.
#[derive(Clone, Copy, Default)]
struct Point {
    re: f32,
    im: f32,
    gx: f32,
    gy: f32,
    w: f32,
}

struct Level {
    w: usize,
    h: usize,
    /// Pixels of the film for one pixel here
    scale: f32,
    /// Two for each second column of each second row
    points: Vec<[Point; 2]>,
}

impl Level {
    fn new(k: &Kernel, img: &[f32], w: usize, h: usize, scale: f32) -> Self {
        let rows: Vec<[Vec<f32>; 4]> = (0..h)
            .into_par_iter()
            .map_init(
                || Row::new(w),
                |row, r| {
                    row.run(k, img, w, h, r);
                    row.q.clone()
                },
            )
            .collect();
        let points = (0..h / 2)
            .into_par_iter()
            .flat_map_iter(|r| {
                let rows = &rows;
                (0..w / 2).map(move |c| {
                    let (x, y) = (c * 2, r * 2);
                    std::array::from_fn(|o| {
                        if x < 2 || y < 2 || x + 3 > w || y + 3 > h {
                            return Point::default();
                        }
                        let at = |x: usize, y: usize| -> C { [rows[y][o * 2][x], rows[y][o * 2 + 1][x]] };
                        let angle = |a: C, b: C| {
                            let c = mul(b, [a[0], -a[1]]);
                            c[1].atan2(c[0]) * 0.5
                        };
                        let q = at(x, y);
                        let (gx, gy) = (angle(at(x - 1, y), at(x + 1, y)), angle(at(x, y - 1), at(x, y + 1)));
                        let power = q[0] * q[0] + q[1] * q[1];
                        let turn = gx.hypot(gy);
                        // Near a zero of the answer the angle runs wild
                        let good = (0.35 * WAVE..1.8 * WAVE).contains(&turn) && power > 0.04;
                        let w = if good { power / (1.0 + power / 300.0) * scale * scale } else { 0.0 };
                        Point { re: q[0], im: q[1], gx: gx / scale, gy: gy / scale, w }
                    })
                })
            })
            .collect();
        Self { w, h, scale, points }
    }

    /// Adds up what one picture says, for each cell: b of A d = b, and the power of the angles.
    fn listen(&self, k: &Kernel, img: &[f32], row: &mut Row, prior: impl Fn(f32, f32) -> [f32; 2], gw: usize, gh: usize, sum: &mut [[f32; 3]]) {
        let step = 2.0 * self.scale;
        for r in 0..self.h / 2 {
            let cy = ((r as f32 + 0.25) * step) as usize / CELL;
            if cy >= gh {
                break;
            }
            row.run(k, img, self.w, self.h, r * 2);
            let points = &self.points[r * (self.w / 2)..(r + 1) * (self.w / 2)];
            for (c, both) in points.iter().enumerate() {
                let cx = ((c as f32 + 0.25) * step) as usize / CELL;
                if cx >= gw {
                    break;
                }
                let mut s = [0f32; 3];
                for (o, p) in both.iter().enumerate() {
                    if p.w == 0.0 {
                        continue;
                    }
                    let (re, im) = (row.q[o * 2][c * 2], row.q[o * 2 + 1][c * 2]);
                    let (cr, ci) = (re * p.re + im * p.im, im * p.re - re * p.im);
                    let guess = prior(c as f32 * step, r as f32 * step);
                    let mut t = angle(cr, ci) + p.gx * guess[0] + p.gy * guess[1];
                    if t.abs() > PI {
                        t -= (t / TAU).round() * TAU;
                    }
                    let g = p.w * t;
                    s[0] -= g * p.gx;
                    s[1] -= g * p.gy;
                    s[2] += g * t;
                }
                let to = &mut sum[cy * gw + cx];
                (0..3).for_each(|i| to[i] += s[i]);
            }
        }
    }

    fn sharp(&self, gw: usize, gh: usize) -> Vec<[f32; 4]> {
        let mut a = vec![[0f32; 4]; gw * gh];
        let step = 2.0 * self.scale;
        for (i, both) in self.points.iter().enumerate() {
            let (c, r) = (i % (self.w / 2), i / (self.w / 2));
            let (cx, cy) = (((c as f32 + 0.25) * step) as usize / CELL, ((r as f32 + 0.25) * step) as usize / CELL);
            if cx < gw && cy < gh {
                let to = &mut a[cy * gw + cx];
                for p in both {
                    to[0] += p.w * p.gx * p.gx;
                    to[1] += p.w * p.gx * p.gy;
                    to[2] += p.w * p.gy * p.gy;
                    to[3] += p.w;
                }
            }
        }
        a
    }
}

/// atan2, off by less than 0.0004
#[inline]
fn angle(x: f32, y: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    let (lo, hi) = if ax > ay { (ay, ax) } else { (ax, ay) };
    let t = lo / (hi + 1e-20);
    let s = t * t;
    let mut a = ((-0.046_496_475 * s + 0.159_314_22) * s - 0.327_622_76) * s * t + t;
    if ay > ax {
        a = PI * 0.5 - a;
    }
    if x < 0.0 {
        a = PI - a;
    }
    if y < 0.0 { -a } else { a }
}

/// The picture moved by whole pixels, as numbers.
fn lift(y: &[u8], w: usize, h: usize, by: [i32; 2], out: &mut Vec<f32>) {
    out.clear();
    for r in 0..h {
        let row = &y[(r as i32 + by[1]).clamp(0, h as i32 - 1) as usize * w..][..w];
        if by[0] == 0 {
            out.extend(row.iter().map(|v| *v as f32));
        } else {
            out.extend((0..w).map(|x| row[(x as i32 + by[0]).clamp(0, w as i32 - 1) as usize] as f32));
        }
    }
}

/// Takes the stripes of flickering lamps out: they would look like movement. Only a smooth curve over all lines is taken out,
/// because a single line also gets brighter when an edge moves into it, and that is the movement we want.
fn even_light(img: &mut [f32], want: &[f32], w: usize) {
    const CURVES: usize = 9;
    let h = want.len();
    let part: Vec<f32> = img.chunks_exact(w).zip(want).map(|(l, want)| l.iter().sum::<f32>() / want.max(1.0) - 1.0).collect();
    let step = |r: usize, k: usize| (PI * (r as f32 + 0.5) * k as f32 / h as f32).cos();
    let size: [f32; CURVES] =
        std::array::from_fn(|k| part.iter().enumerate().map(|(r, v)| v * step(r, k)).sum::<f32>() * if k == 0 { 1.0 } else { 2.0 } / h as f32);
    for (r, l) in img.chunks_exact_mut(w).enumerate() {
        let gain = 1.0 / (1.0 + (0..CURVES).map(|k| size[k] * step(r, k)).sum::<f32>()).clamp(0.5, 2.0);
        l.iter_mut().for_each(|v| *v *= gain);
    }
}

/// The picture as it would look without the movement `whole` and `g` of the camera.
fn straighten(y: &[u8], w: usize, h: usize, whole: [i32; 2], g: &[f32; 6], out: &mut Vec<f32>) {
    out.clear();
    let s = w as f32 * 0.5;
    for r in 0..h {
        for c in 0..w {
            let m = at_affine(g, [(c as f32 - s) / s, (r as f32 - h as f32 * 0.5) / s]);
            let x = (c as f32 + whole[0] as f32 + m[0]).clamp(0.0, (w - 1) as f32);
            let v = (r as f32 + whole[1] as f32 + m[1]).clamp(0.0, (h - 1) as f32);
            let (ix, iy) = (x as usize, v as usize);
            if ix < 1 || iy < 1 || ix + 2 >= w || iy + 2 >= h {
                out.push(y[iy * w + ix] as f32);
                continue;
            }
            let (kx, ky) = (cubic(x - ix as f32), cubic(v - iy as f32));
            out.push(
                (0..4)
                    .map(|j| {
                        let l = &y[(iy + j - 1) * w + ix - 1..][..4];
                        ky[j] * (kx[0] * l[0] as f32 + kx[1] * l[1] as f32 + kx[2] * l[2] as f32 + kx[3] * l[3] as f32)
                    })
                    .sum(),
            );
        }
    }
}

/// Weights of four neighbours for a place between the middle two
#[inline]
pub fn cubic(t: f32) -> [f32; 4] {
    let (a, b) = (t * t, t * t * t);
    [-0.5 * b + a - 0.5 * t, 1.5 * b - 2.5 * a + 1.0, -1.5 * b + 2.0 * a + 0.5 * t, 0.5 * b - 0.5 * a]
}

fn half(img: &[f32], w: usize, h: usize, out: &mut Vec<f32>) {
    let (hw, hh) = (w / 2, h / 2);
    out.clear();
    for r in 0..hh {
        let (a, b) = (&img[2 * r * w..][..w], &img[(2 * r + 1) * w..][..w]);
        out.extend((0..hw).map(|x| 0.25 * (a[2 * x] + a[2 * x + 1] + b[2 * x] + b[2 * x + 1])));
    }
}

/// Finds large jumps between two pictures from the angles of their Fourier transforms.
struct Jump {
    fx: Fft,
    fy: Fft,
    step: usize,
    want: Vec<C>,
}

impl Jump {
    fn new(y: &[u8], w: usize, h: usize) -> Self {
        let step = (w.max(h) / 256).max(1);
        let size = |v: usize| (v / step).max(16).next_power_of_two();
        let mut j = Self { fx: Fft::new(size(w)), fy: Fft::new(size(h)), step, want: Vec::new() };
        j.want = j.spectrum(y, w, h);
        j
    }

    fn spectrum(&self, y: &[u8], w: usize, h: usize) -> Vec<C> {
        let (nx, ny, s) = (self.fx.len(), self.fy.len(), self.step);
        let (cw, ch) = (w / s, h / s);
        let mut p = vec![[0f32; 2]; nx * ny];
        let mut mean = 0.0;
        for r in 0..ch {
            for c in 0..cw {
                let v = (0..s).map(|i| y[(r * s + i) * w + c * s..][..s].iter().map(|v| *v as u32).sum::<u32>()).sum::<u32>() as f32 / (s * s) as f32;
                p[r * nx + c][0] = v;
                mean += v / (cw * ch) as f32;
            }
        }
        let edge = |k: usize, n: usize| (PI * (k as f32 + 0.5) / n as f32).sin();
        for r in 0..ch {
            for c in 0..cw {
                let v = &mut p[r * nx + c][0];
                *v = (*v - mean) * edge(r, ch) * edge(c, cw);
            }
        }
        self.turn(&mut p, false);
        p
    }

    fn turn(&self, p: &mut [C], back: bool) {
        let (nx, ny) = (self.fx.len(), self.fy.len());
        let run = |f: &Fft, x: &mut [C]| if back { f.back(x) } else { f.forward(x) };
        p.chunks_exact_mut(nx).for_each(|r| run(&self.fx, r));
        let mut col = vec![[0f32; 2]; ny];
        for c in 0..nx {
            (0..ny).for_each(|r| col[r] = p[r * nx + c]);
            run(&self.fy, &mut col);
            (0..ny).for_each(|r| p[r * nx + c] = col[r]);
        }
    }

    /// How far the picture moved against the first one, in pixels.
    fn find(&self, y: &[u8], w: usize, h: usize) -> [f32; 2] {
        let (nx, ny) = (self.fx.len(), self.fy.len());
        let mut p = self.spectrum(y, w, h);
        for (a, b) in p.iter_mut().zip(&self.want) {
            let c = mul(*a, [b[0], -b[1]]);
            let m = c[0].hypot(c[1]).sqrt().max(1e-6);
            *a = [c[0] / m, c[1] / m];
        }
        self.turn(&mut p, true);
        let best = (0..p.len()).max_by(|a, b| p[*a][0].total_cmp(&p[*b][0])).unwrap_or(0);
        let (bx, by) = (best % nx, best / nx);
        let at = |x: usize, y: usize| p[(y % ny) * nx + x % nx][0];
        let top = |a: f32, b: f32, c: f32| if a + c - 2.0 * b < -1e-9 { (0.5 * (a - c) / (a + c - 2.0 * b)).clamp(-0.5, 0.5) } else { 0.0 };
        let sx = top(at(bx + nx - 1, by), at(bx, by), at(bx + 1, by));
        let sy = top(at(bx, by + ny - 1), at(bx, by), at(bx, by + 1));
        let around = |k: usize, n: usize| if k > n / 2 { k as f32 - n as f32 } else { k as f32 };
        [(around(bx, nx) + sx) * self.step as f32, (around(by, ny) + sy) * self.step as f32]
    }
}

/// Fills cells that show little with what their surroundings do.
struct Spread {
    steps: Vec<Step>,
}

struct Step {
    w: usize,
    h: usize,
    /// (A + λ)⁻¹
    inverse: Vec<[f32; 3]>,
}

pub fn soften<const N: usize>(v: &[[f32; N]], w: usize, h: usize) -> Vec<[f32; N]> {
    let mut a = vec![[0f32; N]; w * h];
    for r in 0..h {
        for c in 0..w {
            let (l, m, n) = (v[r * w + c.saturating_sub(1)], v[r * w + c], v[r * w + (c + 1).min(w - 1)]);
            a[r * w + c] = std::array::from_fn(|i| 0.25 * l[i] + 0.5 * m[i] + 0.25 * n[i]);
        }
    }
    let mut b = vec![[0f32; N]; w * h];
    for r in 0..h {
        for c in 0..w {
            let (l, m, n) = (a[r.saturating_sub(1) * w + c], a[r * w + c], a[(r + 1).min(h - 1) * w + c]);
            b[r * w + c] = std::array::from_fn(|i| 0.25 * l[i] + 0.5 * m[i] + 0.25 * n[i]);
        }
    }
    b
}

fn gather<const N: usize>(v: &[[f32; N]], w: usize, h: usize) -> (Vec<[f32; N]>, usize, usize) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![[0f32; N]; nw * nh];
    for r in 0..h {
        for c in 0..w {
            let to = &mut out[r / 2 * nw + c / 2];
            (0..N).for_each(|i| to[i] += v[r * w + c][i]);
        }
    }
    (out, nw, nh)
}

/// How much the surroundings count, against a cell with usual texture
const PULL: f32 = 0.04;

impl Spread {
    fn new(a: &[[f32; 3]], gw: usize, gh: usize) -> (Self, f32) {
        let mut traces: Vec<f32> = a.iter().map(|a| a[0] + a[2]).filter(|t| *t > 0.0).collect();
        traces.sort_by(f32::total_cmp);
        let pull = PULL * traces.get(traces.len() * 3 / 4).copied().unwrap_or(1.0).max(1e-3);
        let (mut steps, mut a, mut w, mut h) = (Vec::new(), a.to_vec(), gw, gh);
        loop {
            let last = w <= 2 || h <= 2;
            let s = soften(&a, w, h);
            let inverse = s
                .iter()
                .map(|a| {
                    let (x, y) = (a[0] + pull, a[2] + pull);
                    let det = x * y - a[1] * a[1];
                    [y / det, -a[1] / det, x / det]
                })
                .collect();
            steps.push(Step { w, h, inverse });
            if last {
                break;
            }
            (a, w, h) = gather(&a, w, h);
        }
        (Self { steps }, pull)
    }

    fn solve(&self, b: &[[f32; 2]], pull: f32) -> Vec<[f32; 2]> {
        let mut all = vec![b.to_vec()];
        for s in &self.steps[..self.steps.len() - 1] {
            let next = gather(all.last().unwrap(), s.w, s.h).0;
            all.push(next);
        }
        let mut up: Vec<[f32; 2]> = Vec::new();
        let mut size = (0, 0);
        for (s, b) in self.steps.iter().zip(&all).rev() {
            let b = soften(b, s.w, s.h);
            let d = (0..s.w * s.h)
                .map(|i| {
                    let from =
                        if up.is_empty() { [0.0; 2] } else { between(&up, size.0, size.1, ((i % s.w) as f32 - 0.5) * 0.5, ((i / s.w) as f32 - 0.5) * 0.5) };
                    let (x, y, m) = (b[i][0] + pull * from[0], b[i][1] + pull * from[1], s.inverse[i]);
                    [m[0] * x + m[1] * y, m[1] * x + m[2] * y]
                })
                .collect();
            up = d;
            size = (s.w, s.h);
        }
        up
    }
}

/// Reads between the cells.
#[inline]
pub fn between(v: &[[f32; 2]], w: usize, h: usize, x: f32, y: f32) -> [f32; 2] {
    let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
    let (cx, cy) = (x as usize, y as usize);
    let (fx, fy) = (x - cx as f32, y - cy as f32);
    let (nx, ny) = ((cx + 1).min(w - 1), (cy + 1).min(h - 1));
    let (a, b, c, d) = (v[cy * w + cx], v[cy * w + nx], v[ny * w + cx], v[ny * w + nx]);
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

/// Solves three equations with equal numbers on both sides of the diagonal: xx xy xz yy yz zz
fn inverse3(m: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, e, f] = m;
    let (x, y, z) = (d * f - e * e, c * e - b * f, b * e - c * d);
    let det = a * x + b * y + c * z;
    let det = if det.abs() < 1e-30 { 1e-30 } else { det };
    [x / det, y / det, z / det, (a * f - c * c) / det, (b * c - a * e) / det, (a * d - b * b) / det]
}

/// Where a cell lies, from the middle, with half the width as one.
fn place(i: usize, gw: usize, gh: usize) -> [f32; 2] {
    let s = gw as f32 * 0.5;
    [((i % gw) as f32 + 0.5 - s) / s, ((i / gw) as f32 + 0.5 - gh as f32 * 0.5) / s]
}

fn affine(d: &[[f32; 2]], weight: &[f32], inv: &[f64; 6], gw: usize, gh: usize) -> [f32; 6] {
    let mut s = [0f64; 6];
    for (i, (d, w)) in d.iter().zip(weight).enumerate() {
        let p = place(i, gw, gh);
        for k in 0..2 {
            let v = (d[k] * w) as f64;
            s[k * 3] += v;
            s[k * 3 + 1] += v * p[0] as f64;
            s[k * 3 + 2] += v * p[1] as f64;
        }
    }
    let one = |s: &[f64]| {
        let [a, b, c, d, e, f] = *inv;
        [a * s[0] + b * s[1] + c * s[2], b * s[0] + d * s[1] + e * s[2], c * s[0] + e * s[1] + f * s[2]]
    };
    let (x, y) = (one(&s[..3]), one(&s[3..]));
    [x[0], x[1], x[2], y[0], y[1], y[2]].map(|v| v as f32)
}

fn affine_at(d: &[[f32; 2]], weight: &[f32], inv: &[f64; 6], places: &[([f32; 2], f32)]) -> [f32; 6] {
    let mut s = [0f64; 6];
    for ((d, w), (p, _)) in d.iter().zip(weight).zip(places) {
        for k in 0..2 {
            let v = (d[k] * w) as f64;
            s[k * 3] += v;
            s[k * 3 + 1] += v * p[0] as f64;
            s[k * 3 + 2] += v * p[1] as f64;
        }
    }
    let [a, b, c, d, e, f] = *inv;
    let one = |s: &[f64]| [a * s[0] + b * s[1] + c * s[2], b * s[0] + d * s[1] + e * s[2], c * s[0] + e * s[1] + f * s[2]];
    let (x, y) = (one(&s[..3]), one(&s[3..]));
    [x[0], x[1], x[2], y[0], y[1], y[2]].map(|v| v as f32)
}

/// Shift and turn only. A stretch could swallow the vibration of one half of the picture.
fn rigid_at(d: &[[f32; 2]], weight: &[f32], places: &[([f32; 2], f32)]) -> [f32; 6] {
    let (mut m, mut s) = ([0f64; 6], [0f64; 3]);
    for ((d, w), (p, _)) in d.iter().zip(weight).zip(places) {
        let (x, y, u, v, w) = (p[0] as f64, p[1] as f64, d[0] as f64, d[1] as f64, *w as f64);
        m.iter_mut().zip([1.0, 0.0, -y, 1.0, x, x * x + y * y]).for_each(|(m, v)| *m += w * v);
        s.iter_mut().zip([u, v, x * v - y * u]).for_each(|(s, v)| *s += w * v);
    }
    let ease = m[0] * 1e-6 + 1e-20;
    [0, 3, 5].iter().for_each(|i| m[*i] += ease);
    let [a, b, c, d, e, f] = inverse3(m);
    let (x, y, t) = ((a * s[0] + b * s[1] + c * s[2]) as f32, (b * s[0] + d * s[1] + e * s[2]) as f32, (c * s[0] + e * s[1] + f * s[2]) as f32);
    [x, 0.0, -t, y, t, 0.0]
}

fn normal(weight: &[f32], gw: usize, gh: usize) -> [f64; 6] {
    let mut m = [0f64; 6];
    for (i, w) in weight.iter().enumerate() {
        let (p, w) = (place(i, gw, gh), *w as f64);
        let (x, y) = (p[0] as f64, p[1] as f64);
        for (m, v) in m.iter_mut().zip([1.0, x, y, x * x, x * y, y * y]) {
            *m += w * v;
        }
    }
    let ease = m[0] * 1e-6 + 1e-20;
    m[0] += ease;
    m[3] += ease;
    m[5] += ease;
    inverse3(m)
}

pub fn at_affine(m: &[f32; 6], p: [f32; 2]) -> [f32; 2] {
    [m[0] + m[1] * p[0] + m[2] * p[1], m[3] + m[4] * p[0] + m[5] * p[1]]
}

pub fn measure(clip: &Clip, camera: Camera, job: &Job) -> Result<Motion, String> {
    let (w, h, n) = (clip.w, clip.h, clip.len());
    if w < 64 || h < 64 || n < 16 {
        return Err("The film is too small or too short to measure.".into());
    }
    let (gw, gh) = (w / CELL, h / CELL);
    job.begin(n * 2);
    let k = kernel();
    let jump = Jump::new(&clip.y[n / 2], w, h);
    let jumps: Vec<[f32; 2]> = clip
        .y
        .par_iter()
        .map(|y| {
            job.step();
            if job.stopped() { [0.0; 2] } else { jump.find(y, w, h) }
        })
        .collect();
    let largest = jumps.iter().map(|j| j[0].hypot(j[1])).fold(0.0, f32::max);
    // On a tripod every picture stays where it is.
    let whole: Vec<[i32; 2]> = jumps.iter().map(|j| if largest < 1.5 { [0; 2] } else { j.map(|v| v.round() as i32) }).collect();
    let mut mean = vec![0f32; w * h];
    let mut one = Vec::new();
    let every = (n / 40).max(1);
    let used = (0..n).step_by(every).count() as f32;
    for t in (0..n).step_by(every) {
        lift(&clip.y[t], w, h, whole[t], &mut one);
        mean.iter_mut().zip(&one).for_each(|(m, v)| *m += v / used);
    }
    let light: Vec<f32> = mean.chunks_exact(w).map(|l| l.iter().sum()).collect();
    half(&mean, w, h, &mut one);
    let levels = [Level::new(&k, &mean, w, h, 1.0), Level::new(&k, &one, w / 2, h / 2, 2.0)];
    let coarse = levels[1].sharp(gw, gh);
    let fine = levels[0].sharp(gw, gh);
    let raw: Vec<[f32; 4]> = fine.iter().zip(&coarse).map(|(a, b)| std::array::from_fn(|i| a[i] + b[i])).collect();
    let coarse_a: Vec<[f32; 3]> = coarse.iter().map(|a| [a[0], a[1], a[2]]).collect();
    let (rough, rough_pull) = Spread::new(&coarse_a, gw, gh);
    let weight: Vec<f32> = coarse.iter().map(|a| (a[0] + a[2]).sqrt()).collect();
    let inv = normal(&weight, gw, gh);
    if weight.iter().filter(|w| **w > 0.0).count() < 12 {
        return Err("The picture shows too little to follow. Film a part with edges, labels or bolts, in good light.".into());
    }

    struct Said {
        guess: [f32; 6],
        sum: Vec<[f32; 3]>,
    }
    let said: Vec<Said> = clip
        .y
        .par_iter()
        .enumerate()
        .map_init(
            || (Vec::new(), Vec::new(), Row::new(w)),
            |(big, small, row), (t, y)| {
                job.step();
                if job.stopped() {
                    return Said { guess: [0.0; 6], sum: Vec::new() };
                }
                lift(y, w, h, whole[t], big);
                even_light(big, &light, w);
                half(big, w, h, small);
                let mut half_row = Row::new(w / 2);
                let mut first = vec![[0f32; 3]; gw * gh];
                levels[1].listen(&k, small, &mut half_row, |_, _| [0.0; 2], gw, gh, &mut first);
                let b: Vec<[f32; 2]> = first.iter().map(|s| [s[0], s[1]]).collect();
                let mut guess = affine(&rough.solve(&b, rough_pull), &weight, &inv, gw, gh);
                if largest < 1.5 && guess.iter().all(|g| g.abs() < 0.5) {
                    guess = [0.0; 6];
                }
                if guess != [0.0; 6] {
                    straighten(y, w, h, whole[t], &guess, big);
                    even_light(big, &light, w);
                    half(big, w, h, small);
                }
                let prior = |_: f32, _: f32| [0.0; 2];
                let mut sum = vec![[0f32; 3]; gw * gh];
                levels[1].listen(&k, small, &mut half_row, prior, gw, gh, &mut sum);
                levels[0].listen(&k, big, row, prior, gw, gh, &mut sum);
                Said { guess, sum }
            },
        )
        .collect();
    if job.stopped() {
        return Err("stopped".into());
    }

    // What the movement of a cell does not explain
    let trust: Vec<f32> = (0..gw * gh)
        .into_par_iter()
        .map(|c| {
            let a = raw[c];
            if a[3] <= 0.0 {
                return 0.0;
            }
            let ease = 1e-3 * (a[0] + a[2]) + 1e-9;
            let (x, y) = (a[0] + ease, a[2] + ease);
            let det = x * y - a[1] * a[1];
            let left: f32 = said
                .iter()
                .map(|s| {
                    let b = s.sum[c];
                    (b[2] - (y * b[0] * b[0] - 2.0 * a[1] * b[0] * b[1] + x * b[1] * b[1]) / det).max(0.0)
                })
                .sum::<f32>()
                / (n as f32 * a[3]);
            1.0 / (1.0 + (left / 0.12).powi(3))
        })
        .collect();
    let sharp: Vec<[f32; 3]> = raw.iter().zip(&trust).map(|(a, t)| [a[0] * t, a[1] * t, a[2] * t]).collect();
    let (spread, pull) = Spread::new(&sharp, gw, gh);
    let mut d = vec![[0f32; 2]; gw * gh * n];
    d.par_chunks_exact_mut(gw * gh).zip(&said).zip(&whole).for_each(|((d, s), jump)| {
        let b: Vec<[f32; 2]> = s.sum.iter().zip(&trust).map(|(s, t)| [s[0] * t, s[1] * t]).collect();
        for (i, (to, v)) in d.iter_mut().zip(spread.solve(&b, pull)).enumerate() {
            let g = at_affine(&s.guess, place(i, gw, gh));
            *to = [v[0] + g[0] + jump[0] as f32, v[1] + g[1] + jump[1] as f32];
        }
    });
    let mut m =
        Motion { gw, gh, n, fps: clip.fps, d, sharp, trust, still: vec![0.0; gw * gh], camera: vec![[0.0; 6]; n], camera_removed: false, shake: largest };
    m.steady(camera);
    Ok(m)
}

/// Movement below about thirteen swings each second
pub fn slow_part(path: &[[f32; 6]], fps: f64) -> Vec<[f32; 6]> {
    let cut = 13.0 / fps as f32;
    if cut >= 0.45 {
        return path.to_vec();
    }
    let half = (0.35 * fps as f32) as i32;
    let weight: Vec<f32> = (-half..=half)
        .map(|k| {
            let x = PI * 2.0 * cut * k as f32;
            (if k == 0 { 1.0 } else { x.sin() / x }) * (0.5 + 0.5 * (PI * k as f32 / (half + 1) as f32).cos())
        })
        .collect();
    let sum: f32 = weight.iter().sum();
    let last = path.len() as i32 - 1;
    // Beyond both ends the path goes on as if turned around its last point, so that it keeps its direction there.
    let at = |t: i32, i: usize| {
        let end = t.clamp(0, last);
        if t == end { path[t as usize][i] } else { 2.0 * path[end as usize][i] - path[(2 * end - t).clamp(0, last) as usize][i] }
    };
    (0..=last).map(|t| std::array::from_fn(|i| (-half..=half).zip(&weight).map(|(k, w)| w * at(t + k, i)).sum::<f32>() / sum)).collect()
}

impl Motion {
    /// Looks for a background that moves as one stiff picture, and takes its movement away from everything.
    fn steady(&mut self, camera: Camera) {
        let (gw, gh, n) = (self.gw, self.gh, self.n);
        // Movement counts from the mean place of each cell
        let mean: Vec<[f32; 2]> = (0..gw * gh)
            .into_par_iter()
            .map(|c| {
                let s = (0..n).fold([0f64; 2], |s, t| [s[0] + self.d[t * gw * gh + c][0] as f64, s[1] + self.d[t * gw * gh + c][1] as f64]);
                [(s[0] / n as f64) as f32, (s[1] / n as f64) as f32]
            })
            .collect();
        self.d.par_chunks_exact_mut(gw * gh).for_each(|d| d.iter_mut().zip(&mean).for_each(|(d, m)| *d = [d[0] - m[0], d[1] - m[1]]));
        let mut traces: Vec<f32> = self.sharp.iter().map(|a| a[0] + a[2]).collect();
        traces.sort_by(f32::total_cmp);
        let usual = traces[traces.len() * 3 / 4].max(1e-6);
        let base: Vec<f32> = self
            .sharp
            .iter()
            .map(|a| {
                // Both directions have to show
                let (t, det) = (a[0] + a[2], a[0] * a[2] - a[1] * a[1]);
                let low = det / t.max(1e-9);
                low / (low + 0.2 * usual)
            })
            .collect();
        // Blocks of cells are calmer than single cells, so a small movement stands out.
        const BLOCK: usize = 3;
        let (bw, bh) = (gw.div_ceil(BLOCK), gh.div_ceil(BLOCK));
        let block = |i: usize| i / gw / BLOCK * bw + i % gw / BLOCK;
        let mut places = vec![[0f32; 3]; bw * bh];
        for (i, b) in base.iter().enumerate() {
            let (p, to) = (place(i, gw, gh), &mut places[block(i)]);
            *to = [to[0] + p[0] * b, to[1] + p[1] * b, to[2] + b];
        }
        let places: Vec<([f32; 2], f32)> = places.iter().map(|p| ([p[0] / p[2].max(1e-9), p[1] / p[2].max(1e-9)], p[2])).collect();
        let some: Vec<Vec<[f32; 2]>> = (0..n)
            .into_par_iter()
            .step_by((n / 240).max(1))
            .map(|t| {
                let mut out = vec![[0f32; 2]; bw * bh];
                for (i, (d, b)) in self.d[t * gw * gh..(t + 1) * gw * gh].iter().zip(&base).enumerate() {
                    let j = block(i);
                    let g = b / places[j].1.max(1e-9);
                    out[j] = [out[j][0] + d[0] * g, out[j][1] + d[1] * g];
                }
                out
            })
            .collect();
        let points = |weight: &[f32]| {
            let mut m = [0f64; 6];
            for ((p, _), w) in places.iter().zip(weight) {
                let (x, y, w) = (p[0] as f64, p[1] as f64, *w as f64);
                m.iter_mut().zip([1.0, x, y, x * x, x * y, y * y]).for_each(|(m, v)| *m += w * v);
            }
            let ease = m[0] * 1e-6 + 1e-20;
            [0, 3, 5].iter().for_each(|i| m[*i] += ease);
            inverse3(m)
        };
        let mass: Vec<f32> = places.iter().map(|p| p.1).collect();
        let all: f32 = mass.iter().sum();
        let hand = self.shake > 1.0;
        // First guess: the camera does not move, and what moves least is the background.
        let mut block_weight = vec![0f32; bw * bh];
        let mut off = vec![0f32; bw * bh];
        for round in 0..25 {
            let inv = points(&block_weight);
            off = some
                .par_iter()
                .map(|d| {
                    let m = match round {
                        0 => [0.0; 6],
                        // A hand also bends the picture, because the sensor is read line by line.
                        17.. if hand => affine_at(d, &block_weight, &inv, &places),
                        _ => rigid_at(d, &block_weight, &places),
                    };
                    d.iter()
                        .zip(&places)
                        .map(|(d, (p, _))| {
                            let g = at_affine(&m, *p);
                            (d[0] - g[0]).powi(2) + (d[1] - g[1]).powi(2)
                        })
                        .collect::<Vec<f32>>()
                })
                .reduce(
                    || vec![0f32; bw * bh],
                    |mut a, b| {
                        a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                        a
                    },
                );
            off.iter_mut().for_each(|o| *o = (*o / some.len() as f32).sqrt());
            let mut order: Vec<(f32, f32)> = off.iter().copied().zip(mass.iter().copied()).filter(|m| m.1 > 0.0).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut seen = 0.0;
            // The calmest eighth sets what still means
            let calm = order
                .iter()
                .find(|(_, b)| {
                    seen += b;
                    seen > all / 8.0
                })
                .map_or(0.01, |o| o.0)
                .max(0.003);
            for i in 0..mass.len() {
                // What goes beyond the noise of a calm block is real movement.
                let more = (off[i] * off[i] - calm * calm).max(0.0).sqrt();
                block_weight[i] = mass[i] / (1.0 + (more / (0.6 * calm)).powi(4));
            }
        }
        let weight: Vec<f32> = base.iter().enumerate().map(|(i, b)| b * block_weight[block(i)] / mass[block(i)].max(1e-9)).collect();
        let off: Vec<f32> = (0..gw * gh).map(|i| off[block(i)]).collect();
        let inv = normal(&weight, gw, gh);
        let calm = {
            let (a, b) = weight.iter().zip(&off).fold((0.0, 0.0), |s, (w, o)| (s.0 + w * o, s.1 + w));
            (a / b.max(1e-9)).max(0.003)
        };
        self.still = off.iter().map(|o| 1.0 / (1.0 + (o / (1.8 * calm)).powi(4))).collect();
        let part = weight.iter().sum::<f32>() / base.iter().sum::<f32>().max(1e-6);
        let cells: Vec<([f32; 2], f32)> = (0..gw * gh).map(|i| (place(i, gw, gh), 1.0)).collect();
        self.camera = self.d.par_chunks_exact(gw * gh).map(|d| if hand { affine(d, &weight, &inv, gw, gh) } else { rigid_at(d, &weight, &cells) }).collect();
        let moved = (self.camera.iter().map(|c| c[0].powi(2) + c[3].powi(2)).sum::<f32>() / n as f32).sqrt();
        // A hand moves slowly, a machine fast. What looks like a fast movement of the camera is mostly the machine itself and noise,
        // so only the slow part is taken out.
        self.camera = slow_part(&self.camera, self.fps);
        let sway = (self.camera.iter().map(|c| c[0].powi(2) + c[3].powi(2)).sum::<f32>() / n as f32).sqrt();
        self.camera_removed = match camera {
            Camera::Fixed => false,
            Camera::Moving => true,
            // On a tripod nothing is taken out. Without a still background only a large movement is surely the camera.
            Camera::Auto => part > 0.12 && sway > 0.06 || moved > 1.0,
        };
        if self.camera_removed {
            let camera = &self.camera;
            self.d.par_chunks_exact_mut(gw * gh).zip(camera).for_each(|(d, m)| {
                for (i, d) in d.iter_mut().enumerate() {
                    let g = at_affine(m, place(i, gw, gh));
                    *d = [d[0] - g[0], d[1] - g[1]];
                }
            });
        }
    }

    /// Movement of a round spot, cells with clear texture count more. Place and radius in pixels.
    pub fn spot(&self, x: f32, y: f32, radius: f32) -> Vec<[f32; 2]> {
        let cells = self.cells(x, y, radius);
        let g = cells.iter().fold([1e-9f32; 2], |s, (c, w)| [s[0] + self.sharp[*c][0] * w, s[1] + self.sharp[*c][2] * w]);
        self.d
            .chunks_exact(self.gw * self.gh)
            .map(|d| {
                let s = cells.iter().fold([0f32; 2], |s, (c, w)| [s[0] + d[*c][0] * self.sharp[*c][0] * w, s[1] + d[*c][1] * self.sharp[*c][2] * w]);
                [s[0] / g[0], s[1] / g[1]]
            })
            .collect()
    }

    fn cells(&self, x: f32, y: f32, radius: f32) -> Vec<(usize, f32)> {
        let c = CELL as f32;
        let (cx, cy, r) = (x / c - 0.5, y / c - 0.5, (radius / c).max(0.8));
        let mut out = Vec::new();
        for gy in (cy - r).floor().max(0.0) as usize..=((cy + r).ceil().max(0.0) as usize).min(self.gh - 1) {
            for gx in (cx - r).floor().max(0.0) as usize..=((cx + r).ceil().max(0.0) as usize).min(self.gw - 1) {
                let q = ((gx as f32 - cx).powi(2) + (gy as f32 - cy).powi(2)) / (r * r);
                if q < 1.0 {
                    out.push((gy * self.gw + gx, 1.0 - q));
                }
            }
        }
        if out.is_empty() {
            let gx = (cx.round().max(0.0) as usize).min(self.gw - 1);
            let gy = (cy.round().max(0.0) as usize).min(self.gh - 1);
            out.push((gy * self.gw + gx, 1.0));
        }
        out
    }

    /// How well a spot can be measured, 0 to 1
    pub fn quality(&self, x: f32, y: f32, radius: f32) -> f32 {
        let cells = self.cells(x, y, radius);
        let (mut t, mut s, mut all) = (0.0, [0f32; 3], 0.0);
        for (c, w) in cells {
            t += self.trust[c] * w;
            (0..3).for_each(|i| s[i] += self.sharp[c][i] * w);
            all += w;
        }
        let low = (s[0] * s[2] - s[1] * s[1]) / (s[0] + s[2]).max(1e-9) / all;
        (t / all) * low / (low + 30.0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A picture made of many soft spots, so that it can be moved by any distance exactly.
    pub fn film(
        w: usize,
        h: usize,
        n: usize,
        fps: f64,
        noise: f32,
        light: impl Fn(usize, usize) -> f32,
        d: impl Fn(usize, f32, f32) -> [f32; 2] + Sync,
    ) -> Clip {
        let mut s = 7u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32
        };
        let spots: Vec<[f32; 4]> = (0..w * h / 60).map(|_| [next() * w as f32, next() * h as f32, 1.6 + 1.6 * next(), 70.0 * (next() - 0.5)]).collect();
        let mut clip = Clip { w, h, fps, times: (0..n).map(|k| k as f64 / fps).collect(), file_size: [w, h], ..Default::default() };
        for t in 0..n {
            let mut p = vec![120f32; w * h];
            for [x, y, r, a] in &spots {
                let m = d(t, *x, *y);
                let (x, y) = (x + m[0], y + m[1]);
                let reach = r * 4.0;
                for py in (y - reach).max(0.0) as usize..((y + reach).max(0.0) as usize).min(h) {
                    for px in (x - reach).max(0.0) as usize..((x + reach).max(0.0) as usize).min(w) {
                        let q = ((px as f32 - x).powi(2) + (py as f32 - y).powi(2)) / (2.0 * r * r);
                        p[py * w + px] += a * (-q).exp();
                    }
                }
            }
            let y = p
                .iter()
                .enumerate()
                .map(|(i, v)| (v * light(t, i / w) + noise * (next() + next() + next() + next() - 2.0) * 1.73 + next()).clamp(0.0, 255.0) as u8)
                .collect();
            clip.y.push(y);
            clip.uv.push(vec![128; w * h / 2].into());
        }
        clip
    }

    fn error(got: &[[f32; 2]], want: impl Fn(usize) -> [f32; 2]) -> f32 {
        let n = got.len() as f32;
        let mean = (0..got.len()).fold([0f32; 2], |s, t| [s[0] + want(t)[0] / n, s[1] + want(t)[1] / n]);
        (got.iter().enumerate().map(|(t, g)| (g[0] - want(t)[0] + mean[0]).powi(2) + (g[1] - want(t)[1] + mean[1]).powi(2)).sum::<f32>() / n).sqrt()
    }

    #[test]
    fn a_hundredth_of_a_pixel() {
        let want = |t: usize| [0.05 * (t as f32 * 0.9).sin(), 0.03 * (t as f32 * 1.7).cos()];
        let c = film(320, 240, 48, 60.0, 1.5, |_, _| 1.0, |t, x, _| if x < 160.0 { want(t) } else { [0.0; 2] });
        let m = measure(&c, Camera::Auto, &Job::default()).unwrap();
        let (a, b) = (error(&m.spot(80.0, 120.0, 40.0), want), error(&m.spot(250.0, 120.0, 40.0), |_| [0.0; 2]));
        println!("moving {a:.5} still {b:.5} removed {} background {:.2}", m.camera_removed, m.still.iter().sum::<f32>() / m.still.len() as f32);
        assert!(a < 0.013 && b < 0.013, "{a} {b}");
    }

    #[test]
    fn a_shaking_hand_and_a_lamp() {
        let hand = |t: usize| [6.0 * (t as f32 * 0.11).sin() + 1.5 * (t as f32 * 0.9).sin(), 4.0 * (t as f32 * 0.07).cos()];
        let own = |t: usize| [0.10 * (t as f32 * 1.3).sin(), 0.06 * (t as f32 * 2.1).cos()];
        let lamp = |t: usize, r: usize| 1.0 + 0.12 * (t as f32 * 2.0 + r as f32 * 0.05).sin();
        let c = film(320, 240, 64, 60.0, 1.5, lamp, |t, x, y| {
            let (h, turn) = (hand(t), 0.004 * (t as f32 * 0.13).sin());
            let o = if (100.0..220.0).contains(&x) && (70.0..170.0).contains(&y) { own(t) } else { [0.0; 2] };
            [h[0] + o[0] - turn * (y - 120.0), h[1] + o[1] + turn * (x - 160.0)]
        });
        let m = measure(&c, Camera::Auto, &Job::default()).unwrap();
        assert!(m.camera_removed);
        let e = error(&m.spot(160.0, 120.0, 32.0), own);
        let camera = error(&m.spot(40.0, 200.0, 32.0), |_| [0.0; 2]);
        println!("with a shaking hand {e:.5}, still part {camera:.5}, shake {}", m.shake);
        assert!(e < 0.025, "{e}");
    }

    #[test]
    fn hand_and_lamp_apart() {
        let own = |t: usize| [0.10 * (t as f32 * 1.3).sin(), 0.06 * (t as f32 * 2.1).cos()];
        for (hand, light, noise) in [(1.0, 0.0, 1.5), (0.0, 0.12, 1.5), (0.0, 0.0, 1.5), (1.0, 0.0, 0.0), (0.0, 0.12, 0.0)] {
            let lamp = |t: usize, r: usize| 1.0 + light * (t as f32 * 2.0 + r as f32 * 0.05).sin();
            let c = film(320, 240, 64, 60.0, noise, lamp, |t, x, y| {
                let o = if (100.0..220.0).contains(&x) && (70.0..170.0).contains(&y) { own(t) } else { [0.0; 2] };
                [hand * (6.0 * (t as f32 * 0.11).sin() + 1.5 * (t as f32 * 0.9).sin()) + o[0], hand * 4.0 * (t as f32 * 0.07).cos() + o[1]]
            });
            let m = measure(&c, Camera::Auto, &Job::default()).unwrap();
            println!(
                "apart: hand {hand} light {light} noise {noise}: {:.4} still {:.4}",
                error(&m.spot(160.0, 120.0, 32.0), own),
                error(&m.spot(40.0, 200.0, 32.0), |_| [0.0; 2])
            );
        }
    }

    #[test]
    fn gain_is_one() {
        for (noise, size) in [(0.0, 0.05), (1.5, 0.05), (1.5, 0.5)] {
            let want = |t: usize| [size * (t as f32 * 0.9).sin(), size * 0.6 * (t as f32 * 1.7).cos()];
            let c = film(320, 240, 48, 60.0, noise, |_, _| 1.0, |t, x, _| if x < 160.0 { want(t) } else { [0.0; 2] });
            let m = measure(&c, Camera::Fixed, &Job::default()).unwrap();
            for (x, r) in [(80.0, 40.0), (80.0, 6.0), (240.0, 40.0), (240.0, 6.0)] {
                let g = m.spot(x, 120.0, r);
                let part = |i: usize| {
                    let (a, b) = g.iter().enumerate().fold((0.0, 0.0), |s, (t, g)| (s.0 + g[i] * want(t)[i], s.1 + want(t)[i] * want(t)[i]));
                    a / b
                };
                println!(
                    "noise {noise} size {size} at {x} radius {r}: gain {:.3} {:.3} error {:.4} quality {:.2}",
                    part(0),
                    part(1),
                    error(&g, |t| if x < 160.0 { want(t) } else { [0.0; 2] }),
                    m.quality(x, 120.0, r)
                );
                if x < 160.0 && r > 10.0 {
                    assert!((part(0) - 1.0).abs() < 0.03 && (part(1) - 1.0).abs() < 0.03);
                }
            }
            println!("trust {:.2}", m.trust.iter().sum::<f32>() / m.trust.len() as f32);
        }
    }

    #[test]
    fn angle_is_close() {
        for k in 0..1000 {
            let a = (k as f32 / 1000.0 - 0.5) * 6.2;
            assert!((angle(a.cos(), a.sin()) - a).abs() < 0.0005);
        }
    }
}
