//! Makes small movement large. The measured movement of each part is filtered, multiplied, and the original picture is bent by it.
//! Because the picture itself is bent and not its noise multiplied, even 200 times stays clean.

use crate::clip::{Clip, rgb};
use crate::fft::{C, Fft};
use crate::motion::{CELL, Motion, at_affine, between, cubic, soften};
use rayon::prelude::*;

/// The part of the movement that lies in the chosen bands.
#[derive(Clone, Default)]
pub struct Field {
    pub gw: usize,
    pub gh: usize,
    pub n: usize,
    pub d: Vec<[f32; 2]>,
    /// Typical size of the strongest movement in pixels
    pub strong: f32,
}

/// One band, from and to in Hz
pub type Band = [f32; 2];

fn within(f: f32, bands: &[Band], df: f32) -> f32 {
    bands
        .iter()
        .map(|[lo, hi]| {
            let soft = (0.12 * (hi - lo)).max(1.5 * df);
            ((f - lo) / soft + 0.5).clamp(0.0, 1.0) * ((hi - f) / soft + 0.5).clamp(0.0, 1.0)
        })
        .fold(0.0, f32::max)
}

pub fn filter(m: &Motion, bands: &[Band]) -> Field {
    let (cells, n) = (m.gw * m.gh, m.n);
    let size = (n + n / 4).next_power_of_two();
    let fft = Fft::new(size);
    let df = m.fps as f32 / size as f32;
    let mask: Vec<f32> = (0..size).map(|k| within(k.min(size - k) as f32 * df, bands, df)).collect();
    let part = mask.iter().map(|m| m * m).sum::<f32>();
    let low = (1.0 / df).ceil() as usize;
    // Neighbours together first: a machine moves in one piece, noise does not
    let calm: Vec<Vec<[f32; 2]>> = (0..n).into_par_iter().map(|t| soften(&soften(&m.d[t * cells..(t + 1) * cells], m.gw, m.gh), m.gw, m.gh)).collect();
    let done: Vec<(Vec<[f32; 2]>, f32)> = (0..cells)
        .into_par_iter()
        .map_init(
            || vec![[0f32; 2]; size],
            |x: &mut Vec<C>, c| {
                (0..n).for_each(|t| x[t] = calm[t][c]);
                // From the end back to the start without a jump
                let (a, b) = (x[n - 1], x[0]);
                for t in n..size {
                    let s = (t - n + 1) as f32 / (size - n + 1) as f32;
                    let s = s * s * (3.0 - 2.0 * s);
                    x[t] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s);
                }
                fft.forward(x);
                let mut power: Vec<f32> = x[low.min(size / 4)..=size / 2].iter().map(|c| c[0] * c[0] + c[1] * c[1]).collect();
                let mid = power.len() / 2;
                // The middle of a noise spectrum is ln 2 of its mean
                let floor = *power.select_nth_unstable_by(mid, f32::total_cmp).1 / std::f32::consts::LN_2;
                let mut kept = 0.0;
                for (x, m) in x.iter_mut().zip(&mask) {
                    *x = [x[0] * m, x[1] * m];
                    kept += x[0] * x[0] + x[1] * x[1];
                }
                fft.back(x);
                // Full size as soon as a third of it is more than noise, so that the number on the screen is true for the machine
                (x[..n].to_vec(), (3.0 * (1.0 - 1.5 * floor * part / kept.max(1e-20))).clamp(0.0, 1.0))
            },
        )
        .collect();
    let gain: Vec<[f32; 1]> = done.iter().map(|d| [d.1]).collect();
    let gain = soften(&gain, m.gw, m.gh);
    // A shaft that spins seems to move far. No part may be stretched much more than the machine as a whole.
    let size: Vec<f32> = done.iter().zip(&gain).map(|(d, g)| g[0] * (d.0.iter().map(|v| v[0] * v[0] + v[1] * v[1]).sum::<f32>() / n as f32).sqrt()).collect();
    let mut order = size.clone();
    order.sort_by(f32::total_cmp);
    let most = 1.15 * order[cells * 93 / 100];
    let gain: Vec<f32> = gain.iter().zip(&size).map(|(g, s)| g[0] * (most / s.max(1e-9)).min(1.0)).collect();
    let mut d = vec![[0f32; 2]; cells * n];
    d.par_chunks_exact_mut(cells).enumerate().for_each(|(t, d)| {
        for (c, d) in d.iter_mut().enumerate() {
            let g = gain[c];
            *d = [done[c].0[t][0] * g, done[c].0[t][1] * g];
        }
        let smooth = (0..3).fold(d.to_vec(), |v, _| soften(&v, m.gw, m.gh));
        d.copy_from_slice(&smooth);
    });
    let mut sizes: Vec<f32> = (0..cells)
        .into_par_iter()
        .map(|c| ((0..n).map(|t| d[t * cells + c][0].powi(2) + d[t * cells + c][1].powi(2)).sum::<f32>() / n as f32).sqrt())
        .collect();
    sizes.sort_by(f32::total_cmp);
    let strong = sizes[(cells * 49 / 50).min(cells - 1)];
    Field { gw: m.gw, gh: m.gh, n, d, strong }
}

