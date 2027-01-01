//! Plays a list of steps in the real window, for tests and for films of the program.
//!
//! One step on a line: `wait 0.5`, `settle`, `click X Y`, `double X Y`, `glide X Y SECONDS`, `down`, `up`, `shot FILE`,
//! `film FILE` starts a film of the window and `end` closes it, `split 0.4`, `times 80`, `show once`, `pace 0.12`, `at 3.5`, `play`, `pause`,
//! `open FILE`, `make FAULT RPM FPS hand|still off|on SEED`, `apart 1`, `cut`, `xray`, `big film|machine|all`, `passes 64`, `wobble 90`, `spot 2`, `truth`, `view TURN LIFT FAR X Y Z`,
//! `save FILE`, `report FILE`, `say`, `quit`. A `>` before `split`, `times`, `apart` or `view` with seconds at the end glides there.

use crate::app::{App, Big, Show};
use eframe::egui::{self, Color32, Event, Modifiers, PointerButton, Pos2, Stroke, pos2, vec2};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tremorwright_engine::video::Writer;
use tremorwright_machine::sim::Fault;

const FPS: u32 = 30;
type Px = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

struct Glide {
    what: String,
    from: Vec<f32>,
    to: Vec<f32>,
    began: f64,
    long: f64,
}

pub struct Script {
    lines: VecDeque<String>,
    until: f64,
    more: VecDeque<Vec<Event>>,
    shot: Option<(Px, Option<String>)>,
    film: Option<Writer>,
    /// Time of the window goes on for this frame
    tick: bool,
    /// Frames to wait until the window shows what was changed
    rest: u32,
    mouse: Pos2,
    pressed: f64,
    glides: Vec<Glide>,
    now: f64,
    begun: f64,
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

impl Script {
    pub fn load(file: &str) -> Result<Self, String> {
        let t = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        Ok(Self {
            lines: t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect(),
            until: 0.0,
            more: VecDeque::new(),
            shot: None,
            film: None,
            tick: true,
            rest: 0,
            mouse: pos2(-50.0, -50.0),
            pressed: -1.0,
            glides: Vec::new(),
            now: 0.0,
            begun: -1.0,
        })
    }

    pub fn step(&self) -> f32 {
        if self.tick { 1.0 / FPS as f32 } else { 0.0 }
    }

    /// A drawn mouse pointer, because pictures of the window do not hold the real one
    pub fn pointer(&self, ctx: &egui::Context) {
        if self.film.is_none() || self.mouse.x < 0.0 {
            return;
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("script mouse")));
        let since = (self.now - self.pressed) as f32;
        if (0.0..0.35).contains(&since) {
            p.circle_stroke(self.mouse, 6.0 + since * 60.0, Stroke::new(2.0, Color32::WHITE.gamma_multiply(1.0 - since / 0.35)));
        }
        let m = |x: f32, y: f32| self.mouse + vec2(x, y) * 1.25;
        p.add(egui::Shape::Path(egui::epaint::PathShape {
            points: vec![m(0.0, 0.0), m(0.0, 16.0), m(3.8, 12.4), m(6.4, 18.0), m(9.0, 16.8), m(6.4, 11.4), m(11.6, 11.4)],
            closed: true,
            fill: Color32::BLACK,
            stroke: Stroke::new(1.4, Color32::WHITE).into(),
        }));
    }

