use super::*;

const X: f32 = plan::MOTOR as f32;
const INNER: f32 = 0.108;
const LONG: f32 = 0.225;
const SHEETS: usize = 220;
const SLOTS: usize = 36;

fn on(made: Made, apart: Vec3, shell: bool) -> Now {
    Now { moves: Moves::Body(1), made, group: Group::Motor, apart, shell }
}

fn turning(made: Made, apart: Vec3) -> Now {
    Now { moves: Moves::Shaft(0), made, group: Group::Motor, apart, shell: false }
}

/// A line that repeats around the shaft: radius and angle, the angle as a part of one step
fn repeat(count: usize, one: &[(f32, f32)]) -> Vec<Vec2> {
    let step = TAU / count as f32;
    (0..count).flat_map(|k| one.iter().map(move |(r, a)| *r * Vec2::from_angle(step * (k as f32 + a)))).collect()
}

const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];

impl Machine {
    pub(super) fn motor(&mut self) {
        self.frame();
        self.stator();
        self.rotor();
        self.shields();
        self.fan();
        self.motor_feet();
        self.terminals();
    }

    fn frame(&mut self) {
        let lifted = vec3(0.0, 0.62, -0.10);
        // Cooling fins, left out where the feet and the terminal box are
        let (wall, tip, fins) = (0.117, 0.142, 52);
        let mut line = Vec::new();
        for k in 0..fins {
            let c = TAU * (k as f32 + 0.5) / fins as f32;
            let (side, up) = (c.sin().abs(), c.cos());
            let low = if up > 0.93 || (up < -0.55 && side > 0.35 && side < 0.8) { wall + 0.004 } else { tip };
            for (r, a) in [(wall, -0.024), (wall + 0.003, -0.017), (low, -0.0105), (low, 0.0105), (wall + 0.003, 0.017), (wall, 0.024)] {
                line.push(r * Vec2::from_angle(c + a));
            }
        }
        self.one("Motor frame", prism(&line, &[circle(INNER, 96)], -0.19, 0.19, 0.0015), vec3(X, S, 0.0), &on(Made::MotorPaint, lifted, true));
        let eye: Vec<Vec3> = (0..=48).map(|k| TAU * k as f32 / 48.0).map(|a| vec3(0.0, 0.030 + 0.018 * a.cos(), 0.018 * a.sin())).collect();
        let eye = tube(&eye, |_| 0.0052, 12).with(rod(-0.004, 0.010, 0.013, 24).along(Vec3::Y));
        self.one("Lifting eye", eye, vec3(X - 0.10, S + 0.124, 0.0), &on(Made::Zinc, lifted + Vec3::Y * 0.14, false));
        let plate = vec3(X - 0.05, S + 0.02, 0.0);
        self.one("Plate holder", block(vec3(0.112, 0.068, 0.016), 0.002), plate + Vec3::Z * 0.1355, &on(Made::MotorPaint, lifted + Vec3::Z * 0.05, true));
        let shown = on(Made::Label, lifted + Vec3::Z * 0.18, false);
        self.label("Name plate", vec3(0.105, 0.062, 0.0014), plate + Vec3::Z * 0.1445, &shown, 1);
        self.label("Turn arrow", vec3(0.07, 0.026, 0.001), vec3(X + 0.115, S + 0.02, 0.1435), &shown, 2);
        let rivet = self.mesh(ball(0.0024, 14));
        for (sx, sy) in CORNERS {
            self.put(
                "Rivet",
                rivet,
                Affine3A::from_translation(plate + vec3(sx * 0.048, sy * 0.027, 0.1452)),
                &on(Made::Steel, lifted + Vec3::Z * 0.21, false),
            );
        }
    }

