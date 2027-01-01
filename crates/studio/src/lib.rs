//! Films of the virtual machine, with known truth. A film can be drawn picture by picture like a real one, or, much faster, only
//! the movement of the spots is calculated the way a camera would have seen it.

use glam::{Vec3, vec3};
use std::f64::consts::TAU;
use tremorwright_doctor as doctor;
use tremorwright_doctor::{Known, Role, Trace};
use tremorwright_engine::{
    clip::Clip,
    motion::Motion,
    video::{Job, nv12},
};
use tremorwright_machine::{
    parts::Pose,
    rng::Rng,
    sim::{Fault, Run, Setup},
};
use tremorwright_render::{Renderer, Shake, Shutter, View};

/// A place to measure: what it sits on, where, and which body it belongs to
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub role: Role,
    pub at: [f64; 3],
    pub body: usize,
}

/// Places that a person would choose too, all on the side that looks at the camera
pub const MARKS: [Mark; 7] = [
    Mark { role: Role::MotorFar, at: [-0.80, 0.46, 0.15], body: 1 },
    Mark { role: Role::MotorNear, at: [-0.42, 0.46, 0.14], body: 1 },
    Mark { role: Role::Driven, at: [0.06, 0.41, 0.12], body: 2 },
    Mark { role: Role::FootFar, at: [-0.77, 0.30, 0.16], body: 1 },
    Mark { role: Role::FootNear, at: [-0.47, 0.30, 0.16], body: 1 },
    Mark { role: Role::Base, at: [-0.77, 0.225, 0.226], body: 0 },
    Mark { role: Role::Base, at: [-0.47, 0.225, 0.226], body: 0 },
];

#[derive(Clone, Debug)]
pub struct Take {
    pub view: View,
    pub fps: f64,
    pub seconds: f64,
    /// Seconds that a picture is open, and from the first line to the last
    pub open: f64,
    pub readout: f64,
    /// Lamp flicker: strength and flashes each second
    pub lamp: [f32; 2],
    /// Shake of the hand, 0 for a tripod, 1 for a calm hand
    pub hand: f32,
    /// Noise of the sensor in steps of brightness
    pub noise: f32,
    pub seed: u64,
}

impl Default for Take {
    fn default() -> Self {
        Self { view: close(960, 540), fps: 60.0, seconds: 8.0, open: 1.0 / 1000.0, readout: 0.011, lamp: [0.03, 100.0], hand: 0.0, noise: 1.5, seed: 1 }
    }
}

/// The view that the app asks for: motor, coupling and the start of the driven machine fill the picture.
pub fn close(w: u32, h: u32) -> View {
    View {
        eye: vec3(-0.36, 0.66, 2.55),
        target: vec3(-0.36, 0.42, 0.0),
        tall: 18.5,
        roll: 0.022,
        size: [w, h],
        passes: 64,
        closed: true,
        edge: 0.0,
        bloom: 0.1,
        ..Default::default()
    }
}

/// So near that one bearing of the motor fills the picture: 0 at the fan, 1 at the coupling
pub fn near(bearing: usize, w: u32, h: u32) -> View {
    let x = [-0.80, -0.42][bearing];
    View { eye: vec3(x + 0.1, 0.52, 1.35), target: vec3(x, 0.44, 0.14), tall: 9.5, ..close(w, h) }
}

impl Take {
    /// The marks that this view shows
    pub fn marks(&self) -> Vec<Mark> {
        let [w, h] = self.view.size.map(|v| v as f32);
        let m = 0.03 * w;
        MARKS
            .into_iter()
            .filter(|k| {
                let [x, y] = self.mark(k);
                x > m && y > m && x < w - m && y < h - m
            })
            .collect()
    }

    pub fn shake(&self, t: f64) -> Shake {
        if self.hand == 0.0 {
            return Shake::default();
        }
        let mut r = Rng::new(self.seed ^ 0x5a5a);
        let mut wave = |size: f64| -> f32 {
            (0..5).map(|k| size / (1.0 + k as f64) * (TAU * (0.35 + 1.3 * k as f64 * r.range(0.7, 1.3)) * t + r.range(0.0, TAU)).sin()).sum::<f64>() as f32
                * self.hand
        };
        Shake { shift: [wave(0.0012), wave(0.0012)], lean: [wave(0.0008), wave(0.0008), wave(0.0009)] }
    }

    pub fn mark(&self, m: &Mark) -> [f32; 2] {
        self.view.project(Vec3::from(m.at.map(|v| v as f32)))
    }

