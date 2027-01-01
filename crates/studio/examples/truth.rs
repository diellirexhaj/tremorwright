//! Films the virtual machine picture by picture, measures the film and compares with the true movement.
use tremorwright_doctor::*;
use tremorwright_engine::{
    motion::{Camera, measure},
    video::Job,
};
use tremorwright_machine::{parts, sim};
use tremorwright_studio::*;

fn main() {
    let m = parts::build();
    let (d, q) = tremorwright_render::alone().unwrap();
    let mut r = tremorwright_render::Renderer::new(&d, &q, &m);
    for (fault, seed, hand, size) in
        [(sim::Fault::Imbalance, 11, 0.0, [960, 540]), (sim::Fault::Misalignment, 12, 1.0, [960, 540]), (sim::Fault::Bearing, 13, 0.0, [1280, 720])]
    {
        let s = sim::chance(fault, seed);
        let t = Take { seconds: 2.5, hand, view: close(size[0], size[1]), seed, ..Default::default() };
        let run = sim::run(&s, t.seconds + 0.1);
        let c = std::time::Instant::now();
        let clip = t.film(&mut r, &run, &Job::default());
        let film = c.elapsed().as_secs_f32();
        let mut px = Vec::new();
        clip.rgba(10, &mut px);
        image::save_buffer(format!("work/film_{fault:?}.png"), &px, size[0], size[1], image::ColorType::Rgba8).unwrap();
        let c = std::time::Instant::now();
        let mo = measure(&clip, Camera::Auto, &Job::default()).unwrap();
        println!(
            "{fault:?} {:.1} Hz: film {film:.1} s, measured in {:.1} s, camera removed {}, shake {:.1}",
            s.speed,
            c.elapsed().as_secs_f32(),
            mo.camera_removed,
            mo.shake
        );
        let traces = t.read(&mo);
        for (k, tr) in t.marks().iter().zip(&traces) {
            let n = tr.d.len();
            let truth: Vec<[f32; 2]> = (0..n).map(|i| t.truth(&run, k, i)).collect();
            let mean = |v: &[[f32; 2]], i: usize| v.iter().map(|v| v[i]).sum::<f32>() / n as f32;
            print!("  {:22} quality {:.2}", words::role(k.role), mo.quality(t.mark(k)[0], t.mark(k)[1], 26.0));
            for i in 0..2 {
                let (a, b) = (mean(&truth, i), mean(&tr.d, i));
                let (mut tt, mut tm, mut e) = (0.0, 0.0, 0.0);
                for j in 0..n {
                    let (x, y) = (truth[j][i] - a, tr.d[j][i] - b);
                    tt += x * x;
                    tm += x * y;
                    e += (x - y).powi(2);
                }
                print!("   {} true {:.4} gain {:.2} error {:.4}", ["x", "y"][i], (tt / n as f32).sqrt(), tm / tt, (e / n as f32).sqrt());
            }
            println!();
        }
        let g = signs(&traces, &t.known(s.speed));
        println!("  speed {:.3} (true {:.3}) sure {} signs {:.1?}", g.speed, s.speed, g.sure, g.list);
    }
}
