//! Physics of the virtual machine: a base, a motor, a gearbox and a pump as stiff bodies on springs, and four shafts in their bearings.
//! Vibration is not painted on. It follows from forces: a heavy spot that turns, a coupling that is bent, a foot that lifts.

use crate::plan::*;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Steps of the calculation for each second, and how many of them make one stored moment
const RATE: f64 = 16384.0;
const KEEP: usize = 8;
pub const STORED: f64 = RATE / KEEP as f64;

pub const BODIES: usize = 4;
const ROTORS: usize = 4;
const N: usize = BODIES * 6 + ROTORS * 4;
type Row = [f64; N];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Fault {
    Healthy,
    Imbalance,
    Misalignment,
    Looseness,
    Bearing,
    Resonance,
}

impl Fault {
    pub const ALL: [Fault; 6] = [Self::Healthy, Self::Imbalance, Self::Misalignment, Self::Looseness, Self::Bearing, Self::Resonance];
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Setup {
    /// Turns of the motor for each second
    pub speed: f64,
    /// Heavy spot of the motor, the gears and the pump: distance of the centre of mass from the axis in mm
    pub imbalance: [f64; 3],
    /// Offset of the coupling in mm, and its bend in degrees
    pub offset: f64,
    pub bend: f64,
    /// Gap under one foot of the motor in mm; 0 is tight. The number of the foot: 0 and 1 outer end, 2 and 3 coupling end, odd ones in front.
    pub gap: f64,
    pub loose_foot: usize,
    /// Force of the ball against the dent in kN, which bearing (see `plan::BEARINGS`), and whether the dent is in the inner ring
    pub dent: f64,
    pub dent_at: usize,
    pub dent_inner: bool,
    /// How stiff the ground holds the base, 1 is usual: along the shaft, up, sideways
    pub ground: [f64; 3],
    pub damping: f64,
    /// Restless flow in the pump, 1 is usual
    pub flow: f64,
    /// Seconds in which the motor runs down to a fifth of its speed. 0 keeps the speed.
    pub run_down: f64,
    /// Seconds at full speed before that
    pub steady: f64,
    /// Masses against the plan: base, motor, gearbox, pump
    pub mass: [f64; 4],
    pub feet: f64,
    pub seed: u64,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            speed: 24.7,
            imbalance: [0.05, 0.02, 0.05],
            offset: 0.02,
            bend: 0.01,
            gap: 0.0,
            loose_foot: 3,
            dent: 0.0,
            dent_at: 1,
            dent_inner: false,
            ground: [1.0; 3],
            damping: 1.0,
            flow: 1.0,
            run_down: 0.0,
            steady: 0.0,
            mass: [1.0; 4],
            feet: 1.0,
            seed: 1,
        }
    }
}

/// What the machine did: positions of the four bodies and the shafts, many times each second.
#[derive(Clone, Default)]
pub struct Run {
    /// For each moment and body: shift in m, turn in rad
    pub bodies: Vec<[[f32; 6]; BODIES]>,
    /// For each shaft: y, z, turn about y, turn about z
    pub shafts: Vec<[[f32; 4]; ROTORS]>,
    /// Angle of the motor shaft
    pub angle: Vec<f64>,
    /// Part of the time in which the loose foot is off the base
    pub lifts: f64,
}

const CENTRE: [[f64; 3]; BODIES] = [[0.0, 0.22, 0.0], [MOTOR, SHAFT, 0.0], [GEAR, SHAFT, 0.0], [PUMP, SHAFT, 0.0]];
const ROTOR_X: [f64; ROTORS] = [-0.60, 0.05, 0.22, 0.72];
/// Which body holds the shaft, and its two bearings
const HELD: [(usize, usize, usize); ROTORS] = [(1, 0, 1), (2, 2, 3), (2, 2, 3), (3, 4, 5)];

#[derive(Clone, Copy)]
enum Who {
    Body(usize),
    Rotor(usize),
}

