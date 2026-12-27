#![doc = include_str!("../docs/core.md")]

use serde::{Deserialize, Serialize};

mod crypto;
#[cfg(target_os = "linux")]
pub mod evidence;
pub mod ffi;
pub mod integrity;
pub mod rules;
pub mod server;

/// A position sample using the authoritative game clock and world coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub tick_ms: u64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Advisory review signals. Risk uses the inclusive range 0.0 to 100.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub risk: f64,
    pub flags: Vec<String>,
}
