//! Name plates, stickers and signs, drawn in code. All makers and numbers on them are made up.

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};

pub const W: usize = 768;
pub const H: usize = 384;

type Colour = [u8; 3];

struct Sheet {
    px: Vec<u8>,
    bold: FontRef<'static>,
}

impl Sheet {
    fn new(c: Colour) -> Self {
        let bold = FontRef::try_from_slice(epaint_default_fonts::HACK_REGULAR).expect("the font is part of the program");
        Self { px: [c[0], c[1], c[2], 255].repeat(W * H), bold }
    }

    fn dot(&mut self, x: i32, y: i32, c: Colour, part: f32) {
        if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
            let i = (y as usize * W + x as usize) * 4;
            for k in 0..3 {
                self.px[i + k] = (self.px[i + k] as f32 * (1.0 - part) + c[k] as f32 * part) as u8;
            }
        }
    }

    fn fill(&mut self, c: Colour, inside: impl Fn(f32, f32) -> bool) {
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let n = (0..9).filter(|k| inside(x as f32 + 0.17 + 0.33 * (k % 3) as f32, y as f32 + 0.17 + 0.33 * (k / 3) as f32)).count();
                if n > 0 {
                    self.dot(x, y, c, n as f32 / 9.0);
                }
            }
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Colour) {
        self.fill(c, |px, py| px >= x && px < x + w && py >= y && py < y + h);
    }

    fn frame(&mut self, m: f32, t: f32, c: Colour) {
        let (w, h) = (W as f32, H as f32);
        self.fill(c, |x, y| {
            let d = (x - m).min(w - m - x).min(y - m).min(h - m - y);
            d >= 0.0 && d < t
        });
    }

    fn wide(&self, text: &str, size: f32) -> f32 {
        let f = self.bold.as_scaled(PxScale::from(size));
        text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
    }

    /// `y` is the line on which the letters stand. `stretch` makes them wider.
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, stretch: f32, c: Colour) {
        let scale = PxScale { x: size * stretch, y: size };
        let mut at = x;
        for ch in text.chars() {
            let font = self.bold.clone();
            let id = font.glyph_id(ch);
            // Printed twice with a small shift: bold
            for more in [0.0, size * 0.035] {
                if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, ab_glyph::point(at + more, y))) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, v| self.dot(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, v.min(1.0)));
                }
            }
            at += font.as_scaled(scale).h_advance(id);
        }
    }

    fn middle(&mut self, text: &str, y: f32, size: f32, c: Colour) {
        let w = self.wide(text, size);
        self.text(text, (W as f32 - w) * 0.5, y, size, 1.0, c);
    }
}

const INK: Colour = [22, 24, 26];
const PLATE: Colour = [176, 178, 176];
const YELLOW: Colour = [238, 178, 12];
const WHITE: Colour = [232, 232, 226];

fn plate(title: &str, lines: &[(&str, &str)]) -> Sheet {
    let mut s = Sheet::new(PLATE);
    s.frame(10.0, 5.0, INK);
    s.rect(10.0, 10.0, W as f32 - 20.0, 84.0, INK);
    s.text(title, 34.0, 72.0, 58.0, 1.0, PLATE);
    let step = 268.0 / lines.len() as f32;
    for (k, (a, b)) in lines.iter().enumerate() {
        let y = 94.0 + step * (k as f32 + 0.76);
        let size = step * 0.62;
        s.text(a, 34.0, y, size, 1.0, INK);
        s.text(b, 330.0, y, size, 1.0, INK);
        s.rect(24.0, 94.0 + step * (k as f32 + 1.0), W as f32 - 48.0, 2.0, [120, 122, 120]);
    }
    s
}

/// A yellow triangle with a black edge
fn warning(s: &mut Sheet, cx: f32, cy: f32, r: f32) {
    let inside = move |x: f32, y: f32, r: f32| {
        let (x, y) = (x - cx, y - cy);
        y < r * 0.5 && y > -r + 1.732 * x.abs()
    };
    s.fill(INK, |x, y| inside(x, y, r));
    s.fill(YELLOW, |x, y| inside(x, y, r * 0.80));
    s.fill(INK, |x, y| (x - cx).abs() < r * 0.07 && y > cy - r * 0.42 && y < cy + r * 0.12);
    s.fill(INK, |x, y| (x - cx).hypot(y - cy - r * 0.26) < r * 0.08);
}