    fn stator(&mut self) {
        let away = Vec3::Z * 0.42;
        let hole = repeat(
            SLOTS,
            &[
                (0.0665, -0.40),
                (0.0665, -0.10),
                (0.069, -0.10),
                (0.071, -0.26),
                (0.088, -0.24),
                (0.090, -0.1),
                (0.090, 0.1),
                (0.088, 0.24),
                (0.071, 0.26),
                (0.069, 0.10),
                (0.0665, 0.10),
                (0.0665, 0.40),
            ],
        );
        let step = LONG / SHEETS as f32;
        let m = self.mesh(prism(&circle(INNER - 0.0004, 96), &[hole], 0.0, step * 0.80, 0.0));
        for k in 0..SHEETS {
            let t = k as f32 / (SHEETS - 1) as f32 - 0.5;
            self.put("Stator sheet", m, at(X + t * (LONG - step), S, 0.0), &on(Made::Laminate, away + Vec3::X * t * 0.20, true));
        }
        // Each coil lies in two slots and bends around the ends.
        let span = 8.0 * TAU / SLOTS as f32;
        let p = |x: f32, r: f32, a: f32| around(r, a) + Vec3::X * x;
        let mut coil = Mesh::default();
        for w in 0..10 {
            let (row, col) = ((w / 2) as f32, (w % 2) as f32);
            let r = 0.0735 + 0.0031 * row;
            let shift = (col - 0.5) * 0.0036 / r;
            let half = LONG * 0.5 + 0.004;
            let mut path = Vec::new();
            for (dir, a0, a1) in [(1.0f32, 0.0, span), (-1.0, span, 0.0)] {
                path.push(p(-dir * half * 0.98, r, a0 + shift));
                path.push(p(dir * half * 0.98, r, a0 + shift));
                for k in 1..12 {
                    let t = k as f32 / 12.0;
                    let lift = (PI * t).sin();
                    path.push(p(
                        dir * (half + (0.022 + 0.0032 * row) * lift.powf(0.55)),
                        r + 0.012 * (t - 0.2).clamp(0.0, 0.6) * lift,
                        a0 + (a1 - a0) * t + shift,
                    ));
                }
            }
            path.push(p(-half * 0.98, r, shift));
            coil.add(&tube(&path, |_| 0.00148, 7));
        }
        let m = self.mesh(coil);
        for k in 0..SLOTS {
            let a = TAU * k as f32 / SLOTS as f32;
            self.put("Winding coil", m, at(X, S, 0.0) * Affine3A::from_rotation_x(a), &on(Made::Copper, away + around(0.05, a + span * 0.5), true));
        }
        let tie = self.mesh(tube(&(0..=40).map(|k| around(0.0868, TAU * k as f32 / 40.0)).collect::<Vec<_>>(), |_| 0.0013, 6));
        for side in [-1.0f32, 1.0] {
            for k in 0..3 {
                self.put("Winding tie", tie, at(X + side * (0.128 + 0.006 * k as f32), S, 0.0), &on(Made::Plastic, away + Vec3::X * side * 0.03, true));
            }
        }
    }

    fn rotor(&mut self) {
        let gone = Vec3::Z * 0.92;
        let bars = 28;
        let skew = TAU / bars as f32;
        let one = [
            (0.0655, -0.45),
            (0.0655, -0.09),
            (0.064, -0.09),
            (0.062, -0.27),
            (0.052, -0.16),
            (0.052, 0.16),
            (0.062, 0.27),
            (0.064, 0.09),
            (0.0655, 0.09),
            (0.0655, 0.45),
        ];
        let step = LONG / SHEETS as f32;
        let m = self.mesh(prism(&repeat(bars, &one), &[circle(0.0245, 40)], 0.0, step * 0.80, 0.0));
        for k in 0..SHEETS {
            let t = k as f32 / (SHEETS - 1) as f32 - 0.5;
            self.put(
                "Rotor sheet",
                m,
                at(X + t * (LONG - step), S, 0.0) * Affine3A::from_rotation_x(t * skew),
                &turning(Made::Laminate, gone + Vec3::X * t * 0.12),
            );
        }
        let bar: Vec<Vec3> = (0..=8).map(|k| k as f32 / 8.0 - 0.5).map(|t| around(0.0575, t * skew) + Vec3::X * t * LONG).collect();
        let bar = self.mesh(tube(&bar, |_| 0.0031, 8));
        for k in 0..bars {
            let a = skew * k as f32;
            self.put("Rotor bar", bar, at(X, S, 0.0) * Affine3A::from_rotation_x(a), &turning(Made::Aluminium, gone + around(0.035, a)));
        }
        let mut end = ring(-0.006, 0.006, 0.040, 0.0650, 72);
        for k in 0..12 {
            end.add(&block(vec3(0.018, 0.018, 0.0035), 0.001).at(0.013, 0.052, 0.0).turn_x(TAU * k as f32 / 12.0));
        }
        let m = self.mesh(end);
        for side in [-1.0f32, 1.0] {
            let turn = if side < 0.0 { Affine3A::from_rotation_y(PI) } else { Affine3A::IDENTITY };
            self.put("Rotor end ring", m, at(X + side * (LONG * 0.5 + 0.006), S, 0.0) * turn, &turning(Made::Aluminium, gone + Vec3::X * side * 0.10));
        }
        let (b0, b1) = (plan::BEARINGS[0] as f32 - X, plan::BEARINGS[1] as f32 - X);
        #[rustfmt::skip]
        let shaft = [(b0 - 0.095, 0.0), (b0 - 0.095, 0.015), (b0 - 0.093, 0.017), (b0 - 0.014, 0.017), (b0 - 0.014, 0.0200), (b0 + 0.014, 0.0200), (b0 + 0.014, 0.0235), (-0.12, 0.0235), (-0.12, 0.0245),
            (0.12, 0.0245), (0.12, 0.0235), (b1 - 0.014, 0.0235), (b1 - 0.014, 0.0225), (b1 + 0.016, 0.0225), (b1 + 0.016, 0.0190), (0.385, 0.0190), (0.388, 0.0165), (0.388, 0.0)];
        self.one("Motor shaft", lathe(&shaft, 64), vec3(X, S, 0.0), &turning(Made::Steel, gone));
        self.one("Key", block(vec3(0.05, 0.008, 0.010), 0.001), vec3(X + 0.355, S + 0.019, 0.0), &turning(Made::Steel, gone + Vec3::Y * 0.05));
        self.bearing(0, 0.0200, 0.0450, 0.024, 1, Moves::Shaft(0), Group::Motor, -0.42);
        self.bearing(1, 0.0225, 0.0500, 0.026, 1, Moves::Shaft(0), Group::Motor, 0.0);
    }

