//! Pictures of the machine for a critical look: cargo run -p tremorwright-render --example look -- folder
use glam::vec3;
use tremorwright_machine::parts::{Pose, build};
use tremorwright_render::*;

fn main() {
    let to = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let only = std::env::args().nth(2);
    let m = build();
    println!("{} parts, {} triangles", m.parts.len(), m.triangles());
    let (d, q) = alone().unwrap();
    let mut r = Renderer::new(&d, &q, &m);
    let base = View { size: [1600, 900], passes: 96, ..Default::default() };
    let shots = [
        ("whole", base.clone()),
        ("cut", View { cut: 0.0, eye: vec3(-0.5, 0.95, 2.1), target: vec3(-0.15, 0.45, 0.0), ..base.clone() }),
        ("apart", View { apart: 1.0, eye: vec3(-1.9, 1.7, 4.2), target: vec3(0.05, 0.62, 0.2), tall: 30.0, ..base.clone() }),
        ("xray", View { xray: 1.0, eye: vec3(0.9, 1.1, 2.2), target: vec3(0.05, 0.45, 0.0), ..base.clone() }),
        ("motor", View { cut: 0.0, eye: vec3(-0.95, 0.78, 1.0), target: vec3(-0.55, 0.45, 0.0), ..base.clone() }),
        ("pump", View { eye: vec3(1.15, 0.8, 1.5), target: vec3(0.7, 0.48, 0.0), ..base }),
    ];
    for (name, v) in shots {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        let t = std::time::Instant::now();
        r.draw(&v, Shutter::default(), &|_| (Pose::default(), Shake::default()));
        let px = r.read().unwrap();
        println!("{name}: {:.0} ms", t.elapsed().as_secs_f32() * 1000.0);
        image::save_buffer(to.join(format!("{name}.png")), &px, v.size[0], v.size[1], image::ColorType::Rgba8).unwrap();
    }
}