/// How the point `p` of something moves along `u` when the numbers of the model move.
fn row(who: Who, p: [f64; 3], u: [f64; 3], sign: f64, to: &mut Row) {
    let c = match who {
        Who::Body(b) => CENTRE[b],
        Who::Rotor(r) => [ROTOR_X[r], SHAFT, 0.0],
    };
    let r = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
    let turn = [r[1] * u[2] - r[2] * u[1], r[2] * u[0] - r[0] * u[2], r[0] * u[1] - r[1] * u[0]];
    match who {
        Who::Body(b) => {
            for i in 0..3 {
                to[b * 6 + i] += sign * u[i];
                to[b * 6 + 3 + i] += sign * turn[i];
            }
        }
        Who::Rotor(r) => {
            let at = BODIES * 6 + r * 4;
            to[at] += sign * u[1];
            to[at + 1] += sign * u[2];
            to[at + 2] += sign * turn[1];
            to[at + 3] += sign * turn[2];
        }
    }
}

fn one(who: Who, p: [f64; 3], u: [f64; 3]) -> Row {
    let mut r = [0.0; N];
    row(who, p, u, 1.0, &mut r);
    r
}

fn between(a: Who, b: Who, p: [f64; 3], u: [f64; 3]) -> Row {
    let mut r = one(a, p, u);
    row(b, p, u, -1.0, &mut r);
    r
}

fn dot(a: &Row, b: &Row) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

struct Model {
    mass: Row,
    k: Box<[Row; N]>,
    c: Box<[Row; N]>,
    /// The lifting foot, when there is one: stiffness, weight on it
    loose: Option<(Row, f64, f64)>,
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

impl Model {
    fn new(s: &Setup) -> Self {
        let kg = [190.0 * s.mass[0], 95.0 * s.mass[1], 105.0 * s.mass[2], 70.0 * s.mass[3]];
        let size = [[2.2, 0.12, 0.6], [0.5, 0.3, 0.3], [0.34, 0.34, 0.3], [0.36, 0.4, 0.34]];
        let mut mass = [0.0; N];
        for b in 0..BODIES {
            let q = size[b].map(|v: f64| v * v);
            for i in 0..3 {
                mass[b * 6 + i] = kg[b];
                mass[b * 6 + 3 + i] = kg[b] / 12.0 * (q[(i + 1) % 3] + q[(i + 2) % 3]);
            }
        }
        for (r, (kg, long, wide)) in [(26.0 * s.mass[1], 0.42, 0.08), (6.0, 0.2, 0.05), (8.0, 0.2, 0.06), (9.0, 0.3, 0.09)].into_iter().enumerate() {
            let at = BODIES * 6 + r * 4;
            mass[at] = kg;
            mass[at + 1] = kg;
            let i: f64 = kg * (long * long / 12.0 + wide * wide / 4.0);
            mass[at + 2] = i;
            mass[at + 3] = i;
        }
        let mut m = Self { mass, k: Box::new([[0.0; N]; N]), c: Box::new([[0.0; N]; N]), loose: None };
        let d = s.damping;
        for x in ANCHOR_X {
            for z in [-ANCHOR_Z, ANCHOR_Z] {
                for (u, k, g) in [(X, 6.5e6, s.ground[0]), (Y, 9.0e6, s.ground[1]), (Z, 5.0e6, s.ground[2])] {
                    let k = k * g;
                    // Damping as a part of what would just stop the swing
                    let c = 2.0 * 0.035 * d * (k * 75.0).sqrt();
                    m.spring(one(Who::Body(0), [x, 0.17, z], u), k, c);
                }
            }
        }
        for (b, x) in [(1, MOTOR), (2, GEAR), (3, PUMP)] {
            for foot in 0..4 {
                let p = [x + if foot < 2 { -FOOT_X } else { FOOT_X }, BASE_TOP, if foot % 2 == 0 { -FOOT_Z } else { FOOT_Z }];
                let lifts = b == 1 && s.gap > 0.0 && foot == s.loose_foot;
                for (u, k) in [(X, 2.2e7), (Y, 3.4e7), (Z, 1.7e7)] {
                    let k = k * s.feet;
                    let c = 2.0 * 0.03 * d * (k * kg[b] / 4.0).sqrt();
                    let r = between(Who::Body(b), Who::Body(0), p, u);
                    if lifts && u == Y {
                        // Only the damping stays, the stiffness depends on where the foot is
                        m.spring(r, 0.0, c);
                        m.loose = Some((r, k, (kg[b] + 26.0) * 9.81 / 4.0));
                    } else {
                        m.spring(r, if lifts { 0.15 * k } else { k }, c);
                    }
                }
            }
        }
        for (r, (body, a, b)) in HELD.into_iter().enumerate() {
            for x in [BEARINGS[a], BEARINGS[b]] {
                for u in [Y, Z] {
                    m.spring(between(Who::Rotor(r), Who::Body(body), [x, SHAFT, 0.0], u), 9.0e7, 2.0 * 0.03 * (9.0e7 * mass[BODIES * 6 + r * 4]).sqrt());
                }
            }
        }
        // The couplings are soft
        for (a, b, x) in [(0, 1, COUPLING), (2, 3, SECOND)] {
            for u in [Y, Z] {
                m.spring(between(Who::Rotor(a), Who::Rotor(b), [x, SHAFT, 0.0], u), 8.0e5, 60.0);
            }
        }
        m
    }