    fn picture(&mut self, ctx: &egui::Context, to: Option<String>) {
        let px: Px = Default::default();
        let p = px.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img: Arc<egui::ColorImage>| {
            *p.lock().expect("one writer") = Some(img);
        })));
        self.shot = Some((px, to));
    }

    fn button(&self, down: bool) -> Event {
        Event::PointerButton { pos: self.mouse, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }
    }

    fn set(app: &mut App, what: &str, v: &[f32]) {
        match what {
            "split" => app.split = v[0],
            "times" => app.set_times(v[0]),
            "apart" => app.rig.apart = v[0],
            "view" => {
                let r = &mut app.rig;
                (r.turn, r.lift, r.far) = (v[0], v[1], v[2]);
                r.target = glam::vec3(v[3], v[4], v[5]);
            }
            _ => {}
        }
    }

    pub fn feed(&mut self, app: &mut App, ctx: &egui::Context, raw: &mut egui::RawInput) {
        ctx.request_repaint();
        self.tick = false;
        // The real mouse of the person at the computer does not disturb the test.
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_)
                    | Event::PointerGone
                    | Event::PointerButton { .. }
                    | Event::MouseWheel { .. }
                    | Event::Key { .. }
                    | Event::Text(_)
                    | Event::MouseMoved(_)
            )
        });
        raw.focused = true;
        if let Some((px, to)) = &self.shot {
            let Some(img) = px.lock().expect("one writer").take() else { return };
            let [w, h] = [img.resolution()[0], img.resolution()[1]];
            let bytes: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b(), 255]).collect();
            if let Some(f) = to {
                if let Err(e) = image::save_buffer(f, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                    println!("shot: {e}");
                }
            } else if let Some(film) = &mut self.film
                && let Err(e) = film.add_rgba(&bytes)
            {
                println!("film: {e}");
            }
            self.shot = None;
        }
        if self.rest > 0 {
            self.rest -= 1;
            if self.rest == 0 && self.film.is_some() {
                self.picture(ctx, None);
            }
            return;
        }
        // One step of time
        self.tick = true;
        self.now += 1.0 / FPS as f64;
        if self.film.is_some() {
            self.rest = 1;
        }
        let now = self.now;
        for g in &self.glides {
            let t = ease((((now - g.began) / g.long) as f32).clamp(0.0, 1.0));
            let v: Vec<f32> = g.from.iter().zip(&g.to).map(|(a, b)| a + (b - a) * t).collect();
            if g.what == "mouse" { self.mouse = pos2(v[0], v[1]) } else { Self::set(app, &g.what, &v) }
        }
        self.glides.retain(|g| now < g.began + g.long);
        raw.events.push(Event::PointerMoved(self.mouse));
        if let Some(e) = self.more.pop_front() {
            if e.iter().any(|e| matches!(e, Event::PointerButton { pressed: true, .. })) {
                self.pressed = now;
            }
            raw.events.extend(e);
            return;
        }
        while now >= self.until && self.more.is_empty() && self.shot.is_none() {
            let Some(line) = self.lines.front().cloned() else { return };
            let glides = line.starts_with('>');
            let mut w = line.trim_start_matches('>').split_whitespace();
            let cmd = w.next().unwrap_or("").to_string();
            let rest: Vec<&str> = w.collect();
            let n: Vec<f32> = rest.iter().filter_map(|v| v.parse().ok()).collect();
            let first = n.first().copied().unwrap_or(0.0);
            let arg = line.split_once(' ').map_or("", |s| s.1).to_string();
            if cmd == "settle" {
                if self.begun < 0.0 {
                    self.begun = now;
                }
                if !app.settled() && now - self.begun < 6000.0 {
                    return;
                }
                self.begun = -1.0;
            }
            self.lines.pop_front();
            if glides {
                let from = match cmd.as_str() {
                    "split" => vec![app.split],
                    "times" => vec![app.times],
                    "apart" => vec![app.rig.apart],
                    _ => vec![app.rig.turn, app.rig.lift, app.rig.far, app.rig.target.x, app.rig.target.y, app.rig.target.z],
                };
                let long = *n.last().unwrap_or(&1.0) as f64;
                self.glides.push(Glide { what: cmd, from, to: n[..n.len() - 1].to_vec(), began: now, long });
                continue;
            }
            match cmd.as_str() {
                "wait" => self.until = now + first as f64,
                "glide" => {
                    let long = n[2] as f64;
                    self.glides.push(Glide { what: "mouse".into(), from: vec![self.mouse.x, self.mouse.y], to: vec![n[0], n[1]], began: now, long });
                    self.until = now + long + 0.05;
                }
                "mouse" => self.mouse = pos2(n[0], n[1]),
                "down" => self.more.push_back(vec![self.button(true)]),
                "up" => self.more.push_back(vec![self.button(false)]),
                "click" | "double" => {
                    self.mouse = pos2(n[0], n[1]);
                    self.more.push_back(vec![Event::PointerMoved(self.mouse)]);
                    for _ in 0..if cmd == "double" { 2 } else { 1 } {
                        self.more.push_back(vec![self.button(true)]);
                        self.more.push_back(vec![self.button(false)]);
                    }
                }
                "split" | "times" | "apart" | "view" => Self::set(app, &cmd, &n),
                "show" => app.set_show(match rest[0] {
                    "once" => Show::Once,
                    "twice" => Show::Twice,
                    "beat" => Show::Beat,
                    "all" => Show::All,
                    _ => Show::Own([n[0], n[1]]),
                }),
                "pace" => app.slow = first,
                "at" => app.now = first as f64 * app.clip.as_ref().map_or(60.0, |c| c.fps),
                "play" => app.playing = true,
                "pause" => app.playing = false,
                "cut" => (app.rig.cut, app.rig.xray) = (!app.rig.cut, false),
                "xray" => (app.rig.xray, app.rig.cut) = (!app.rig.xray, false),
                "spot" => app.choose(first as usize - 1),
                "big" => {
                    app.big = match rest[0] {
                        "film" => Big::Film,
                        "machine" => Big::Machine,
                        _ => Big::All,
                    }
                }
                "seed" => app.next_seed = Some(first as u64),
                "passes" => app.rig.passes = first as u32,
                "wobble" => app.rig.times = first,
                "truth" => app.told = true,
                "open" => app.load(Path::new(&arg)),
                "make" => {
                    let f = Fault::ALL.into_iter().find(|f| format!("{f:?}").eq_ignore_ascii_case(rest[0]));
                    app.film_virtual(f, n[0] as f64, n[1] as f64, rest[3] == "hand", rest[4] == "off", n[2] as u64);
                    app.verdict = None;
                }
                "save" => app.save_film(arg.into()),
                "report" => app.save_report(Path::new(&arg)),
                "film" => match Writer::new(
                    Path::new(&arg),
                    [ctx.content_rect().width() as u32, ctx.content_rect().height() as u32].map(|v| (v as f32 * ctx.pixels_per_point()) as u32),
                    FPS,
                    9_000_000,
                ) {
                    Ok(f) => {
                        self.film = Some(f);
                        self.rest = 1;
                        return;
                    }
                    Err(e) => println!("film: {e}"),
                },
                "end" => {
                    if let Some(Err(e)) = self.film.take().map(Writer::end) {
                        println!("film: {e}");
                    }
                }
                "shot" => self.picture(ctx, Some(arg)),
                "say" => {
                    println!(
                        "{:?} split {} times {:.0} now {:.0} {:.1?}",
                        app.verdict.as_ref().map(|v| (v.fault, v.chances, v.unsure)),
                        app.split,
                        app.times,
                        app.now,
                        app.signs.as_ref().map(|s| (s.speed, s.steady, s.list))
                    );
                    app.log.iter().for_each(|l| println!("  {}", l.1));
                }
                "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                "settle" => {}
                _ => println!("not known: {line}"),
            }
        }
    }
}
