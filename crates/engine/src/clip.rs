//! A film in memory: brightness of every pixel, colour at half the size, and the time of every picture.

#[derive(Clone, Default)]
pub struct Clip {
    pub name: String,
    pub w: usize,
    pub h: usize,
    pub fps: f64,
    /// Seconds from the first picture
    pub times: Vec<f64>,
    pub y: Vec<Box<[u8]>>,
    /// U and V in turn, half as wide and high
    pub uv: Vec<Box<[u8]>>,
    /// How far the phone turned the picture, in degrees. The sensor is read along its own short side.
    pub turned: u32,
    /// The size in the file, before it was made smaller
    pub file_size: [usize; 2],
    /// Pictures in the file that did not fit
    pub left_out: usize,
}

/// How a film is made to fit into memory.
#[derive(Clone, Copy)]
pub struct Limits {
    pub width: usize,
    pub pictures: usize,
    pub bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { width: 1280, pictures: 1440, bytes: 700 << 20 }
    }
}

impl Clip {
    pub fn len(&self) -> usize {
        self.y.len()
    }

    pub fn is_empty(&self) -> bool {
        self.y.is_empty()
    }

    pub fn seconds(&self) -> f64 {
        self.len() as f64 / self.fps.max(1e-6)
    }

    /// The true rate follows from the times, because phones do not keep to the number they write down.
    pub fn settle(&mut self) {
        let n = self.times.len();
        if n < 2 {
            return;
        }
        let t0 = self.times[0];
        self.times.iter_mut().for_each(|t| *t -= t0);
        let long = self.times[n - 1];
        if long > 0.0 {
            self.fps = (n - 1) as f64 / long;
        }
    }

    /// Largest distance between a picture and an even beat, as a part of one picture.
    pub fn uneven(&self) -> f64 {
        self.times.iter().enumerate().map(|(k, t)| (t * self.fps - k as f64).abs()).fold(0.0, f64::max)
    }

    pub fn rgba(&self, k: usize, out: &mut Vec<u8>) {
        use rayon::prelude::*;
        let (w, y, uv) = (self.w, &self.y[k], &self.uv[k]);
        out.resize(w * self.h * 4, 255);
        out.par_chunks_exact_mut(w * 4).enumerate().for_each(|(r, row)| {
            let c = &uv[(r / 2).min(self.h / 2 - 1) * (w / 2) * 2..];
            for x in 0..w {
                let i = (x / 2).min(w / 2 - 1) * 2;
                row[x * 4..x * 4 + 3].copy_from_slice(&rgb(y[r * w + x] as f32, c[i] as f32, c[i + 1] as f32));
            }
        });
    }
}

/// BT.709, limited range
#[inline]
pub fn rgb(y: f32, u: f32, v: f32) -> [u8; 3] {
    let (y, u, v) = ((y - 16.0) * 1.164_384, u - 128.0, v - 128.0);
    [(y + 1.792_741 * v + 0.5) as u8, (y - 0.213_249 * u - 0.532_909 * v + 0.5) as u8, (y + 2.112_402 * u + 0.5) as u8]
}

/// Puts one NV12 picture into the wanted size by averaging areas.
pub fn shrink(src: &[u8], stride: usize, rows: usize, [sw, sh]: [usize; 2], [w, h]: [usize; 2]) -> (Box<[u8]>, Box<[u8]>) {
    if [sw, sh] == [w, h] {
        let mut y = Vec::with_capacity(w * h);
        let mut uv = Vec::with_capacity(w * h / 2);
        (0..h).for_each(|r| y.extend_from_slice(&src[r * stride..r * stride + w]));
        (0..h / 2).for_each(|r| uv.extend_from_slice(&src[(rows + r) * stride..(rows + r) * stride + w]));
        return (y.into(), uv.into());
    }
    (area(src, stride, [sw, sh], [w, h], 1), area(&src[rows * stride..], stride, [sw / 2, sh / 2], [w / 2, h / 2], 2))
}

fn area(src: &[u8], stride: usize, [sw, sh]: [usize; 2], [w, h]: [usize; 2], parts: usize) -> Box<[u8]> {
    // For each target: first source, and the weights
    let plan = |from: usize, to: usize| -> Vec<(usize, Vec<f32>)> {
        let s = from as f64 / to as f64;
        (0..to)
            .map(|k| {
                let (a, b) = (k as f64 * s, ((k + 1) as f64 * s).min(from as f64));
                let first = a as usize;
                let last = (b.ceil() as usize).min(from).max(first + 1);
                (first, (first..last).map(|i| (((i + 1) as f64).min(b) - (i as f64).max(a)).max(0.0) as f32 / (b - a) as f32).collect())
            })
            .collect()
    };
    let (px, py) = (plan(sw, w), plan(sh, h));
    let mut out = Vec::with_capacity(w * h * parts);
    let mut sum = vec![0f32; sw * parts];
    for (first, weights) in &py {
        sum.fill(0.0);
        for (k, g) in weights.iter().enumerate() {
            let row = &src[(first + k) * stride..(first + k) * stride + sw * parts];
            sum.iter_mut().zip(row).for_each(|(s, v)| *s += g * *v as f32);
        }
        for (first, weights) in &px {
            for p in 0..parts {
                out.push((weights.iter().enumerate().map(|(k, g)| g * sum[(first + k) * parts + p]).sum::<f32>() + 0.5) as u8);
            }
        }
    }
    out.into()
}

/// The size that fits the limits, even in both directions.
pub fn fit([w, h]: [usize; 2], pictures: usize, l: Limits) -> [usize; 2] {
    let n = pictures.min(l.pictures).max(1);
    let by_bytes = (l.bytes as f64 / (n as f64 * 1.5) / (w * h) as f64).sqrt();
    let s = by_bytes.min(l.width as f64 / w.max(h) as f64).min(1.0);
    [((w as f64 * s) as usize / 2 * 2).max(2), ((h as f64 * s) as usize / 2 * 2).max(2)]
}
