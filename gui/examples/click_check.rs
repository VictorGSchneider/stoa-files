//! Checks that double-clicking a folder in the main list opens it. Exits 1 if not.
//! SLINT_BACKEND=headless cargo run -p stoa-files --example click_check --features slint/mcp
use slint::ComponentHandle;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::LogicalPosition;
use std::time::Duration;

fn main() {
    let tmp = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("cfg"));
        std::env::set_var("XDG_STATE_HOME", tmp.path().join("state"));
        std::env::set_var("HOME", tmp.path());
    }
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("Alpha/inner")).unwrap();
    std::fs::write(home.join("zeta.txt"), b"x").unwrap();
    let ui = stoa_files::AppWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(980, 640));
    stoa_files::wiring::setup(&ui, home);
    let w = ui.as_weak();
    let step = std::cell::Cell::new(0);
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, Duration::from_millis(300), move || {
        let ui = w.upgrade().unwrap();
        let pos = LogicalPosition::new(320.0, 104.0); // first row of the list
        let click = |ui: &stoa_files::AppWindow| {
            ui.window().dispatch_event(WindowEvent::PointerPressed { position: pos, button: PointerEventButton::Left });
            ui.window().dispatch_event(WindowEvent::PointerReleased { position: pos, button: PointerEventButton::Left });
        };
        match step.get() {
            1 => { click(&ui); click(&ui); }
            3 => {
                let path = ui.get_path().to_string();
                println!("path after double-click: {path}");
                std::process::exit(if path.ends_with("/Alpha") { 0 } else { 1 });
            }
            _ => {}
        }
        step.set(step.get() + 1);
    });
    ui.run().unwrap();
}
