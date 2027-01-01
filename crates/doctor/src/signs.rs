//! The numbers that speak for or against a fault.

use crate::{Known, Role, Trace};
use std::f64::consts::TAU;
use tremorwright_engine::{
    reach::{Seen, blur, folded, seen},
    spectrum::{Spectrum, spectrum, tone},
};

pub const SIGNS: usize = 11;
/// Short names, in the order of `Signs::list`
pub const NAMES: [&str; SIGNS] = [
    "speed of the movement",
    "once per turn",
    "twice per turn",
    "along the shaft",
    "many times per turn",
    "half turns",
    "coupling pushes apart",
    "one foot lifts",
    "beat of the bearing",
    "one foot more than the other",
    "calms down when slower",
];

/// Movement while the machine runs down
#[derive(Clone, Default, Debug)]
pub struct Down {
    /// Picture at which the speed starts to fall
    pub from: usize,
    /// Turns each second, and movement in pixels
    pub curve: Vec<[f32; 2]>,
}

#[derive(Clone, Default, Debug)]
pub struct Signs {
    /// Turns each second as measured
    pub speed: f64,
    /// Was there a clear beat at this speed?
    pub sure: bool,
    /// Pictures at full speed
    pub steady: usize,
    pub list: [Option<f32>; SIGNS],
    /// Largest speed of movement in mm/s (rms) and the spot
    pub level: Option<(f32, usize)>,
    /// Movement once per turn in mm (or pixels without a scale), largest spot, half the way from end to end
    pub once: f32,
    pub twice: f32,
    /// Bearing: 0 outer ring, 1 inner ring, and the true frequency
    pub ring: Option<(usize, f64)>,
    /// Which foot moves more against the base
    pub foot: Option<usize>,
    pub down: Option<Down>,
    /// How much better a falling speed explains the film than a steady one
    pub falls: f32,
    /// Orders that this film cannot show
    pub hidden: Vec<f64>,
    /// Orders that show up at a wrong, lower frequency
    pub folded: Vec<(f64, f64)>,
}

type C = [f64; 2];

struct Tone {
    /// Speed of the movement in pixels each second: along x and along y
    v: [C; 2],
    /// The same for what noise alone would give
    noise: [f64; 2],
}

fn size(c: C) -> f64 {
    c[0].hypot(c[1])
}

impl Tone {
    /// Without the part that noise adds
    fn clean(&self, i: usize) -> f64 {
        (size(self.v[i]).powi(2) - self.noise[i].powi(2)).max(0.0).sqrt()
    }

    /// The same, but nothing at all unless the beat stands clearly above the noise beside it
    fn clear(&self, i: usize) -> f64 {
        if size(self.v[i]) > 2.5 * self.noise[i] { self.clean(i) } else { 0.0 }
    }
}

struct Spot<'a> {
    t: &'a Trace,
    s: Spectrum,
}

fn listen(s: &Spot, n: usize, k: &Known, f: f64) -> Tone {
    let (at, back) = folded(f, k.fps);
    let c = tone(&s.t.d[..n], k.fps, at);
    let gain = TAU * f / if k.open > 0.0 { blur(f, k.open).max(0.3) } else { 1.0 };
    let late = TAU * f * s.t.late;
    let (sin, cos) = late.sin_cos();
    let v = c.map(|c| {
        let c = [c[0] as f64 * gain, if back { -c[1] } else { c[1] } as f64 * gain];
        // Read later, so the angle has turned further already
        [c[0] * cos + c[1] * sin, c[1] * cos - c[0] * sin]
    });
    let floor = |v: &[f32]| Spectrum::floor(v, s.s.df, at as f32) as f64 * gain;
    Tone { v, noise: [floor(&s.s.x), floor(&s.s.y)] }
}

