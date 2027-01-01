//! The 3D machine beside the film: shows the named fault, enlarged, with the suspect part glowing.

use crate::theme::*;
use eframe::egui::{self, Rect, RichText, Sense, TextureId, Ui, pos2, vec2};
use eframe::{egui_wgpu::RenderState, wgpu};
use glam::{Vec3, vec3};
use std::collections::HashSet;
use std::sync::Arc;
use tremorwright_doctor::{Fault, Role};
use tremorwright_machine::parts::{Group, Machine, Moves, Pose, foot_at, middle};
use tremorwright_machine::{plan, sim};
use tremorwright_render::{Renderer, Shake, Shutter, View};

pub struct Rig {
    pen: Renderer,
    pub machine: Arc<Machine>,
    runs: Vec<sim::Run>,
    pub fault: Option<Fault>,
    /// Foot or bearing at the far end (0), beside the coupling (1), or not known (2)
    pub end: usize,
    pub suspects: HashSet<usize>,
    pub turn: f32,
    pub lift: f32,
    pub far: f32,
    pub target: Vec3,
    pub apart: f32,
    apart_now: f32,
    pub cut: bool,
    cut_now: f32,
    pub xray: bool,
    xray_now: f32,
    pub moving: bool,
    pub times: f32,
    clock: f64,
    glow_clock: f32,
    tex: Option<TextureId>,
    size: [u32; 2],
    /// The picture is finished and nothing changes
    seen: Option<View>,
    pub passes: u32,
}

/// Parts that belong to a fault
fn suspects(m: &Machine, f: Fault, end: usize) -> HashSet<usize> {
    let foot = |k: usize| foot_at(plan::MOTOR, k);
    (0..m.parts.len())
        .filter(|i| {
            let p = &m.parts[*i];
            if p.group == Group::Room && f != Fault::Resonance {
                return false;
            }
            match f {
                Fault::Healthy => false,
                Fault::Imbalance => p.moves == Moves::Shaft(0) && p.group == Group::Motor,
                Fault::Misalignment => p.group == Group::Coupling && (middle(m, p).x - plan::COUPLING as f32).abs() < 0.14 && !p.name.contains("uard"),
                Fault::Looseness => {
                    let c = middle(m, p);
                    (0..4).filter(|k| end == 2 || k / 2 == end).any(|k| (c - foot(k)).length() < 0.06)
                        && ["Bolt", "Bolt shank", "Washer", "Nut", "Shim"].contains(&p.name)
                }
                Fault::Bearing => {
                    p.name.starts_with("Bearing")
                        && p.name != "Bearing cover"
                        && (middle(m, p).x - plan::BEARINGS[end] as f32).abs() < 0.04
                        && p.group == Group::Motor
                }
                Fault::Resonance => p.group == Group::Base && !p.name.starts_with("Name") && p.label == 0,
            }
        })
        .collect()
}

impl Rig {
    pub fn new(rs: &RenderState, machine: Arc<Machine>) -> Self {
        // One typical machine for each fault, with the foot in front loose
        let runs = sim::Fault::ALL
            .iter()
            .map(|f| {
                let mut s = sim::Setup { speed: 24.0, seed: 5, damping: 1.4, ..Default::default() };
                match f {
                    sim::Fault::Healthy => {}
                    sim::Fault::Imbalance => s.imbalance[0] = 2.2,
                    sim::Fault::Misalignment => (s.offset, s.bend) = (0.45, 0.5),
                    sim::Fault::Looseness => (s.gap, s.imbalance[0], s.loose_foot) = (0.3, 1.0, 3),
                    sim::Fault::Bearing => (s.dent, s.dent_at) = (8.0, 1),
                    sim::Fault::Resonance => {
                        s.imbalance[0] = 0.25;
                        s.damping = 0.6;
                        sim::tune_ground(&mut s, 1, 24.0);
                    }
                }
                sim::run(&s, 2.0)
            })
            .collect();
        Self {
            pen: Renderer::new(&rs.device, &rs.queue, &machine),
            machine,
            runs,
            fault: None,
            end: 1,
            suspects: HashSet::new(),
            turn: -0.42,
            lift: 0.30,
            far: 2.75,
            target: vec3(-0.12, 0.46, 0.0),
            apart: 0.0,
            apart_now: 0.0,
            cut: false,
            cut_now: 9.0,
            xray: false,
            xray_now: 0.0,
            moving: true,
            times: 90.0,
            clock: 0.0,
            glow_clock: 0.0,
            tex: None,
            size: [0; 2],
            seen: None,
            passes: 12,
        }
    }