    fn shields(&mut self) {
        for (side, k, out) in [(-1.0f32, 0, 0.045f32), (1.0, 1, 0.050)] {
            let edge = 0.19;
            let hub = (plan::BEARINGS[k] as f32 - X).abs();
            #[rustfmt::skip]
            let p = [(edge - 0.012, INNER - 0.0002), (edge - 0.012, INNER - 0.010), (edge + 0.010, INNER - 0.012), (hub - 0.018, out + 0.012), (hub - 0.018, out), (hub + 0.015, out), (hub + 0.015, 0.026),
                (hub + 0.021, 0.026), (hub + 0.021, out + 0.012), (hub + 0.004, out + 0.019), (edge + 0.021, 0.106), (edge + 0.018, 0.1255), (edge + 0.0005, 0.1265), (edge + 0.0005, INNER - 0.0002)];
            let mut shield = lathe(&p, 96);
            for k in 0..8 {
                let rib = [vec2(0.060, -0.004), vec2(0.108, -0.004), vec2(0.108, 0.004), vec2(0.060, 0.004)];
                shield.add(&prism(&rib, &[], edge + 0.004, hub + 0.012, 0.001).turn_x(TAU * (k as f32 + 0.5) / 8.0));
            }
            let quarter = |k: i32| PI * 0.25 + PI * 0.5 * k as f32;
            for k in 0..4 {
                shield.add(&rod(edge + 0.0005, edge + 0.021, 0.012, 24).at(0.0, 0.125, 0.0).turn_x(quarter(k)));
            }
            let shield = if side < 0.0 { mirror(shield) } else { shield };
            let away = Vec3::X * side * if side < 0.0 { 0.30 } else { 0.08 };
            self.one("End shield", shield, vec3(X, S, 0.0), &on(Made::MotorPaint, away, true));
            let n = on(Made::Zinc, away, false);
            let b = self.bolts(0.008, 0.045);
            for k in 0..4 {
                self.bolt(&b, vec3(X + side * (edge + 0.021), S, 0.0) + around(0.125, quarter(k)), Vec3::X * side, 0.07, false, &n);
            }
            let b = self.bolts(0.005, 0.02);
            for k in 0..3 {
                self.bolt(&b, vec3(X + side * (hub + 0.021), S, 0.0) + around(out - 0.008, TAU * k as f32 / 3.0), Vec3::X * side, 0.05, false, &n);
            }
            self.one("Shaft seal", ring(-0.004, 0.004, 0.0196, 0.0262, 48), vec3(X + side * (hub + 0.0165), S, 0.0), &on(Made::Rubber, away * 1.15, false));
        }
    }

