use super::*;

impl Machine {
    pub(super) fn coupling(&mut self) {
        self.join(plan::COUPLING as f32, [0, 1], [0.019, 0.0165], 1.0, 0.098);
        self.join(plan::SECOND as f32, [2, 3], [0.0185, 0.0165], 0.88, 0.072);
    }

    /// Two hubs, two packs of thin steel discs that bend instead of the shafts, and a guard made of wire
    fn join(&mut self, x: f32, shafts: [usize; 2], bores: [f32; 2], big: f32, wide: f32) {
        let group = Group::Coupling;
        let gap = 0.026 * big;
        let c = vec3(x, S, 0.0);
        let out = Vec3::Z * 0.30;
        let mut line = Vec::new();
        for k in 0..72 {
            let a = TAU * k as f32 / 72.0;
            line.push((0.0525 + 0.0045 * (8.0 * a).cos()) * big * Vec2::from_angle(a));
        }
        let disc = self.mesh(prism(&line, &[circle(0.026 * big, 48)], -0.0002, 0.0002, 0.0));
        let b = self.bolts(0.007 * big, 0.034 * big);
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let bore = bores[i];
            let n = |made, apart| Now { moves: Moves::Shaft(shafts[i]), made, group, apart, shell: false };
            let away = out + Vec3::X * side * 0.02;
            #[rustfmt::skip]
            let hub = lathe(&[(gap, bore), (gap, 0.058 * big), (gap + 0.002, 0.060 * big), (gap + 0.011, 0.060 * big), (gap + 0.013, 0.058 * big), (gap + 0.013, 0.036 * big),
                (gap + 0.050, 0.034 * big), (gap + 0.052, 0.032 * big), (gap + 0.052, bore)], 72);
            self.one("Coupling hub", if side < 0.0 { mirror(hub) } else { hub }, c, &n(Made::Ground, away + Vec3::X * side * 0.05));
            self.one(
                "Set screw",
                socket_screw(0.005).along(Vec3::Y),
                c + vec3(side * (gap + 0.032), 0.0335 * big - 0.003, 0.0),
                &n(Made::Black, away + vec3(side * 0.05, 0.05, 0.0)),
            );
            for k in 0..10 {
                self.put(
                    "Coupling disc",
                    disc,
                    at(x + side * (gap - 0.007 + 0.00055 * k as f32), S, 0.0),
                    &n(Made::Steel, away + Vec3::X * side * (0.012 + 0.0022 * k as f32)),
                );
            }
            for k in 0..8 {
                let outer = k % 2 == 0;
                let px = side * if outer { gap + 0.013 } else { gap - 0.0125 };
                let to = Vec3::X * side * if outer { 1.0 } else { -1.0 };
                self.bolt(&b, c + Vec3::X * px + around(0.049 * big, TAU * k as f32 / 8.0), to, 0.035, true, &n(Made::Zinc, away));
            }
        }
        let w = gap - 0.009;
        #[rustfmt::skip]
        let spacer = lathe(&[(-w, 0.027 * big), (-w, 0.058 * big), (-w + 0.006, 0.058 * big), (-w + 0.008, 0.036 * big), (w - 0.008, 0.036 * big), (w - 0.006, 0.058 * big), (w, 0.058 * big), (w, 0.027 * big)], 72);
        self.one("Coupling spacer", spacer, c, &Now { moves: Moves::Shaft(shafts[0]), made: Made::Ground, group, apart: out, shell: false });

        let n = Now { moves: Moves::Body(0), made: Made::Guard, group, apart: Vec3::Y * 0.42, shell: true };
        let r = 0.098 * big;
        let low = TOP - S + 0.004;
        let arch = |x: f32| -> Vec<Vec3> {
            let mut p = vec![vec3(x, low, r)];
            p.extend((0..=20).map(|k| PI * k as f32 / 20.0).map(|a| vec3(x, r * a.sin(), r * a.cos())));
            p.push(vec3(x, low, -r));
            p
        };
        let mut wire = Mesh::default();
        let count = (wide * 2.0 / 0.013) as i32;
        for k in 0..=count {
            let thick = if k == 0 || k == count { 0.0034 } else { 0.0012 };
            wire.add(&tube(&arch(-wide + 2.0 * wide * k as f32 / count as f32), |_| thick, 7));
        }
        for k in 0..=26 {
            let up = |k: i32| low + 0.008 - (low + 0.008) * k as f32 / 7.0;
            let p = match k {
                0..7 => vec3(0.0, up(k), r),
                7..20 => {
                    let a = PI * (k - 7) as f32 / 12.0;
                    vec3(0.0, r * a.sin(), r * a.cos())
                }
                _ => vec3(0.0, up(26 - k), -r),
            };
            let thick = if k == 0 || k == 26 { 0.0034 } else { 0.0012 };
            wire.add(&tube(&[p - Vec3::X * wide, p + Vec3::X * wide], |_| thick, 7));
        }
        self.one("Coupling guard", wire, c, &n);
        let b = self.bolts(0.008, 0.03);
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0f32)] {
            let p = vec3(x + sx * (wide - 0.012), TOP, sz * (r + 0.013));
            self.one("Guard foot", block(vec3(0.026, 0.005, 0.034), 0.001), p + Vec3::Y * 0.0025, &n);
            self.bolt(&b, p + Vec3::Y * 0.005, Vec3::Y, 0.10, false, &n);
        }
    }
}
