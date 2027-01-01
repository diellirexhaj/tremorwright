//! Says in plain words what the film shows.

use crate::{Fault, Known, Role, Signs, Verdict};

pub fn name(f: Fault) -> &'static str {
    match f {
        Fault::Healthy => "Runs well",
        Fault::Imbalance => "Out of balance",
        Fault::Misalignment => "Shafts not in line",
        Fault::Looseness => "Something is loose",
        Fault::Bearing => "Damaged bearing",
        Fault::Resonance => "Resonance",
    }
}

/// The word that people in the trade use
pub fn trade(f: Fault) -> &'static str {
    match f {
        Fault::Healthy => "no fault found",
        Fault::Imbalance => "imbalance",
        Fault::Misalignment => "misalignment",
        Fault::Looseness => "looseness",
        Fault::Bearing => "bearing defect",
        Fault::Resonance => "resonance",
    }
}

pub fn role(r: Role) -> &'static str {
    match r {
        Role::MotorFar => "Motor, far end",
        Role::MotorNear => "Motor, coupling end",
        Role::Driven => "Driven machine",
        Role::FootFar => "Foot, far end",
        Role::FootNear => "Foot, coupling end",
        Role::Base => "Base frame",
        Role::Other => "Other part",
    }
}

pub fn meaning(f: Fault) -> &'static str {
    match f {
        Fault::Healthy => "The movement is small and shows no pattern of a fault.",
        Fault::Imbalance => {
            "One side of a turning part is heavier than the other. It pulls outwards once in every turn, like a washing machine with a wet blanket."
        }
        Fault::Misalignment => "The motor and the machine it drives do not stand in one line. The coupling between them is bent in every turn.",
        Fault::Looseness => "A foot or a bolt does not hold tight. The part lifts and falls back in every turn.",
        Fault::Bearing => "Balls roll over a dent in a bearing ring. Each time there is a small blow.",
        Fault::Resonance => "The machine likes to swing at just the speed at which it runs. A small push becomes a large movement, like a child on a swing.",
    }
}

pub fn advice(f: Fault) -> &'static [&'static str] {
    match f {
        Fault::Healthy => &["Keep this film. Compare it with a new one in a few weeks."],
        Fault::Imbalance => {
            &["Stop the machine and look for dirt, wear or a missing piece on fan and impeller.", "If they are clean, have the rotor balanced."]
        }
        Fault::Misalignment => {
            &["Stop the machine and check the line of both shafts with a ruler or a laser.", "Look at the coupling: rubber dust below it is a typical trace."]
        }
        Fault::Looseness => {
            &["Stop the machine and check the bolts of the marked feet first.", "Look for cracks in the frame and for rust dust between foot and base."]
        }
        Fault::Bearing => &[
            "Listen at the bearing and feel whether it gets hot.",
            "Plan the change of the bearing. Ask for a measurement with a sensor first, a film sees only strong damage.",
        ],
        Fault::Resonance => &[
            "Run the machine a little slower or faster, if you can. The movement should fall clearly.",
            "If the speed is fixed, the base has to become stiffer. Balancing alone will not cure it.",
        ],
    }
}

fn times(ln: f32) -> String {
    let v = ln.exp();
    if v >= 9.5 {
        format!("{v:.0} times")
    } else if v >= 1.05 {
        format!("{v:.1} times")
    } else {
        format!("{:.0} %", 100.0 * v)
    }
}