/// The exact speed near `guess`, and how far it stands out. Uses the beat of the turn and its multiples together.
pub fn speed_near(traces: &[Trace], n: usize, k: &Known, guess: f64) -> (f64, f64) {
    let all: Vec<Spectrum> = traces.iter().map(|t| spectrum(&t.d[..n], k.fps)).collect();
    let step = k.fps / n as f64 / 6.0;
    let wide = (0.035 * guess).max(2.0 * k.fps / n as f64);
    let floors: Vec<Vec<f32>> = all.iter().map(Spectrum::both).collect();
    let mut best = (guess, 0.0);
    let mut f = guess - wide;
    while f <= guess + wide {
        let mut score = 0.0;
        for (order, weight) in [(1.0, 1.0), (2.0, 0.6), (3.0, 0.3)] {
            let at = folded(order * f, k.fps).0;
            if at < 0.8 || (order > 1.0 && k.open > 0.0 && blur(order * f, k.open) < 0.3) {
                continue;
            }
            for v in &floors {
                let df = k.fps as f32 / ((v.len() * 2) as f32);
                let x = at as f32 / df;
                let i = (x as usize).min(v.len() - 2);
                let g = v[i] + (v[i + 1] - v[i]) * x.fract();
                score += weight * (1.0 + (g / Spectrum::floor(v, df, at as f32)).powi(2) as f64 * 0.1).ln();
            }
        }
        // The name plate is a good guess
        score -= 0.5 * ((f - guess) / wide).powi(2);
        if score > best.1 {
            best = (f, score);
        }
        f += step;
    }
    (best.0, best.1 / traces.len().max(1) as f64)
}

/// Without a name plate: the strongest line that also has company at twice its frequency counts as the speed.
fn speed_alone(traces: &[Trace], n: usize, k: &Known) -> f64 {
    let mut best = (0.0f32, 0.0f32);
    for t in traces {
        for p in spectrum(&t.d[..n], k.fps).peaks(6.0, 3.0).iter().take(4) {
            // Speed of movement counts, slow swaying does not
            let s = p.size * p.f;
            if s > best.1 {
                best = (p.f, s);
            }
        }
    }
    best.0 as f64
}