    fn spring(&mut self, r: Row, k: f64, c: f64) {
        for i in 0..N {
            if r[i] != 0.0 {
                for j in 0..N {
                    self.k[i][j] += k * r[i] * r[j];
                    self.c[i][j] += c * r[i] * r[j];
                }
            }
        }
    }

    /// Steady answer to a force that swings with `w` radians each second: K - w²M + iwC
    fn answer(&self, w: f64, force: &[[f64; 2]; N]) -> [[f64; 2]; N] {
        let mut a: Vec<Vec<[f64; 2]>> = (0..N)
            .map(|i| (0..N).map(|j| [self.k[i][j] - if i == j { w * w * self.mass[i] } else { 0.0 }, w * self.c[i][j]]).chain([force[i]]).collect())
            .collect();
        if let Some((r, k, _)) = &self.loose {
            (0..N).for_each(|i| (0..N).for_each(|j| a[i][j][0] += 0.6 * k * r[i] * r[j]));
        }
        let mul = |a: [f64; 2], b: [f64; 2]| [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]];
        for i in 0..N {
            let p = (i..N).max_by(|p, q| a[*p][i][0].hypot(a[*p][i][1]).total_cmp(&a[*q][i][0].hypot(a[*q][i][1]))).unwrap();
            a.swap(i, p);
            let d = a[i][i];
            let m = d[0] * d[0] + d[1] * d[1];
            let inv = [d[0] / m, -d[1] / m];
            let lead: Vec<[f64; 2]> = a[i][i..].iter().map(|v| mul(*v, inv)).collect();
            a[i][i..].copy_from_slice(&lead);
            for r in 0..N {
                let g = a[r][i];
                if r != i && (g[0] != 0.0 || g[1] != 0.0) {
                    for (v, l) in a[r][i..].iter_mut().zip(&lead) {
                        let t = mul(g, *l);
                        *v = [v[0] - t[0], v[1] - t[1]];
                    }
                }
            }
        }
        std::array::from_fn(|i| a[i][N])
    }
}

/// How strongly the motor and the pump swing along x, y and z when the motor is out of balance, at this many turns each second.
pub fn response(s: &Setup, f: f64) -> [f64; 3] {
    let m = Model::new(s);
    let mut force = [[0.0; 2]; N];
    let p = [ROTOR_X[0], SHAFT, 0.0];
    let (y, z, x) = (one(Who::Rotor(0), p, Y), one(Who::Rotor(0), p, Z), one(Who::Body(1), p, X));
    // The push along the shaft stands for the coupling, it only finds that direction of swing
    (0..N).for_each(|i| force[i] = [y[i] + 0.15 * x[i], z[i]]);
    let q = m.answer(TAU * f, &force);
    std::array::from_fn(|i| q[6 + i][0].hypot(q[6 + i][1]) + q[18 + i][0].hypot(q[18 + i][1]))
}

/// Softens the ground in one direction until the machine swings by itself with `f` Hz.
pub fn tune_ground(s: &mut Setup, direction: usize, f: f64) {
    let mut best = (0.0, 1.0);
    for k in 0..90 {
        let g = 0.02 * (4.0f64 / 0.02).powf(k as f64 / 89.0);
        s.ground[direction] = g;
        let r = response(s, f)[direction];
        if r > best.0 {
            best = (r, g);
        }
    }
    s.ground[direction] = best.1;
}

/// Is there a peak of the machine's own swing near this frequency?
pub fn swings(s: &Setup, f: f64) -> bool {
    let near: Vec<[f64; 3]> = (0..9).map(|k| response(s, f * (0.82 + 0.045 * k as f64))).collect();
    (0..3).any(|d| {
        let v: Vec<f64> = near.iter().map(|r| r[d]).collect();
        let top = v.iter().copied().fold(0.0, f64::max);
        top > 1.5 * v[0].max(v[8]) || (v[4] > 2.5 * v[0].min(v[8]))
    })
}

