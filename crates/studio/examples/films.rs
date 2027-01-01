//! The whole way on films with pictures: draw, press into H.264, open, measure, judge. films FROM HOW_MANY
//! The measured movement is kept in work/seen, `films again` judges it once more without drawing.
use std::fmt::Write as _;
use tremorwright_doctor::*;
use tremorwright_engine::{
    clip::Limits,
    motion::{Camera, measure},
    video::{Job, Writer, open},
};
use tremorwright_machine::{parts, sim};
use tremorwright_render::View;
use tremorwright_studio::*;

/// The same machine and film every time for one number
fn case(seed: u64) -> (sim::Fault, sim::Setup, Take, f64) {
    let fault = sim::Fault::ALL[(seed % 6) as usize];
    let (s, mut t, plate, _) = chance(fault, seed);
    // Bounds for the time this takes: at most 60 pictures each second. Whoever switches the machine off keeps filming.
    t.fps = t.fps.min(60.0);
    t.seconds = t.seconds.min(if s.run_down > 0.0 { s.steady + 4.5 } else { 9.0 });
    t.view = View { size: [960, 540], ..t.view };
    (fault, s, t, plate)
}

fn film(r: &mut tremorwright_render::Renderer, seed: u64, raw: bool) {
    let (_, s, t, _) = case(seed);
    let run = sim::run(&s, t.seconds + 0.1);
    let c = t.film(r, &run, &Job::default());
    let to = std::path::PathBuf::from(format!("work/exam{seed}.mp4"));
    let mut w = Writer::new(&to, [c.w as u32, c.h as u32], t.fps.round() as u32, 17_000_000).unwrap();
    c.y.iter().zip(&c.uv).for_each(|(y, uv)| w.add_nv12(y, uv).unwrap());
    w.end().unwrap();
    if raw {
        keep(&t, &measure(&c, Camera::Auto, &Job::default()).unwrap(), format!("{seed}.raw"));
    }
    drop(c);
    let mut c = open(&to, Limits::default(), &Job::default()).unwrap();
    std::fs::remove_file(&to).ok();
    c.fps = t.fps;
    let m = measure(&c, Camera::Auto, &Job::default()).unwrap();
    keep(&t, &m, seed.to_string());
}

fn keep(t: &Take, m: &tremorwright_engine::motion::Motion, name: String) {
    let mut o = String::new();
    for k in t.read(m) {
        k.d.iter().for_each(|d| write!(o, "{:.5} {:.5} ", d[0], d[1]).unwrap());
        o.push('\n');
    }
    std::fs::create_dir_all("work/seen").unwrap();
    std::fs::write(format!("work/seen/{name}.txt"), o).unwrap();
}

fn load(name: String, like: &[Trace]) -> Option<Vec<Trace>> {
    let text = std::fs::read_to_string(format!("work/seen/{name}.txt")).ok()?;
    Some(
        like.iter()
            .zip(text.lines())
            .map(|(e, l)| {
                let v: Vec<f32> = l.split_whitespace().map(|v| v.parse().unwrap()).collect();
                Trace { role: e.role, at: e.at, late: e.late, d: v.as_chunks::<2>().0.iter().map(|c| [c[0], c[1]]).collect() }
            })
            .collect(),
    )
}

/// Strength against the truth and noise of one direction, both without slow drift
fn compare(got: &[f32], want: &[f32]) -> (f32, f32) {
    let quick = |v: &[f32]| -> Vec<f32> { (8..v.len() - 8).map(|t| v[t] - v[t - 8..t + 9].iter().sum::<f32>() / 17.0).collect() };
    let (g, w) = (quick(got), quick(want));
    let gain = g.iter().zip(&w).map(|(a, b)| a * b).sum::<f32>() / w.iter().map(|b| b * b).sum::<f32>().max(1e-12);
    (gain, (g.iter().zip(&w).map(|(a, b)| (a - gain * b).powi(2)).sum::<f32>() / g.len() as f32).sqrt())
}

