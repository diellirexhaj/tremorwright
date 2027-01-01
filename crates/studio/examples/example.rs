//! Writes the film that lies in the program: example FILE
use tremorwright_engine::video::{Job, Writer};
use tremorwright_machine::{parts, sim};
use tremorwright_studio::*;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("find") {
        // Which loose machine shows its fault well?
        let mut all: Vec<(f32, u64, String)> = (0..400)
            .filter_map(|seed| {
                let mut s = sim::chance(sim::Fault::Looseness, seed);
                (s.steady, s.run_down) = (5.0, 7.0);
                if !(20.0..29.0).contains(&s.speed) {
                    return None;
                }
                let t = Take { seconds: 9.0, seed: 21, ..Default::default() };
                let run = sim::run(&s, 9.1);
                let g = tremorwright_doctor::signs(&t.traces(&run, 0.012), &t.known(s.speed));
                let v = tremorwright_doctor::judge(&tremorwright_doctor::Weights::default(), &g);
                Some((v.chances[3], seed, format!("lifts {:.2} level {:.1?} down {} {:.2?} {s:?}", run.lifts, g.level, g.down.is_some(), v.chances)))
            })
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.iter().take(8).for_each(|a| println!("{} {}", a.1, a.2));
        return;
    }
    let to = std::env::args().nth(1).unwrap();
    let (s, mut t, plate) = example();
    if std::env::args().nth(2).as_deref() == Some("wide") {
        // The same machine, larger and from the side, for the film that shows the wobble
        t.view = tremorwright_render::View { eye: glam::vec3(-1.45, 0.88, 1.95), target: glam::vec3(-0.40, 0.40, 0.0), tall: 21.0, ..close(1440, 810) };
        t.seconds = 3.2;
    }
    let run = sim::run(&s, t.seconds + 0.1);
    println!("the foot is off the base {:.0} % of the time", run.lifts * 100.0);
    let g = tremorwright_doctor::signs(&t.traces(&run, 0.008), &t.known(plate));
    println!("from the true movement: {:?} {:.1?}", tremorwright_doctor::judge(&tremorwright_doctor::Weights::default(), &g).chances, g.list);
    if to == "look" {
        return;
    }
    for m in &MARKS {
        println!("{:?} {:.1?} mm/s", m.role, run.velocity(m.body, m.at));
    }
    let (d, q) = tremorwright_render::alone().unwrap();
    let mut r = tremorwright_render::Renderer::new(&d, &q, &parts::build());
    let c = t.film(&mut r, &run, &Job::default());
    let mut w = Writer::new(to.as_ref(), [c.w as u32, c.h as u32], 60, if t.seconds < 4.0 { 24_000_000 } else { 9_000_000 }).unwrap();
    c.y.iter().zip(&c.uv).for_each(|(y, uv)| w.add_nv12(y, uv).unwrap());
    w.end().unwrap();
}
