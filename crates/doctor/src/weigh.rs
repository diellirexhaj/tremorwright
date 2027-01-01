//! Weighs the signs. For every fault there is one sum: each sign times its weight. The largest sum wins, and the parts of the sum
//! are the reasons. There is nothing hidden: `weights.txt` holds all numbers.

use crate::Fault;
use crate::signs::{SIGNS, Signs};

const FAULTS: usize = 6;
/// For every sign: the value, its size below and above the usual (both bend away from the straight line)
const PARTS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Weights {
    /// Usual value and spread of each sign
    pub usual: [[f32; 2]; SIGNS],
    pub start: [f32; FAULTS],
    pub by: [[[f32; PARTS]; SIGNS]; FAULTS],
}

impl Default for Weights {
    fn default() -> Self {
        Self::read(include_str!("weights.txt")).expect("the weights are part of the program")
    }
}

fn bend(z: f32) -> [f32; PARTS] {
    let z = z.clamp(-3.0, 3.0);
    [z, (z - 0.7).max(0.0), (-0.7 - z).max(0.0)]
}

impl Weights {
    fn zero(usual: [[f32; 2]; SIGNS]) -> Self {
        Self { usual, start: [0.0; FAULTS], by: [[[0.0; PARTS]; SIGNS]; FAULTS] }
    }

    fn look(&self, list: &[Option<f32>; SIGNS]) -> [[f32; PARTS]; SIGNS] {
        std::array::from_fn(|s| list[s].map_or([0.0; PARTS], |v| bend((v - self.usual[s][0]) / self.usual[s][1])))
    }

    /// Reasons for each fault, sign by sign
    fn parts(&self, x: &[[f32; PARTS]; SIGNS]) -> [[f32; SIGNS]; FAULTS] {
        std::array::from_fn(|f| std::array::from_fn(|s| (0..PARTS).map(|p| self.by[f][s][p] * x[s][p]).sum()))
    }

    fn chances(&self, x: &[[f32; PARTS]; SIGNS]) -> [f32; FAULTS] {
        let parts = self.parts(x);
        let sum: [f32; FAULTS] = std::array::from_fn(|f| self.start[f] + parts[f].iter().sum::<f32>());
        let top = sum.iter().copied().fold(f32::MIN, f32::max);
        let e = sum.map(|s| (s - top).exp());
        let all: f32 = e.iter().sum();
        e.map(|e| e / all)
    }

    pub fn write(&self) -> String {
        let mut out = String::from(
            "# Learned from simulated machines. For each sign: usual value and spread. For each fault: start, then three weights for each sign.\n",
        );
        let line = |v: &mut dyn Iterator<Item = f32>| v.map(|v| format!("{v:.4}")).collect::<Vec<_>>().join(" ") + "\n";
        for (u, n) in self.usual.iter().zip(crate::NAMES) {
            out += &format!("# {n}\n");
            out += &line(&mut u.iter().copied());
        }
        for f in 0..FAULTS {
            out += &format!("# {:?}\n", Fault::ALL[f]);
            out += &line(&mut [self.start[f]].into_iter().chain(self.by[f].iter().flatten().copied()));
        }
        out
    }

    pub fn read(text: &str) -> Option<Self> {
        let mut v = text.lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.split_whitespace()).map(|v| v.parse::<f32>().ok());
        let mut w = Self::zero([[0.0, 1.0]; SIGNS]);
        for u in w.usual.iter_mut().flatten() {
            *u = v.next()??;
        }
        for f in 0..FAULTS {
            w.start[f] = v.next()??;
            for b in w.by[f].iter_mut().flatten() {
                *b = v.next()??;
            }
        }
        Some(w)
    }
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub fault: Fault,
    /// How likely each fault is among these six, by the experience with simulated machines
    pub chances: [f32; FAULTS],
    /// Signs that speak for the named fault (positive) or against it, strongest first
    pub reasons: Vec<(usize, f32)>,
    /// The film does not decide it
    pub unsure: bool,
}