/// Follows the speed while the machine runs down: the best path that only falls.
fn follow(traces: &[Trace], n: usize, k: &Known, speed: f64, falls: &mut f32) -> Option<Down> {
    let piece = ((0.55 * k.fps) as usize).max(16);
    let hop = (piece / 5).max(1);
    if n < piece * 6 {
        return None;
    }
    const GRID: usize = 150;
    // From a little above full speed down to an eighth
    let grid: Vec<f64> = (0..GRID).map(|g| speed * 1.03 * 0.12f64.powf(g as f64 / (GRID - 1) as f64)).collect();
    let starts: Vec<usize> = (0..=(n - piece) / hop).map(|i| i * hop).collect();
    let clear: Vec<Vec<f32>> = starts
        .iter()
        .map(|a| {
            let mut e = vec![0f32; GRID];
            for t in traces {
                let part = &t.d[*a..a + piece];
                let s = spectrum(part, k.fps);
                for v in [&s.x, &s.y] {
                    let floor = {
                        let mut f = v[(1.0 / s.df) as usize..].to_vec();
                        let m = f.len() / 3;
                        *f.select_nth_unstable_by(m, f32::total_cmp).1
                    }
                    .max(2e-4);
                    for (e, g) in e.iter_mut().zip(&grid) {
                        let at = folded(*g, k.fps).0 as f32;
                        if at > 2.2 * k.fps as f32 / piece as f32 {
                            let x = at / s.df;
                            let i = (x as usize).min(v.len() - 2);
                            let g = v[i] + (v[i + 1] - v[i]) * x.fract();
                            *e += (1.0 + (g / floor).powi(2) * 0.04).ln();
                        }
                    }
                }
            }
            e
        })
        .collect();
    let most = 14;
    let (mut score, mut from) = (vec![f32::MIN; GRID], Vec::new());
    let start = grid.iter().position(|g| *g <= speed).unwrap_or(0);
    score[start] = clear[0][start];
    for e in &clear[1..] {
        let mut next = vec![f32::MIN; GRID];
        let mut back = vec![0usize; GRID];
        for g in 0..GRID {
            for j in g.saturating_sub(most)..=g {
                // Leaving the full speed costs a little, and a jump more than a steady fall
                let s = score[j] - 0.02 * (g - j) as f32 - if j == start && g > j { 1.5 } else { 0.0 };
                if s > next[g] {
                    (next[g], back[g]) = (s, j);
                }
            }
            if next[g] > f32::MIN {
                next[g] += e[g];
            }
        }
        score = next;
        from.push(back);
    }
    let end = (0..GRID).max_by(|a, b| score[*a].total_cmp(&score[*b]))?;
    let mut path = vec![end];
    for back in from.iter().rev() {
        path.push(back[*path.last().unwrap()]);
    }
    path.reverse();
    if grid[end] > 0.7 * speed {
        return None;
    }
    let leaves = path.iter().position(|g| *g > start + 1)?;
    // How much better the falling path explains the film than a steady speed, for each moment and spot
    let part = |of: &dyn Fn(usize) -> usize| (leaves..clear.len()).map(|i| clear[i][of(i)]).sum::<f32>() / ((clear.len() - leaves) * traces.len() * 2) as f32;
    let better = part(&|i| path[i]) - part(&|_| start);
    *falls = better;
    if better < NEED || clear.len() - leaves < 5 {
        return None;
    }
    let first = (starts[leaves.saturating_sub(1)] + piece / 2).min(n);

    // Movement at the speed of each moment, with the turning angle followed
    let at = |t: f64| {
        let x = ((t - piece as f64 * 0.5) / hop as f64).clamp(0.0, (path.len() - 1) as f64);
        let (i, f) = (x as usize, x.fract());
        grid[path[i]] * (1.0 - f) + grid[path[(i + 1).min(path.len() - 1)]] * f
    };
    let mut angle = vec![0f64; n];
    for t in 1..n {
        angle[t] = angle[t - 1] + TAU * at(t as f64 - 0.5) / k.fps;
    }
    let mut curve = Vec::new();
    for a in starts.iter().skip(leaves.saturating_sub(4)) {
        let mut power = 0.0;
        for t in traces {
            let mean = (0..piece).fold([0f64; 2], |m, i| [m[0] + t.d[a + i][0] as f64 / piece as f64, m[1] + t.d[a + i][1] as f64 / piece as f64]);
            let (mut s, mut w0) = ([[0f64; 2]; 2], 0.0);
            for i in 0..piece {
                let w = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / piece as f64).cos();
                let (sin, cos) = angle[a + i].sin_cos();
                for c in 0..2 {
                    let v = (t.d[a + i][c] as f64 - mean[c]) * w;
                    s[c] = [s[c][0] + v * cos, s[c][1] - v * sin];
                }
                w0 += w;
            }
            power += s.iter().map(|s| (2.0 * size(*s) / w0).powi(2)).sum::<f64>();
        }
        let f = at((a + piece / 2) as f64);
        // Shut out moments in which the speed falls on standstill in the film
        if folded(f, k.fps).0 > 2.2 * k.fps / piece as f64 {
            curve.push([f as f32, (power / traces.len() as f64).sqrt() as f32]);
        }
    }
    Some(Down { from: first, curve })
}

const NEED: f32 = 0.12;
const NONE: f64 = 1e-9;

fn ratio(a: f64, b: f64) -> f32 {
    ((a + NONE) / (b + NONE)).ln().clamp(-5.0, 5.0) as f32
}