    /// Millimetres for one pixel at the front of the motor
    pub fn scale(&self) -> f64 {
        let p = self.marks().first().unwrap_or(&MARKS[0]).at.map(|v| v as f32);
        let a = self.view.project(Vec3::from(p) - Vec3::X * 0.05);
        let b = self.view.project(Vec3::from(p) + Vec3::X * 0.05);
        100.0 / (b[0] - a[0]) as f64
    }

    pub fn known(&self, speed: f64) -> Known {
        Known { fps: self.fps, speed, open: self.open, scale: self.scale(), side: true, ..Default::default() }
    }

    pub fn pictures(&self) -> usize {
        (self.seconds * self.fps) as usize
    }

    /// Where a mark is in picture `k`, exactly, without the camera
    pub fn truth(&self, run: &Run, m: &Mark, k: usize) -> [f32; 2] {
        let row = self.mark(m)[1] as f64 / self.view.size[1] as f64;
        let mut s = [0.0; 2];
        const N: usize = 4;
        for i in 0..N {
            let t = k as f64 / self.fps + self.readout * row + self.open * (i as f64 + 0.5) / N as f64;
            let at = (t * tremorwright_machine::sim::STORED).min((run.bodies.len() - 2) as f64);
            let (a, b, f) = (run.point(at as usize, m.body, m.at), run.point(at as usize + 1, m.body, m.at), at.fract() as f32);
            let p = Vec3::from(m.at.map(|v| v as f32));
            // Large steps for the direction, because a pixel is coarse for this precision
            let d = Vec3::from_array(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f));
            let (p0, p1) = (self.view.project(p), self.view.project(p + d * 100.0));
            s = [s[0] + (p1[0] - p0[0]) / 100.0 / N as f32, s[1] + (p1[1] - p0[1]) / 100.0 / N as f32];
        }
        s
    }

    /// What measuring a film would give, without the film: the true movement and noise of this size in pixels.
    pub fn traces(&self, run: &Run, noise: f64) -> Vec<Trace> {
        let mut r = Rng::new(self.seed ^ 0x77);
        self.marks()
            .iter()
            .map(|m| Trace {
                role: m.role,
                at: self.mark(m),
                late: self.readout * self.mark(m)[1] as f64 / self.view.size[1] as f64,
                d: (0..self.pictures()).map(|k| self.truth(run, m, k).map(|v| v + (noise * r.normal()) as f32)).collect(),
            })
            .collect()
    }

    /// The same, but as rough as measured films really are. The numbers come from comparing drawn, compressed and measured films
    /// with their truth: small movement is measured too small, feet and frame are noisier than the motor, a hand makes everything
    /// noisier, and what the whole picture does slowly is taken for the hand.
    pub fn rough(&self, run: &Run, noise: f64) -> Vec<Trace> {
        let mut r = Rng::new(self.seed ^ 0x3117);
        let mut v = self.traces(run, 0.0);
        let n = self.pictures();
        let mean: Vec<[f32; 6]> = (0..n)
            .map(|k| {
                let s = v.iter().fold([0f32; 2], |s, t| [s[0] + t.d[k][0], s[1] + t.d[k][1]]);
                [s[0] / v.len() as f32, s[1] / v.len() as f32, 0.0, 0.0, 0.0, 0.0]
            })
            .collect();
        let near = self.view.tall < 12.0;
        let taken = if self.hand == 0.0 {
            0.0
        } else if near {
            r.range(0.6, 1.0)
        } else {
            r.range(0.0, 0.3)
        } as f32;
        let slow = if taken > 0.0 { tremorwright_engine::motion::slow_part(&mean, self.fps) } else { vec![[0.0; 6]; n] };
        let noise = noise * if self.hand > 0.0 { r.range(2.0, 3.5) } else { 1.0 } * self.view.size[0] as f64 / 960.0;
        let strength = r.range(0.65, 1.05);
        for t in &mut v {
            let (size, leak) = match t.role {
                Role::MotorFar | Role::MotorNear => ([0.0090, 0.0047], 0.0),
                Role::Driven => ([0.0062, 0.0065], 0.05),
                Role::FootFar | Role::FootNear => ([0.0130, 0.0110], 0.2),
                _ => ([0.0240, 0.0140], 0.2),
            };
            let gain: [f64; 2] = std::array::from_fn(|_| strength * r.range(0.8, 1.15));
            let leak = r.range(0.0, leak + 1e-6) as f32;
            let size = size.map(|s| s * noise * r.log(0.75, 1.35));
            // Pressing a film together bends small movement a little, which makes beats at multiples of the speed that nobody has
            let typical: [f32; 2] = std::array::from_fn(|i| (2.0 * t.d.iter().map(|d| d[i] * d[i]).sum::<f32>() / n as f32).sqrt().max(1e-6));
            let bend: [[f32; 2]; 2] = std::array::from_fn(|_| [0.08 * r.normal() as f32, 0.12 * r.normal() as f32]);
            for d in &mut t.d {
                *d = std::array::from_fn(|i| {
                    let x = (d[i] / typical[i]).clamp(-1.5, 1.5);
                    d[i] + typical[i] * (bend[i][0] * x * x + bend[i][1] * x * x * x)
                });
            }
            for (k, d) in t.d.iter_mut().enumerate() {
                *d = std::array::from_fn(|i| gain[i] as f32 * (d[i] * (1.0 - leak) + mean[k][i] * leak - taken * slow[k][i]) + (size[i] * r.normal()) as f32);
            }
        }
        v
    }

    pub fn film(&self, r: &mut Renderer, run: &Run, job: &Job) -> Clip {
        let [w, h] = self.view.size.map(|v| v as usize);
        let n = self.pictures();
        job.begin(n);
        let mut clip = Clip { name: "Virtual machine".into(), w, h, fps: self.fps, file_size: [w, h], ..Default::default() };
        let mut rng = Rng::new(self.seed ^ 0x99);
        // Enough grains that no pattern shows
        let grains: Vec<f32> = (0..(1 << 20) + w * h).map(|_| rng.normal() as f32 * self.noise).collect();
        r.glow(|_| 0.0);
        for k in 0..n {
            if job.stopped() {
                break;
            }
            let start = k as f64 / self.fps;
            r.draw(&self.view, Shutter { start, open: self.open, readout: self.readout, lamp: self.lamp }, &|t| (Pose::of(run, t, 1.0), self.shake(t)));
            let Ok(px) = r.read() else { break };
            let (mut y, uv) = nv12(&px, w, h);
            let from = rng.below(1 << 20);
            y.iter_mut().zip(&grains[from..]).for_each(|(y, g)| *y = (*y as f32 + g * (0.6 + *y as f32 / 250.0) + 0.5).clamp(0.0, 255.0) as u8);
            clip.times.push(start);
            clip.y.push(y.into());
            clip.uv.push(uv.into());
            job.step();
        }
        clip
    }

    /// Reads the spots from a measured film
    pub fn read(&self, m: &Motion) -> Vec<Trace> {
        self.marks()
            .iter()
            .map(|k| {
                let [x, y] = self.mark(k);
                let radius = self.view.size[0] as f32 * 0.026;
                Trace { role: k.role, at: [x, y], d: m.spot(x, y, radius), late: self.readout * y as f64 / self.view.size[1] as f64 }
            })
            .collect()
    }
}

