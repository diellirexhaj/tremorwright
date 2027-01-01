//! Tremorwright: film a machine, see it shake, get a named cause.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod charts;
mod report;
mod rig;
mod script;
mod theme;
mod work;

use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use std::sync::Arc;

fn main() -> eframe::Result {
    let (mut open, mut script, mut size) = (None, None, [1600.0, 930.0]);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--script" => match args.next().map(|f| script::Script::load(&f)) {
                Some(Ok(s)) => script = Some(s),
                Some(Err(e)) => eprintln!("{e}"),
                None => {}
            },
            "--size" => {
                let s: Vec<f32> = args.next().unwrap_or_default().split('x').filter_map(|v| v.parse().ok()).collect();
                if let [w, h] = s[..] {
                    size = [w, h];
                }
            }
            _ => open = Some(a.into()),
        }
    }
    let mut view = ViewportBuilder::default().with_title("Tremorwright").with_inner_size(size).with_min_inner_size([1180.0, 720.0]);
    if script.is_some() {
        // A test stays out of the way of the person at the computer.
        view = view.with_position([-6000.0, 40.0]).with_active(false).with_taskbar(false).with_decorations(false);
    }
    let mut new = WgpuSetupCreateNew::without_display_handle();
    new.instance_descriptor.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::DX12);
    new.power_preference = wgpu::PowerPreference::HighPerformance;
    new.device_descriptor = Arc::new(tremorwright_render::wishes);
    let options = eframe::NativeOptions {
        viewport: view,
        centered: script.is_none(),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(new), ..Default::default() },
        ..Default::default()
    };
    eframe::run_native("Tremorwright", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, open, script)))))
}
