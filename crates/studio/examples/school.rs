//! Trains the diagnosis on simulated machines and tests it on machines it has not seen.
//!   school train       writes crates/doctor/src/weights.txt
//!   school blind       counts right and wrong on new seeds
use rayon::prelude::*;
use tremorwright_doctor::*;
use tremorwright_machine::sim;
use tremorwright_studio::*;

type Case = (Signs, Fault, f64, [bool; 4]);

/// What a film can show at most: a dent that does not stand out of the noise looks like a healthy machine.
fn visible(c: &Case) -> Fault {
    if c.1 == Fault::Bearing && c.0.list[8].is_none_or(|b| b < 1.25) { Fault::Healthy } else { c.1 }
}

fn cases(from: u64, each: u64) -> Vec<Case> {
    (0..each * 6)
        .into_par_iter()
        .map(|i| {
            let fault = sim::Fault::ALL[(i % 6) as usize];
            let (s, t, plate, noise) = chance(fault, from + i);
            let run = sim::run(&s, t.seconds + 0.1);
            let traces = t.rough(&run, noise);
            let mut known = t.known(plate);
            // Some people do not know how long a picture was open, or give no size.
            if i % 5 == 0 {
                known.open = 0.0;
            }
            if i % 7 == 0 {
                known.scale = 0.0;
            }
            (signs(&traces, &known), same(fault), s.speed, [s.run_down > 0.0, t.fps < 50.0, i % 7 != 0, t.view.tall < 12.0])
        })
        .collect()
}

fn main() {
    let what = std::env::args().nth(1).unwrap_or_default();
    let each: u64 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(300);
    let clock = std::time::Instant::now();
    if what == "train" {
        let c = cases(1_000_000, each);
        println!("simulated in {:.1} s", clock.elapsed().as_secs_f32());
        for (s, name) in NAMES.iter().enumerate() {
            print!("{name:26}");
            for f in Fault::ALL {
                let mut v: Vec<f32> = c.iter().filter(|c| c.1 == f).filter_map(|c| c.0.list[s]).collect();
                v.sort_by(f32::total_cmp);
                let q = |p: f32| v.get((v.len() as f32 * p) as usize).copied().unwrap_or(f32::NAN);
                print!(" {:5.1}{:5.1}{:5.1}|", q(0.15), q(0.5), q(0.85));
            }
            println!();
        }
        let w = train(&c.iter().map(|c| (c.0.list, visible(c))).collect::<Vec<_>>());
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../doctor/src/weights.txt"), w.write()).unwrap();
        report(&w, &c);
        println!("--- machines it has not seen");
        report(&w, &cases(2_000_000, each / 3));
    } else {
        // Only for the last test, never looked at while the program was made
        report(&Weights::default(), &cases(9_000_000, each));
    }
    println!("{:.1} s", clock.elapsed().as_secs_f32());
}

fn report(w: &Weights, c: &[Case]) {
    let mut table = [[0usize; 7]; 6];
    let mut parts = [[0usize; 2]; 10];
    let (mut speed, mut clear, mut down) = (0, [0usize; 2], [0usize; 4]);
    let mut sure = [[0f32; 3]; 5];
    let mut second = 0;
    for case in c {
        let (s, _, f, [ran, slow, size, near]) = case;
        let truth = &visible(case);
        let v = judge(w, s);
        let mut order: Vec<usize> = (0..6).collect();
        order.sort_by(|a, b| v.chances[*b].total_cmp(&v.chances[*a]));
        second += usize::from(order[..2].iter().any(|i| Fault::ALL[*i] == *truth));
        let t = Fault::ALL.iter().position(|a| a == truth).unwrap();
        let g = Fault::ALL.iter().position(|a| *a == v.fault).unwrap();
        table[t][if v.unsure { 6 } else { g }] += 1;
        let p = v.chances[g];
        let b = &mut sure[((p * 5.0) as usize).min(4)];
        *b = [b[0] + 1.0, b[1] + p, b[2] + f32::from(t == g)];
        for (k, on) in [
            *ran,
            !*ran,
            *slow,
            !*slow,
            *size,
            !*size,
            *near && *truth != Fault::Bearing,
            !*near && *truth != Fault::Bearing,
            *near && *truth == Fault::Bearing,
            !*near && *truth == Fault::Bearing,
        ]
        .into_iter()
        .enumerate()
        {
            if on {
                parts[k][0] += usize::from(t == g);
                parts[k][1] += 1;
            }
        }
        let ok = (s.speed / f - 1.0).abs() < 0.005;
        speed += usize::from(ok);
        if s.sure {
            clear = [clear[0] + usize::from(ok), clear[1] + 1];
        }
        down[usize::from(*ran) * 2 + usize::from(s.down.is_some())] += 1;
    }
    let dents = c.iter().filter(|c| c.1 == Fault::Bearing).count();
    println!(
        "damaged bearings: {dents}, visible in the film: {} (the others count as healthy below)",
        c.iter().filter(|c| c.1 == Fault::Bearing && visible(c) == Fault::Bearing).count()
    );
    println!("the truth is among the first two names: {:.1} %", 100.0 * second as f32 / c.len() as f32);
    println!("rows: truth, columns: {:?}, unsure", Fault::ALL);
    for (t, r) in table.iter().enumerate() {
        println!("{:13} {:4?}", format!("{:?}", Fault::ALL[t]), r);
    }
    let right: usize = (0..6).map(|i| table[i][i]).sum();
    let unsure: usize = table.iter().map(|r| r[6]).sum();
    println!("right {:.1} % of the named ones, {:.1} % unsure", 100.0 * right as f32 / (c.len() - unsure) as f32, 100.0 * unsure as f32 / c.len() as f32);
    for (k, n) in ["with run-down", "steady only", "30 pictures", "60 and more", "size known", "size unknown", "near", "wide", "bearing, near", "bearing, wide"]
        .iter()
        .enumerate()
    {
        println!("  {n:14} {:.1} % of {}", 100.0 * parts[k][0] as f32 / parts[k][1].max(1) as f32, parts[k][1]);
    }
    for ran in [true, false] {
        let mut v: Vec<f32> = c.iter().filter(|c| c.3[0] == ran).map(|c| c.0.falls).collect();
        v.sort_by(f32::total_cmp);
        println!("  run-down {ran}: {:.3?}", [0.01, 0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95, 0.99].map(|q| v[(v.len() as f32 * q) as usize]));
    }
    println!(
        "  chance said and true: {}",
        sure.iter().filter(|b| b[0] > 0.0).map(|b| format!("{:.2}/{:.2}", b[1] / b[0], b[2] / b[0])).collect::<Vec<_>>().join("  ")
    );
    println!("  speed called clear {} times, right {} times", clear[1], clear[0]);
    println!(
        "  speed right {:.1} %; run-down: seen {} of {}, wrongly seen {} of {}",
        100.0 * speed as f32 / c.len() as f32,
        down[3],
        down[2] + down[3],
        down[1],
        down[0] + down[1]
    );
}
