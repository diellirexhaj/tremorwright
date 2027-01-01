//! Fourier transform for lengths that are powers of two.

use std::f32::consts::TAU;

pub type C = [f32; 2];

pub fn mul(a: C, b: C) -> C {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

pub struct Fft {
    n: usize,
    turn: Vec<C>,
    order: Vec<u32>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2);
        let bits = n.trailing_zeros();
        let turn = (0..n / 2).map(|k| (-(k as f64) * std::f64::consts::TAU / n as f64).sin_cos()).map(|(s, c)| [c as f32, s as f32]).collect();
        Self { n, turn, order: (0..n as u32).map(|k| k.reverse_bits() >> (32 - bits)).collect() }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn forward(&self, x: &mut [C]) {
        assert_eq!(x.len(), self.n);
        for i in 0..self.n {
            let j = self.order[i] as usize;
            if i < j {
                x.swap(i, j);
            }
        }
        let mut half = 1;
        while half < self.n {
            let step = self.n / (2 * half);
            for block in x.chunks_exact_mut(2 * half) {
                let (a, b) = block.split_at_mut(half);
                for (k, (a, b)) in a.iter_mut().zip(b).enumerate() {
                    let t = mul(*b, self.turn[k * step]);
                    *b = [a[0] - t[0], a[1] - t[1]];
                    *a = [a[0] + t[0], a[1] + t[1]];
                }
            }
            half *= 2;
        }
    }

    /// Back again, already divided by the length.
    pub fn back(&self, x: &mut [C]) {
        x.iter_mut().for_each(|c| c[1] = -c[1]);
        self.forward(x);
        let s = 1.0 / self.n as f32;
        x.iter_mut().for_each(|c| *c = [c[0] * s, -c[1] * s]);
    }
}

pub fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|k| 0.5 - 0.5 * (TAU * (k as f32 + 0.5) / n as f32).cos()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let f = Fft::new(64);
        let x: Vec<C> = (0..64).map(|k| [(k as f32 * 0.7).sin(), (k as f32 * 0.31).cos()]).collect();
        let mut y = x.clone();
        f.forward(&mut y);
        f.back(&mut y);
        assert!(x.iter().zip(&y).all(|(a, b)| (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5));
    }

    #[test]
    fn one_tone_in_one_place() {
        let f = Fft::new(128);
        let mut y: Vec<C> = (0..128).map(|k| [(TAU * 9.0 * k as f32 / 128.0).cos(), 0.0]).collect();
        f.forward(&mut y);
        assert!((y[9][0] - 64.0).abs() < 1e-2 && y[10][0].hypot(y[10][1]) < 1e-2);
    }
}