    fn fan(&mut self) {
        let b0 = plan::BEARINGS[0] as f32 - X;
        let fx = b0 - 0.062;
        let mut fan = lathe(&[(-0.02, 0.0172), (-0.02, 0.030), (0.02, 0.034), (0.02, 0.0172)], 48)
            .with(lathe(&[(0.014, 0.030), (0.014, 0.100), (0.017, 0.100), (0.020, 0.030)], 64));
        for k in 0..9 {
            let blade = [vec2(0.030, -0.0014), vec2(0.104, -0.0014), vec2(0.104, 0.0014), vec2(0.030, 0.0014)];
            fan.add(&prism(&blade, &[], -0.022, 0.016, 0.0004).turn_x(TAU * k as f32 / 9.0));
        }
        self.one("Cooling fan", fan, vec3(X + fx, S, 0.0), &turning(Made::Plastic, Vec3::X * -0.58));
        self.one("Fan clamp", ring(-0.003, 0.003, 0.017, 0.022, 36), vec3(X + fx - 0.024, S, 0.0), &turning(Made::Steel, Vec3::X * -0.64));
        let (c0, c1) = (-0.182, b0 - 0.112);
        #[rustfmt::skip]
        let p = [(c0, 0.1432), (c0, 0.1450), (c1 + 0.012, 0.1450), (c1 + 0.003, 0.140), (c1, 0.128), (c1, 0.120), (c1 + 0.0018, 0.120), (c1 + 0.0018, 0.1275), (c1 + 0.0048, 0.1385), (c1 + 0.0125, 0.1432)];
        let mut cover = lathe(&p, 128);
        for k in 0..12 {
            let r = 0.012 + 0.0098 * k as f32;
            cover.add(&tube(&(0..=64).map(|s| around(r, TAU * s as f32 / 64.0) + Vec3::X * (c1 + 0.001)).collect::<Vec<_>>(), |_| 0.0013, 6));
            let a = TAU * k as f32 / 12.0;
            cover.add(&tube(&[around(0.010, a) + Vec3::X * (c1 + 0.0024), around(0.124, a) + Vec3::X * (c1 + 0.0024)], |_| 0.0015, 6));
        }
        let away = Vec3::X * -0.82;
        self.one("Fan cover", cover, vec3(X, S, 0.0), &on(Made::MotorPaint, away, true));
        let b = self.bolts(0.005, 0.012);
        for k in 0..4 {
            let a = PI * 0.25 + PI * 0.5 * k as f32;
            self.bolt(&b, vec3(X + c0 - 0.012, S, 0.0) + around(0.145, a), around(1.0, a), 0.06, false, &on(Made::Zinc, away, false));
        }
    }

    fn motor_feet(&mut self) {
        let b = self.bolts(0.014, 0.075);
        let shim = self.mesh(block(vec3(0.055, 0.0018, 0.05), 0.0004));
        for k in 0..4 {
            let p = foot_at(plan::MOTOR, k);
            let side = p.z.signum();
            let c = |y: f32, z: f32| vec2(TOP + y - S, side * z);
            // From the frame down to the pad
            let line = [c(0.006, 0.165), c(0.006, 0.060), c(0.030, 0.052), c(0.085, 0.070), c(0.096, 0.094), c(0.026, 0.118), c(0.026, 0.165)];
            self.one("Motor foot", prism(&line, &[], -0.03, 0.03, 0.0015), vec3(p.x, S, 0.0), &on(Made::MotorPaint, vec3(0.0, 0.62, -0.10), true));
            for s in 0..3 {
                self.put(
                    "Shim",
                    shim,
                    Affine3A::from_translation(p + Vec3::Y * (0.001 + 0.002 * s as f32)),
                    &on(Made::Steel, Vec3::Y * (0.03 + 0.025 * s as f32), false),
                );
            }
            self.bolt(&b, p + Vec3::Y * 0.026, Vec3::Y, 0.17, true, &on(Made::Zinc, Vec3::ZERO, false));
        }
    }

