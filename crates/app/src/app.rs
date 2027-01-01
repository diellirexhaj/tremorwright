//! The window: film, machine, charts and report, all at once.

use crate::charts::{self, Marker, number};
use crate::report;
use crate::rig::{Rig, end_of};
use crate::script::Script;
use crate::theme::{self, *};
use crate::work::{Ask, Say, Truth, Worker, halves};
use eframe::egui::{self, Align2, Color32, ColorImage, FontId, Key, Panel, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tremorwright_doctor::{Fault, Known, NAMES, Role, Signs, Trace, Verdict, rings, words};
use tremorwright_engine::{
    clip::Clip,
    magnify::{self, Band, Field},
    motion::{Camera, Motion},
    reach::{folded, readout},
    spectrum::{Spectrum, Waterfall, spectrum, tone, waterfall},
};
use tremorwright_machine::{parts, sim};
use tremorwright_studio::Take;

/// The film that lies in the program, so that there is something to look at right away
const EXAMPLE: &[u8] = include_bytes!("../example/pump.mp4");

pub fn example() -> Truth {
    let (setup, take, plate) = tremorwright_studio::example();
    Truth { setup, take, fault: Fault::Looseness, plate }
}

#[derive(Clone)]
pub struct Spot {
    pub role: Role,
    pub at: [f32; 2],
    pub radius: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    All,
    Once,
    Twice,
    Beat,
    Own([f32; 2]),
}

/// What the person types about the machine
#[derive(Clone, PartialEq)]
pub struct Typed {
    pub rpm: f64,
    pub know_rpm: bool,
    pub side: bool,
    pub balls: u32,
    /// Millimetres for one pixel
    pub scale: f64,
    pub shutter: f64,
}

struct Seen {
    spectrum: Spectrum,
    fall: Waterfall,
    picture: Option<TextureHandle>,
    d: Vec<[f32; 2]>,
    path: Vec<[f32; 2]>,
    raw: Vec<[f32; 2]>,
}

pub struct App {
    rs: eframe::egui_wgpu::RenderState,
    pub worker: Worker,
    pub clip: Option<Arc<Clip>>,
    pub motion: Option<Arc<Motion>>,
    pub field: Option<Arc<Field>>,
    pub truth: Option<Truth>,
    pub told: bool,
    pub spots: Vec<Spot>,
    pub chosen: usize,
    pub typed: Typed,
    asked: Option<Typed>,
    pub show: Show,
    pub times: f32,
    own_times: bool,
    pub split: f32,
    pub now: f64,
    pub playing: bool,
    pub slow: f32,
    pub still: bool,
    camera: Camera,
    pub signs: Option<Signs>,
    pub verdict: Option<Verdict>,
    readout: Option<f64>,
    seen: Option<Seen>,
    tex: Option<TextureHandle>,
    drawn: Option<(usize, u32, u32, usize)>,
    buffers: [Vec<u8>; 2],
    pub log: Vec<(f64, String)>,
    pub rig: Rig,
    band_from: Option<f32>,
    ruler: Option<Vec<[f32; 2]>>,
    ruler_mm: f64,
    lab: Option<Lab>,
    script: Option<Script>,
    grab: Option<Grab>,
    pub clock: f64,
    pub big: Big,
    /// The next virtual machine, for films that can be repeated
    pub next_seed: Option<u64>,
}

/// What fills the window
#[derive(Clone, Copy, PartialEq)]
pub enum Big {
    All,
    Film,
    Machine,
}

#[derive(Clone, Copy)]
enum Grab {
    Split,
    Spot(usize),
}

/// The window in which a virtual film is ordered
struct Lab {
    fault: Option<sim::Fault>,
    rpm: f64,
    fps: f64,
    hand: bool,
    off: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>, script: Option<Script>) -> Self {
        theme::set(&cc.egui_ctx);
        let rs = cc.wgpu_render_state.clone().expect("the window draws with wgpu");
        let machine = Arc::new(parts::build());
        let mut worker = Worker::new(&cc.egui_ctx, rs.device.clone(), rs.queue.clone(), machine.clone());
        let mut log = vec![(0.0, format!("Ready. The model machine has {} parts.", machine.parts.len()))];
        match &open {
            Some(f) => worker.ask(Ask::Open(f.clone(), None)),
            None => match Self::unpack() {
                Ok(f) => worker.ask(Ask::Open(f, Some(example()))),
                Err(e) => log.push((0.0, format!("The example could not be opened: {e}"))),
            },
        }
        let mut rig = Rig::new(&rs, machine);
        if script.is_some() {
            rig.passes = 24;
        }
        Self {
            rs,
            worker,
            clip: None,
            motion: None,
            field: None,
            truth: None,
            told: false,
            spots: Vec::new(),
            chosen: 0,
            typed: Typed { rpm: 1480.0, know_rpm: false, side: true, balls: 8, scale: 0.0, shutter: 0.0 },
            asked: None,
            show: Show::All,
            times: 50.0,
            own_times: false,
            split: 0.5,
            now: 0.0,
            playing: true,
            slow: 0.12,
            still: true,
            camera: Camera::Auto,
            signs: None,
            verdict: None,
            readout: None,
            seen: None,
            tex: None,
            drawn: None,
            buffers: Default::default(),
            log,
            rig,
            band_from: None,
            ruler: None,
            ruler_mm: 100.0,
            lab: None,
            script,
            grab: None,
            clock: 0.0,
            big: Big::All,
            next_seed: None,
        }
    }

    fn unpack() -> std::io::Result<PathBuf> {
        let f = std::env::temp_dir().join("tremorwright-example.mp4");
        std::fs::write(&f, EXAMPLE)?;
        Ok(f)
    }

    fn say(&mut self, t: impl Into<String>) {
        self.log.push((self.clock, t.into()));
    }

    pub fn settled(&self) -> bool {
        !self.worker.busy() && self.verdict.is_some() && self.field.is_some()
    }

    pub fn load(&mut self, f: &Path) {
        self.worker.ask(Ask::Open(f.into(), None));
    }

    pub fn load_example(&mut self) {
        if let Ok(f) = Self::unpack() {
            self.worker.ask(Ask::Open(f, Some(example())));
        }
    }

    pub fn known(&self) -> Known {
        Known {
            fps: self.clip.as_ref().map_or(60.0, |c| c.fps),
            speed: if self.typed.know_rpm { self.typed.rpm / 60.0 } else { 0.0 },
            open: if self.typed.shutter > 0.0 { 1.0 / self.typed.shutter } else { 0.0 },
            scale: self.typed.scale,
            side: self.typed.side,
            bearing: rings(self.typed.balls, 0.235),
        }
    }

    fn traces(&self) -> Vec<Trace> {
        let (Some(m), Some(c)) = (&self.motion, &self.clip) else { return Vec::new() };
        let across = c.turned % 180 == 90;
        self.spots
            .iter()
            .map(|s| Trace {
                role: s.role,
                at: s.at,
                d: m.spot(s.at[0], s.at[1], s.radius),
                late: self.readout.unwrap_or(0.0) * if across { s.at[0] / c.w as f32 } else { s.at[1] / c.h as f32 } as f64,
            })
            .collect()
    }

    fn judge(&mut self) {
        let t = self.traces();
        if !t.is_empty() {
            self.asked = Some(self.typed.clone());
            self.worker.ask(Ask::Judge(t, self.known()));
        }
        self.seen = None;
    }

    fn bands(&self) -> Vec<Band> {
        let fps = self.clip.as_ref().map_or(60.0, |c| c.fps);
        let f1 = self.signs.as_ref().map_or(0.0, |s| s.speed);
        let near = |o: f64| {
            let at = folded(o * f1, fps).0 as f32;
            let wide = (0.05 * f1 as f32).max(0.8);
            [at - wide, at + wide]
        };
        match self.show {
            Show::All => vec![[1.8, fps as f32 * 0.5 + 1.0]],
            Show::Once => vec![near(1.0)],
            Show::Twice => vec![near(2.0)],
            Show::Beat => vec![near(self.known().bearing[self.signs.as_ref().and_then(|s| s.ring).map_or(0, |r| r.0)])],
            Show::Own(b) => vec![b],
        }
    }

    pub fn bend(&mut self) {
        if let Some(m) = &self.motion {
            self.worker.ask(Ask::Bend(m.clone(), self.bands()));
        }
    }

    pub fn set_show(&mut self, s: Show) {
        if self.show != s {
            self.show = s;
            self.own_times = false;
            self.bend();
        }
    }

    pub fn choose(&mut self, i: usize) {
        self.chosen = i.min(self.spots.len().saturating_sub(1));
        self.seen = None;
    }

    pub fn set_times(&mut self, t: f32) {
        self.times = t;
        self.own_times = true;
    }

    /// Places that can be measured well and that move, when nobody has chosen any
    fn suggest(&self, m: &Motion, c: &Clip) -> Vec<Spot> {
        let radius = c.w as f32 * 0.026;
        let mut all: Vec<(f32, [f32; 2])> = Vec::new();
        for gy in 1..10 {
            for gx in 1..16 {
                let p = [c.w as f32 * gx as f32 / 16.0, c.h as f32 * gy as f32 / 10.0];
                let q = m.quality(p[0], p[1], radius);
                if q < 0.35 {
                    continue;
                }
                let d = m.spot(p[0], p[1], radius);
                let s = spectrum(&d, m.fps);
                let top = s.peaks(5.0, 2.5).first().map_or(0.0, |k| k.size * k.f);
                all.push((top * q, p));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<Spot> = Vec::new();
        for (_, p) in all {
            if out.iter().all(|s| (s.at[0] - p[0]).hypot(s.at[1] - p[1]) > c.w as f32 * 0.17) {
                out.push(Spot { role: Role::Other, at: p, radius });
            }
            if out.len() == 4 {
                break;
            }
        }
        if out.is_empty() {
            out.push(Spot { role: Role::Other, at: [c.w as f32 * 0.5, c.h as f32 * 0.5], radius });
        }
        out
    }

    fn hear(&mut self, s: Say) {
        match s {
            Say::Film(c, truth) => {
                self.say(format!("{}: {} x {}, {} pictures, {:.2} each second", c.name, c.w, c.h, c.len(), c.fps));
                if c.left_out > 0 {
                    self.say(format!("{} pictures did not fit into memory", c.left_out));
                }
                if c.uneven() > 0.3 {
                    self.say("The pictures do not come in an even beat. Small errors are possible.");
                }
                (self.motion, self.field, self.signs, self.verdict, self.seen, self.tex, self.drawn) = (None, None, None, None, None, None, None);
                (self.now, self.told, self.show, self.own_times, self.chosen) = (0.0, false, Show::All, false, 0);
                self.spots.clear();
                self.rig.show(None, 1);
                self.readout = [100.0, 120.0].iter().filter_map(|l| readout(&c, *l)).max_by(|a, b| a.1.total_cmp(&b.1)).map(|r| r.0);
                if let Some(r) = self.readout {
                    self.say(format!("Lamp flicker found. The sensor needs {:.1} ms from the first to the last line.", r * 1000.0));
                }
                if let Some(t) = &truth {
                    let k = c.w as f32 / t.take.view.size[0] as f32;
                    self.spots = t.take.marks().iter().map(|m| Spot { role: m.role, at: t.take.mark(m).map(|v| v * k), radius: c.w as f32 * 0.026 }).collect();
                    self.typed = Typed {
                        rpm: (t.plate * 60.0).round(),
                        know_rpm: true,
                        side: true,
                        balls: 8,
                        scale: t.take.scale() / k as f64,
                        shutter: 1.0 / t.take.open,
                    };
                } else {
                    self.typed.scale = 0.0;
                    self.typed.shutter = 0.0;
                    self.typed.know_rpm = false;
                }
                self.truth = truth;
                self.clip = Some(c.clone());
                self.worker.ask(Ask::Measure(c, self.camera));
            }
            Say::Motion(m, took) => {
                self.say(format!(
                    "Measured {} places in {} pictures in {took:.1} s{}",
                    m.gw * m.gh,
                    m.n,
                    if m.camera_removed { ", movement of the camera taken out" } else { "" }
                ));
                if self.spots.is_empty()
                    && let Some(c) = &self.clip
                {
                    self.spots = self.suggest(&m, c);
                }
                self.motion = Some(m);
                self.judge();
                self.bend();
            }
            Say::Field(f) => {
                if !self.own_times {
                    self.times = f.times_for(self.clip.as_ref().map_or(960, |c| c.w) as f32 * 0.0105);
                }
                self.field = Some(f);
                self.drawn = None;
            }
            Say::Verdict(b) => {
                let (s, v) = *b;
                self.say(words::headline(&s, &v));
                let end = match v.fault {
                    // Only when the film really tells the feet apart
                    Fault::Looseness => s.foot.filter(|_| s.list[9].is_some_and(|d| d > 0.6)).unwrap_or(2),
                    Fault::Bearing => s.level.map_or(1, |l| self.spots.get(l.1).map_or(1, |s| end_of(s.role))),
                    _ => 1,
                };
                self.rig.show((!v.unsure).then_some(v.fault), end);
                self.signs = Some(s);
                self.verdict = Some(v);
                self.seen = None;
            }
            Say::Saved(f) => self.say(format!("Written: {}", f.display())),
            Say::Failed(e) => self.say(e),
        }
    }

    /// Charts of the chosen spot
    fn look(&mut self, ctx: &egui::Context) {
        if self.seen.is_some() {
            return;
        }
        let (Some(m), Some(s)) = (&self.motion, self.spots.get(self.chosen)) else { return };
        let d = m.spot(s.at[0], s.at[1], s.radius);
        let steady = self.signs.as_ref().map_or(d.len(), |s| s.steady).clamp(16, d.len());
        let spec = spectrum(&d[..steady], m.fps);
        let fall = waterfall(&d, m.fps, 150);
        let picture = ctx.load_texture("waterfall", charts::waterfall_picture(&fall), TextureOptions::LINEAR);
        let mut path = Vec::new();
        if let Some(f1) = self.signs.as_ref().map(|s| s.speed).filter(|f| *f > 0.0) {
            let parts: Vec<(f64, [[f32; 2]; 2])> = [1.0, 2.0]
                .iter()
                .map(|o| {
                    let (at, back) = folded(o * f1, m.fps);
                    (*o, tone(&d[..steady], m.fps, at).map(|c| if back { [c[0], -c[1]] } else { c }))
                })
                .collect();
            path = (0..180)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / 180.0;
                    std::array::from_fn(|i| parts.iter().map(|(o, c)| c[i][0] * (a * o).cos() as f32 - c[i][1] * (a * o).sin() as f32).sum())
                })
                .collect();
        }
        // Without the slow part, so that the dots stay on the path
        let half = (m.fps * 0.25) as usize;
        let raw = (0..d.len())
            .map(|t| {
                let (a, b) = (t.saturating_sub(half), (t + half + 1).min(d.len()));
                std::array::from_fn(|i| d[t][i] - d[a..b].iter().map(|v| v[i]).sum::<f32>() / (b - a) as f32)
            })
            .collect();
        self.seen = Some(Seen { spectrum: spec, fall, picture: Some(picture), d, path, raw });
    }

    /// Unit of the charts: micrometres when the size is known, else thousandths of a pixel
    fn unit(&self) -> (f32, &'static str) {
        if self.typed.scale > 0.0 { (self.typed.scale as f32 * 1000.0, "µm") } else { (1000.0, "1/1000 pixel") }
    }

    fn picture(&mut self, ctx: &egui::Context) {
        let Some(c) = self.clip.clone() else { return };
        let t = (self.now as usize).min(c.len() - 1);
        let field = self.field.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize);
        // In slow motion the movement goes on between two pictures
        let fine = if self.playing && self.slow < 0.6 { (self.now * 24.0) as usize } else { t * 24 };
        let key = (fine, (self.times * 10.0) as u32, (self.split * 4000.0) as u32 + if self.still { 100_000 } else { 0 }, field);
        if self.drawn == Some(key) {
            return;
        }
        let [a, b] = &mut self.buffers;
        match (&self.motion, &self.field) {
            (Some(m), Some(f)) if self.split < 0.999 && m.n == c.len() => {
                magnify::draw(&c, m, f, (fine as f64 / 24.0).min((c.len() - 1) as f64), self.times, self.still, b);
                if self.split > 0.001 {
                    c.rgba(t, a);
                    halves(a, b, c.w, self.split);
                }
            }
            _ => c.rgba(t, b),
        }
        let img = ColorImage::from_rgba_unmultiplied([c.w, c.h], b);
        match &mut self.tex {
            Some(x) if x.resolution() == [c.w, c.h] => x.set(img, TextureOptions::LINEAR),
            x => *x = Some(ctx.load_texture("film", img, TextureOptions::LINEAR)),
        }
        self.drawn = Some(key);
    }

    fn film_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.picture(&ctx);
        let (all, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(all);
        p.rect_filled(all, 0.0, DESK);
        let Some(c) = self.clip.clone() else {
            p.text(all.center(), Align2::CENTER_CENTER, "Opening the example film", FontId::proportional(16.0), SOFT);
            return;
        };
        let k = (all.width() / c.w as f32).min(all.height() / c.h as f32);
        let rect = Rect::from_center_size(all.center(), vec2(c.w as f32, c.h as f32) * k);
        if let Some(t) = &self.tex {
            p.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let to = |a: [f32; 2]| rect.min + vec2(a[0], a[1]) * k;
        let from = |q: Pos2| [((q.x - rect.left()) / k).clamp(0.0, c.w as f32), ((q.y - rect.top()) / k).clamp(0.0, c.h as f32)];
        let x = rect.left() + self.split * rect.width();
        // Mouse
        if let Some(points) = &mut self.ruler {
            if r.clicked()
                && let Some(q) = r.interact_pointer_pos()
            {
                points.push(from(q));
                if points.len() > 2 {
                    points.remove(0);
                }
            }
        } else {
            if r.drag_started()
                && let Some(q) = ui.input(|i| i.pointer.press_origin())
            {
                self.grab = self.spots.iter().position(|s| (to(s.at) - q).length() < (s.radius * k).max(10.0)).map(Grab::Spot);
                if self.grab.is_none() && (q.x - x).abs() < 16.0 {
                    self.grab = Some(Grab::Split);
                }
                if let Some(Grab::Spot(i)) = self.grab {
                    self.chosen = i;
                    self.seen = None;
                }
            }
            if let (Some(g), Some(q)) = (self.grab, r.interact_pointer_pos()) {
                match g {
                    Grab::Split => self.split = ((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                    Grab::Spot(i) => {
                        self.spots[i].at = from(q);
                        self.seen = None;
                    }
                }
            }
            if r.drag_stopped() {
                if let Some(Grab::Spot(_)) = self.grab {
                    self.judge();
                }
                self.grab = None;
            }
            if r.clicked()
                && let Some(q) = r.interact_pointer_pos()
            {
                if let Some(i) = self.spots.iter().position(|s| (to(s.at) - q).length() < (s.radius * k).max(10.0)) {
                    self.chosen = i;
                    self.seen = None;
                } else {
                    self.split = ((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                }
            }
            if r.double_clicked()
                && let Some(q) = r.interact_pointer_pos()
            {
                self.spots.push(Spot { role: Role::Other, at: from(q), radius: c.w as f32 * 0.026 });
                self.chosen = self.spots.len() - 1;
                self.judge();
            }
        }
        if let Some(q) = r.hover_pos() {
            ctx.set_cursor_icon(if (q.x - x).abs() < 10.0 { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::Crosshair });
        }
        // The line between original and enlarged
        if self.field.is_some() {
            p.vline(x, rect.y_range(), Stroke::new(2.0, LAMP));
            let mid = pos2(x, rect.bottom() - 42.0);
            p.circle_filled(mid, 15.0, LAMP);
            for s in [-1.0f32, 1.0] {
                p.add(egui::Shape::convex_polygon(vec![mid + vec2(s * 10.0, 0.0), mid + vec2(s * 4.0, -5.5), mid + vec2(s * 4.0, 5.5)], DESK, Stroke::NONE));
            }
            let tag = |at: Pos2, a: Align2, t: &str, c: Color32| {
                let g = p.layout_no_wrap(t.into(), FontId::proportional(14.0), c);
                let b = a.anchor_size(at, g.size() + vec2(16.0, 8.0));
                p.rect_filled(b, 2.0, DESK.gamma_multiply(0.86));
                p.galley(b.min + vec2(8.0, 4.0), g, c);
            };
            if self.split > 0.12 {
                tag(pos2(x - 10.0, rect.top() + 10.0), Align2::RIGHT_TOP, "As filmed", TEXT);
            }
            if self.split < 0.88 {
                tag(pos2(x + 10.0, rect.top() + 10.0), Align2::LEFT_TOP, &format!("Movement {:.0} times larger", self.times), LAMP);
            }
        }
        // Spots, but the large view is only for looking
        for (i, s) in self.spots.iter().enumerate().filter(|_| self.big == Big::All) {
            let (q, rad) = (to(s.at), s.radius * k);
            let c = if i == self.chosen { LAMP } else { Color32::WHITE };
            let b = Rect::from_center_size(q, vec2(rad, rad) * 2.0);
            // Four corners, like the focus of a camera
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0f32)] {
                let e = b.center() + vec2(sx, sy) * rad;
                for w in [(DESK.gamma_multiply(0.6), 3.4), (c, 1.6)] {
                    p.line_segment([e, e - vec2(sx * rad * 0.45, 0.0)], Stroke::new(w.1, w.0));
                    p.line_segment([e, e - vec2(0.0, sy * rad * 0.45)], Stroke::new(w.1, w.0));
                }
            }
            let g = p.layout_no_wrap(format!("{}", i + 1), FontId::monospace(11.0), DESK);
            let t = Rect::from_min_size(b.left_top() - vec2(0.0, 15.0), g.size() + vec2(8.0, 1.0));
            p.rect_filled(t, 0.0, c);
            p.galley(t.min + vec2(4.0, 0.0), g, DESK);
        }
        if let Some(points) = &self.ruler {
            for w in points {
                p.circle_filled(to(*w), 4.0, LAMP);
            }
            if let [a, b] = points[..] {
                p.line_segment([to(a), to(b)], Stroke::new(2.0, LAMP));
            }
        }
        if self.worker.busy() && self.field.is_none() {
            let b = Rect::from_center_size(rect.center(), vec2(360.0, 62.0));
            p.rect_filled(b, 3.0, DESK.gamma_multiply(0.92));
            p.text(b.center_top() + vec2(0.0, 12.0), Align2::CENTER_TOP, self.worker.doing, FontId::proportional(15.0), TEXT);
            let l = Rect::from_min_size(b.left_bottom() + vec2(20.0, -18.0), vec2(320.0, 5.0));
            p.rect_filled(l, 0.0, HEAD);
            p.rect_filled(Rect::from_min_size(l.min, vec2(l.width() * self.worker.job.part().min(1.0), 5.0)), 0.0, LAMP);
        }
    }

    fn transport(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if ui.add_sized([58.0, 24.0], egui::Button::new(if self.playing { "Pause" } else { "Play" })).on_hover_text("Space bar").clicked() {
                self.playing = !self.playing;
            }
            let (n, fps) = self.clip.as_ref().map_or((2, 60.0), |c| (c.len(), c.fps));
            ui.spacing_mut().slider_width = (ui.available_width() - 760.0).clamp(80.0, 420.0);
            let mut t = self.now as f32;
            if ui.add(egui::Slider::new(&mut t, 0.0..=(n - 1) as f32).show_value(false)).changed() {
                self.now = t as f64;
                self.playing = false;
            }
            ui.label(mono(format!("{:5.2} s", self.now / fps)));
            ui.separator();
            for (name, v) in [("1/16", 0.0625), ("1/8", 0.12), ("1/4", 0.25), ("Real", 1.0)] {
                if ui.selectable_label(self.slow == v, name).on_hover_text("How fast the film plays").clicked() {
                    self.slow = v;
                }
            }
            ui.separator();
            ui.label(small("Enlarge"));
            ui.spacing_mut().slider_width = 84.0;
            let mut t = self.times;
            if ui
                .add(egui::Slider::new(&mut t, 1.0..=1000.0).logarithmic(true).suffix(" x").max_decimals(0))
                .on_hover_text("How many times larger the movement is drawn")
                .changed()
            {
                self.set_times(t);
            }
            ui.separator();
            ui.label(small("Show"));
            for (name, s, tip) in [
                ("All", Show::All, "Every movement that the film can show"),
                ("1x", Show::Once, "Only what happens once per turn"),
                ("2x", Show::Twice, "Only what happens twice per turn"),
                ("Bearing", Show::Beat, "Only the beat of the bearing"),
            ] {
                if ui.selectable_label(self.show == s, name).on_hover_text(tip).clicked() {
                    self.set_show(s);
                }
            }
            if let Show::Own([a, b]) = self.show {
                ui.label(RichText::new(format!("{a:.1} to {b:.1} Hz")).color(LAMP));
            }
        });
    }

    fn back(&mut self, ui: &mut Ui) {
        if ui.button("Back").on_hover_text("Shows everything again (Esc)").clicked() {
            self.big = Big::All;
        }
    }

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::hover());
            // The sign: a line that is calm and then shakes
            let pts: Vec<Pos2> = (0..60)
                .map(|i| i as f32 / 59.0)
                .map(|x| pos2(r.left() + x * r.width(), r.center().y + 9.0 * (x * 22.0).sin() * (-((x - 0.62) * 4.2).powi(2)).exp()))
                .collect();
            ui.painter().add(egui::Shape::line(pts, Stroke::new(2.0, LAMP)));
            ui.label(RichText::new("Tremorwright").size(16.0));
            ui.add_space(12.0);
            let b = egui::Button::new(RichText::new("Open a film").color(DESK).size(14.0)).fill(LAMP).min_size(vec2(104.0, 27.0));
            if ui.add(b).on_hover_text("A film of a running machine, from your phone").clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("Films", &["mp4", "mov", "m4v", "avi", "mkv", "webm", "wmv"]).pick_file()
            {
                self.load(&f);
            }
            if ui.button("Example").on_hover_text("Opens the example again").clicked() {
                self.load_example();
            }
            if ui.button("Virtual machine").on_hover_text("Breaks a machine on purpose, films it and lets you test the program").clicked() {
                self.lab = Some(Lab { fault: Some(sim::Fault::Misalignment), rpm: 1480.0, fps: 60.0, hand: false, off: true });
            }
            ui.separator();
            let ready = self.settled();
            if ui.add_enabled(ready, egui::Button::new("Save film")).on_hover_text("Writes the film with the enlarged movement").clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("Film", &["mp4"]).set_file_name("enlarged.mp4").save_file()
            {
                self.save_film(f);
            }
            if ui.add_enabled(ready, egui::Button::new("Save report")).on_hover_text("Writes a page with picture, reasons and advice").clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("Page", &["html"]).set_file_name("report.html").save_file()
            {
                self.save_report(&f);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.worker.busy() {
                    if ui.button("Stop").clicked() {
                        self.worker.stop();
                    }
                    ui.add(egui::ProgressBar::new(self.worker.job.part().min(1.0)).desired_width(150.0).desired_height(8.0).fill(LAMP));
                    ui.label(small(self.worker.doing));
                } else if let Some((_, t)) = self.log.last() {
                    ui.add(egui::Label::new(small(t.clone())).truncate());
                }
            });
        });
    }

    pub fn save_film(&mut self, to: PathBuf) {
        if let (Some(c), Some(m), Some(f)) = (&self.clip, &self.motion, &self.field) {
            let split = (self.split > 0.02).then_some(self.split);
            self.worker.ask(Ask::Save { clip: c.clone(), motion: m.clone(), field: f.clone(), times: self.times, still: self.still, split, to });
        }
    }

    pub fn save_report(&mut self, to: &Path) {
        let (Some(c), Some(s), Some(v)) = (&self.clip, &self.signs, &self.verdict) else { return };
        let page = report::page(c, &self.buffers[1], s, v, &self.known(), &self.spots, self.motion.as_deref());
        match std::fs::write(to, page) {
            Ok(()) => self.say(format!("Written: {}", to.display())),
            Err(e) => self.say(format!("The report could not be written: {e}")),
        }
    }

    fn left(&mut self, ui: &mut Ui) {
        head(ui, "Machine", |_| {});
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            let line = |ui: &mut Ui, name: &str, tip: &str, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.label(small(name)).on_hover_text(tip);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui));
                });
            };
            let mut t = self.typed.clone();
            line(ui, "Speed on the plate", "Turns per minute, as the name plate of the motor says", &mut |ui| {
                ui.add_enabled(t.know_rpm, egui::DragValue::new(&mut t.rpm).range(60.0..=20000.0).speed(2.0).suffix(" /min"));
                ui.checkbox(&mut t.know_rpm, "").on_hover_text("Take the tick away when you do not know it");
            });
            line(ui, "Shaft runs", "How the shaft lies in the picture", &mut |ui| {
                ui.selectable_value(&mut t.side, false, "to me");
                ui.selectable_value(&mut t.side, true, "across");
            });
            line(ui, "Balls in the bearing", "Eight is common for middle-sized motors", &mut |ui| {
                ui.add(egui::DragValue::new(&mut t.balls).range(5..=24));
            });
            line(ui, "Shutter", "How long a picture is open. 0 if you do not know it", &mut |ui| {
                let s = t.shutter;
                ui.add(
                    egui::DragValue::new(&mut t.shutter)
                        .range(0.0..=20000.0)
                        .speed(5.0)
                        .custom_formatter(move |_, _| if s > 0.0 { format!("1/{s:.0} s") } else { "not known".into() }),
                );
            });
            let mut measure = false;
            line(ui, "Size", "Needed for mm/s. Click two points in the film whose distance you know", &mut |ui| {
                measure = ui.button("Measure").clicked();
                ui.label(mono(if t.scale > 0.0 { format!("{:.2} mm/px", t.scale) } else { "not known".into() }));
            });
            if measure {
                self.ruler = Some(Vec::new());
            }
            self.typed = t;
            if let Some(points) = &self.ruler {
                let two = if let [a, b] = points[..] { Some((a[0] - b[0]).hypot(a[1] - b[1])) } else { None };
                ui.label(RichText::new("Click both ends of something in the film, then type its length.").color(LAMP).size(12.0));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.ruler_mm).range(1.0..=10000.0).suffix(" mm"));
                    if ui.add_enabled(two.is_some_and(|d| d > 3.0), egui::Button::new("Use")).clicked() {
                        self.typed.scale = self.ruler_mm / two.unwrap() as f64;
                        self.ruler = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.ruler = None;
                    }
                });
            }
        });
        let mut remove = None;
        head(ui, "Spots", |ui| {
            ui.label(small("double-click adds one"));
        });
        let unit = self.unit();
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
            let mut changed = false;
            for i in 0..self.spots.len() {
                ui.horizontal(|ui| {
                    let on = i == self.chosen;
                    if ui.selectable_label(on, mono(format!("{}", i + 1))).clicked() {
                        self.chosen = i;
                        self.seen = None;
                    }
                    let s = &mut self.spots[i];
                    egui::ComboBox::from_id_salt(("role", i)).width(146.0).selected_text(words::role(s.role)).show_ui(ui, |ui| {
                        for r in Role::ALL {
                            changed |= ui.selectable_value(&mut s.role, r, words::role(r)).changed();
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("x").on_hover_text("Remove").clicked() {
                            remove = Some(i);
                        }
                        if let Some(m) = &self.motion {
                            let q = m.quality(s.at[0], s.at[1], s.radius);
                            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 8.0), Sense::hover());
                            ui.painter().rect_filled(r, 0.0, HEAD);
                            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(26.0 * q, 8.0)), 0.0, if q > 0.35 { UP } else { BAD });
                            resp.on_hover_text(if q > 0.35 {
                                "Good to measure"
                            } else {
                                "Hard to measure: plain surface, or something that spins. Move the spot to an edge, a bolt or a label."
                            });
                        }
                    });
                });
            }
            if changed {
                self.judge();
            }
        });
        if let Some(i) = remove {
            self.spots.remove(i);
            self.chosen = 0;
            self.judge();
        }
        head(ui, "Peaks", |ui| {
            ui.label(small(format!("spot {}, {}", self.chosen + 1, unit.1)));
        });
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
            if let Some(s) = &self.seen {
                let f1 = self.signs.as_ref().map_or(0.0, |s| s.speed as f32);
                egui::Grid::new("peaks").num_columns(4).striped(true).spacing(vec2(14.0, 3.0)).show(ui, |ui| {
                    ["Hz", "size", "noise x", "what"].iter().for_each(|t| {
                        ui.label(small(*t));
                    });
                    ui.end_row();
                    for p in s.spectrum.peaks(4.0, 1.5).iter().take(7) {
                        ui.label(mono(format!("{:.2}", p.f)));
                        ui.label(mono(number(p.size * unit.0)));
                        ui.label(mono(format!("{:.0}", p.above)));
                        let m = self.marks().into_iter().filter(|m| (m.f - p.f).abs() < 0.35).min_by(|a, b| (a.f - p.f).abs().total_cmp(&(b.f - p.f).abs()));
                        ui.label(mono(m.map_or(if f1 > 0.0 { format!("{:.2}x", p.f / f1) } else { String::new() }, |m| m.name)));
                        ui.end_row();
                    }
                });
            }
        });
        head(ui, "Journal", |_| {});
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                for (t, s) in &self.log {
                    ui.horizontal_top(|ui| {
                        ui.label(mono(format!("{:02}:{:02}", *t as u32 / 60, *t as u32 % 60)).size(10.0).color(SOFT));
                        ui.add(egui::Label::new(RichText::new(s).size(11.5)).wrap());
                    });
                }
            });
        });
    }

    fn marks(&self) -> Vec<Marker> {
        let Some(s) = self.signs.as_ref().filter(|s| s.speed > 0.0) else { return Vec::new() };
        let fps = self.known().fps;
        let mut all: Vec<(f64, String, Color32)> = [1.0, 2.0, 3.0, 4.0].iter().map(|o| (o * s.speed, format!("{o:.0}x"), TEXT)).collect();
        if let Some((ring, f)) = s.ring {
            all.push((f, ["outer ring", "inner ring"][ring].into(), LAMP));
        }
        all.into_iter()
            .map(|(f, name, colour)| {
                let at = folded(f, fps).0;
                let over = f > fps / 2.0;
                Marker { f: at as f32, name: if over { format!("{name} ({f:.0} Hz)") } else { name }, colour, folded: over }
            })
            .collect()
    }

    fn low(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.look(&ctx);
        let unit = self.unit();
        let marks = self.marks();
        let fps = self.known().fps as f32;
        let wide = ui.available_width();
        let band = if self.show == Show::All { None } else { self.bands().first().copied() };
        let name = self.spots.get(self.chosen).map_or(String::new(), |s| format!("{} {}", self.chosen + 1, words::role(s.role)));
        let mut own = None;
        let mut jump = None;
        let steady = self.signs.as_ref().filter(|s| s.down.is_some()).map(|s| s.steady);
        let key = |ui: &mut Ui| {
            ui.label(RichText::new("up").size(11.5).color(UP));
            ui.label(RichText::new("across").size(11.5).color(ACROSS));
        };
        let line = egui::Frame::new().fill(PANEL);
        Panel::left("spectrum").exact_size(wide * 0.38).resizable(false).frame(line).show(ui, |ui| {
            head(ui, "Frequencies", key);
            if let Some(s) = &self.seen {
                own = charts::spectrum(ui, &s.spectrum, unit.0, &format!("{name}   {}", unit.1), &marks, band, &mut self.band_from);
            }
        });
        Panel::left("fall").exact_size(wide * 0.20).resizable(false).frame(line).show(ui, |ui| {
            head(ui, "Waterfall", |ui| {
                ui.label(small("Hz over time"));
            });
            if let Some(s) = &self.seen
                && let Some(t) = &s.picture
            {
                jump = charts::waterfall(ui, &s.fall, t, self.now as f32 / fps, s.d.len() as f32 / fps).map(|t| t * fps);
            }
        });
        Panel::left("orbit").exact_size(wide * 0.15).resizable(false).frame(line).show(ui, |ui| {
            head(ui, "Path of the spot", |_| {});
            if let Some(s) = &self.seen {
                charts::orbit(ui, &s.path, &s.raw, self.now as usize, unit.0, unit.1);
            }
        });
        egui::CentralPanel::default().frame(line).show(ui, |ui| {
            head(ui, "Movement", key);
            if let Some(s) = &self.seen {
                jump = charts::time(ui, &s.raw, fps, self.now as f32, unit.0, &format!("{name}   {}", unit.1), steady).or(jump);
            }
        });
        if let Some(b) = own {
            self.set_show(Show::Own(b));
        }
        if let Some(t) = jump {
            self.now = t as f64;
            self.playing = false;
        }
    }

    fn report_ui(&mut self, ui: &mut Ui) {
        let (Some(s), Some(v)) = (&self.signs, &self.verdict) else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| ui.label(small("The report comes when the film is measured.")));
            return;
        };
        let known = self.known();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.label(RichText::new(words::headline(s, v)).size(20.0).color(if v.fault == Fault::Healthy { UP } else { LAMP }));
                if !v.unsure {
                    ui.label(words::meaning(v.fault));
                }
                ui.add_space(4.0);
                let mut order: Vec<usize> = (0..6).collect();
                order.sort_by(|a, b| v.chances[*b].total_cmp(&v.chances[*a]));
                for (k, i) in order.into_iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), Sense::hover());
                    let p = ui.painter();
                    let bar = Rect::from_min_size(r.min + vec2(128.0, 3.0), vec2((r.width() - 172.0).max(10.0), 9.0));
                    p.text(r.left_center(), Align2::LEFT_CENTER, words::name(Fault::ALL[i]), FontId::proportional(12.0), if k == 0 { TEXT } else { SOFT });
                    p.rect_filled(bar, 0.0, HEAD);
                    p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * v.chances[i], bar.height())), 0.0, if k == 0 { LAMP } else { SOFT });
                    p.text(
                        r.right_center(),
                        Align2::RIGHT_CENTER,
                        format!("{:.0} %", v.chances[i] * 100.0),
                        FontId::monospace(11.0),
                        if k == 0 { TEXT } else { SOFT },
                    );
                }
                if let Some(t) = &self.truth {
                    ui.add_space(8.0);
                    if self.told {
                        let right = !v.unsure && t.fault == v.fault;
                        ui.label(
                            RichText::new(format!(
                                "The truth: {}. {}",
                                words::trade(t.fault),
                                if v.unsure {
                                    "The program did not decide."
                                } else if right {
                                    "The answer is right."
                                } else {
                                    "The answer is not right."
                                }
                            ))
                            .color(if right { UP } else { BAD })
                            .size(15.0),
                        );
                    } else if ui.button("This film is simulated. Show the truth").clicked() {
                        self.told = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Why").size(15.0));
                for (sign, w) in v.reasons.iter().filter(|r| r.1.abs() > 0.25).take(5) {
                    ui.horizontal_top(|ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
                        let c = r.center();
                        let (line, col) = (Stroke::new(1.8, if *w > 0.0 { LAMP } else { ACROSS }), *w > 0.0);
                        ui.painter().hline(c.x - 4.0..=c.x + 4.0, c.y, line);
                        if col {
                            ui.painter().vline(c.x, c.y - 4.0..=c.y + 4.0, line);
                        }
                        resp.on_hover_text(if col { "Speaks for it" } else { "Speaks against it" });
                        ui.add(egui::Label::new(words::sentence(*sign, s, v, &known, *w > 0.0)).wrap()).on_hover_text(format!(
                            "{}: {:.2}, weight {w:+.2}",
                            NAMES[*sign],
                            s.list[*sign].unwrap_or(0.0)
                        ));
                    });
                }
                if !v.unsure {
                    ui.add_space(6.0);
                    ui.label(RichText::new("What to do").size(15.0));
                    for a in words::advice(v.fault) {
                        ui.label(*a);
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new("What this film cannot show").size(15.0));
                for l in words::limits(s, &known) {
                    ui.label(RichText::new(l).color(SOFT));
                }
                ui.add_space(6.0);
                ui.label(small("Learned from simulated machines. It is a hint for a closer look, not a safety check."));
            });
        });
    }

    fn lab_ui(&mut self, ctx: &egui::Context) {
        let Some(lab) = &mut self.lab else { return };
        let (mut go, mut keep) = (false, true);
        egui::Window::new("Break a machine and film it")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .open(&mut keep)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(small("The program does not get to know what you choose. Afterwards you can compare."));
                ui.add_space(4.0);
                let name = |f: Option<sim::Fault>| f.map_or("Surprise me", |f| words::name(tremorwright_studio::same(f)));
                egui::Grid::new("lab").num_columns(2).spacing(vec2(20.0, 8.0)).show(ui, |ui| {
                    ui.label("Fault");
                    egui::ComboBox::from_id_salt("fault").width(180.0).selected_text(name(lab.fault)).show_ui(ui, |ui| {
                        for f in [None].into_iter().chain(sim::Fault::ALL.map(Some)) {
                            ui.selectable_value(&mut lab.fault, f, name(f));
                        }
                    });
                    ui.end_row();
                    ui.label("Speed");
                    ui.add(egui::Slider::new(&mut lab.rpm, 720.0..=3000.0).suffix(" /min").max_decimals(0));
                    ui.end_row();
                    ui.label("Pictures each second");
                    ui.horizontal(|ui| {
                        for f in [30.0, 60.0, 120.0] {
                            ui.selectable_value(&mut lab.fps, f, format!("{f:.0}"));
                        }
                    });
                    ui.end_row();
                    ui.label("Camera");
                    ui.checkbox(&mut lab.hand, "held by hand");
                    ui.end_row();
                    ui.label("At the end");
                    ui.checkbox(&mut lab.off, "switch the machine off");
                    ui.end_row();
                });
                ui.add_space(6.0);
                go = ui.add(egui::Button::new(RichText::new("Film it").color(DESK).size(14.0)).fill(LAMP).min_size(vec2(90.0, 28.0))).clicked();
            });
        if go {
            let seed = self.next_seed.take().unwrap_or((ctx.input(|i| i.time) * 1e6) as u64);
            let (f, rpm, fps, hand, off) = (lab.fault, lab.rpm, lab.fps, lab.hand, lab.off);
            self.film_virtual(f, rpm, fps, hand, off, seed);
        }
        if go || !keep {
            self.lab = None;
        }
    }

    pub fn film_virtual(&mut self, fault: Option<sim::Fault>, rpm: f64, fps: f64, hand: bool, off: bool, seed: u64) {
        let fault = fault.unwrap_or(sim::Fault::ALL[(seed / 7 % 6) as usize]);
        let mut s = sim::chance(fault, seed);
        // Same machine, but at the wanted speed
        let k = rpm / 60.0 / s.speed;
        s.speed = rpm / 60.0;
        s.imbalance.iter_mut().for_each(|i| *i /= k.powf(1.5));
        if fault == sim::Fault::Resonance {
            let f = s.speed;
            sim::tune_ground(&mut s, 1, f);
        }
        s.steady = 5.0;
        s.run_down = if off { 7.0 } else { 0.0 };
        let take = Take { fps, seconds: if off { 9.0 } else { 6.0 }, hand: f32::from(hand), seed, ..Default::default() };
        let plate = s.speed;
        self.worker.ask(Ask::Film(Box::new(Truth { setup: s, take, fault: tremorwright_studio::same(fault), plate })));
    }

    fn keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        ui.input(|i| {
            for (key, big) in [(Key::F, Big::Film), (Key::M, Big::Machine)] {
                if i.key_pressed(key) {
                    self.big = if self.big == big { Big::All } else { big };
                }
            }
            if i.key_pressed(Key::Escape) {
                self.big = Big::All;
            }
            if i.key_pressed(Key::Space) {
                self.playing = !self.playing;
            }
            let step = f64::from(i.key_pressed(Key::ArrowRight)) - f64::from(i.key_pressed(Key::ArrowLeft));
            if step != 0.0 {
                self.playing = false;
                self.now = (self.now + step).max(0.0);
            }
        });
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(mut s) = self.script.take() {
            s.feed(self, ctx, raw);
            self.script = Some(s);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        // While a film of the window is made, time stands still between its pictures.
        let dt = match &self.script {
            Some(s) => s.step(),
            None => ui.input(|i| i.stable_dt).min(0.1),
        };
        self.clock += dt as f64;
        while let Some(s) = self.worker.heard() {
            self.hear(s);
        }
        if let Some(f) = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.load(&f);
        }
        if self.asked.as_ref().is_some_and(|a| *a != self.typed) && !self.worker.busy() && !ui.input(|i| i.pointer.any_down()) {
            self.judge();
        }
        self.keys(ui);
        if let Some(c) = &self.clip {
            if self.playing && self.field.is_some() {
                self.now = (self.now + dt as f64 * c.fps * self.slow as f64).rem_euclid(c.len() as f64);
                ui.ctx().request_repaint();
            }
            self.now = self.now.min((c.len() - 1) as f64 + 0.999);
        }
        if self.worker.busy() {
            ui.ctx().request_repaint_after_secs(0.05);
        }
        let line = |m: i8| egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(m, 0));
        Panel::top("top").exact_size(42.0).resizable(false).frame(line(10)).show(ui, |ui| self.top(ui));
        let rs = self.rs.clone();
        match self.big {
            Big::All => {}
            Big::Film => {
                Panel::bottom("transport big").exact_size(36.0).resizable(false).frame(line(8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        self.back(ui);
                        self.transport(ui);
                    })
                });
                egui::CentralPanel::default().frame(line(0)).show(ui, |ui| self.film_ui(ui));
                return;
            }
            Big::Machine => {
                egui::CentralPanel::default().frame(line(0)).show(ui, |ui| {
                    head(ui, "Where it sits", |ui| {
                        self.back(ui);
                        self.rig.tools(ui);
                    });
                    self.rig.ui(ui, &rs, dt);
                });
                return;
            }
        }
        let high = ui.available_height();
        Panel::left("left").exact_size(252.0).resizable(false).frame(line(0)).show(ui, |ui| self.left(ui));
        let side = (ui.available_width() * 0.33).clamp(330.0, 520.0);
        Panel::right("right").exact_size(side).resizable(false).frame(line(0)).show(ui, |ui| {
            Panel::top("rig").exact_size(high * 0.47).resizable(false).frame(line(0)).show(ui, |ui| {
                head(ui, "Where it sits", |ui| {
                    if ui.button("Large").on_hover_text("Fills the window (M)").clicked() {
                        self.big = Big::Machine;
                    }
                    self.rig.tools(ui);
                });
                self.rig.ui(ui, &rs, dt);
            });
            egui::CentralPanel::default().frame(line(0)).show(ui, |ui| {
                let note = self.rig.note();
                head(ui, "Report", |ui| {
                    ui.label(note);
                });
                self.report_ui(ui);
            });
        });
        Panel::bottom("low").exact_size((high * 0.31).max(190.0)).resizable(false).frame(line(0)).show(ui, |ui| self.low(ui));
        egui::CentralPanel::default().frame(line(0)).show(ui, |ui| {
            let name = self.clip.as_ref().map_or(String::new(), |c| c.name.clone());
            head(ui, "Film", |ui| {
                if ui.button("Large").on_hover_text("Fills the window (F)").clicked() {
                    self.big = Big::Film;
                }
                if ui.checkbox(&mut self.still, "Hold the camera still").on_hover_text("Takes the shake of the hand out of the enlarged side").changed() {
                    self.drawn = None;
                }
                ui.label(small(name));
            });
            Panel::bottom("transport").exact_size(36.0).resizable(false).frame(line(8)).show(ui, |ui| self.transport(ui));
            egui::CentralPanel::default().frame(line(0)).show(ui, |ui| self.film_ui(ui));
        });
        let ctx = ui.ctx().clone();
        self.lab_ui(&ctx);
        if let Some(s) = &self.script {
            s.pointer(&ctx);
        }
    }
}
