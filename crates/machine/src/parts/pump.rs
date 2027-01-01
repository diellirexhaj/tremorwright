use super::*;

const X: f32 = plan::PUMP as f32;
const WHEEL: f32 = 0.895;

fn on(made: Made, apart: Vec3, shell: bool) -> Now {
    Now { moves: Moves::Body(3), made, group: Group::Pump, apart, shell }
}

fn turn(made: Made, apart: Vec3) -> Now {
    Now { moves: Moves::Shaft(3), made, group: Group::Pump, apart, shell: false }
}

fn flange(r: f32, hole: f32, thick: f32) -> Mesh {
    lathe(&[(0.0, hole), (0.0, r - 0.002), (0.002, r), (thick - 0.002, r), (thick, r - 0.002), (thick, hole)], 72)
}

/// A pipe with enough steps that it can bend with the pump
fn pipe(points: &[Vec3], bend: f32, r: f32, free: f32) -> Mesh {
    let run = bent(points, bend, 14);
    let mut dense = Vec::new();
    for w in run.windows(2) {
        let k = ((w[1] - w[0]).length() / 0.02).ceil().max(1.0) as usize;
        dense.extend((0..k).map(|i| w[0].lerp(w[1], i as f32 / k as f32)));
    }
    dense.push(run[run.len() - 1]);
    let from = points[0];
    tube(&dense, |_| r, 40).flex(move |p| (p - from).length() / free)
}

