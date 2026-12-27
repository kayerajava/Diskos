//! Reads a drive and explains what is on it.
//!
//! Nothing in this crate changes, moves or deletes a file.

mod drive;
mod rules;
mod scan;
mod tell;

pub use drive::{Space, drives, space};
pub use rules::{Catalog, Known, Verdict};
pub use scan::{Finding, Part, Progress, Report, folder, scan, still};
pub use tell::{json, text};

/// A size for people, in the units that Windows shows.
pub fn size(bytes: u64) -> String {
    const GB: f64 = (1u64 << 30) as f64;
    let gb = bytes as f64 / GB;
    match gb {
        gb if gb >= 99.95 => format!("{gb:.0} GB"),
        gb if gb >= 0.95 => format!("{gb:.1} GB"),
        gb => format!("{:.0} MB", gb * 1024.),
    }
}
