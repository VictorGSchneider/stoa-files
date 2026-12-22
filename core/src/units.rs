//! Size units for the whole app: binary (KiB = 1024) or decimal (kB = 1000).
use std::sync::atomic::{AtomicBool, Ordering};

static SI: AtomicBool = AtomicBool::new(false);

pub fn set_si(on: bool) {
    SI.store(on, Ordering::Relaxed);
}

pub fn si() -> bool {
    SI.load(Ordering::Relaxed)
}

/// The step between units and their names from kilo up.
pub fn scale() -> (f64, [&'static str; 5]) {
    if si() {
        (1000.0, ["kB", "MB", "GB", "TB", "PB"])
    } else {
        (1024.0, ["KiB", "MiB", "GiB", "TiB", "PiB"])
    }
}