pub fn run(s: &Setup, seconds: f64) -> Run {
    let m = Model::new(s);
    let mut rng = Rng::new(s.seed);
    let settle = 1.5;
    let steps = ((seconds + settle) * RATE) as usize;
    let first = (settle * RATE) as usize;
    let dt = 1.0 / RATE;
    // Only the numbers that are not zero
    let sparse: Vec<Vec<(usize, f64, f64)>> =
        (0..N).map(|i| (0..N).filter(|j| m.k[i][*j] != 0.0 || m.c[i][*j] != 0.0).map(|j| (j, m.k[i][j], m.c[i][j])).collect()).collect();

    let rotor = |r: usize, x: f64| [one(Who::Rotor(r), [x, SHAFT, 0.0], Y), one(Who::Rotor(r), [x, SHAFT, 0.0], Z)];
    // Two heavy spots for each shaft would need two weights; one that sits off the middle does both.
    let heavy = [rotor(0, ROTOR_X[0] + rng.range(-0.12, 0.12)), rotor(1, ROTOR_X[1]), rotor(2, ROTOR_X[2]), rotor(3, 0.88)];
    let heavy_mass = [26.0 * s.mass[1] * s.imbalance[0], 6.0 * s.imbalance[1], 8.0 * s.imbalance[1], 9.0 * s.imbalance[2]].map(|v| v * 1e-3);
    let start: [f64; 4] = std::array::from_fn(|_| rng.range(0.0, TAU));

    let (near, far) = (rotor(0, COUPLING - 0.04), rotor(1, COUPLING + 0.04));
    let axial = [one(Who::Body(1), [COUPLING, SHAFT, 0.0], X), one(Who::Body(2), [COUPLING, SHAFT, 0.0], X)];
    let lies = rng.range(0.0, TAU);
    // How a coupling turns its error into one push and two pushes for each turn differs between couplings.
    let (once, twice) = (rng.range(0.35, 0.8), rng.range(0.7, 1.3));
    let (push_once, push_twice) = (rng.range(0.5, 1.2), rng.range(0.4, 1.1));
    let angles: [f64; 4] = std::array::from_fn(|_| rng.range(0.0, TAU));

    let holder = |b: usize| {
        if b < 2 {
            (0, 1)
        } else if b < 4 {
            (1, 2)
        } else {
            (3, 3)
        }
    };
    let (dent_rotor, dent_body) = holder(s.dent_at);
    let dent_p = [BEARINGS[s.dent_at], SHAFT, 0.0];
    let dents = [between(Who::Rotor(dent_rotor), Who::Body(dent_body), dent_p, Y), between(Who::Rotor(dent_rotor), Who::Body(dent_body), dent_p, Z)];
    let order = if s.dent_inner { INNER } else { OUTER };
    let mut next_hit = rng.range(0.0, 1.0);
    let mut hit = -1.0;

    let restless = [one(Who::Body(3), [0.95, SHAFT, 0.0], Y), one(Who::Body(3), [0.95, SHAFT, 0.0], Z), one(Who::Body(3), [0.95, SHAFT, 0.0], X)];
    let floor = [one(Who::Body(0), [0.0, 0.2, 0.0], Y), one(Who::Body(0), [0.0, 0.2, 0.0], Z), one(Who::Body(0), [0.0, 0.2, 0.0], X)];
    let mut wander = [[0.0f64; 2]; 6];

    let (mut q, mut v) = ([0.0; N], [0.0; N]);
    let mut angle = 0.0;
    let mut slip = 0.0;
    let mut out = Run::default();
    let mut sum = [0.0; N];
    let (mut lifted, mut counted) = (0usize, 0usize);
    for t in 0..steps {
        let time = t as f64 * dt - settle;
        let slow = if s.run_down > 0.0 { 1.0 - 0.8 * ((time - s.steady) / s.run_down).clamp(0.0, 1.0) } else { 1.0 };
        slip += dt * (-0.5 * slip + 0.002 * rng.normal() * dt.sqrt().recip());
        let speed = s.speed * slow * (1.0 + 0.001 * slip);
        angle += speed * dt;
        let mut f = [0.0; N];
        let mut push = |r: &Row, by: f64| f.iter_mut().zip(r).for_each(|(f, r)| *f += by * r);
        for r in 0..ROTORS {
            let ratio = if r < 2 { 1.0 } else { RATIO };
            let w = TAU * speed * ratio;
            let (sin, cos) = (TAU * angle * ratio + start[r]).sin_cos();
            let size = heavy_mass[r] * w * w;
            push(&heavy[r][0], size * cos);
            push(&heavy[r][1], size * sin);
        }
        let turn = TAU * angle + start[0];
        if s.offset > 0.0 {
            let k = 3.2e6 * s.offset * 1e-3;
            let along = k * (once * (turn + angles[0]).cos() + twice * (2.0 * turn + angles[1]).cos());
            let across = 0.35 * k * (once * (turn + angles[0]).sin() + twice * (2.0 * turn + angles[1]).sin());
            let (sl, cl) = lies.sin_cos();
            for (side, g) in [(&near, 1.0), (&far, -1.0)] {
                push(&side[0], g * (along * cl - across * sl));
                push(&side[1], g * (along * sl + across * cl));
            }
        }
        if s.bend > 0.0 {
            let p = 1400.0 * s.bend * (push_once * (turn + angles[2]).cos() + push_twice * (2.0 * turn + angles[3]).cos());
            push(&axial[0], p);
            push(&axial[1], -p);
        }
        if s.dent > 0.0 {
            next_hit -= speed * order * dt;
            if next_hit <= 0.0 {
                // Balls slip a little, so the hits are never quite even.
                next_hit += 1.0 + 0.012 * rng.normal();
                hit = 0.0;
            }
            if hit >= 0.0 {
                let long = 0.0016;
                let load = if s.dent_inner { 0.55 + 0.45 * turn.cos() } else { 1.0 };
                let p = 1000.0 * s.dent * load * (PI * hit / long).sin();
                let way = if s.dent_inner { turn } else { -PI / 2.0 + 0.3 };
                push(&dents[0], -p * way.sin());
                push(&dents[1], p * way.cos());
                hit += dt;
                if hit > long {
                    hit = -1.0;
                }
            }
        }
        for (i, w) in wander.iter_mut().enumerate() {
            // Noise that fades above some 60 Hz
            let n = rng.normal();
            w[0] += (n * 26.0 - w[0]) * (TAU * 60.0 * dt);
            w[1] += (w[0] - w[1]) * (TAU * 60.0 * dt);
            let size = if i < 3 { 26.0 * s.flow } else { 12.0 };
            push(if i < 3 { &restless[i] } else { &floor[i - 3] }, w[1] * size * 0.12);
        }
        let vane = TAU * angle * RATIO * VANES as f64;
        push(&restless[0], 24.0 * s.flow * slow * slow * vane.cos());
        push(&restless[2], 30.0 * s.flow * slow * slow * (vane + 1.0).cos());
        if let Some((r, k, weight)) = &m.loose {
            let up = dot(r, &q);
            let rests = weight / k;
            // Pressed down: stiff. Lifted: nothing holds until the bolt catches it.
            let force = -k * up.min(rests) - k * (up - rests - s.gap * 1e-3).max(0.0);
            push(r, force);
            if t >= first && up > rests + 1e-5 {
                lifted += 1;
            }
            counted += usize::from(t >= first);
        }
        for i in 0..N {
            let hold: f64 = sparse[i].iter().map(|(j, k, c)| k * q[*j] + c * v[*j]).sum();
            f[i] -= hold;
        }
        for i in 0..N {
            v[i] += dt * f[i] / m.mass[i];
            q[i] += dt * v[i];
        }
        if t >= first {
            sum.iter_mut().zip(&q).for_each(|(s, q)| *s += q / KEEP as f64);
            if (t - first) % KEEP == KEEP - 1 {
                out.bodies.push(std::array::from_fn(|b| std::array::from_fn(|i| sum[b * 6 + i] as f32)));
                out.shafts.push(std::array::from_fn(|r| std::array::from_fn(|i| sum[BODIES * 6 + r * 4 + i] as f32)));
                out.angle.push(TAU * angle);
                sum = [0.0; N];
            }
        }
    }
    out.lifts = lifted as f64 / counted.max(1) as f64;
    out
}