/// One sentence for one sign. `for_it` tells whether it speaks for the named fault.
pub fn sentence(sign: usize, s: &Signs, v: &Verdict, known: &Known, for_it: bool) -> String {
    let x = s.list[sign].unwrap_or(0.0);
    // What the noise of the film alone would give for a beat. Nothing may be claimed that is not clearly above it.
    let only_noise = x < 0.5f32.ln() - s.list[1].unwrap_or(0.0) + 0.45;
    match sign {
        2 if only_noise => "No movement twice per turn stands out of the noise.".into(),
        4 if only_noise => "No beats three, four or five times per turn stand out of the noise.".into(),
        5 if only_noise => "No beats at half turns stand out of the noise.".into(),
        0 => {
            let l = x.exp();
            let word = if l < 1.8 {
                "That is calm"
            } else if l < 4.5 {
                "That is more than a calm machine shows"
            } else {
                "That is a lot"
            };
            format!("The strongest spot moves with {l:.1} mm/s. {word}.")
        }
        1 => {
            if x > 1.2 {
                format!("The movement once per turn stands {} above the noise of the film.", times(x))
            } else {
                "Hardly any movement once per turn can be told from the noise of the film.".into()
            }
        }
        2 => {
            if x > -1.0 {
                format!("Strong movement twice per turn: {} of that once per turn.", times(x))
            } else {
                format!("Little movement twice per turn: only {} of that once per turn.", times(x))
            }
        }
        3 => {
            if x > -0.5 {
                format!("At the coupling the parts push along the shaft: {} of the movement up and down.", times(x))
            } else {
                "There is little movement along the shaft.".into()
            }
        }
        4 => {
            if x > -1.6 {
                "The movement is rough: there are beats three, four and five times per turn as well.".into()
            } else {
                "The movement is smooth, higher beats are weak.".into()
            }
        }
        5 => {
            if x > -1.6 {
                "There are beats at half turns. They come when a part lifts and lands in its own rhythm.".into()
            } else {
                "There are no beats at half turns.".into()
            }
        }
        6 => {
            if x > 0.3 {
                "Motor and driven machine move against each other along the shaft, as if the coupling pushed them apart.".into()
            } else {
                "Motor and driven machine do not push against each other.".into()
            }
        }
        7 => {
            let foot = match s.foot {
                Some(0) => "The far foot of the motor",
                Some(_) => "The foot beside the coupling",
                None => "A foot",
            };
            if x > -0.8 {
                format!("{foot} moves against the base below it: {} of the whole movement.", times(x))
            } else {
                "The feet move together with the base, they hold.".into()
            }
        }
        8 => {
            let (ring, f) = s.ring.unwrap_or((0, 0.0));
            let ring = ["outer", "inner"][ring];
            if x > 1.4 {
                format!("There is a beat at {f:.1} Hz, where a dent in the {ring} ring of a bearing beats. It stands {} above the noise.", times(x))
            } else {
                "No beat of a bearing stands out.".into()
            }
        }
        9 => {
            if x > 0.6 {
                "One foot of the motor moves much more than the other.".into()
            } else {
                "Both feet of the motor move alike.".into()
            }
        }
        10 => {
            if x > 0.5 {
                format!("When the machine gets slower by a fifth, the movement falls {} more than a heavy spot explains.", times(x))
            } else {
                "When the machine gets slower, the movement falls evenly. It was not swinging along.".into()
            }
        }
        _ => unreachable!("{:?} {:?} {for_it}", v.fault, known.fps),
    }
}

/// What this film cannot show, in plain words
pub fn limits(s: &Signs, known: &Known) -> Vec<String> {
    let mut out = Vec::new();
    let half = known.fps / 2.0;
    out.push(format!(
        "At {:.0} pictures per second, beats up to {half:.0} Hz appear as they are. Faster ones appear at a wrong, slower place, and I calculate them back.",
        known.fps
    ));
    if !s.hidden.is_empty() {
        let l = s.hidden.iter().map(|o| if o.fract() == 0.0 { format!("{o:.0}") } else { format!("{o:.1}") }).collect::<Vec<_>>().join(", ");
        out.push(format!("At this speed the film hides the beats {l} times per turn. Another picture rate (for example 120 or 240) shows them."));
    }
    if s.down.is_none() {
        out.push(
            "Resonance and imbalance look alike at one speed. Film again, switch the machine off after 8 seconds and keep filming: that tells them apart."
                .into(),
        );
    }
    if known.scale <= 0.0 {
        out.push("I do not know how large things are. Give one length in the picture, then I can say how strong the movement is in mm/s.".into());
    }
    if known.speed <= 0.0 {
        out.push("I guessed the speed from the film. Type in the speed from the name plate to be sure.".into());
    }
    out
}

/// The headline of the report
pub fn headline(s: &Signs, v: &Verdict) -> String {
    let p = v.chances.iter().copied().fold(0.0, f32::max) * 100.0;
    if !s.sure && v.fault != Fault::Healthy {
        "I cannot find a clear beat at this speed. Check the speed, or film closer and in better light.".into()
    } else if v.unsure {
        let mut l: Vec<(usize, f32)> = v.chances.iter().copied().enumerate().collect();
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        format!(
            "Not decided: {} ({:.0} %) or {} ({:.0} %).",
            name(Fault::ALL[l[0].0]).to_lowercase(),
            l[0].1 * 100.0,
            name(Fault::ALL[l[1].0]).to_lowercase(),
            l[1].1 * 100.0
        )
    } else if v.fault == Fault::Healthy {
        format!("Runs well ({p:.0} %).")
    } else {
        format!("Likely cause: {} ({p:.0} %).", trade(v.fault))
    }
}