impl Field {
    /// How many times to enlarge, so that the strongest parts move by about this many pixels.
    pub fn times_for(&self, pixels: f32) -> f32 {
        (pixels / self.strong.max(1e-4)).clamp(2.0, 1000.0)
    }

    /// The movement at a time between two pictures. It holds no beat faster than half the picture rate, so the pictures around it
    /// tell exactly what happens in between.
    fn moment(&self, t: f64) -> Vec<[f32; 2]> {
        const REACH: i64 = 8;
        let c = self.gw * self.gh;
        let (k, f) = (t.floor() as i64, t.fract() as f32);
        if f < 1e-3 {
            return self.d[k as usize * c..(k as usize + 1) * c].to_vec();
        }
        let sinc = |x: f32| if x.abs() < 1e-4 { 1.0 } else { (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x) };
        let mut out = vec![[0f32; 2]; c];
        for j in 1 - REACH..=REACH {
            let x = j as f32 - f;
            let w = sinc(x) * sinc(x / REACH as f32);
            let from = (k + j).clamp(0, self.n as i64 - 1) as usize;
            out.iter_mut().zip(&self.d[from * c..(from + 1) * c]).for_each(|(o, d)| *o = [o[0] + w * d[0], o[1] + w * d[1]]);
        }
        out
    }
}

