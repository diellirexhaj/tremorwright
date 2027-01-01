use super::*;

const X: f32 = plan::GEAR as f32;
/// Size of the teeth; both pairs have the same distance between their shafts.
const MODULE: f32 = 0.0034;
pub(super) const DROP: f32 = MODULE * (plan::TEETH[0] + plan::TEETH[1]) as f32 * 0.5;
const HALF: f32 = 0.150;
const WALL: f32 = 0.011;
const SEAT: f32 = 0.052;

fn on(made: Made, apart: Vec3, shell: bool) -> Now {
    Now { moves: Moves::Body(2), made, group: Group::Gearbox, apart, shell }
}

/// Outline of the housing above or below the shaft, open at the parting
fn shape(grow: f32, top: bool) -> Vec<Vec2> {
    // The back is deeper, there the second shaft runs.
    let (r, back) = (0.112 + grow, 0.152 + grow);
    if top {
        let mut l = vec![vec2(0.0, -back)];
        l.extend(
            (0..=20)
                .map(|k| PI * k as f32 / 20.0)
                .map(|a| vec2(0.004 + r * a.sin().max(0.0).powf(0.75), if a < PI * 0.5 { -back } else { r } * a.cos().abs().powf(0.75))),
        );
        l.push(vec2(0.0, r));
        l
    } else {
        let low = TOP - S + 0.030 - grow;
        vec![vec2(0.0, r), vec2(low + 0.03, r - 0.002), vec2(low, r - 0.030), vec2(low, -back + 0.030), vec2(low + 0.03, -back + 0.002), vec2(0.0, -back)]
    }
}

fn half_hole(r: f32, top: bool) -> Vec<Vec2> {
    let sign = if top { 1.0 } else { -1.0 };
    (0..=16).map(|k| PI * k as f32 / 16.0).map(|a| vec2(sign * r * a.sin(), r * a.cos())).collect()
}

fn housing(top: bool) -> Mesh {
    let outer = shape(0.0, top);
    let inner = shape(-WALL, top);
    let strip = |a: &[Vec2], b: &[Vec2]| -> Vec<Vec2> { a.iter().chain(b.iter().rev()).copied().collect() };
    let mut m = prism(&strip(&outer, &inner), &[], -HALF + WALL, HALF - WALL, 0.0);
    // End walls leave the seats of the bearings open. The hole runs back from where the outline ends.
    let mut hole = half_hole(SEAT, top);
    if !top {
        hole.reverse();
    }
    let end: Vec<Vec2> = outer.iter().chain(&hole).copied().collect();
    m.add(&prism(&end, &[], -HALF, -HALF + WALL, 0.0)).add(&prism(&end, &[], HALF - WALL, HALF, 0.0));
    let rib = strip(&shape(0.007, top), &shape(-0.002, top));
    for k in 0..7 {
        let c = -0.108 + 0.036 * k as f32;
        m.add(&prism(&rib, &[], c - 0.0035, c + 0.0035, 0.0012));
    }
    let boss = strip(&half_hole(0.074, top), &half_hole(SEAT, top));
    m.add(&prism(&boss, &[], -HALF - 0.016, -HALF, 0.0012)).add(&prism(&boss, &[], HALF, HALF + 0.016, 0.0012));
    for z in [-0.166f32, 0.126] {
        let y = if top { 0.0062 } else { -0.0062 };
        m.add(&prism(&rounded(vec2(y, z), vec2(0.012, 0.034), 0.003, 3), &[], -HALF - 0.012, HALF + 0.012, 0.0012));
    }
    m
}