    fn terminals(&mut self) {
        let up = vec3(0.0, 0.85, -0.10);
        let c = vec3(X + 0.055, S, 0.0);
        let shell = prism(&rounded(Vec2::ZERO, vec2(0.062, 0.120), 0.012, 5), &[rounded(vec2(0.004, 0.0), vec2(0.056, 0.110), 0.009, 5)], -0.075, 0.075, 0.002);
        let side = |x: f32| block(vec3(0.006, 0.058, 0.116), 0.002).at(x, 0.0, 0.0);
        let shell = shell.with(block(vec3(0.15, 0.006, 0.12), 0.002).at(0.0, -0.028, 0.0)).with(side(-0.073)).with(side(0.073));
        self.one("Terminal box", shell, c + Vec3::Y * 0.166, &on(Made::MotorPaint, up * 0.86, true));
        let lid = up + Vec3::Y * 0.09;
        self.one("Terminal box lid", block(vec3(0.158, 0.010, 0.128), 0.004), c + Vec3::Y * 0.203, &on(Made::MotorPaint, lid, true));
        self.one("Lid gasket", block(vec3(0.152, 0.002, 0.122), 0.0008), c + Vec3::Y * 0.1975, &on(Made::Rubber, up + Vec3::Y * 0.05, true));
        self.one("Terminal board", block(vec3(0.085, 0.010, 0.055), 0.002), c + Vec3::Y * 0.150, &on(Made::Black, up, false));
        let post = self.mesh(thread(0.0, 0.022, 0.005));
        let tiny = self.mesh(nut(0.005));
        for k in 0..6 {
            let p = c + vec3(-0.028 + 0.028 * (k % 3) as f32, 0.155, if k < 3 { -0.014 } else { 0.014 });
            self.put("Terminal post", post, facing(p, Vec3::Y), &on(Made::Brass, up + Vec3::Y * 0.02, false));
            for j in 0..2 {
                self.put(
                    "Terminal nut",
                    tiny,
                    facing(p + Vec3::Y * (0.004 + 0.007 * j as f32), Vec3::Y),
                    &on(Made::Brass, up + Vec3::Y * (0.035 + 0.015 * j as f32), false),
                );
            }
        }
        for k in 0..3 {
            let px = -0.028 + 0.028 * k as f32;
            self.one("Bridge", block(vec3(0.009, 0.0016, 0.040), 0.0005), c + vec3(px, 0.1585, 0.0), &on(Made::Copper, up + Vec3::Y * 0.028, false));
            let path = curve(&[vec3(px, 0.161, 0.014), vec3(px, 0.175, 0.026), vec3(-0.02, 0.168, 0.040), vec3(-0.035, 0.166, 0.062)], 8);
            self.one("Wire", tube(&path, |_| 0.0026, 10), c, &on([Made::Black, Made::Guard, Made::Rubber][k], up + Vec3::Y * 0.03, false));
        }
        let b = self.bolts(0.005, 0.016);
        for (sx, sz) in CORNERS {
            self.bolt(&b, c + vec3(sx * 0.070, 0.208, sz * 0.055), Vec3::Y, 0.07, false, &on(Made::Zinc, lid, false));
        }
        let gland = c + vec3(-0.035, 0.166, 0.0);
        let hex: Vec<Vec2> = (0..6).map(|k| 0.016 * Vec2::from_angle(TAU * k as f32 / 6.0)).collect();
        let body = prism(&hex, &[circle(0.0095, 24)], 0.0, 0.012, 0.001)
            .with(lathe(&[(0.012, 0.0095), (0.012, 0.0145), (0.026, 0.0135), (0.030, 0.0115), (0.030, 0.0095)], 32));
        self.one("Cable gland", body.along(Vec3::Z), gland + Vec3::Z * 0.061, &on(Made::Brass, up * 0.86 + Vec3::Z * 0.06, false));
        let start = gland + Vec3::Z * 0.060;
        #[rustfmt::skip]
        let path = curve(&[start, gland + Vec3::Z * 0.105, gland + vec3(-0.05, 0.0, 0.150), gland + vec3(-0.17, -0.02, 0.165), gland + vec3(-0.33, -0.06, 0.19),
            vec3(X - 0.46, 0.30, 0.27), vec3(X - 0.52, 0.10, 0.36), vec3(X - 0.66, 0.012, 0.42), vec3(X - 1.3, 0.012, 0.46)], 14);
        self.one("Motor cable", tube(&path, |_| 0.0092, 14).flex(|p| (p - start).length() / 0.5), Vec3::ZERO, &on(Made::Rubber, Vec3::ZERO, false));
    }
}