pub fn judge(w: &Weights, s: &Signs) -> Verdict {
    let x = w.look(&s.list);
    let chances = w.chances(&x);
    let parts = w.parts(&x);
    let f = (0..FAULTS).max_by(|a, b| chances[*a].total_cmp(&chances[*b])).unwrap();
    // Against what the other faults make of the same sign, each as much as it is a rival
    let rest: f32 = (0..FAULTS).filter(|g| *g != f).map(|g| chances[g] + 0.02).sum();
    let mut reasons: Vec<(usize, f32)> = (0..SIGNS)
        .filter(|i| s.list[*i].is_some())
        .map(|i| (i, parts[f][i] - (0..FAULTS).filter(|g| *g != f).map(|g| parts[g][i] * (chances[g] + 0.02)).sum::<f32>() / rest))
        .collect();
    reasons.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    Verdict { fault: Fault::ALL[f], chances, reasons, unsure: chances[f] < 0.5 || !s.sure && Fault::ALL[f] != Fault::Healthy }
}

/// Learns the weights from examples: signs and the fault that made them.
pub fn train(examples: &[([Option<f32>; SIGNS], Fault)]) -> Weights {
    let usual = std::array::from_fn(|s| {
        let v: Vec<f32> = examples.iter().filter_map(|e| e.0[s]).collect();
        let n = v.len().max(1) as f32;
        let mean = v.iter().sum::<f32>() / n;
        [mean, (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n).sqrt().max(1e-3)]
    });
    let mut w = Weights::zero(usual);
    let mut data: Vec<([[f32; PARTS]; SIGNS], usize)> = Vec::new();
    for (i, (list, fault)) in examples.iter().enumerate() {
        let f = Fault::ALL.iter().position(|a| a == fault).unwrap();
        data.push((w.look(list), f));
        // The same machine once more with a sign missing, because films often miss some
        let mut less = *list;
        less[i % SIGNS] = None;
        less[(i / SIGNS) % SIGNS] = None;
        data.push((w.look(&less), f));
    }
    let n = data.len() as f32;
    let mut speed = w.clone();
    speed.start = [0.0; FAULTS];
    for step in 0..1500 {
        let rate = if step < 1100 { 0.5 } else { 0.15 };
        let mut g0 = [0f32; FAULTS];
        let mut g = [[[0f32; PARTS]; SIGNS]; FAULTS];
        for (x, f) in &data {
            let p = w.chances(x);
            for c in 0..FAULTS {
                let e = (p[c] - f32::from(c == *f)) / n;
                g0[c] += e;
                for s in 0..SIGNS {
                    (0..PARTS).for_each(|k| g[c][s][k] += e * x[s][k]);
                }
            }
        }
        for c in 0..FAULTS {
            speed.start[c] = 0.9 * speed.start[c] - rate * g0[c];
            w.start[c] += speed.start[c];
            for s in 0..SIGNS {
                for k in 0..PARTS {
                    speed.by[c][s][k] = 0.9 * speed.by[c][s][k] - rate * (g[c][s][k] + 1.5e-3 * w.by[c][s][k]);
                    w.by[c][s][k] += speed.by[c][s][k];
                }
            }
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_learns_and_keeps_what_it_learned() {
        let examples: Vec<_> = (0..600)
            .map(|i| {
                let f = i % 6;
                let mut l = [Some(((i * 37) % 11) as f32 * 0.1); SIGNS];
                l[f] = Some(2.0);
                (l, Fault::ALL[f])
            })
            .collect();
        let w = train(&examples);
        let s = Signs { list: examples[3].0, sure: true, ..Default::default() };
        let v = judge(&w, &s);
        assert_eq!(v.fault, Fault::Looseness);
        assert_eq!(v.reasons[0].0, 3, "{v:?}");
        let again = Weights::read(&w.write()).unwrap();
        assert!((again.by[2][2][0] - w.by[2][2][0]).abs() < 1e-3);
    }
}
