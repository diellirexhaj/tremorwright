//! Slow things happen on a second thread: opening, measuring, filming, saving.

use eframe::{egui, wgpu};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, atomic::Ordering};
use tremorwright_doctor::{Known, Signs, Trace, Verdict, Weights, judge, signs};
use tremorwright_engine::{
    clip::{Clip, Limits},
    magnify::{self, Band, Field},
    motion::{Camera, Motion, measure},
    video::{self, Job},
};
use tremorwright_machine::{
    parts::Machine,
    sim::{Setup, run},
};
use tremorwright_studio::Take;

/// What a virtual film knows about itself
#[derive(Clone)]
pub struct Truth {
    pub setup: Setup,
    pub take: Take,
    pub fault: tremorwright_doctor::Fault,
    pub plate: f64,
}

#[allow(clippy::large_enum_variant)] // A few of them in a minute, the size does not matter.
pub enum Ask {
    Open(PathBuf, Option<Truth>),
    Film(Box<Truth>),
    Measure(Arc<Clip>, Camera),
    Bend(Arc<Motion>, Vec<Band>),
    Judge(Vec<Trace>, Known),
    Save { clip: Arc<Clip>, motion: Arc<Motion>, field: Arc<Field>, times: f32, still: bool, split: Option<f32>, to: PathBuf },
}

#[allow(clippy::large_enum_variant)] // A few of them in a minute, the size does not matter.
pub enum Say {
    Film(Arc<Clip>, Option<Truth>),
    Motion(Arc<Motion>, f32),
    Field(Arc<Field>),
    Verdict(Box<(Signs, Verdict)>),
    Saved(PathBuf),
    Failed(String),
}

pub struct Worker {
    ask: Sender<Ask>,
    pub say: Receiver<Say>,
    pub job: Arc<Job>,
    waiting: usize,
    pub doing: &'static str,
}

impl Worker {
    pub fn new(ctx: &egui::Context, device: wgpu::Device, queue: wgpu::Queue, machine: Arc<Machine>) -> Self {
        let (ask, asked) = channel::<Ask>();
        let (tell, say) = channel();
        let job = Arc::new(Job::default());
        let (j, ctx) = (job.clone(), ctx.clone());
        std::thread::spawn(move || {
            let weights = Weights::default();
            for a in asked {
                j.stop.store(false, Ordering::Relaxed);
                j.begin(0);
                let clock = std::time::Instant::now();
                let r = match a {
                    Ask::Open(f, truth) => video::open(&f, Limits { bytes: 620 << 20, ..Default::default() }, &j).map(|mut c| {
                        if truth.is_some() {
                            c.name = "Example: virtual machine".into();
                        }
                        Say::Film(Arc::new(c), truth)
                    }),
                    Ask::Film(t) => {
                        let r = run(&t.setup, t.take.seconds + 0.1);
                        // Drawing takes a second copy of the machine on the graphics card, only as long as it is needed.
                        let mut pen = tremorwright_render::Renderer::new(&device, &queue, &machine);
                        let c = t.take.film(&mut pen, &r, &j);
                        if j.stopped() { Err("Stopped.".into()) } else { Ok(Say::Film(Arc::new(c), Some(*t))) }
                    }
                    Ask::Measure(c, camera) => measure(&c, camera, &j).map(|m| Say::Motion(Arc::new(m), clock.elapsed().as_secs_f32())),
                    Ask::Bend(m, bands) => Ok(Say::Field(Arc::new(magnify::filter(&m, &bands)))),
                    Ask::Judge(traces, known) => {
                        let s = signs(&traces, &known);
                        let v = judge(&weights, &s);
                        Ok(Say::Verdict(Box::new((s, v))))
                    }
                    Ask::Save { clip, motion, field, times, still, split, to } => {
                        save(&clip, &motion, &field, times, still, split, &to, &j).map(|_| Say::Saved(to))
                    }
                };
                if tell.send(r.unwrap_or_else(Say::Failed)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { ask, say, job, waiting: 0, doing: "" }
    }

    pub fn ask(&mut self, a: Ask) {
        self.doing = match &a {
            Ask::Open(..) => "Opening the film",
            Ask::Film(..) => "Filming the virtual machine",
            Ask::Measure(..) => "Measuring every part of the picture",
            Ask::Bend(..) => "Bending the pictures",
            Ask::Judge(..) => "Looking for the cause",
            Ask::Save { .. } => "Writing the film",
        };
        self.waiting += 1;
        let _ = self.ask.send(a);
    }

    pub fn heard(&mut self) -> Option<Say> {
        let s = self.say.try_recv().ok()?;
        self.waiting = self.waiting.saturating_sub(1);
        Some(s)
    }

    pub fn busy(&self) -> bool {
        self.waiting > 0
    }

    pub fn stop(&self) {
        self.job.stop.store(true, Ordering::Relaxed);
    }
}

fn save(clip: &Clip, m: &Motion, field: &Field, times: f32, still: bool, split: Option<f32>, to: &std::path::Path, job: &Job) -> Result<(), String> {
    let (w, h) = (clip.w / 2 * 2, clip.h / 2 * 2);
    // Slow, so that the eye can follow
    let mut out = video::Writer::new(to, [w as u32, h as u32], 30, 9_000_000)?;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    job.begin(clip.len());
    for k in 0..clip.len() {
        if job.stopped() {
            return Err("Stopped.".into());
        }
        magnify::draw(clip, m, field, k as f64, times, still, &mut b);
        if let Some(s) = split {
            clip.rgba(k, &mut a);
            halves(&a, &mut b, clip.w, s);
        }
        if clip.w != w || clip.h != h {
            let c: Vec<u8> = (0..h).flat_map(|r| b[r * clip.w * 4..][..w * 4].to_vec()).collect();
            out.add_rgba(&c)?;
        } else {
            out.add_rgba(&b)?;
        }
        job.step();
    }
    out.end()
}

/// Puts the left part of `a` over `b`.
pub fn halves(a: &[u8], b: &mut [u8], w: usize, split: f32) {
    let x = ((w as f32 * split) as usize).min(w) * 4;
    b.chunks_exact_mut(w * 4).zip(a.chunks_exact(w * 4)).for_each(|(b, a)| b[..x].copy_from_slice(&a[..x]));
}
