//! Every part of the machine as a 3D model, made from numbers.

mod coupling;
mod gearbox;
mod motor;
mod pump;
mod room;

use crate::mesh::*;
use crate::plan;
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, Vec3A, vec2, vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moves {
    /// Floor and walls
    Ground,
    /// 0 base, 1 motor, 2 gearbox, 3 pump
    Body(usize),
    /// 0 motor shaft, 1 gearbox in, 2 gearbox out, 3 pump
    Shaft(usize),
    /// The shaft between the two pairs of gears
    Middle,
    /// The cage of a bearing
    Cage(usize),
    /// A ball: bearing and number
    Ball(usize, usize),
}

/// What a part is made of. The numbers are known to the shader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Made {
    MotorPaint = 0,
    GearPaint = 1,
    PumpPaint = 2,
    BasePaint = 3,
    Steel = 4,
    Ground = 5,
    Copper = 6,
    Laminate = 7,
    Brass = 8,
    Rubber = 9,
    Zinc = 10,
    Concrete = 11,
    Floor = 12,
    Wall = 13,
    Guard = 14,
    Glass = 15,
    Label = 16,
    Aluminium = 17,
    Plastic = 18,
    Black = 19,
    Pipe = 20,
    Lamp = 21,
}

/// Which bigger thing a part belongs to: decides how it is taken apart, and what can be hidden.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Group {
    Room,
    Base,
    Motor,
    Coupling,
    Gearbox,
    Pump,
}

#[derive(Clone)]
pub struct Part {
    pub name: &'static str,
    pub mesh: usize,
    pub place: Affine3A,
    pub moves: Moves,
    pub made: Made,
    pub group: Group,
    /// Where it goes in the exploded view, in m
    pub apart: Vec3,
    /// Housing: opened by the cut and made clear in the x-ray view
    pub shell: bool,
    /// Which picture of the label sheet, 0 for none
    pub label: u32,
}

#[derive(Default)]
pub struct Machine {
    pub meshes: Vec<Mesh>,
    pub parts: Vec<Part>,
}

const S: f32 = plan::SHAFT as f32;
const TOP: f32 = plan::BASE_TOP as f32;

#[derive(Clone, Copy)]
struct Now {
    moves: Moves,
    made: Made,
    group: Group,
    apart: Vec3,
    shell: bool,
}

fn at(x: f32, y: f32, z: f32) -> Affine3A {
    Affine3A::from_translation(vec3(x, y, z))
}

/// Puts the x axis of a part along `to`.
fn facing(p: Vec3, to: Vec3) -> Affine3A {
    Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::X, to.normalize()), p)
}

/// Places around the shaft: (y, z) for an angle
fn around(r: f32, a: f32) -> Vec3 {
    vec3(0.0, r * a.cos(), r * a.sin())
}

fn mirror(m: Mesh) -> Mesh {
    m.map(Affine3A::from_mat3(Mat3::from_diagonal(vec3(-1.0, 1.0, 1.0))))
}

struct Bolts {
    head: usize,
    washer: usize,
    nut: usize,
    shank: usize,
    long: f32,
    /// Thickness of the washer, height of the nut
    thick: [f32; 2],
}

impl Machine {
    fn mesh(&mut self, m: Mesh) -> usize {
        self.meshes.push(m);
        self.meshes.len() - 1
    }

    fn put(&mut self, name: &'static str, mesh: usize, place: Affine3A, n: &Now) {
        self.parts.push(Part { name, mesh, place, moves: n.moves, made: n.made, group: n.group, apart: n.apart, shell: n.shell, label: 0 });
    }

    fn one(&mut self, name: &'static str, m: Mesh, p: Vec3, n: &Now) {
        let m = self.mesh(m);
        self.put(name, m, Affine3A::from_translation(p), n);
    }