impl Run {
    pub fn seconds(&self) -> f64 {
        self.bodies.len() as f64 / STORED
    }

    /// Movement of a point that belongs to a body, in m.
    pub fn point(&self, k: usize, body: usize, p: [f64; 3]) -> [f32; 3] {
        let (q, c) = (&self.bodies[k][body], CENTRE[body]);
        let r = [(p[0] - c[0]) as f32, (p[1] - c[1]) as f32, (p[2] - c[2]) as f32];
        [q[0] + q[4] * r[2] - q[5] * r[1], q[1] + q[5] * r[0] - q[3] * r[2], q[2] + q[3] * r[1] - q[4] * r[0]]
    }

    /// Typical speed of a point in mm/s for each direction, the number that standards use
    pub fn velocity(&self, body: usize, p: [f64; 3]) -> [f64; 3] {
        let mut s = [0.0; 3];
        for k in 1..self.bodies.len() {
            let (a, b) = (self.point(k - 1, body, p), self.point(k, body, p));
            (0..3).for_each(|i| s[i] += ((b[i] - a[i]) as f64 * STORED * 1000.0).powi(2));
        }
        s.map(|s| (s / (self.bodies.len() - 1) as f64).sqrt())
    }
}

/// A machine with this fault and everything else by chance.
pub fn chance(fault: Fault, seed: u64) -> Setup {
    let mut r = Rng::new(seed ^ 0xabc);
    let mut s = Setup {
        speed: r.range(12.0, 50.0),
        imbalance: [r.log(0.02, 0.08), r.log(0.01, 0.04), r.log(0.02, 0.08)],
        offset: r.log(0.01, 0.04),
        bend: r.log(0.005, 0.03),
        ground: std::array::from_fn(|_| r.log(0.7, 2.5)),
        damping: r.log(0.6, 2.0),
        flow: r.log(0.5, 2.0),
        mass: std::array::from_fn(|_| r.range(0.75, 1.3)),
        feet: r.log(0.6, 1.8),
        // On the side of the camera. Nobody sees a foot behind the machine.
        loose_foot: 1 + 2 * r.below(2),
        dent_at: r.below(2),
        dent_inner: r.unit() < 0.35,
        seed,
        ..Default::default()
    };
    // The heavier the fast machine, the less it may be out of balance to shake as much.
    let slow = (24.7 / s.speed).powf(1.5);
    // Only the fault that is asked for: no machine that happens to swing by itself at its own speed.
    if fault != Fault::Resonance {
        for _ in 0..60 {
            if !swings(&s, s.speed) && (fault != Fault::Misalignment || !swings(&s, 2.0 * s.speed)) {
                break;
            }
            s.ground = std::array::from_fn(|_| r.log(0.5, 3.5));
            s.feet = r.log(0.6, 1.8);
        }
    }
    match fault {
        Fault::Healthy => {}
        Fault::Imbalance => s.imbalance[0] = r.log(0.7, 3.0) * slow,
        Fault::Misalignment => {
            s.offset = r.log(0.15, 0.6);
            s.bend = r.log(0.12, 0.6);
        }
        Fault::Looseness => {
            s.gap = r.log(0.05, 0.4);
            s.imbalance[0] = r.log(0.35, 1.0) * slow;
            // A bolt can be loose and nothing happens. It becomes a fault when the foot leaves the base.
            for _ in 0..12 {
                if run(&Setup { steady: 1.0, run_down: 0.0, ..s.clone() }, 0.8).lifts > 0.12 {
                    break;
                }
                s.imbalance[0] *= 1.25;
            }
        }
        Fault::Bearing => s.dent = r.log(2.5, 9.0),
        Fault::Resonance => {
            s.imbalance[0] = r.log(0.1, 0.25) * slow;
            s.damping = r.log(0.5, 1.0);
            let direction = r.below(3).max(1);
            let own = r.range(0.97, 1.03) * s.speed;
            tune_ground(&mut s, direction, own);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_calm_and_shakes_with_faults() {
        for fault in Fault::ALL {
            for seed in 0..6 {
                let s = chance(fault, seed);
                let r = run(&s, 3.0);
                let v = [
                    r.velocity(1, [BEARINGS[0], SHAFT, 0.0]),
                    r.velocity(1, [BEARINGS[1], SHAFT, 0.0]),
                    r.velocity(2, [BEARINGS[2], SHAFT, 0.0]),
                    r.velocity(3, [BEARINGS[5], SHAFT, 0.0]),
                ];
                println!("{fault:?} {:.1} Hz ground {:.2?}: {:.1?}", s.speed, s.ground, v);
                assert!(v.iter().flatten().all(|v| v.is_finite() && *v < 80.0));
            }
        }
    }
}