    /// Shows a fault: the parts glow, and the view turns to them.
    pub fn show(&mut self, f: Option<Fault>, end: usize) {
        if self.fault == f && self.end == end {
            return;
        }
        self.fault = f;
        self.end = end;
        self.suspects = f.map(|f| suspects(&self.machine, f, end)).unwrap_or_default();
        let s = &self.suspects;
        self.pen.glow(|i| if s.contains(&i) { 1.0 } else { 0.0 });
        let x = plan::BEARINGS[end.min(1)] as f32;
        (self.cut, self.xray) = (matches!(f, Some(Fault::Imbalance | Fault::Bearing | Fault::Misalignment)), false);
        (self.target, self.far, self.turn, self.lift) = match f {
            Some(Fault::Imbalance) => (vec3(-0.55, 0.45, 0.0), 1.75, -0.35, 0.28),
            Some(Fault::Misalignment) => (vec3(-0.17, 0.44, 0.0), 1.45, 0.35, 0.30),
            Some(Fault::Looseness) if end == 2 => (vec3(plan::MOTOR as f32, 0.38, 0.1), 1.65, 0.3, 0.32),
            Some(Fault::Looseness) => (vec3(foot_at(plan::MOTOR, end * 2 + 1).x, 0.36, 0.1), 1.25, 0.4, 0.34),
            Some(Fault::Bearing) => (vec3(x, 0.45, 0.0), 0.95, 0.5, 0.22),
            Some(Fault::Resonance) => (vec3(0.0, 0.38, 0.0), 3.0, -0.45, 0.30),
            _ => (vec3(-0.12, 0.46, 0.0), 2.75, -0.42, 0.30),
        };
    }