impl Machine {
    pub(super) fn gearbox(&mut self) {
        let up = Vec3::Y * 0.70;
        self.one("Gearbox cover", housing(true), vec3(X, S, 0.0), &on(Made::GearPaint, up, true));
        self.one("Gearbox case", housing(false), vec3(X, S, 0.0), &on(Made::GearPaint, Vec3::ZERO, true));
        let b = self.bolts(0.009, 0.036);
        for k in 0..6 {
            for z in [-0.172f32, 0.133] {
                self.bolt(&b, vec3(X - 0.145 + 0.058 * k as f32, S + 0.0125, z), Vec3::Y, 0.12, true, &on(Made::Zinc, up * 0.55, false));
            }
        }
        for side in [-1.0f32, 1.0] {
            let bore = 0.0215;
            #[rustfmt::skip]
            let cap = lathe(&[(0.0, bore), (0.0, 0.050), (0.004, 0.0515), (0.004, 0.072), (0.012, 0.072), (0.014, 0.070), (0.014, 0.046), (0.021, 0.042), (0.021, bore)], 80);
            let away = vec3(side * 0.13, 0.35, 0.0);
            self.one("Bearing cover", if side < 0.0 { mirror(cap) } else { cap }, vec3(X + side * (HALF + 0.012), S, 0.0), &on(Made::GearPaint, away, true));
            self.one("Shaft seal", ring(-0.004, 0.004, 0.0188, 0.0215, 48), vec3(X + side * (HALF + 0.030), S, 0.0), &on(Made::Rubber, away * 1.2, false));
            let b = self.bolts(0.006, 0.022);
            for k in 0..8 {
                self.bolt(
                    &b,
                    vec3(X + side * (HALF + 0.026), S, 0.0) + around(0.0585, TAU * (k as f32 + 0.5) / 8.0),
                    Vec3::X * side,
                    0.06,
                    false,
                    &on(Made::Zinc, away, false),
                );
            }
        }
        self.gears();
        self.lid(up);
        self.feet(plan::GEAR, 2, Group::Gearbox, Made::GearPaint);
        self.label("Name plate", vec3(0.085, 0.045, 0.0012), vec3(X - 0.012, S - 0.068, 0.1200), &on(Made::Label, Vec3::Z * 0.10, false), 3);
    }

    fn gears(&mut self) {
        let out = vec3(0.0, 0.30, 0.42);
        let turn = |s, made, apart| Now { moves: s, made, group: Group::Gearbox, apart, shell: false };
        let [z1, z2, z3, z4] = plan::TEETH;
        let helix = 0.24f32;
        let (g1, g2) = (X - 0.055, X + 0.060);
        let c = vec3(X, S, 0.0);
        let (b2, b3) = (plan::BEARINGS[2] as f32 - X, plan::BEARINGS[3] as f32 - X);
        #[rustfmt::skip]
        let shaft = [(-0.300, 0.0), (-0.300, 0.0155), (-0.298, 0.0165), (b2 - 0.040, 0.0165), (b2 - 0.040, 0.0188), (b2 - 0.013, 0.0188), (b2 - 0.013, 0.0200), (b2 + 0.013, 0.0200), (b2 + 0.013, 0.0240),
            (-0.020, 0.0240), (-0.020, 0.014), (-0.004, 0.014), (-0.004, 0.0)];
        self.one("Input shaft", lathe(&shaft, 56), c, &turn(Moves::Shaft(1), Made::Steel, out));
        #[rustfmt::skip]
        let shaft = [(0.004, 0.0), (0.004, 0.0240), (b3 - 0.013, 0.0240), (b3 - 0.013, 0.0200), (b3 + 0.013, 0.0200), (b3 + 0.013, 0.0186), (0.300, 0.0185), (0.302, 0.0170), (0.302, 0.0)];
        self.one("Output shaft", lathe(&shaft, 56), c, &turn(Moves::Shaft(2), Made::Steel, out + Vec3::X * 0.06));
        self.one("Input gear", gear(z1, MODULE, 0.044, helix, 0.0240), vec3(g1, S, 0.0), &turn(Moves::Shaft(1), Made::Ground, out + vec3(-0.02, 0.0, 0.05)));
        self.one("Output gear", gear(z4, MODULE, 0.044, -helix, 0.0240), vec3(g2, S, 0.0), &turn(Moves::Shaft(2), Made::Ground, out + vec3(0.08, 0.0, 0.05)));
        let mid = vec3(0.0, S, -DROP);
        let back = vec3(0.0, 0.30, 0.16);
        #[rustfmt::skip]
        let shaft = [(-0.138, 0.0), (-0.138, 0.0165), (-0.112, 0.0165), (-0.112, 0.0220), (0.112, 0.0220), (0.112, 0.0165), (0.138, 0.0165), (0.138, 0.0)];
        self.one("Middle shaft", lathe(&shaft, 56), mid + Vec3::X * X, &turn(Moves::Middle, Made::Steel, back));
        // The first pair meets at the back of the main shaft: a tooth there needs a gap here.
        let meet = |z: u32, partner: u32| {
            let own = TAU / z as f32;
            // Angle of the nearest tooth of the partner to -z, seen from its own shaft
            let step = TAU / partner as f32;
            let miss = (1.5 * PI / step).fract() * step;
            PI * 0.5 + own * 0.5 + miss * partner as f32 / z as f32
        };
        self.one("Large gear", gear(z2, MODULE, 0.042, -helix, 0.0220).turn_x(meet(z2, z1)), mid + Vec3::X * g1, &turn(Moves::Middle, Made::Ground, back));
        self.one("Second gear", gear(z3, MODULE, 0.042, helix, 0.0220).turn_x(meet(z3, z4)), mid + Vec3::X * g2, &turn(Moves::Middle, Made::Ground, back));
        self.one("Spacer sleeve", ring(-0.034, 0.034, 0.0222, 0.0285, 48), mid + Vec3::X * (X + 0.0025), &turn(Moves::Middle, Made::Ground, back));
        for (g, s) in [(g1, Moves::Shaft(1)), (g2, Moves::Shaft(2))] {
            self.one("Key", block(vec3(0.036, 0.008, 0.009), 0.0008), vec3(g, S + 0.0245, 0.0), &turn(s, Made::Steel, out + Vec3::Y * 0.09));
        }
        self.bearing(2, 0.0200, 0.0500, 0.024, 2, Moves::Shaft(1), Group::Gearbox, -0.07);
        self.bearing(3, 0.0200, 0.0500, 0.024, 2, Moves::Shaft(2), Group::Gearbox, 0.07);
        let inner = self.mesh(ring(-0.009, 0.009, 0.0165, 0.0235, 48));
        let outer = self.mesh(ring(-0.009, 0.009, 0.0325, 0.0400, 48));
        let small = self.mesh(rod(-0.0075, 0.0075, 0.0044, 16));
        for side in [-1.0f32, 1.0] {
            let p = mid + Vec3::X * (X + side * 0.126);
            let gone = back + Vec3::X * side * 0.075;
            self.put("Roller bearing inner ring", inner, Affine3A::from_translation(p), &turn(Moves::Middle, Made::Steel, gone));
            self.put("Roller bearing outer ring", outer, Affine3A::from_translation(p), &on(Made::Steel, gone + Vec3::X * side * 0.02, false));
            for k in 0..14 {
                let a = TAU * k as f32 / 14.0;
                self.put("Roller", small, Affine3A::from_translation(p + around(0.028, a)), &turn(Moves::Middle, Made::Steel, gone + around(0.012, a)));
            }
        }
    }

