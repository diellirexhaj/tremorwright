//! From movement over time to frequencies.

use crate::fft::{C, Fft, hann};
use std::f64::consts::TAU;

/// Peak size of the movement for each frequency, in the unit of the signal.
#[derive(Clone, Default, Debug)]
pub struct Spectrum {
    pub df: f32,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub f: f32,
    pub size: f32,
    /// How far it stands above the noise around it
    pub above: f32,
}

pub fn spectrum(signal: &[[f32; 2]], fps: f64) -> Spectrum {
    let n = signal.len();
    if n < 4 {
        return Spectrum::default();
    }
    let size = (n * 3).next_power_of_two();
    let window = hann(n);
    let total: f32 = window.iter().sum();
    let mean = signal.iter().fold([0f32; 2], |m, s| [m[0] + s[0] / n as f32, m[1] + s[1] / n as f32]);
    let mut p: Vec<C> = signal.iter().zip(&window).map(|(s, w)| [(s[0] - mean[0]) * w, (s[1] - mean[1]) * w]).collect();
    p.resize(size, [0.0; 2]);
    Fft::new(size).forward(&mut p);
    let (mut x, mut y) = (Vec::with_capacity(size / 2), Vec::with_capacity(size / 2));
    for k in 0..size / 2 {
        // Two real signals went through as one complex signal.
        let (a, b) = (p[k], p[(size - k) % size]);
        x.push((a[0] + b[0]).hypot(a[1] - b[1]) / total);
        y.push((a[1] + b[1]).hypot(b[0] - a[0]) / total);
    }
    Spectrum { df: fps as f32 / size as f32, x, y }
}

impl Spectrum {
    /// Both directions together
    pub fn both(&self) -> Vec<f32> {
        self.x.iter().zip(&self.y).map(|(x, y)| x.hypot(*y)).collect()
    }

    /// Noise around a frequency: the middle value of what lies near.
    pub fn floor(v: &[f32], df: f32, f: f32) -> f32 {
        let span = (v.len() / 12).max(24);
        let k = (f / df) as usize;
        let from = k.saturating_sub(span).max((0.5 / df) as usize).min(v.len().saturating_sub(4));
        let mut near = v[from..(k + span).min(v.len()).max(from + 2)].to_vec();
        let mid = near.len() / 2;
        near.select_nth_unstable_by(mid, f32::total_cmp).1.max(1e-9)
    }

    pub fn peaks(&self, above: f32, from: f32) -> Vec<Peak> {
        peaks(&self.both(), self.df, above, from)
    }
}

pub fn peaks(v: &[f32], df: f32, above: f32, from: f32) -> Vec<Peak> {
    // The bump of one tone is about twelve steps wide here.
    const NEAR: usize = 9;
    let mut out = Vec::new();
    for k in ((from / df) as usize).max(2)..v.len().saturating_sub(2) {
        let near = &v[k.saturating_sub(NEAR)..(k + NEAR).min(v.len())];
        if v[k] <= 0.0 || near.iter().any(|n| *n > v[k]) {
            continue;
        }
        let floor = Spectrum::floor(v, df, k as f32 * df);
        if v[k] > above * floor {
            let (a, b, c) = (v[k - 1], v[k], v[k + 1]);
            let s = if a + c - 2.0 * b < 0.0 { 0.5 * (a - c) / (a + c - 2.0 * b) } else { 0.0 };
            out.push(Peak { f: (k as f32 + s) * df, size: b - 0.25 * (a - c) * s, above: b / floor });
        }
    }
    out.sort_by(|a, b| b.size.total_cmp(&a.size));
    out
}

/// Size and angle of one tone, for both directions. The angle belongs to time zero.
pub fn tone(signal: &[[f32; 2]], fps: f64, f: f64) -> [C; 2] {
    let n = signal.len();
    let mean = signal.iter().fold([0f64; 2], |m, s| [m[0] + s[0] as f64 / n as f64, m[1] + s[1] as f64 / n as f64]);
    let (mut s, mut total) = ([[0f64; 2]; 2], 0.0);
    for (t, v) in signal.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * (t as f64 + 0.5) / n as f64).cos();
        let (sin, cos) = (TAU * f * t as f64 / fps).sin_cos();
        for i in 0..2 {
            let v = (v[i] as f64 - mean[i]) * w;
            s[i][0] += v * cos;
            s[i][1] -= v * sin;
        }
        total += w;
    }
    s.map(|c| [(2.0 * c[0] / total) as f32, (2.0 * c[1] / total) as f32])
}

/// Spectra of short pieces, one after the other: how the frequencies change over time.
#[derive(Clone, Default)]
pub struct Waterfall {
    pub df: f32,
    pub dt: f32,
    pub bins: usize,
    pub rows: Vec<Vec<f32>>,
}

pub fn waterfall(signal: &[[f32; 2]], fps: f64, rows: usize) -> Waterfall {
    let n = signal.len();
    let piece = (n / 4).clamp(16, 512).min(n);
    let step = ((n - piece) as f32 / (rows.max(2) - 1) as f32).max(1.0);
    let count = ((n - piece) as f32 / step) as usize + 1;
    let all: Vec<Spectrum> = (0..count).map(|k| (k as f32 * step) as usize).map(|a| spectrum(&signal[a..a + piece], fps)).collect();
    Waterfall { df: all[0].df, dt: step / fps as f32, bins: all[0].x.len(), rows: all.iter().map(Spectrum::both).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_and_place_of_a_tone() {
        let s: Vec<[f32; 2]> = (0..480)
            .map(|t| t as f32 / 120.0)
            .map(|t| [0.3 * (std::f32::consts::TAU * 24.7 * t).cos() + 5.0, 0.1 * (std::f32::consts::TAU * 24.7 * t).sin()])
            .collect();
        let p = spectrum(&s, 120.0);
        let top = peaks(&p.x, p.df, 5.0, 1.0)[0];
        assert!((top.f - 24.7).abs() < 0.03 && (top.size - 0.3).abs() < 0.005, "{top:?}");
        let t = tone(&s, 120.0, 24.7);
        assert!((t[0][0] - 0.3).abs() < 0.002 && (t[1][1] + 0.1).abs() < 0.002, "{t:?}");
        let y = peaks(&p.y, p.df, 5.0, 1.0)[0];
        assert!((y.size - 0.1).abs() < 0.003, "{y:?}");
    }
}