pub fn all() -> Vec<Vec<u8>> {
    let motor = plate("MOTOR 7.5 kW", &[("SPEED", "1480 / min"), ("VOLT", "400 V  50 Hz"), ("BEARING", "8 BALLS"), ("MASS", "95 kg"), ("No.", "TW-0001")]);

    let mut arrow = Sheet::new(YELLOW);
    arrow.frame(8.0, 8.0, INK);
    arrow.fill(INK, |x, y| (x > 90.0 && x < 470.0 && (y - 192.0).abs() < 42.0) || ((460.0..680.0).contains(&x) && (y - 192.0).abs() < (680.0 - x) * 0.55));

    let gear = plate("GEARBOX", &[("RATIO", "1.505"), ("TEETH", "23/37  31/29"), ("OIL", "ISO VG 220")]);

    let mut dial = Sheet::new(WHITE);
    let (cx, cy) = (W as f32 * 0.5, H as f32 * 0.5);
    for k in 0..=50 {
        let a = (-225.0 + 5.4 * k as f32).to_radians();
        let (long, thick) = if k % 10 == 0 {
            (0.62, 0.016)
        } else if k % 5 == 0 {
            (0.69, 0.011)
        } else {
            (0.74, 0.007)
        };
        let (sin, cos) = a.sin_cos();
        let c = if k > 40 { [190, 24, 16] } else { INK };
        s_line(&mut dial, [cx + cos * long * cx, cy + sin * long * cy], [cx + cos * 0.84 * cx, cy + sin * 0.84 * cy], thick * cy, c);
    }
    for k in 0..=5 {
        let a = (-225.0 + 54.0 * k as f32).to_radians();
        let t = format!("{}", k * 2);
        let w = dial.wide(&t, 56.0) * 2.0;
        dial.text(&t, cx + a.cos() * 0.44 * cx - w * 0.5, cy + a.sin() * 0.44 * cy + 20.0, 56.0, 2.0, INK);
    }
    let w = dial.wide("bar", 44.0) * 2.0;
    dial.text("bar", cx - w * 0.5, cy + 0.62 * cy, 44.0, 2.0, INK);

    let pump = plate("PUMP", &[("FLOW", "42 m3/h"), ("HEAD", "18 m"), ("VANES", "6"), ("No.", "TW-0003")]);

    let mut hands = Sheet::new(YELLOW);
    hands.frame(8.0, 8.0, INK);
    warning(&mut hands, 150.0, 226.0, 128.0);
    hands.text("ROTATING", 300.0, 176.0, 84.0, 1.0, INK);
    hands.text("PARTS", 300.0, 274.0, 84.0, 1.0, INK);

    let mut maker = Sheet::new([20, 23, 27]);
    maker.frame(12.0, 4.0, YELLOW);
    maker.middle("TREMORWRIGHT", 208.0, 96.0, WHITE);
    maker.middle("VIRTUAL TEST RIG", 306.0, 60.0, YELLOW);

    let mut volt = Sheet::new(YELLOW);
    volt.frame(8.0, 10.0, INK);
    let bolt = [[430.0, 40.0], [270.0, 215.0], [370.0, 215.0], [310.0, 350.0], [500.0, 160.0], [392.0, 160.0f32]];
    volt.fill(INK, |x, y| {
        let mut odd = false;
        for i in 0..6 {
            let (a, b) = (bolt[i], bolt[(i + 5) % 6]);
            if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                odd = !odd;
            }
        }
        odd
    });

    let mut sign = Sheet::new(WHITE);
    sign.frame(10.0, 8.0, [18, 78, 140]);
    sign.rect(18.0, 18.0, W as f32 - 36.0, 104.0, [18, 78, 140]);
    sign.middle("TEST BAY 3", 92.0, 78.0, WHITE);
    sign.middle("Stop the machine", 186.0, 52.0, INK);
    sign.middle("before you open", 256.0, 52.0, INK);
    sign.middle("the guard", 326.0, 52.0, INK);
    vec![motor.px, arrow.px, gear.px, dial.px, pump.px, hands.px, maker.px, volt.px, sign.px]
}

fn s_line(s: &mut Sheet, a: [f32; 2], b: [f32; 2], r: f32, c: Colour) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    s.fill(c, |x, y| {
        let t = (((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l).clamp(0.0, 1.0);
        ((x - a[0] - t * d[0]) * 0.5).hypot(y - a[1] - t * d[1]) < r
    });
}