fn judged(seed: u64, more: bool) -> [bool; 4] {
    let (fault, s, t, plate) = case(seed);
    let run = sim::run(&s, t.seconds + 0.1);
    let known = t.known(plate);
    let exact = t.traces(&run, 0.0);
    let seen = load(seed.to_string(), &exact).unwrap();
    // A dent that even the true movement does not show cannot be seen in a film.
    let hidden = fault == sim::Fault::Bearing && signs(&t.traces(&run, 0.008), &known).list[8].is_none_or(|b| b < 1.25);
    let want = if hidden { Fault::Healthy } else { same(fault) };
    let look = |v: &[Trace]| {
        let g = signs(v, &known);
        let v = judge(&Weights::default(), &g);
        (g, v)
    };
    let ((g, v), (g0, v0)) = (look(&seen), look(&t.rough(&run, 1.0)));
    let word = |v: &Verdict| {
        format!(
            "{:12} {:.2} {}",
            format!("{:?}", v.fault),
            v.chances.iter().fold(0f32, |a, b| a.max(*b)),
            if v.unsure {
                "unsure"
            } else if v.fault == want {
                "right "
            } else {
                "WRONG "
            }
        )
    };
    println!(
        "{seed} {:13} {:4.1} Hz {:2.0} fps hand {} near {} | film {} | movement {} | speed {:.2} {} down {}/{}",
        format!("{fault:?}{}", if hidden { "*" } else { "" }),
        s.speed,
        t.fps,
        t.hand,
        u8::from(t.view.tall < 12.0),
        word(&v),
        word(&v0),
        g.speed,
        g.sure,
        g.down.is_some(),
        g0.down.is_some()
    );
    if more {
        println!("     film     {:.1?}\n     movement {:.1?}", g.list, g0.list);
        let raw = load(format!("{seed}.raw"), &exact);
        for (a, b) in seen.iter().zip(&exact).chain(raw.iter().flatten().zip(&exact)) {
            let c: Vec<String> = (0..2)
                .map(|i| {
                    let pick = |v: &[[f32; 2]]| v.iter().map(|d| d[i]).collect::<Vec<_>>();
                    let (gain, noise) = compare(&pick(&a.d), &pick(&b.d));
                    let size = (b.d.iter().map(|d| d[i] * d[i]).sum::<f32>() / b.d.len() as f32).sqrt();
                    format!("gain {gain:5.2} noise {noise:.4} size {size:.4}")
                })
                .collect();
            println!("     {:10} {}", format!("{:?}", a.role), c.join("  |  "));
        }
    }
    [v.fault == want && !v.unsure, v.unsure, v0.fault == want && !v0.unsure, v0.unsure]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] != "again" {
        let (from, many): (u64, u64) = (a[0].parse().unwrap(), a[1].parse().unwrap());
        let (d, q) = tremorwright_render::alone().unwrap();
        let mut r = tremorwright_render::Renderer::new(&d, &q, &parts::build());
        for seed in from..from + many {
            if !std::path::Path::new(&format!("work/seen/{seed}.txt")).exists() {
                film(&mut r, seed, a.len() > 2);
            }
            judged(seed, true);
        }
        return;
    }
    // again FROM TO: everything that was kept between these numbers
    let (from, to): (u64, u64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let mut all: Vec<u64> =
        std::fs::read_dir("work/seen").unwrap().filter_map(|f| f.ok()?.path().file_stem()?.to_str()?.parse().ok()).filter(|s| (from..to).contains(s)).collect();
    all.sort();
    let sum = all.iter().map(|s| judged(*s, a.len() > 3)).fold([0; 4], |mut n, v| {
        n.iter_mut().zip(v).for_each(|(n, v)| *n += usize::from(v));
        n
    });
    println!(
        "{} films: {} right, {} unsure, {} wrong. From the true movement: {} right, {} unsure",
        all.len(),
        sum[0],
        sum[1],
        all.len() - sum[0] - sum[1],
        sum[2],
        sum[3]
    );
}