    pub fn look(&self, size: [u32; 2]) -> View {
        let (st, ct) = self.turn.sin_cos();
        let (sl, cl) = self.lift.sin_cos();
        let far = self.far * (1.0 + 0.55 * self.apart_now) * if (size[0] as f32) < 1.25 * size[1] as f32 { 1.2 } else { 1.0 };
        let target = self.target.lerp(vec3(0.05, 0.62, 0.15), self.apart_now);
        View {
            eye: target + far * vec3(st * cl, sl, ct * cl),
            target,
            tall: 32.0,
            size,
            passes: self.passes,
            apart: self.apart_now,
            cut: self.cut_now,
            xray: self.xray_now,
            time: self.glow_clock,
            glow: [3.4, 0.62, 0.05],
            bright: 0.92,
            ..Default::default()
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, rs: &RenderState, dt: f32) {
        let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }
        let k = ui.ctx().pixels_per_point();
        let size = [(rect.width() * k) as u32, (rect.height() * k) as u32].map(|v| v.max(16));
        if r.dragged_by(egui::PointerButton::Primary) {
            let d = r.drag_delta();
            self.turn -= d.x * 0.006;
            self.lift = (self.lift + d.y * 0.005).clamp(-0.05, 1.35);
        }
        if r.dragged_by(egui::PointerButton::Secondary) || r.dragged_by(egui::PointerButton::Middle) {
            let d = r.drag_delta() * self.far * 0.0012;
            self.target += vec3(-d.x * self.turn.cos(), d.y, d.x * self.turn.sin());
        }
        if r.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta().y);
            self.far = (self.far * (-s * 0.0016).exp()).clamp(0.4, 5.5);
        }
        // Everything glides to its new place
        let ease = 1.0 - (-dt * 5.0).exp();
        let glide = |now: &mut f32, want: f32, ease: f32| if (*now - want).abs() < 0.002 { *now = want } else { *now += (want - *now) * ease };
        glide(&mut self.apart_now, self.apart, ease);
        glide(&mut self.xray_now, f32::from(self.xray), ease);
        // The cut comes in from the front
        let want = if self.cut { 0.0 } else { 0.45 };
        if self.cut_now > 1.0 && self.cut {
            self.cut_now = 0.45;
        }
        glide(&mut self.cut_now, want, ease);
        if !self.cut && self.cut_now >= 0.445 {
            self.cut_now = 9.0;
        }
        if self.moving {
            // One turn takes about two seconds, so that the eye can follow
            self.clock += dt as f64 * 0.022;
        }
        self.glow_clock += dt;
        let still = !self.moving && self.suspects.is_empty();
        let v = self.look(size);
        let fault = self.fault.unwrap_or(Fault::Healthy);
        let run = &self.runs[Fault::ALL.iter().position(|f| *f == fault).unwrap()];
        let second = {
            // There and on: the run repeats after whole turns
            let long = 36.0 / 24.0;
            self.clock.rem_euclid(long)
        };
        let times = self.times * if fault == Fault::Bearing { 6.0 } else { 1.0 };
        let mut pose = Pose::of(run, second, times);
        pose.turn = self.clock * 24.0 * std::f64::consts::TAU;
        let moment = |_: f64| (pose.clone(), Shake::default());
        let same = still && self.seen.as_ref().is_some_and(|s| View { time: v.time, ..s.clone() } == v);
        if same {
            if self.pen.more(&v, Shutter::default(), &moment) < 160 {
                ui.ctx().request_repaint();
            }
        } else {
            self.pen.draw(&v, Shutter::default(), &moment);
            ui.ctx().request_repaint();
        }
        self.seen = Some(v.clone());
        if size != self.size || self.tex.is_none() {
            self.size = size;
            let mut w = rs.renderer.write();
            if let Some(t) = self.tex.take() {
                w.free_texture(&t);
            }
            self.tex = self.pen.view().map(|v| w.register_native_texture(&rs.device, v, wgpu::FilterMode::Linear));
        }
        let p = ui.painter_at(rect);
        if let Some(t) = self.tex {
            p.image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        // The name of the suspect, with a line to it
        if let Some((name, at)) = self.pointer() {
            let q = v.project(at + self.apart_now * self.suspects.iter().next().map_or(Vec3::ZERO, |i| self.machine.parts[*i].apart));
            let q = rect.min + vec2(q[0], q[1]) / k;
            let g = p.layout_no_wrap(name.into(), egui::FontId::proportional(14.0), TEXT);
            let to = pos2((q.x + 70.0).min(rect.right() - g.size().x - 20.0).max(rect.left() + 12.0), rect.top() + 26.0);
            let line = egui::Stroke::new(1.3, LAMP);
            p.line_segment([q, pos2(to.x - 8.0, to.y + 8.0)], line);
            p.circle_filled(q, 3.0, LAMP);
            let b = Rect::from_min_size(to - vec2(8.0, 4.0), g.size() + vec2(16.0, 8.0));
            p.rect_filled(b, 2.0, DESK.gamma_multiply(0.88));
            p.rect_stroke(b, 2.0, line, egui::StrokeKind::Inside);
            p.galley(to, g, TEXT);
        }
        r.on_hover_text("Drag to turn, wheel to come closer, right button to move");
    }

    fn pointer(&self) -> Option<(&'static str, Vec3)> {
        let x = plan::BEARINGS[self.end.min(1)] as f32;
        Some(match self.fault? {
            Fault::Healthy => return None,
            Fault::Imbalance => ("Heavy side of the rotor", vec3(plan::MOTOR as f32, 0.50, 0.08)),
            Fault::Misalignment => ("Coupling is bent in every turn", vec3(plan::COUPLING as f32, 0.50, 0.03)),
            Fault::Looseness if self.end == 2 => ("One of these feet is loose", foot_at(plan::MOTOR, 3) + Vec3::Y * 0.03),
            Fault::Looseness => {
                (if self.end == 1 { "Loose foot, coupling end" } else { "Loose foot, far end" }, foot_at(plan::MOTOR, self.end * 2 + 1) + Vec3::Y * 0.03)
            }
            Fault::Bearing => (if self.end == 1 { "Bearing at the coupling" } else { "Bearing at the fan" }, vec3(x, 0.50, 0.02)),
            Fault::Resonance => ("The base swings along", vec3(-0.3, 0.22, 0.3)),
        })
    }

    pub fn tools(&mut self, ui: &mut Ui) {
        ui.toggle_value(&mut self.moving, "Move").on_hover_text("Shows the movement of this fault, strongly enlarged and slowed down");
        if ui.toggle_value(&mut self.xray, "X-ray").on_hover_text("Housings become clear").clicked() && self.xray {
            self.cut = false;
        }
        if ui.toggle_value(&mut self.cut, "Cut").on_hover_text("Takes the front half of the housings away").clicked() && self.cut {
            self.xray = false;
        }
        ui.spacing_mut().slider_width = 74.0;
        ui.visuals_mut().widgets.inactive.bg_fill = crate::theme::LINE;
        ui.add(egui::Slider::new(&mut self.apart, 0.0..=1.0).show_value(false))
            .on_hover_text(format!("Takes the machine apart: {} parts", self.machine.parts.len()));
        ui.label(small("Take apart"));
    }

    pub fn note(&self) -> RichText {
        small(if self.fault.is_some_and(|f| f != Fault::Healthy) { "A model of the named fault, not a copy of your machine" } else { "The model machine" })
    }
}

/// Which end of the motor a spot belongs to
pub fn end_of(r: Role) -> usize {
    usize::from(!matches!(r, Role::MotorFar | Role::FootFar))
}