/// Takes away what is slower than about two swings each second: the hand, the wind, the light.
fn calm(d: &[[f32; 2]], fps: f64) -> Vec<[f32; 2]> {
    let half = ((0.25 * fps) as usize).max(2).min(d.len() / 2);
    let w: Vec<f64> = (0..=half).map(|k| 0.5 + 0.5 * (std::f64::consts::PI * k as f64 / (half + 1) as f64).cos()).collect();
    (0..d.len())
        .map(|t| {
            let (mut s, mut a) = ([0f64; 2], 0.0);
            // Even at the ends the window stays the same on both sides
            let reach = half.min(t).min(d.len() - 1 - t).max(half / 3);
            for j in t.saturating_sub(reach)..=(t + reach).min(d.len() - 1) {
                let g = w[j.abs_diff(t)];
                s = [s[0] + g * d[j][0] as f64, s[1] + g * d[j][1] as f64];
                a += g;
            }
            [d[t][0] - (s[0] / a) as f32, d[t][1] - (s[1] / a) as f32]
        })
        .collect()
}

/// Reads all signs from the movement of the spots.
pub fn signs(traces: &[Trace], known: &Known) -> Signs {
    let traces: Vec<Trace> = traces.iter().map(|t| Trace { d: calm(&t.d, known.fps), ..t.clone() }).collect();
    let traces = &traces[..];
    let mut out = Signs::default();
    let n = traces.iter().map(|t| t.d.len()).min().unwrap_or(0);
    if n < 32 {
        return out;
    }
    let k = known;
    // The first seconds count as steady, that is what the film should start with.
    let early = ((3.0 * k.fps) as usize).clamp(32, n);
    let first = if k.speed > 0.0 { k.speed } else { speed_alone(traces, early, k) };
    if first <= 0.5 {
        return out;
    }
    let guess = speed_near(traces, early, k, first).0;
    out.down = follow(traces, n, k, guess, &mut out.falls);
    let n = out.down.as_ref().map_or(n, |d| d.from).max(32);
    out.steady = n;
    let (speed, clear) = speed_near(traces, n, k, guess);
    out.speed = speed;
    out.sure = clear > 0.8;

    let spots: Vec<Spot> = traces.iter().map(|t| Spot { t, s: spectrum(&t.d[..n], k.fps) }).collect();
    let df = k.fps / n as f64;
    let [outer, inner] = k.bearing;
    let expected: Vec<f64> = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0].iter().map(|o| o * speed).collect();
    let mut show = |o: f64| {
        let ok = match seen(o * speed, k.fps, &expected, df) {
            Seen::Hidden => {
                out.hidden.push(o);
                false
            }
            Seen::Folded(at) => {
                out.folded.push((o, at));
                true
            }
            Seen::True => true,
        };
        ok && (k.open <= 0.0 || blur(o * speed, k.open) > 0.3)
    };
    let orders: Vec<(f64, bool)> = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0].iter().map(|o| (*o, show(*o))).collect();
    let tones: Vec<Vec<Option<Tone>>> = spots.iter().map(|s| orders.iter().map(|(o, ok)| ok.then(|| listen(s, n, k, o * speed))).collect()).collect();
    let (half, one, onehalf, two, twohalf, three, four, five) = (0, 1, 2, 3, 4, 5, 6, 7);
    let (along, up) = (0, 1);
    let body = |r: Role| matches!(r, Role::MotorFar | Role::MotorNear | Role::Driven | Role::Other);
    let which = |want: &dyn Fn(Role) -> bool| -> Vec<usize> { (0..spots.len()).filter(|i| want(spots[*i].t.role)).collect() };
    let mean = |who: &[usize], order: usize, axes: &[usize], raw: bool| -> Option<f64> {
        if who.is_empty() || !orders[order].1 {
            return None;
        }
        let s: f64 = who
            .iter()
            .flat_map(|i| axes.iter().map(move |a| (i, a)))
            .filter_map(|(i, a)| {
                tones[*i][order].as_ref().map(|t| {
                    if raw {
                        t.noise[*a]
                    } else if order == one {
                        t.clean(*a)
                    } else {
                        t.clear(*a)
                    }
                    .powi(2)
                })
            })
            .sum();
        Some((s / who.len() as f64).sqrt())
    };
    let bodies = which(&body);
    let radial: &[usize] = if k.side { &[1] } else { &[0, 1] };
    let both = &[0usize, 1][..];
    let v1 = mean(&bodies, one, both, false);
    let noise = mean(&bodies, one, both, true).unwrap_or(1e-3).max(1e-6);

    // Speed of the movement as a rule for machines uses it
    if k.scale > 0.0 {
        out.level = bodies
            .iter()
            .map(|i| {
                let s: f64 = tones[*i].iter().flatten().map(|t| t.clear(0).powi(2) + t.clear(1).powi(2)).sum();
                (((s * 0.5).sqrt() * k.scale) as f32, *i)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        out.list[0] = out.level.map(|l| (l.0.max(0.05)).ln());
    }
    let unit = if k.scale > 0.0 { k.scale } else { 1.0 };
    let largest = |o: usize| bodies.iter().filter_map(|i| tones[*i][o].as_ref()).map(|t| t.clear(0).hypot(t.clear(1))).fold(0.0, f64::max);
    out.once = (largest(one) / (TAU * speed) * unit) as f32;
    out.twice = (largest(two) / (TAU * 2.0 * speed) * unit) as f32;

    if let Some(v1) = v1 {
        out.list[1] = Some(ratio(v1, noise));
        let ground = v1 + noise;
        out.list[2] = mean(&bodies, two, both, false).map(|v| ratio(v + 0.5 * noise, ground));
        let near = which(&|r| matches!(r, Role::MotorNear | Role::Driven));
        if k.side && !near.is_empty() {
            let a = [one, two].iter().filter_map(|o| mean(&near, *o, &[along], false)).map(|v| v * v).sum::<f64>().sqrt();
            let r = [one, two].iter().filter_map(|o| mean(&near, *o, radial, false)).map(|v| v * v).sum::<f64>().sqrt();
            out.list[3] = Some(ratio(a + 0.5 * noise, r + noise));
        }
        let many: Vec<f64> = [three, four, five].iter().filter_map(|o| mean(&bodies, *o, both, false)).collect();
        if !many.is_empty() {
            out.list[4] = Some(ratio((many.iter().map(|v| v * v).sum::<f64>() / many.len() as f64).sqrt() + 0.5 * noise, ground));
        }
        let halves: Vec<f64> = [half, onehalf, twohalf].iter().filter_map(|o| mean(&bodies, *o, both, false)).collect();
        if !halves.is_empty() {
            out.list[5] = Some(ratio((halves.iter().map(|v| v * v).sum::<f64>() / halves.len() as f64).sqrt() + 0.5 * noise, ground));
        }
    }
    // Do both sides of the coupling move against each other along the shaft?
    let (a, b) = (which(&|r| matches!(r, Role::MotorNear | Role::MotorFar)), which(&|r| r == Role::Driven));
    if k.side && !a.is_empty() && !b.is_empty() {
        let (mut cross, mut power) = (0.0, 0.0);
        for o in [one, two].into_iter().filter(|o| orders[*o].1) {
            let sum = |w: &[usize]| {
                w.iter()
                    .filter_map(|i| tones[*i][o].as_ref())
                    .fold([0.0; 2], |s, t| [s[0] + t.v[along][0] / w.len() as f64, s[1] + t.v[along][1] / w.len() as f64])
            };
            let (p, q) = (sum(&a), sum(&b));
            cross += p[0] * q[0] + p[1] * q[1];
            power += 0.5 * (size(p).powi(2) + size(q).powi(2));
        }
        out.list[6] = Some((-cross / (power + (1.5 * noise).powi(2))) as f32);
    }
    // A foot that moves against the base below it
    let base = which(&|r| r == Role::Base);
    let feet = [which(&|r| r == Role::FootFar), which(&|r| r == Role::FootNear)];
    if !base.is_empty() && feet.iter().any(|f| !f.is_empty()) && orders[one].1 {
        let gap = |foot: usize| {
            let far = |i: usize| (spots[i].t.at[0] - spots[foot].t.at[0]).abs();
            let below = *base.iter().min_by(|a, b| far(**a).total_cmp(&far(**b))).unwrap();
            let mut p = 0.0;
            for (_, o) in [(1.0, one), (2.0, two)].into_iter().filter(|o| orders[o.1].1) {
                if let (Some(a), Some(b)) = (&tones[foot][o], &tones[below][o]) {
                    p += ((a.v[up][0] - b.v[up][0]).powi(2) + (a.v[up][1] - b.v[up][1]).powi(2) - a.noise[up].powi(2) - b.noise[up].powi(2)).max(0.0);
                }
            }
            p.sqrt()
        };
        let g: Vec<Option<f64>> = feet.iter().map(|f| f.iter().map(|i| gap(*i)).reduce(f64::max)).collect();
        let most = g.iter().flatten().copied().fold(0.0, f64::max);
        out.foot = g.iter().position(|v| *v == Some(most));
        out.list[7] = Some(ratio(most + 0.5 * noise, v1.unwrap_or(0.0) + noise));
        if let [Some(a), Some(b)] = g[..] {
            out.list[9] = Some(ratio(a.max(b) + noise, a.min(b) + noise));
        }
    }
    // Beats of the bearing are no whole multiples of the speed, and never quite even.
    let motor = which(&|r| matches!(r, Role::MotorFar | Role::MotorNear | Role::Other));
    let mut beat = [(0.0f64, 0usize); 2];
    for (ring, order) in [outer, inner].into_iter().enumerate() {
        for m in 1..=3 {
            let f = order * m as f64 * speed;
            let wide = (0.005 * f / m as f64).max(1.5 * df);
            let at = folded(f, k.fps).0;
            let clash = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0].iter().any(|o| (folded(o * speed, k.fps).0 - at).abs() < wide + 1.6 * df);
            if clash || at < 1.0 + wide || at + wide > k.fps / 2.0 || (k.open > 0.0 && blur(f, k.open) < 0.2) {
                continue;
            }
            let mut sum = 0.0;
            for i in &motor {
                for v in [&spots[*i].s.x, &spots[*i].s.y] {
                    let step = spots[*i].s.df as f64;
                    let (lo, hi) = (((at - wide) / step) as usize, ((at + wide) / step) as usize);
                    let top = v[lo..=hi.min(v.len() - 1)].iter().copied().fold(0.0, f32::max);
                    sum += ((top / Spectrum::floor(v, spots[*i].s.df, at as f32)) as f64).powi(2);
                }
            }
            let s = (sum / (2 * motor.len()).max(1) as f64).sqrt();
            if s > beat[ring].0 {
                beat[ring] = (s, m);
            }
        }
    }
    let ring = usize::from(beat[1].0 > beat[0].0);
    if beat[ring].1 > 0 && !motor.is_empty() {
        out.ring = Some((ring, k.bearing[ring] * beat[ring].1 as f64 * speed));
        out.list[8] = Some((beat[ring].0 as f32).max(0.3).ln());
    }
    // Slower by a fifth: a heavy spot pushes with the square of the speed. What falls faster than that was swinging along.
    if let Some(d) = &out.down {
        let at = |lo: f64, hi: f64| {
            let v: Vec<f64> =
                d.curve.iter().filter(|c| (c[0] as f64) > lo * speed && (c[0] as f64) < hi * speed).map(|c| c[1] as f64 / (c[0] as f64).powi(2)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        if let (Some(full), Some(less)) = (at(0.92, 1.1), at(0.66, 0.84)) {
            out.list[10] = Some(ratio(full, less));
        }
    }
    out
}