impl Machine {
    pub(super) fn pump(&mut self) {
        let away = Vec3::X * 0.30;
        // Volute: a pipe that grows on its way around the wheel, then leaves upwards on the front side
        let steps = 96;
        let grow = |t: f32| 0.017 + 0.024 * t;
        let mut path: Vec<Vec3> = (0..=steps)
            .map(|k| k as f32 / steps as f32)
            .map(|t| {
                let a = 0.35 + t * (TAU - 0.35);
                let r = 0.108 + grow(t);
                vec3(0.0, r * a.sin(), r * a.cos())
            })
            .collect();
        let z = path[steps].z + 0.006;
        path.extend([vec3(0.0, 0.05, z - 0.002), vec3(0.0, 0.10, z), vec3(0.0, 0.205, z)]);
        let total = (path.len() - 1) as f32;
        let casing = tube(&path, |t| grow((t * total / steps as f32).min(1.0)), 28);
        #[rustfmt::skip]
        let body = lathe(&[(-0.034, 0.052), (-0.034, 0.118), (-0.024, 0.126), (0.024, 0.126), (0.034, 0.118), (0.034, 0.048), (0.022, 0.048), (0.022, 0.112), (-0.022, 0.112), (-0.022, 0.052)], 96);
        let throat = lathe(&[(0.022, 0.036), (0.022, 0.050), (0.040, 0.050), (0.110, 0.047), (0.110, 0.036)], 64);
        self.one("Pump casing", casing.with(body).with(throat), vec3(WHEEL, S, 0.0), &on(Made::PumpPaint, away, true));

        let sx = WHEEL + 0.110;
        let far = on(Made::Pipe, away * 1.7, false);
        self.one("Suction flange", flange(0.082, 0.036, 0.016), vec3(sx, S, 0.0), &on(Made::PumpPaint, away, true));
        self.one("Gasket", ring(0.0, 0.0025, 0.038, 0.062, 60), vec3(sx + 0.016, S, 0.0), &on(Made::Rubber, away * 1.35, false));
        self.one("Pipe flange", flange(0.082, 0.040, 0.016), vec3(sx + 0.0185, S, 0.0), &far);
        let b = self.bolts(0.011, 0.058);
        for k in 0..8 {
            self.bolt(&b, vec3(sx + 0.0345, S, 0.0) + around(0.069, TAU * (k as f32 + 0.5) / 8.0), Vec3::X, 0.09, true, &on(Made::Zinc, away * 1.35, false));
        }
        self.one("Suction pipe", pipe(&[vec3(sx + 0.030, S, 0.0), vec3(1.42, S, 0.0), vec3(1.42, -0.02, 0.0)], 0.10, 0.043, 0.40), Vec3::ZERO, &far);

        let out = vec3(WHEEL, S + 0.205, z);
        let high = on(Made::Pipe, away + Vec3::Y * 0.17, false);
        self.one("Pressure flange", flange(0.070, 0.030, 0.015).along(Vec3::Y), out, &on(Made::PumpPaint, away, true));
        self.one("Gasket", ring(0.0, 0.0025, 0.034, 0.054, 60).along(Vec3::Y), out + Vec3::Y * 0.015, &on(Made::Rubber, away + Vec3::Y * 0.08, false));
        self.one("Pipe flange", flange(0.070, 0.034, 0.015).along(Vec3::Y), out + Vec3::Y * 0.0175, &high);
        let b = self.bolts(0.010, 0.052);
        for k in 0..8 {
            let a = TAU * (k as f32 + 0.5) / 8.0;
            self.bolt(&b, out + vec3(0.056 * a.cos(), 0.0325, 0.056 * a.sin()), Vec3::Y, 0.08, true, &on(Made::Zinc, away + Vec3::Y * 0.08, false));
        }
        self.one("Pressure pipe", pipe(&[out + Vec3::Y * 0.030, vec3(out.x, 1.18, z), vec3(out.x, 1.18, -0.92)], 0.11, 0.036, 0.45), Vec3::ZERO, &high);
        self.wheel();
        self.bracket();
        self.gauge(out + vec3(0.0, 0.17, 0.034), &high);
        self.feet(plan::PUMP, 3, Group::Pump, Made::PumpPaint);
        self.one(
            "Oil bottle",
            lathe(&[(0.0, 0.0), (0.0, 0.010), (0.010, 0.010), (0.014, 0.019), (0.052, 0.019), (0.058, 0.014), (0.060, 0.0)], 36).along(Vec3::Y),
            vec3(X - 0.115, S + 0.066, 0.0),
            &on(Made::Glass, Vec3::Y * 0.66, false),
        );
        self.one("Plate holder", block(vec3(0.076, 0.062, 0.003), 0.0006), vec3(X - 0.04, TOP + 0.045, 0.1605), &on(Made::PumpPaint, Vec3::Z * 0.07, false));
        self.label("Name plate", vec3(0.07, 0.035, 0.0012), vec3(X - 0.04, TOP + 0.052, 0.163), &on(Made::Label, Vec3::Z * 0.10, false), 5);
    }

