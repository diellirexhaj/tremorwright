//! From measured movement to a named fault with reasons.
//!
//! 1. `signs` turns the movement of a few spots into a handful of numbers that people who look after machines use as well: how strong
//!    is the movement once per turn, twice per turn, along the shaft, at the feet, at the beat of a bearing.
//! 2. `judge` weighs these numbers. The weights come from simulated machines, see `weights.txt`, and every weight can be read.
//! 3. `words` says it in plain sentences.

mod signs;
mod weigh;
pub mod words;

pub use signs::{Down, NAMES, SIGNS, Signs, signs, speed_near};
pub use weigh::{Verdict, Weights, judge, train};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Fault {
    Healthy,
    Imbalance,
    Misalignment,
    Looseness,
    Bearing,
    Resonance,
}

impl Fault {
    pub const ALL: [Fault; 6] = [Self::Healthy, Self::Imbalance, Self::Misalignment, Self::Looseness, Self::Bearing, Self::Resonance];
}

/// What a spot sits on
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Role {
    /// Motor bearing far from the coupling
    MotorFar,
    /// Motor bearing beside the coupling
    MotorNear,
    /// The machine behind the coupling
    Driven,
    FootFar,
    FootNear,
    Base,
    Other,
}

impl Role {
    pub const ALL: [Role; 7] = [Self::MotorFar, Self::MotorNear, Self::Driven, Self::FootFar, Self::FootNear, Self::Base, Self::Other];
}

/// Movement of one spot
#[derive(Clone)]
pub struct Trace {
    pub role: Role,
    /// Pixels, x to the right and y down
    pub d: Vec<[f32; 2]>,
    /// Where it is in the picture, in pixels
    pub at: [f32; 2],
    /// How much later than the first line of the picture this spot is read, in seconds
    pub late: f64,
}

/// What is known about the film and the machine
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub fps: f64,
    /// Turns each second from the name plate; 0 if nobody knows
    pub speed: f64,
    /// Seconds that each picture is open, 0 if not known
    pub open: f64,
    /// Millimetres for one pixel, 0 if not known
    pub scale: f64,
    /// The shaft runs from left to right in the picture
    pub side: bool,
    /// Balls of the bearings: how often one passes a dent in the outer and the inner ring for each turn
    pub bearing: [f64; 2],
}

impl Default for Known {
    fn default() -> Self {
        Self { fps: 60.0, speed: 0.0, open: 0.0, scale: 0.0, side: true, bearing: rings(8, 0.235) }
    }
}

/// Beats of the outer and the inner ring for each turn. `thick` is the size of a ball against the circle on which the balls run.
pub fn rings(balls: u32, thick: f64) -> [f64; 2] {
    [0.5 * balls as f64 * (1.0 - thick), 0.5 * balls as f64 * (1.0 + thick)]
}
