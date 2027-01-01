use super::*;

impl Machine {
    pub(super) fn base(&mut self) {
        let n = |made, up: f32| Now { moves: Moves::Body(0), made, group: Group::Base, apart: Vec3::Y * up, shell: false };
        let down = n(Made::BasePaint, -0.02);
        // Two channels and cross beams
        let (low, high) = (0.172f32, TOP - 0.012);
        for side in [-1.0f32, 1.0] {
            let z = side * 0.225;
            let i = -side;
            #[rustfmt::skip]
            let c = [vec2(low, z), vec2(low, z + i * 0.062), vec2(low + 0.011, z + i * 0.062), vec2(low + 0.013, z + i * 0.009), vec2(high - 0.013, z + i * 0.009), vec2(high - 0.011, z + i * 0.062), vec2(high, z + i * 0.062), vec2(high, z)];
            self.one("Base beam", prism(&c, &[], -1.10, 1.10, 0.0012), Vec3::ZERO, &down);
        }
        for k in 0..7 {
            self.one("Cross beam", block(vec3(0.012, high - low - 0.026, 0.43), 0.002), vec3(-1.05 + 0.35 * k as f32, (low + high) * 0.5, 0.0), &down);
        }
        for x in [plan::MOTOR, plan::GEAR, plan::PUMP] {
            for side in [-1.0f32, 1.0] {
                self.one(
                    "Machined pad",
                    block(vec3(0.40, 0.012, 0.085), 0.0015),
                    vec3(x as f32, TOP - 0.006, side * plan::FOOT_Z as f32),
                    &n(Made::Ground, 0.02),
                );
            }
        }
        self.one("Drip tray", block(vec3(2.1, 0.003, 0.17), 0.0008), vec3(0.0, TOP - 0.013, 0.0), &n(Made::Zinc, 0.01));
        let b = self.bolts(0.020, 0.13);
        let plate = self.mesh(block(vec3(0.12, 0.014, 0.095), 0.002));
        let sleeve = self.mesh(ring(0.007, 0.020, 0.0105, 0.018, 32).along(Vec3::Y));
        for x in plan::ANCHOR_X {
            for side in [-1.0f32, 1.0] {
                let p = vec3(x as f32, 0.179, side * plan::ANCHOR_Z as f32);
                self.put("Anchor plate", plate, Affine3A::from_translation(p), &down);
                for g in [-0.040f32, 0.040] {
                    self.one(
                        "Gusset",
                        prism(&[vec2(0.007, -side * 0.046), vec2(0.070, -side * 0.046), vec2(0.007, side * 0.040)], &[], -0.004, 0.004, 0.0008),
                        p + Vec3::X * g,
                        &down,
                    );
                }
                self.put("Anchor sleeve", sleeve, Affine3A::from_translation(p), &n(Made::Zinc, 0.03));
                self.bolt(&b, p + Vec3::Y * 0.020, Vec3::Y, 0.16, false, &n(Made::Zinc, 0.0));
            }
        }
        let shown = Now { apart: Vec3::Z * 0.02, ..n(Made::Label, 0.0) };
        self.label("Safety label", vec3(0.13, 0.046, 0.0008), vec3(-0.19, 0.215, 0.2256), &shown, 6);
        self.label("Maker's label", vec3(0.23, 0.046, 0.0008), vec3(0.46, 0.215, 0.2256), &shown, 7);
    }

    pub(super) fn room(&mut self) {
        let n = |made| Now { moves: Moves::Ground, made, group: Group::Room, apart: Vec3::ZERO, shell: false };
        self.one("Grout", block(vec3(2.36, 0.050, 0.70), 0.008), vec3(0.0, 0.147, 0.0), &n(Made::Concrete));
        self.one("Plinth", block(vec3(2.56, 0.128, 0.88), 0.012), vec3(0.0, 0.062, 0.0), &n(Made::Concrete));
        self.one("Floor", block(vec3(14.0, 0.1, 9.0), 0.001), vec3(0.0, -0.05, 1.5), &n(Made::Floor));
        self.one("Wall", block(vec3(14.0, 4.0, 0.1), 0.001), vec3(0.0, 1.95, -0.95), &n(Made::Wall));
        for (y, r, made) in [(1.42f32, 0.030f32, Made::Pipe), (1.52, 0.022, Made::Copper), (1.60, 0.016, Made::Zinc)] {
            self.one("Wall pipe", rod(-4.0, 4.0, r, 32), vec3(0.0, y, -0.80), &n(made));
            let clamp = self.mesh(ring(-0.012, 0.012, r, r + 0.006, 32).with(block(vec3(0.016, 0.016, 0.10), 0.002).at(0.0, 0.0, -r - 0.05)));
            for k in 0..9 {
                self.put("Pipe clamp", clamp, at(-3.2 + 0.8 * k as f32, y, -0.80), &n(Made::Zinc));
            }
        }
        let cab = vec3(-1.28, 0.98, -0.80);
        self.one("Switch cabinet", block(vec3(0.44, 0.60, 0.20), 0.006), cab, &n(Made::GearPaint));
        self.one("Cabinet door", block(vec3(0.42, 0.58, 0.012), 0.004), cab + Vec3::Z * 0.105, &n(Made::GearPaint));
        self.label("Cabinet label", vec3(0.10, 0.10, 0.001), cab + vec3(-0.12, 0.17, 0.1115), &n(Made::Label), 8);
        for (k, made) in [(0, Made::Lamp), (1, Made::Guard), (2, Made::Black)] {
            self.one(
                "Push button",
                ring(0.0, 0.008, 0.012, 0.018, 32).with(rod(0.0, 0.014, 0.0115, 32)).along(Vec3::Z),
                cab + vec3(0.04 + 0.055 * k as f32, 0.17, 0.111),
                &n(made),
            );
        }
        self.one("Cabinet handle", block(vec3(0.016, 0.11, 0.022), 0.005), cab + vec3(0.17, -0.02, 0.121), &n(Made::Black));
        for k in 0..5 {
            let x = cab.x - 0.12 + 0.06 * k as f32;
            self.one("Conduit", tube(&[vec3(x, cab.y - 0.30, cab.z), vec3(x, -0.02, cab.z)], |_| 0.010, 14), Vec3::ZERO, &n(Made::Zinc));
            self.one("Conduit", tube(&[vec3(x, cab.y + 0.30, cab.z), vec3(x, 3.5, cab.z)], |_| 0.010, 14), Vec3::ZERO, &n(Made::Zinc));
        }
        let ext = vec3(1.95, 0.72, -0.80);
        self.one(
            "Fire extinguisher",
            lathe(&[(-0.24, 0.0), (-0.24, 0.060), (-0.22, 0.068), (0.14, 0.068), (0.18, 0.050), (0.20, 0.022), (0.24, 0.020), (0.24, 0.0)], 48).along(Vec3::Y),
            ext,
            &n(Made::Lamp),
        );
        self.one("Extinguisher valve", block(vec3(0.03, 0.03, 0.09), 0.004), ext + vec3(0.0, 0.25, 0.02), &n(Made::Black));
        self.label("Wall sign", vec3(0.42, 0.28, 0.004), vec3(0.42, 1.02, -0.897), &n(Made::Label), 9);
        self.one("Wall socket", block(vec3(0.16, 0.10, 0.02), 0.004), vec3(-0.55, 0.92, -0.892), &n(Made::Plastic));
    }
}