    fn wheel(&mut self) {
        let gone = vec3(0.16, 0.0, 0.42);
        let c = vec3(WHEEL, S, 0.0);
        self.one(
            "Impeller back disc",
            lathe(&[(-0.016, 0.0125), (-0.016, 0.104), (-0.0125, 0.104), (-0.0105, 0.030), (0.012, 0.024), (0.012, 0.0125)], 80),
            c,
            &turn(Made::Brass, gone),
        );
        #[rustfmt::skip]
        self.one("Impeller front disc", lathe(&[(0.0055, 0.104), (0.0090, 0.104), (0.0145, 0.046), (0.024, 0.0400), (0.024, 0.0345), (0.0135, 0.0385), (0.0095, 0.046)], 80), c, &turn(Made::Brass, gone + Vec3::X * 0.09));
        let line = |t: f32, side: f32| {
            let r = 0.034 + 0.069 * t;
            r * Vec2::from_angle(-1.25 * t.powf(0.9) + side * 0.0022 / r)
        };
        let vane: Vec<Vec2> = (0..=14).map(|k| line(k as f32 / 14.0, 1.0)).chain((0..=14).rev().map(|k| line(k as f32 / 14.0, -1.0))).collect();
        let vane = self.mesh(prism(&vane, &[], -0.0125, 0.0085, 0.0));
        for k in 0..plan::VANES {
            let a = TAU * k as f32 / plan::VANES as f32;
            self.put(
                "Impeller vane",
                vane,
                Affine3A::from_translation(c) * Affine3A::from_rotation_x(a),
                &turn(Made::Brass, gone + Vec3::X * 0.045 + around(0.02, a)),
            );
        }
        self.one("Impeller nut", nut(0.018).with(rod(0.0, 0.018, 0.0088, 24)), c + Vec3::X * 0.012, &turn(Made::Steel, gone + Vec3::X * 0.15));
        self.one("Wear ring", ring(0.0145, 0.025, 0.0405, 0.0475, 60), c, &on(Made::Brass, gone + Vec3::X * 0.12, false));
        let (b4, b5) = (plan::BEARINGS[4] as f32 - X, plan::BEARINGS[5] as f32 - X);
        #[rustfmt::skip]
        let shaft = [(-0.305, 0.0), (-0.305, 0.0155), (-0.303, 0.0165), (b4 - 0.013, 0.0165), (b4 - 0.013, 0.0200), (b4 + 0.013, 0.0200), (b4 + 0.013, 0.0230), (b5 - 0.013, 0.0230), (b5 - 0.013, 0.0200),
            (b5 + 0.013, 0.0200), (b5 + 0.013, 0.0165), (0.078, 0.0165), (0.078, 0.0125), (0.108, 0.0125), (0.108, 0.0)];
        self.one("Pump shaft", lathe(&shaft, 56), vec3(X, S, 0.0), &turn(Made::Steel, Vec3::Z * 0.42));
        self.bearing(4, 0.0200, 0.0470, 0.022, 3, Moves::Shaft(3), Group::Pump, 0.0);
        self.bearing(5, 0.0200, 0.0470, 0.022, 3, Moves::Shaft(3), Group::Pump, 0.0);
        // Shaft seal with its spring
        let s = vec3(WHEEL - 0.075, S, 0.0);
        let seal = vec3(0.08, 0.0, 0.42);
        self.one("Seal seat", ring(-0.006, 0.006, 0.0175, 0.0320, 48), s + Vec3::X * 0.044, &on(Made::Concrete, seal + Vec3::X * 0.03, false));
        self.one("Seal face", ring(-0.005, 0.005, 0.0168, 0.0285, 48), s + Vec3::X * 0.033, &turn(Made::Black, seal + Vec3::X * 0.012));
        self.one("Seal spring", spring(0.0, 0.026, 0.0225, 0.0016, 5.5), s, &turn(Made::Steel, seal));
        self.one("Seal collar", ring(-0.008, 0.0, 0.0168, 0.0285, 48), s, &turn(Made::Steel, seal - Vec3::X * 0.015));
    }