/// Draws the picture at `t` (a whole number is a picture of the film, between two of them only the movement goes on) with the movement `times` as large. With `still`, the shake of the camera is taken out as well.
pub fn draw(clip: &Clip, m: &Motion, field: &Field, t: f64, times: f32, still: bool, out: &mut Vec<u8>) {
    let (w, h) = (clip.w, clip.h);
    let d = &field.moment(t)[..];
    let t = t as usize;
    let (y, uv) = (&clip.y[t], &clip.uv[t]);
    let camera = if still && m.camera_removed { m.camera[t] } else { [0.0; 6] };
    let (gw, gh, half) = (field.gw, field.gh, field.gw as f32 * CELL as f32 * 0.5);
    let middle = gh as f32 * CELL as f32 * 0.5;
    // Where the picture is read for the point (x, y) of the result
    let source = |x: f32, y: f32| -> [f32; 2] {
        let at = |q: [f32; 2]| between(d, gw, gh, q[0] / CELL as f32 - 0.5, q[1] / CELL as f32 - 0.5);
        let mut q = [x, y];
        for _ in 0..4 {
            let s = at(q);
            // Half steps, so that strong bends settle
            q = [0.4 * q[0] + 0.6 * (x - times * s[0]), 0.4 * q[1] + 0.6 * (y - times * s[1])];
        }
        let s = at(q);
        let c = at_affine(&camera, [(q[0] - half) / half, (q[1] - middle) / half]);
        [q[0] + s[0] + c[0], q[1] + s[1] + c[1]]
    };
    out.resize(w * h * 4, 255);
    const STEP: usize = 8;
    let across = w.div_ceil(STEP) + 1;
    let nodes: Vec<Vec<[f32; 2]>> =
        (0..=h.div_ceil(4)).into_par_iter().map(|r| (0..across).map(|c| source((c * STEP) as f32, (r * 4) as f32)).collect()).collect();
    out.par_chunks_exact_mut(w * 4).enumerate().for_each(|(r, row)| {
        let (a, b, fy) = (&nodes[r / 4], &nodes[r / 4 + 1], (r % 4) as f32 / 4.0);
        for x in 0..w {
            let (c, fx) = (x / STEP, (x % STEP) as f32 / STEP as f32);
            let p: [f32; 2] = std::array::from_fn(|i| (a[c][i] * (1.0 - fx) + a[c + 1][i] * fx) * (1.0 - fy) + (b[c][i] * (1.0 - fx) + b[c + 1][i] * fx) * fy);
            let (px, py) = (p[0].clamp(0.0, (w - 1) as f32), p[1].clamp(0.0, (h - 1) as f32));
            let (ix, iy) = (px as usize, py as usize);
            let (kx, ky) = (cubic(px - ix as f32), cubic(py - iy as f32));
            let mut v = 0.0;
            if ix >= 1 && iy >= 1 && ix + 2 < w && iy + 2 < h {
                for (j, ky) in ky.iter().enumerate() {
                    let l = &y[(iy + j - 1) * w + ix - 1..][..4];
                    v += ky * (kx[0] * l[0] as f32 + kx[1] * l[1] as f32 + kx[2] * l[2] as f32 + kx[3] * l[3] as f32);
                }
            } else {
                v = y[iy * w + ix] as f32;
            }
            let (cw, ch) = (w / 2, h / 2);
            let (ux, uy) = ((px * 0.5 - 0.25).clamp(0.0, (cw - 1) as f32), (py * 0.5 - 0.25).clamp(0.0, (ch - 1) as f32));
            let (jx, jy) = (ux as usize, uy as usize);
            let (gx, gy) = (ux - jx as f32, uy - jy as f32);
            let (nx, ny) = ((jx + 1).min(cw - 1), (jy + 1).min(ch - 1));
            let c: [f32; 2] = std::array::from_fn(|i| {
                let g = |x: usize, y: usize| uv[(y * cw + x) * 2 + i] as f32;
                (g(jx, jy) * (1.0 - gx) + g(nx, jy) * gx) * (1.0 - gy) + (g(jx, ny) * (1.0 - gx) + g(nx, ny) * gx) * gy
            });
            row[x * 4..x * 4 + 3].copy_from_slice(&rgb(v.clamp(0.0, 255.0), c[0], c[1]));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "400 times larger" has to be true: the machine keeps its movement, the wall behind it stays still.
    #[test]
    fn as_large_as_it_says() {
        let (gw, gh, n) = (120, 68, 480);
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
        };
        let machine = |c: usize| (20..70).contains(&(c % gw)) && (15..50).contains(&(c / gw));
        let mut d = vec![[0f32; 2]; gw * gh * n];
        for (i, d) in d.iter_mut().enumerate() {
            let (t, c) = (i / (gw * gh), i % (gw * gh));
            let v = if machine(c) { 0.04 * (t as f32 / 60.0 * 24.9 * std::f32::consts::TAU).sin() } else { 0.0 };
            *d = [0.3 * v + 0.10 * noise(), v + 0.10 * noise()];
        }
        let m = Motion {
            gw,
            gh,
            n,
            fps: 60.0,
            d,
            sharp: vec![],
            trust: vec![1.0; gw * gh],
            still: vec![0.0; gw * gh],
            camera: vec![[0.0; 6]; n],
            camera_removed: false,
            shake: 0.0,
        };
        for bands in [vec![[1.8, 31.0]], vec![[23.6, 26.2]]] {
            let f = filter(&m, &bands);
            let size = |c: usize| ((60..420).map(|t| f.d[t * gw * gh + c][1].powi(2)).sum::<f32>() / 360.0).sqrt() * std::f32::consts::SQRT_2 / 0.04;
            let (on, wall) = (size(32 * gw + 45), size(32 * gw + 100));
            println!("{bands:?} machine {on:.2} wall {wall:.2}");
            assert!((0.85..1.2).contains(&on) && wall < 0.25, "{bands:?} {on} {wall}");
        }
    }
}
