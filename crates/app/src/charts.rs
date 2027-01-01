//! Charts, drawn line by line.

use crate::theme::*;
use eframe::egui::{Align2, Color32, ColorImage, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, TextureHandle, Ui, pos2, vec2};
use tremorwright_engine::spectrum::{Spectrum, Waterfall};

pub struct Marker {
    pub f: f32,
    pub name: String,
    pub colour: Color32,
    /// The true frequency lies higher, the film shows it here
    pub folded: bool,
}

fn font() -> FontId {
    FontId::monospace(10.0)
}

fn paper(ui: &mut Ui) -> (Rect, Rect, Response, Painter) {
    let (all, r) = ui.allocate_exact_size(ui.available_size().max(vec2(30.0, 30.0)), Sense::click_and_drag());
    let p = ui.painter_at(all);
    p.rect_filled(all, 0.0, DESK);
    let inner = Rect::from_min_max(all.min + vec2(42.0, 8.0), all.max - vec2(8.0, 18.0));
    (all, inner, r, p)
}

/// A round step for about `n` lines
fn step(span: f32, n: f32) -> f32 {
    let raw = (span / n).max(1e-9);
    let ten = 10f32.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|s| *s >= raw).unwrap_or(ten)
}

pub fn number(v: f32) -> String {
    let a = v.abs();
    if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 9.95 {
        format!("{v:.1}")
    } else if a >= 0.0995 || a == 0.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

/// Size of the movement for each frequency. Gives back a band when one was drawn with the mouse.
pub fn spectrum(ui: &mut Ui, s: &Spectrum, unit: f32, name: &str, marks: &[Marker], band: Option<[f32; 2]>, start: &mut Option<f32>) -> Option<[f32; 2]> {
    let (_, r, resp, p) = paper(ui);
    if s.x.len() < 8 {
        return None;
    }
    let top_f = s.df * s.x.len() as f32;
    let from = (0.8 / s.df) as usize;
    let high = s.x[from..].iter().chain(&s.y[from..]).copied().fold(1e-9, f32::max) * unit * 1.9;
    let low = high / 900.0;
    let x = |f: f32| r.left() + f / top_f * r.width();
    let y = |v: f32| r.bottom() - ((v.max(low) / low).ln() / (high / low).ln()).clamp(0.0, 1.0) * r.height();
    if let Some([a, b]) = band {
        p.rect_filled(Rect::from_x_y_ranges(x(a)..=x(b.min(top_f)), r.y_range()), 0.0, LAMP.gamma_multiply(0.13));
    }
    let g = step(top_f, r.width() / 62.0);
    let mut f = 0.0;
    while f <= top_f * 1.001 {
        p.vline(x(f), r.y_range(), Stroke::new(1.0, GRID));
        if x(f) < r.right() - 22.0 {
            p.text(pos2(x(f), r.bottom() + 3.0), Align2::CENTER_TOP, format!("{f:.0}"), font(), SOFT);
        }
        f += g;
    }
    p.text(pos2(r.right(), r.bottom() + 3.0), Align2::RIGHT_TOP, "Hz", font(), TEXT);
    let mut v = 10f32.powf(low.log10().ceil());
    while v < high {
        p.hline(r.x_range(), y(v), Stroke::new(1.0, GRID));
        p.text(pos2(r.left() - 4.0, y(v)), Align2::RIGHT_CENTER, number(v), font(), SOFT);
        v *= 10.0;
    }
    p.text(pos2(r.left() + 4.0, r.top()), Align2::LEFT_TOP, name, font(), TEXT);
    // Names of the beats, those that would lie on each other go one line lower
    let mut used: Vec<(f32, f32, f32)> = Vec::new();
    for m in marks {
        let at = x(m.f);
        let g = p.layout_no_wrap(m.name.clone(), font(), m.colour);
        let left = if at + g.size().x + 8.0 > r.right() { at - g.size().x - 4.0 } else { at + 4.0 };
        let right = left + g.size().x + 6.0;
        let row = (0..6).map(|k| k as f32).find(|k| used.iter().all(|(a, b, w)| (*w - *k).abs() > 0.1 || right < *a || left > *b)).unwrap_or(5.0);
        used.push((left, right, row));
        let line = Stroke::new(1.0, m.colour.gamma_multiply(0.75));
        if m.folded {
            p.extend(Shape::dashed_line(&[pos2(at, r.top()), pos2(at, r.bottom())], line, 3.0, 4.0));
        } else {
            p.vline(at, r.y_range(), line);
        }
        let q = pos2(left, r.top() + 14.0 + row * 13.0);
        p.rect_filled(Rect::from_min_size(q - vec2(2.0, 0.0), g.size() + vec2(4.0, 0.0)), 0.0, DESK);
        p.galley(q, g, m.colour);
    }
    for (line, c) in [(&s.x, ACROSS), (&s.y, UP)] {
        // The largest value of each column of pixels
        let n = r.width().max(1.0) as usize;
        let pts: Vec<Pos2> = (0..n)
            .map(|i| {
                let (a, b) = ((i as f32 / n as f32 * line.len() as f32) as usize, ((i + 1) as f32 / n as f32 * line.len() as f32).ceil() as usize);
                pos2(r.left() + i as f32, y(line[a..b.clamp(a + 1, line.len())].iter().copied().fold(0.0, f32::max) * unit))
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(1.3, c)));
    }
    let f_at = |q: Pos2| ((q.x - r.left()) / r.width() * top_f).clamp(0.0, top_f);
    if let Some(q) = resp.hover_pos().filter(|q| r.contains(*q)) {
        let f = f_at(q);
        let i = ((f / s.df) as usize).min(s.x.len() - 1);
        p.vline(q.x, r.y_range(), Stroke::new(1.0, SOFT));
        p.text(
            pos2(r.right(), r.top()),
            Align2::RIGHT_TOP,
            format!("{f:.2} Hz   across {}   up {}", number(s.x[i] * unit), number(s.y[i] * unit)),
            font(),
            TEXT,
        );
    }
    if resp.drag_started() {
        *start = resp.interact_pointer_pos().map(f_at);
    }
    if let (Some(a), Some(q)) = (*start, resp.interact_pointer_pos()) {
        let b = f_at(q);
        p.rect_filled(Rect::from_x_y_ranges(x(a.min(b))..=x(a.max(b)), r.y_range()), 0.0, LAMP.gamma_multiply(0.25));
        if resp.drag_stopped() {
            *start = None;
            return ((b - a).abs() > 0.4).then_some([a.min(b), a.max(b)]);
        }
    }
    None
}

pub fn waterfall_picture(w: &Waterfall) -> ColorImage {
    let bins = w.bins.clamp(1, 512);
    let from = ((1.5 / w.df) as usize).min(bins / 4);
    let mut all: Vec<f32> = w.rows.iter().flat_map(|r| r[from..].iter().copied()).collect();
    all.sort_by(f32::total_cmp);
    let (lo, hi) = (all[all.len() / 2].max(1e-7), all[all.len() - 1 - all.len() / 2000].max(2e-7));
    let mut px = Vec::with_capacity(bins * w.rows.len());
    for r in &w.rows {
        for b in 0..bins {
            let i = b * w.bins / bins;
            let v = r[i..((b + 1) * w.bins / bins).max(i + 1).min(r.len())].iter().copied().fold(0.0, f32::max);
            px.push(heat((v / lo).max(1.0).ln() / (hi / lo).ln().max(0.1)));
        }
    }
    ColorImage::new([bins, w.rows.len()], px)
}

/// Frequencies over time, the newest at the bottom. A click jumps to that moment.
pub fn waterfall(ui: &mut Ui, w: &Waterfall, tex: &TextureHandle, now: f32, long: f32) -> Option<f32> {
    let (_, r, resp, p) = paper(ui);
    if w.rows.is_empty() {
        return None;
    }
    // A row shows the piece of time around it
    let lead = 0.5 * (long - w.dt * (w.rows.len() - 1) as f32).max(0.0);
    let y = |t: f32| r.top() + t / long * r.height();
    p.image(tex.id(), Rect::from_x_y_ranges(r.x_range(), y(lead)..=y(long - lead)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    let top_f = w.df * w.bins as f32;
    let g = step(top_f, r.width() / 48.0);
    let mut f = 0.0;
    while f <= top_f * 1.001 {
        let x = r.left() + f / top_f * r.width();
        p.vline(x, r.bottom()..=r.bottom() + 3.0, Stroke::new(1.0, SOFT));
        p.text(pos2(x, r.bottom() + 3.0), Align2::CENTER_TOP, format!("{f:.0}"), font(), SOFT);
        f += g;
    }
    let g = step(long, r.height() / 30.0);
    let mut t = 0.0;
    while t <= long {
        p.text(pos2(r.left() - 4.0, y(t)), Align2::RIGHT_CENTER, format!("{t:.0} s"), font(), SOFT);
        t += g;
    }
    p.hline(r.x_range(), y(now), Stroke::new(1.0, LAMP));
    p.rect_stroke(r, 0.0, Stroke::new(1.0, LINE), eframe::egui::StrokeKind::Inside);
    if resp.clicked() || resp.dragged() { resp.interact_pointer_pos().map(|q| ((q.y - r.top()) / r.height()).clamp(0.0, 1.0) * long) } else { None }
}

/// The path of a spot, seen from the front
pub fn orbit(ui: &mut Ui, path: &[[f32; 2]], raw: &[[f32; 2]], now: usize, unit: f32, name: &str) {
    let (all, _, _, p) = paper(ui);
    let c = all.center() - vec2(0.0, 3.0);
    let side = 0.40 * all.width().min(all.height());
    let most = path.iter().map(|v| v[0].hypot(v[1])).fold(1e-6, f32::max);
    let k = side / most;
    let ring = step(most * unit, 2.0);
    let mut v = ring;
    while v <= most * unit * 1.25 {
        p.circle_stroke(c, v / unit * k, Stroke::new(1.0, GRID));
        p.text(c + vec2(4.0, -v / unit * k), Align2::LEFT_BOTTOM, number(v), font(), SOFT);
        v += ring;
    }
    p.hline(all.x_range(), c.y, Stroke::new(1.0, GRID));
    p.vline(c.x, all.y_range(), Stroke::new(1.0, GRID));
    let at = |v: &[f32; 2]| c + vec2(v[0], v[1]) * k;
    let clip = p.with_clip_rect(all);
    let n = raw.len();
    for (j, v) in raw[now.saturating_sub(70).min(n)..now.min(n)].iter().enumerate() {
        clip.circle_filled(at(v), 1.3, SOFT.gamma_multiply(0.25 + 0.6 * j as f32 / 70.0));
    }
    if !path.is_empty() {
        clip.add(Shape::closed_line(path.iter().map(at).collect(), Stroke::new(1.8, LAMP)));
    }
    if let Some(v) = raw.get(now) {
        clip.circle_filled(at(v), 3.5, Color32::WHITE);
    }
    p.text(all.min + vec2(8.0, 6.0), Align2::LEFT_TOP, name, font(), TEXT);
}

/// Movement over time with the present moment. A click jumps.
pub fn time(ui: &mut Ui, d: &[[f32; 2]], fps: f32, now: f32, unit: f32, name: &str, steady: Option<usize>) -> Option<f32> {
    let (_, r, resp, p) = paper(ui);
    let n = d.len();
    if n < 2 {
        return None;
    }
    let most = d.iter().map(|v| v[0].abs().max(v[1].abs())).fold(1e-6, f32::max) * 1.05;
    let mid = r.center().y;
    let y = |v: f32| mid - v / most * r.height() * 0.5;
    let g = step(2.0 * most * unit, r.height() / 24.0);
    let mut v = -((most * unit / g).floor()) * g;
    while v <= most * unit {
        p.hline(r.x_range(), y(v / unit), Stroke::new(1.0, GRID));
        p.text(pos2(r.left() - 4.0, y(v / unit)), Align2::RIGHT_CENTER, number(v), font(), SOFT);
        v += g;
    }
    let x = |t: f32| r.left() + t / (n - 1) as f32 * r.width();
    let g = step(n as f32 / fps, r.width() / 60.0);
    let mut s = 0.0;
    while s <= n as f32 / fps {
        p.text(pos2(x(s * fps), r.bottom() + 3.0), Align2::CENTER_TOP, format!("{} s", number(s).trim_end_matches('0').trim_end_matches('.')), font(), SOFT);
        s += g;
    }
    if let Some(k) = steady.filter(|k| *k + 2 < n) {
        p.vline(x(k as f32), r.y_range(), Stroke::new(1.0, SOFT));
        p.text(pos2(x(k as f32) + 4.0, r.bottom() - 12.0), Align2::LEFT_TOP, "switched off", font(), SOFT);
    }
    for (i, c) in [(0, ACROSS), (1, UP)] {
        p.add(Shape::line(
            d.iter().enumerate().map(|(t, v)| pos2(x(t as f32), y(if i == 0 { v[0] } else { -v[1] }))).collect(),
            Stroke::new(1.0, c.gamma_multiply(0.9)),
        ));
    }
    p.vline(x(now), r.y_range(), Stroke::new(1.0, LAMP));
    p.text(pos2(r.left() + 4.0, r.top()), Align2::LEFT_TOP, name, font(), TEXT);
    if resp.clicked() || resp.dragged() { resp.interact_pointer_pos().map(|q| ((q.x - r.left()) / r.width()).clamp(0.0, 1.0) * (n - 1) as f32) } else { None }
}