    /// Holds the bearings and the casing
    fn bracket(&mut self) {
        let c = vec3(X, S, 0.0);
        let (l, r) = (plan::BEARINGS[4] as f32 - X - 0.022, plan::BEARINGS[5] as f32 - X + 0.020);
        #[rustfmt::skip]
        let mut frame = lathe(&[(l, 0.0472), (l, 0.066), (l + 0.004, 0.068), (l + 0.040, 0.068), (l + 0.052, 0.060), (r - 0.05, 0.060), (r - 0.036, 0.070), (r, 0.070), (r + 0.002, 0.0472)], 80);
        for k in 0..4 {
            let rib = [vec2(0.052, -0.005), vec2(0.082, -0.005), vec2(0.082, 0.005), vec2(0.052, 0.005)];
            frame.add(&prism(&rib, &[], l + 0.012, r - 0.005, 0.0015).turn_x(PI * 0.25 + PI * 0.5 * k as f32));
        }
        self.one("Bearing bracket", frame, c, &on(Made::PumpPaint, Vec3::Y * 0.52, true));
        let end = WHEEL - X;
        #[rustfmt::skip]
        let lantern = lathe(&[(r + 0.013, 0.050), (r + 0.013, 0.082), (r + 0.020, 0.084), (end - 0.046, 0.118), (end - 0.035, 0.122), (end - 0.035, 0.052), (end - 0.044, 0.052), (end - 0.044, 0.105), (r + 0.022, 0.072), (r + 0.022, 0.050)], 80);
        let away = vec3(0.10, 0.30, 0.0);
        self.one("Lantern", lantern, c, &on(Made::PumpPaint, away, true));
        let b = self.bolts(0.007, 0.03);
        for k in 0..10 {
            self.bolt(&b, vec3(WHEEL - 0.0365, S, 0.0) + around(0.1125, TAU * (k as f32 + 0.5) / 10.0), -Vec3::X, 0.05, false, &on(Made::Zinc, away, false));
        }
        for (p, side) in [(l, -1.0f32), (r + 0.002, 1.0)] {
            let cap = lathe(&[(0.0, 0.0235), (0.0, 0.064), (0.008, 0.064), (0.010, 0.060), (0.010, 0.034), (0.015, 0.031), (0.015, 0.0235)], 64);
            let away = vec3(side * 0.05, 0.52, 0.0);
            self.one("Bearing cover", if side < 0.0 { mirror(cap) } else { cap }, c + Vec3::X * p, &on(Made::PumpPaint, away, true));
            let b = self.bolts(0.005, 0.018);
            for k in 0..6 {
                self.bolt(
                    &b,
                    c + Vec3::X * (p + side * 0.0095) + around(0.052, TAU * k as f32 / 6.0),
                    Vec3::X * side,
                    0.03,
                    false,
                    &on(Made::Zinc, away, false),
                );
            }
        }
        for side in [-1.0f32, 1.0] {
            let leg = [vec2(TOP - S + 0.026, side * 0.115), vec2(TOP - S + 0.026, side * 0.150), vec2(-0.060, side * 0.062), vec2(-0.046, side * 0.036)];
            for px in [-0.12f32, 0.04] {
                self.one("Bracket leg", prism(&leg, &[], px - 0.008, px + 0.008, 0.0015), c, &on(Made::PumpPaint, Vec3::ZERO, false));
            }
        }
    }

    fn gauge(&mut self, g: Vec3, n: &Now) {
        self.one("Gauge pipe", tube(&bent(&[g, g + Vec3::Z * 0.045, g + vec3(0.0, 0.05, 0.045)], 0.014, 8), |_| 0.0055, 14), Vec3::ZERO, n);
        let dial = g + vec3(0.0, 0.088, 0.045);
        #[rustfmt::skip]
        let shell = lathe(&[(-0.014, 0.0), (-0.014, 0.036), (-0.010, 0.040), (0.014, 0.040), (0.016, 0.038), (0.016, 0.034), (0.006, 0.034), (0.006, 0.0)], 64);
        self.one("Gauge", shell.along(Vec3::Z), dial, &Now { made: Made::Steel, ..*n });
        self.one("Gauge face", prism(&circle(0.0338, 64), &[], 0.006, 0.0072, 0.0).along(Vec3::Z), dial, &Now { made: Made::Label, ..*n });
        self.parts.last_mut().unwrap().label = 4;
        self.one(
            "Gauge needle",
            block(vec3(0.0022, 0.030, 0.0010), 0.0002).at(0.0, 0.010, 0.0).map(Affine3A::from_rotation_z(-0.7)),
            dial + Vec3::Z * 0.0095,
            &Now { made: Made::Black, ..*n },
        );
        self.one("Gauge glass", rod(0.0125, 0.0145, 0.0342, 64).along(Vec3::Z), dial, &Now { made: Made::Glass, apart: n.apart + Vec3::Z * 0.05, ..*n });
    }
}