    /// A thin plate with a picture from the label sheet
    fn label(&mut self, name: &'static str, size: Vec3, p: Vec3, n: &Now, picture: u32) {
        self.one(name, block(size, 0.0004), p, &Now { made: Made::Label, ..*n });
        self.parts.last_mut().unwrap().label = picture;
    }

    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| self.meshes[p.mesh].i.len() / 3).sum()
    }

    fn bolts(&mut self, d: f32, long: f32) -> Bolts {
        Bolts {
            head: self.mesh(bolt_head(d)),
            washer: self.mesh(washer(d)),
            nut: self.mesh(nut(d)),
            shank: self.mesh(thread(-long, 0.0, d)),
            long,
            thick: [d * 0.16, d * 0.8],
        }
    }

    /// A bolt whose head lies at `p` and looks along `to`. It moves out along `to` when taken apart.
    fn bolt(&mut self, b: &Bolts, p: Vec3, to: Vec3, out: f32, nut: bool, n: &Now) {
        let f = facing(p, to);
        let to = to.normalize();
        let [thick, high] = b.thick;
        let mut one = Now { made: Made::Zinc, apart: n.apart + to * out, shell: false, ..*n };
        self.put("Bolt", b.head, f * at(thick, 0.0, 0.0), &one);
        self.put("Bolt shank", b.shank, f * at(thick, 0.0, 0.0), &one);
        one.apart = n.apart + to * out * 0.7;
        self.put("Washer", b.washer, f, &one);
        if nut {
            one.apart = n.apart - to * out * 0.6;
            self.put("Nut", b.nut, f * at(-b.long + high * 1.4, 0.0, 0.0), &one);
        }
    }

    fn bearing(&mut self, k: usize, bore: f32, outer: f32, wide: f32, holder: usize, shaft: Moves, group: Group, apart: f32) {
        let x = plan::BEARINGS[k] as f32;
        let c = vec3(x, S, 0.0);
        let mid = (bore + outer) * 0.5;
        let r = (outer - bore) * 0.29;
        let h = wide * 0.5;
        let groove = |side: f32| (0..=12).map(move |i| -0.95 + 1.9 * i as f32 / 12.0).map(move |a: f32| (r * 1.03 * a.sin(), mid + side * r * 1.03 * a.cos()));
        let mut n = Now { moves: shaft, made: Made::Steel, group, apart: vec3(apart, 0.0, 0.0), shell: false };
        let edge = mid - r * 0.6;
        let p: Vec<(f32, f32)> = [(-h, bore), (-h, edge)].into_iter().chain(groove(-1.0)).chain([(h, edge), (h, bore)]).collect();
        self.one("Bearing inner ring", lathe(&p, 96), c, &n);
        n.moves = Moves::Body(holder);
        n.apart = vec3(apart * 1.12, 0.0, 0.0);
        let edge = mid + r * 0.6;
        let p: Vec<(f32, f32)> = [(-h, outer), (-h, edge)].into_iter().chain(groove(1.0)).chain([(h, edge), (h, outer)]).collect();
        self.one("Bearing outer ring", lathe(&p, 96), c, &n);
        let b = self.mesh(ball(r, 32));
        for i in 0..plan::BALLS as usize {
            n.moves = Moves::Ball(k, i);
            let a = TAU * i as f32 / plan::BALLS as f32;
            n.apart = vec3(apart, 0.0, 0.0) + around(0.25 * outer, a);
            self.put("Bearing ball", b, Affine3A::from_translation(c + around(mid, a)), &n);
        }
        n.moves = Moves::Cage(k);
        n.made = Made::Brass;
        for side in [-1.0f32, 1.0] {
            n.apart = vec3(apart * (1.0 + 0.10 * side), 0.0, 0.0);
            // A band that bulges around every ball
            let path: Vec<Vec3> = (0..=160)
                .map(|s| {
                    let a = TAU * s as f32 / 160.0;
                    let t = (a * plan::BALLS as f32 / TAU).rem_euclid(1.0);
                    let near = (t.min(1.0 - t) * TAU / plan::BALLS as f32 * mid / (r * 1.08)).min(1.0);
                    around(mid, a) + Vec3::X * side * (0.0008 + r * 1.08 * (1.0 - near * near).sqrt())
                })
                .collect();
            self.one("Bearing cage half", tube(&path, |_| r * 0.16, 6), c, &n);
        }
        n.moves = Moves::Body(holder);
        n.made = Made::Rubber;
        n.shell = true;
        for side in [-1.0f32, 1.0] {
            n.apart = vec3(apart * (1.0 + 0.2 * side), 0.0, 0.0);
            self.one("Bearing seal", ring(-0.0007, 0.0007, mid - r * 0.62, mid + r * 0.72, 72), c + Vec3::X * side * (h - 0.0012), &n);
        }
    }

    /// Feet of the gearbox and the pump
    fn feet(&mut self, x: f64, body: usize, group: Group, made: Made) {
        let n = Now { moves: Moves::Body(body), made, group, apart: Vec3::ZERO, shell: false };
        for side in [-1.0f32, 1.0] {
            let mut foot = block(vec3(0.36, 0.022, 0.064), 0.004);
            for k in [-0.09f32, 0.0, 0.09] {
                foot.add(&prism(&[vec2(0.008, -side * 0.030), vec2(0.060, -side * 0.030), vec2(0.008, side * 0.022)], &[], k - 0.005, k + 0.005, 0.001));
            }
            self.one("Foot", foot, vec3(x as f32, TOP + 0.017, side * plan::FOOT_Z as f32), &n);
        }
        for k in 0..4 {
            let p = foot_at(x, k);
            for s in 0..3 {
                self.one("Shim", block(vec3(0.05, 0.0018, 0.05), 0.0004), p + Vec3::Y * (0.001 + 0.002 * s as f32), &Now { made: Made::Steel, ..n });
            }
            let b = self.bolts(0.014, 0.075);
            self.bolt(&b, p + Vec3::Y * 0.028, Vec3::Y, 0.15, true, &n);
        }
    }
}

pub fn foot_at(x: f64, k: usize) -> Vec3 {
    let z = if k.is_multiple_of(2) { -plan::FOOT_Z } else { plan::FOOT_Z };
    vec3((x + if k < 2 { -plan::FOOT_X } else { plan::FOOT_X }) as f32, TOP, z as f32)
}