    /// Lid to look inside, breather, oil glass, drain and lifting lugs
    fn lid(&mut self, up: Vec3) {
        let y = S + 0.126;
        let high = up + Vec3::Y * 0.10;
        self.one("Inspection lid", block(vec3(0.15, 0.007, 0.088), 0.0025), vec3(X, y, 0.0), &on(Made::Aluminium, high, true));
        self.one(
            "Lid frame",
            prism(&rounded(Vec2::ZERO, vec2(0.022, 0.086), 0.004, 3), &[], -0.074, 0.074, 0.001),
            vec3(X, y - 0.0145, 0.0),
            &on(Made::GearPaint, up, true),
        );
        let b = self.bolts(0.005, 0.014);
        for (px, pz) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0f32)] {
            self.bolt(&b, vec3(X + px * 0.066, y + 0.0035, pz * 0.036), Vec3::Y, 0.06, false, &on(Made::Zinc, high, false));
        }
        let breather =
            rod(0.0, 0.010, 0.006, 20).with(lathe(&[(0.010, 0.0), (0.010, 0.010), (0.012, 0.012), (0.026, 0.012), (0.030, 0.008), (0.031, 0.0)], 28));
        self.one("Breather", breather.along(Vec3::Y), vec3(X + 0.03, y + 0.003, 0.0), &on(Made::Brass, high + Vec3::Y * 0.07, false));
        let level = vec3(X + 0.085, S - 0.075, 0.1105);
        self.one("Oil glass frame", ring(0.0, 0.009, 0.0125, 0.020, 40).along(Vec3::Z), level, &on(Made::Brass, Vec3::Z * 0.10, false));
        self.one("Oil glass", rod(0.001, 0.007, 0.0126, 40).along(Vec3::Z), level, &on(Made::Glass, Vec3::Z * 0.14, false));
        self.one("Drain plug", bolt_head(0.012).along(Vec3::Z), vec3(X - 0.09, TOP + 0.062, 0.100), &on(Made::Brass, Vec3::Z * 0.09, false));
        for side in [-1.0f32, 1.0] {
            let eye = prism(&rounded(vec2(0.008, 0.0), vec2(0.044, 0.034), 0.012, 6), &[circle_at(vec2(0.018, 0.0), 0.008, 24)], -0.005, 0.005, 0.0012);
            self.one("Lifting lug", eye, vec3(X + side * 0.118, S + 0.120, 0.0), &on(Made::GearPaint, up, true));
        }
    }
}
