//! What a film can show and what it cannot. A camera takes few pictures, so fast vibration appears as a slow one or not at all.

/// Where a vibration of `f` Hz appears in a film with `fps` pictures each second. True when it runs backwards.
pub fn folded(f: f64, fps: f64) -> (f64, bool) {
    let r = f.rem_euclid(fps);
    if r > fps / 2.0 { (fps - r, true) } else { (r, false) }
}

/// What is left of the movement when a picture is open for `open` seconds.
pub fn blur(f: f64, open: f64) -> f64 {
    let x = std::f64::consts::PI * f * open;
    if x < 1e-6 { 1.0 } else { (x.sin() / x).abs() }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seen {
    /// Slow enough to be shown as it is
    True,
    /// Appears at a wrong, lower frequency that can be calculated
    Folded(f64),
    /// Falls on another line or on standstill
    Hidden,
}

/// Can this frequency be told apart? `others` are the true frequencies that are expected too, `df` is the sharpness of the film.
pub fn seen(f: f64, fps: f64, others: &[f64], df: f64) -> Seen {
    let at = folded(f, fps).0;
    let near = 2.5 * df;
    if at < near.max(0.7) || others.iter().any(|o| (o - f).abs() > near && (folded(*o, fps).0 - at).abs() < near) {
        Seen::Hidden
    } else if f < fps / 2.0 - near {
        Seen::True
    } else {
        Seen::Folded(at)
    }
}

/// Seconds between the first and the last line of a picture, and the certainty, from the stripes that a lamp leaves.
///
/// A lamp on the mains flickers with 100 or 120 Hz. The sensor reads line by line, so the flicker lies across the picture as stripes.
/// Their distance tells how long the sensor needs for one line.
pub fn readout(clip: &crate::clip::Clip, lamp: f64) -> Option<(f64, f32)> {
    let across = clip.turned % 180 == 90;
    let (w, h, n) = (clip.w, clip.h, clip.len().min(240));
    let lines = if across { w } else { h };
    let mean: Vec<Vec<f32>> = clip.y[..n]
        .iter()
        .map(|y| {
            let mut m = vec![0f32; lines];
            if across {
                y.chunks_exact(w).step_by(2).for_each(|r| m.iter_mut().zip(r).for_each(|(m, v)| *m += *v as f32));
            } else {
                y.chunks_exact(w).zip(&mut m).for_each(|(r, m)| *m = r.iter().step_by(2).map(|v| *v as f32).sum());
            }
            m
        })
        .collect();
    let usual: Vec<f32> = (0..lines).map(|l| mean.iter().map(|m| m[l]).sum::<f32>() / n as f32).collect();
    // The flicker turns by a known angle from picture to picture, so all pictures can be added up in step.
    let turn = std::f64::consts::TAU * lamp;
    let mut sum = vec![[0f64; 2]; lines];
    for (m, t) in mean.iter().zip(&clip.times) {
        let all = m.iter().sum::<f32>() / usual.iter().sum::<f32>().max(1.0);
        let (s, c) = (turn * t).sin_cos();
        for l in 0..lines {
            let v = (m[l] / usual[l].max(1.0) - all) as f64;
            sum[l][0] += v * c;
            sum[l][1] -= v * s;
        }
    }
    let power: f64 = sum.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum();
    let mut best = (0.0, 0.0);
    for k in 5..=350 {
        let long = k as f64 * 1e-4;
        let mut a = [0f64; 2];
        for (l, v) in sum.iter().enumerate() {
            let (s, c) = (turn * long * (l as f64 / lines as f64)).sin_cos();
            a = [a[0] + v[0] * c + v[1] * s, a[1] + v[1] * c - v[0] * s];
        }
        let part = (a[0] * a[0] + a[1] * a[1]) / (power * lines as f64).max(1e-30);
        if part > best.1 {
            best = (long, part);
        }
    }
    // The stripes must be real: compared with what noise would leave over all pictures.
    let noise: f64 = mean
        .iter()
        .map(|m| {
            let all = m.iter().sum::<f32>() / usual.iter().sum::<f32>().max(1.0);
            (0..lines).map(|l| ((m[l] / usual[l].max(1.0) - all) as f64).powi(2)).sum::<f64>()
        })
        .sum();
    (best.1 > 0.75 && power > 12.0 * noise && noise > 0.0).then_some((best.0, best.1 as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding() {
        assert!((folded(24.7, 30.0).0 - 5.3).abs() < 1e-9 && folded(24.7, 30.0).1);
        assert!((folded(49.4, 30.0).0 - 10.6).abs() < 1e-9);
        assert_eq!(folded(24.7, 60.0), (24.7, false));
        assert_eq!(seen(50.0, 25.0, &[], 0.1), Seen::Hidden);
    }

    #[test]
    fn a_lamp_tells_how_fast_the_sensor_is_read() {
        let (fps, long) = (59.94, 0.0112);
        let lamp = |t: usize, r: usize| 1.0 + 0.05 * (std::f64::consts::TAU * 100.0 * (t as f64 / fps + long * r as f64 / 240.0)).sin() as f32;
        let c = crate::motion::tests::film(160, 240, 60, fps, 1.5, lamp, |_, _, _| [0.0; 2]);
        let (got, _) = readout(&c, 100.0).unwrap();
        assert!((got - long).abs() < 3e-4, "{got}");
        let c = crate::motion::tests::film(160, 240, 60, fps, 1.5, |_, _| 1.0, |_, _, _| [0.0; 2]);
        assert!(readout(&c, 100.0).is_none());
    }
}
