//! Where everything sits, in metres. The shaft runs along x, y is up, z points to the viewer. Physics and pictures share these numbers.

/// Height of the shaft above the floor
pub const SHAFT: f64 = 0.46;
pub const BASE_TOP: f64 = 0.27;
pub const MOTOR: f64 = -0.62;
pub const GEAR: f64 = 0.13;
pub const PUMP: f64 = 0.80;
/// Middle of the coupling between motor and gearbox
pub const COUPLING: f64 = -0.175;
pub const SECOND: f64 = 0.455;
/// Bearings: motor outer end, motor coupling end, gearbox in, gearbox out, pump coupling end, pump at the impeller
pub const BEARINGS: [f64; 6] = [-0.865, -0.385, -0.02, 0.28, 0.60, 0.755];
pub const FOOT_X: f64 = 0.15;
pub const FOOT_Z: f64 = 0.135;
pub const ANCHOR_X: [f64; 3] = [-1.0, 0.0, 1.0];
pub const ANCHOR_Z: f64 = 0.27;

/// Teeth of the two pairs of gears
pub const TEETH: [u32; 4] = [23, 37, 31, 29];
pub const VANES: u32 = 6;
pub const RATIO: f64 = 23.0 / 37.0 * 31.0 / 29.0;
/// Balls of the motor bearings, and how often one passes a dent in the outer or inner ring for each turn
pub const BALLS: u32 = 8;
pub const OUTER: f64 = 3.06;
pub const INNER: f64 = 4.94;
