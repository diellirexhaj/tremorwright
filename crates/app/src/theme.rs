//! The look of a trading terminal: dark, dense, one line of light for each number.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle, Ui};
use std::sync::Arc;

pub const DESK: Color32 = Color32::from_rgb(9, 11, 12);
pub const PANEL: Color32 = Color32::from_rgb(19, 22, 23);
pub const HEAD: Color32 = Color32::from_rgb(29, 33, 34);
pub const LINE: Color32 = Color32::from_rgb(43, 49, 50);
pub const GRID: Color32 = Color32::from_rgb(27, 32, 33);
pub const TEXT: Color32 = Color32::from_rgb(214, 218, 212);
pub const SOFT: Color32 = Color32::from_rgb(134, 143, 139);
pub const LAMP: Color32 = Color32::from_rgb(255, 122, 26);
pub const ACROSS: Color32 = Color32::from_rgb(86, 200, 214);
pub const UP: Color32 = Color32::from_rgb(174, 222, 92);
pub const BAD: Color32 = Color32::from_rgb(236, 84, 62);

pub fn set(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // The lettering of machine plates comes with Windows.
    if let Ok(f) = std::fs::read("C:/Windows/Fonts/bahnschrift.ttf") {
        fonts.font_data.insert("din".into(), Arc::new(FontData::from_owned(f)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "din".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [(TextStyle::Heading, 17.0), (TextStyle::Body, 13.0), (TextStyle::Button, 13.0), (TextStyle::Small, 11.0)]
            .map(|(t, v)| (t, FontId::proportional(v)))
            .into_iter()
            .chain([(TextStyle::Monospace, FontId::monospace(11.5))])
            .collect();
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(9.0, 3.0);
        s.spacing.interact_size.y = 22.0;
        s.spacing.scroll.floating = true;
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(2);
        v.menu_corner_radius = CornerRadius::same(2);
        v.extreme_bg_color = DESK;
        v.selection.bg_fill = Color32::from_rgb(92, 48, 18);
        v.selection.stroke = Stroke::new(1.0, LAMP);
        v.slider_trailing_fill = true;
        let w = &mut v.widgets;
        for (s, fill, line, text) in [
            (&mut w.noninteractive, PANEL, LINE, TEXT),
            (&mut w.inactive, HEAD, LINE, TEXT),
            (&mut w.hovered, Color32::from_rgb(44, 50, 51), SOFT, Color32::WHITE),
            (&mut w.active, Color32::from_rgb(92, 48, 18), LAMP, Color32::WHITE),
            (&mut w.open, Color32::from_rgb(44, 50, 51), SOFT, TEXT),
        ] {
            s.bg_fill = fill;
            s.weak_bg_fill = fill;
            s.bg_stroke = Stroke::new(1.0, line);
            s.fg_stroke = Stroke::new(1.0, text);
            s.corner_radius = CornerRadius::same(2);
            s.expansion = 0.0;
        }
    });
}

pub fn small(t: impl Into<String>) -> RichText {
    RichText::new(t).size(11.5).color(SOFT)
}

pub fn mono(t: impl Into<String>) -> RichText {
    RichText::new(t).monospace()
}

/// The bar above a docked panel. Gives back the space at its right end.
pub fn head(ui: &mut Ui, title: &str, more: impl FnOnce(&mut Ui)) {
    let r = egui::Frame::new().fill(HEAD).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(20.0);
            ui.label(RichText::new(title).size(12.5).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), more);
        });
    });
    let r = r.response.rect;
    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, LINE));
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Black over deep red to orange and white, like metal that gets hot
pub fn heat(t: f32) -> Color32 {
    const STEPS: [Color32; 6] = [
        Color32::from_rgb(9, 11, 12),
        Color32::from_rgb(38, 30, 52),
        Color32::from_rgb(120, 34, 58),
        Color32::from_rgb(224, 78, 30),
        Color32::from_rgb(255, 178, 60),
        Color32::from_rgb(255, 250, 226),
    ];
    let x = t.clamp(0.0, 0.9999) * 5.0;
    mix(STEPS[x as usize], STEPS[x as usize + 1], x.fract())
}
