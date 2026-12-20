//! Measures startup, memory and idle CPU, headless, over generated folders.
//! SLINT_BACKEND=headless cargo run --release -p stoa-files --example measure --features slint/mcp -- [COUNT]
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn rss_mb() -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with("VmRSS:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|k| k.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1024.0
}

fn cpu_ticks() -> u64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let f: Vec<&str> = s
        .rsplit_once(')')
        .map(|(_, r)| r.split_whitespace().collect())
        .unwrap_or_default();
    f.get(11).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0)
        + f.get(12).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0)
}

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(1000);
    let tmp = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("cfg"));
        std::env::set_var("XDG_STATE_HOME", tmp.path().join("state"));
        std::env::set_var("HOME", tmp.path());
    }
    let dir = tmp.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    for i in 0..count {
        std::fs::File::create(dir.join(format!("file {i}.txt"))).unwrap();
    }

    let t0 = Instant::now();
    let ui = stoa_files::AppWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(980, 640));
    stoa_files::wiring::setup(&ui, dir);
    let (first, done) = (
        Rc::new(Cell::new(None::<Duration>)),
        Rc::new(Cell::new(None::<Duration>)),
    );
    let w = ui.as_weak();
    let poll = slint::Timer::default();
    let (f2, d2) = (first.clone(), done.clone());
    poll.start(slint::TimerMode::Repeated, Duration::from_millis(2), move || {
        let Some(ui) = w.upgrade() else { return };
        let total = ui.get_total() as usize;
        if total > 0 && f2.get().is_none() { let _ = ui.window().take_snapshot(); f2.set(Some(t0.elapsed())); }
        if total >= count && d2.get().is_none() {
            let _ = ui.window().take_snapshot();
            d2.set(Some(t0.elapsed()));
            let rss = rss_mb();
            let before = cpu_ticks();
            let (f3, d3) = (f2.get(), d2.get());
            slint::Timer::single_shot(Duration::from_secs(5), move || {
                let idle = cpu_ticks() - before;
                println!("{{\"count\":{count},\"first_list_ms\":{},\"all_ms\":{},\"rss_mb\":{rss:.1},\"idle_ticks_5s\":{idle}}}",
                    f3.unwrap().as_millis(), d3.unwrap().as_millis());
                slint::quit_event_loop().unwrap();
            });
        }
    });
    // Stop polling once loaded, so the idle measurement sees no timer.
    let p2 = Rc::new(poll);
    let p3 = p2.clone();
    let d4 = done.clone();
    let stopper = slint::Timer::default();
    stopper.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(50),
        move || {
            if d4.get().is_some() {
                p3.stop();
            }
        },
    );
    let s2 = Rc::new(stopper);
    let s3 = s2.clone();
    let d5 = done.clone();
    let stopper2 = slint::Timer::default();
    stopper2.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(500),
        move || {
            if d5.get().is_some() {
                s3.stop();
            }
        },
    );
    ui.run().unwrap();
    drop((p2, s2, stopper2));
}