pub fn same(f: Fault) -> doctor::Fault {
    doctor::Fault::ALL[Fault::ALL.iter().position(|g| *g == f).unwrap()]
}

/// The film that lies in the program: a foot of the motor is loose, and after five seconds somebody switches the pump off.
pub fn example() -> (Setup, Take, f64) {
    let mut s = tremorwright_machine::sim::chance(Fault::Looseness, 183);
    (s.steady, s.run_down) = (5.0, 7.0);
    let plate = 24.92;
    (s, Take { seconds: 9.0, seed: 21, ..Default::default() }, plate)
}

/// A machine and a film of it, all by chance. `plate` is what the name plate says about the speed.
pub fn chance(fault: Fault, seed: u64) -> (Setup, Take, f64, f64) {
    let mut s = tremorwright_machine::sim::chance(fault, seed);
    let mut r = Rng::new(seed ^ 0xf11);
    let fps = [29.97, 59.94, 59.94, 60.0, 119.88, 239.76][r.below(6)];
    let mut t = Take { fps, seed, readout: r.range(0.004, 0.02), ..Default::default() };
    t.open = r.log(1.0 / 3000.0, 1.0 / 300.0).min(0.7 / fps);
    let steady = r.range(5.0, 9.0);
    t.seconds = steady;
    s.steady = steady;
    if r.unit() < 0.55 {
        s.run_down = r.range(5.0, 10.0);
        t.seconds += s.run_down * r.range(0.6, 1.0);
    }
    match r.unit() {
        v if v < 0.3 => t.view = close(1280, 720),
        // Whoever looks for a bearing goes near it. Other faults are filmed that way too.
        v if v > 0.7 => t.view = near(s.dent_at, 960, 540),
        _ => {}
    }
    let plate = s.speed * r.range(0.985, 1.015);
    // Noise against that of an ordinary film
    let noise = r.log(0.6, 1.7);
    t.hand = f32::from(r.unit() < 0.25);
    (s, t, plate, noise)
}