pub fn build() -> Machine {
    let mut m = Machine::default();
    m.room();
    m.base();
    m.motor();
    m.coupling();
    m.gearbox();
    m.pump();
    m
}

/// Where a part is after a movement of the machine. `turn` is the angle of the motor shaft.
#[derive(Clone)]
pub struct Pose {
    pub bodies: [Affine3A; 4],
    pub shafts: [[f32; 4]; 4],
    pub turn: f64,
}

impl Default for Pose {
    fn default() -> Self {
        Self { bodies: [Affine3A::IDENTITY; 4], shafts: [[0.0; 4]; 4], turn: 0.0 }
    }
}

fn holder(bearing: usize) -> usize {
    [1, 1, 2, 2, 3, 3][bearing]
}

impl Pose {
    /// `times` enlarges the movement, for the eye.
    pub fn of(run: &crate::sim::Run, second: f64, times: f32) -> Self {
        if run.bodies.is_empty() {
            return Self::default();
        }
        let at = (second * crate::sim::STORED).clamp(0.0, (run.bodies.len() - 1) as f64);
        let (k, f) = (at as usize, at.fract() as f32);
        let j = (k + 1).min(run.bodies.len() - 1);
        let mix = |a: f32, b: f32| (a + (b - a) * f) * times;
        let centre = [vec3(0.0, 0.22, 0.0), vec3(plan::MOTOR as f32, S, 0.0), vec3(plan::GEAR as f32, S, 0.0), vec3(plan::PUMP as f32, S, 0.0)];
        let bodies = std::array::from_fn(|b| {
            let q: [f32; 6] = std::array::from_fn(|i| mix(run.bodies[k][b][i], run.bodies[j][b][i]));
            Affine3A::from_translation(vec3(q[0], q[1], q[2]) + centre[b])
                * Affine3A::from_quat(Quat::from_scaled_axis(vec3(q[3], q[4], q[5])))
                * Affine3A::from_translation(-centre[b])
        });
        let shafts = std::array::from_fn(|r| std::array::from_fn(|i| mix(run.shafts[k][r][i], run.shafts[j][r][i])));
        Self { bodies, shafts, turn: run.angle[k] + (run.angle[j] - run.angle[k]) * f as f64 }
    }

    pub fn place(&self, moves: Moves) -> Affine3A {
        let axis = |y: f32, z: f32, a: f64| at(0.0, y, z) * Affine3A::from_rotation_x((a % std::f64::consts::TAU) as f32) * at(0.0, -y, -z);
        let speed = |k: usize| if k < 3 { 1.0 } else { plan::RATIO };
        match moves {
            Moves::Ground => Affine3A::IDENTITY,
            Moves::Body(b) => self.bodies[b],
            Moves::Shaft(r) => {
                let c = vec3([-0.60, 0.05, 0.22, 0.72][r], S, 0.0);
                let q = self.shafts[r];
                let lean = Affine3A::from_quat(Quat::from_scaled_axis(vec3(0.0, q[2], q[3])));
                // Along the shaft it goes with its housing
                let along = self.bodies[[1, 2, 2, 3][r]].transform_point3(c).x - c.x;
                Affine3A::from_translation(c + vec3(along, q[0], q[1]))
                    * lean
                    * Affine3A::from_translation(-c)
                    * axis(S, 0.0, self.turn * if r < 2 { 1.0 } else { plan::RATIO })
            }
            Moves::Middle => self.bodies[2] * axis(S, -gearbox::DROP, -self.turn * plan::TEETH[0] as f64 / plan::TEETH[1] as f64),
            Moves::Cage(k) => self.bodies[holder(k)] * axis(S, 0.0, self.turn * 0.3825 * speed(k)),
            Moves::Ball(k, i) => {
                let mid = [0.0325, 0.03625, 0.035, 0.035, 0.0335, 0.0335][k];
                let a = TAU * i as f32 / plan::BALLS as f32;
                self.place(Moves::Cage(k)) * axis(S + mid * a.cos(), mid * a.sin(), -self.turn * 2.0 * speed(k))
            }
        }
    }
}

/// Middle of a part, for lines and names in the picture
pub fn middle(m: &Machine, p: &Part) -> Vec3 {
    let (mut lo, mut hi) = (Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN));
    for v in &m.meshes[p.mesh].v {
        let q = p.place.transform_point3a(v.p.into());
        lo = lo.min(q);
        hi = hi.max(q);
    }
    ((lo + hi) * 0.5).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_rich_and_whole() {
        let m = build();
        let mut names: Vec<&str> = m.parts.iter().map(|p| p.name).collect();
        names.sort();
        names.dedup();
        println!("{} parts, {} shapes, {} kinds, {} triangles", m.parts.len(), m.meshes.len(), names.len(), m.triangles());
        for p in &m.parts {
            let q = &m.meshes[p.mesh];
            assert!(q.v.iter().all(|v| v.p.is_finite() && v.n.is_finite()), "{}", p.name);
            if q.volume() <= 0.0 {
                println!("{} is inside out: {}", p.name, q.volume());
            }
        }
        assert!(m.parts.len() > 1400);
    }
}
