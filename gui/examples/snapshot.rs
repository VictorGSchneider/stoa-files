//! Renders the window to PNGs, headless, over neutral fixtures in a temp dir.
//! SLINT_BACKEND=headless cargo run -p stoa-files --example snapshot --features slint/mcp -- OUT_DIR
use slint::ComponentHandle;
use std::time::Duration;
use stoa_files::AppWindow;

fn save(ui: &AppWindow, path: &str) {
    let img = ui.window().take_snapshot().expect("snapshot");
    let mut enc = png::Encoder::new(
        std::fs::File::create(path).unwrap(),
        img.width(),
        img.height(),
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(img.as_bytes())
        .unwrap();
    println!("wrote {path}");
}

fn main() {
    let out = std::env::args().nth(1).expect("OUT_DIR");
    let tmp = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("cfg"));
        std::env::set_var("XDG_STATE_HOME", tmp.path().join("state"));
        std::env::set_var("XDG_DATA_HOME", tmp.path().join("share"));
        std::env::set_var("HOME", tmp.path().join("home"));
    }
    let home = tmp.path().join("home");
    for d in ["Documents", "Music", "Pictures", "Projects"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    for (f, n) in [
        ("notes.md", 2_300),
        ("Documents/manual.pdf", 2_400_000),
        ("report 2026.pdf", 840_000),
        ("photo-1.jpg", 3_100_000),
        ("photo-10.jpg", 2_900_000),
        ("photo-2.jpg", 3_000_000),
        ("song.flac", 31_000_000),
    ] {
        std::fs::write(home.join(f), vec![0u8; n]).unwrap();
    }
    std::fs::create_dir_all(home.join("Documents/letters")).unwrap();
    for f in [
        "tax 2025.pdf",
        "a very long file name for the middle cut.txt",
        "budget.ods",
    ] {
        std::fs::write(home.join("Documents").join(f), vec![0u8; 12_000]).unwrap();
    }
    let big = tmp.path().join("big");
    std::fs::create_dir(&big).unwrap();
    for i in 0..100_000 {
        std::fs::File::create(big.join(format!("item {i:06}.txt"))).unwrap();
    }

    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(980, 640));
    stoa_files::wiring::setup(&ui, home.clone());
    let w = ui.as_weak();
    type Step = Box<dyn Fn(&AppWindow)>;
    let steps: Vec<Step> = vec![
        Box::new(|ui| {
            ui.invoke_select(2, false, false);
        }),
        Box::new(move |ui| save(ui, &format!("{out}/list.png"))),
        Box::new(|ui| ui.invoke_set_mode(1)),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/icons.png"))
        }),
        Box::new(|ui| {
            ui.invoke_set_mode(0);
            ui.set_picker_open(true);
        }),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/columns-picker.png"))
        }),
        Box::new(|ui| {
            ui.invoke_close_overlays();
            ui.invoke_open_palette();
            ui.invoke_palette_query("go".into());
        }),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/palette.png"))
        }),
        Box::new(|ui| {
            ui.invoke_close_overlays();
            ui.invoke_set_mode(3);
        }),
        Box::new(|ui| ui.invoke_m_select(0, 0)),
        Box::new(|_| {}),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/miller.png"))
        }),
        Box::new(|ui| ui.global::<stoa_files::Theme>().set_phosphor(true)),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/miller-phosphor.png"))
        }),
        Box::new(|ui| {
            ui.invoke_panel_toggle();
            ui.invoke_panel_action("measure".into());
        }),
        Box::new(|_| {}),
        Box::new(|_| {}),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/panel-folder.png"))
        }),
        Box::new(|ui| ui.invoke_m_select(0, 4)),
        Box::new(|_| {}),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/panel-file.png"))
        }),
        Box::new(|ui| ui.invoke_panel_toggle()),
        Box::new(|ui| {
            ui.global::<stoa_files::Theme>().set_phosphor(false);
            ui.invoke_set_mode(0);
            ui.global::<stoa_files::Theme>().set_phosphor(true);
        }),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/list-phosphor.png"))
        }),
        Box::new(|ui| ui.global::<stoa_files::Theme>().set_phosphor(false)),
        Box::new({
            let b = big.clone();
            move |ui| {
                ui.invoke_new_tab();
                ui.invoke_go(b.to_string_lossy().as_ref().into());
            }
        }),
        Box::new(|_| {}),
        Box::new(|_| {}),
        Box::new(|_| {}),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/two-tabs.png"))
        }),
        Box::new(|ui| ui.invoke_scrolled(i32::MAX)),
        Box::new({
            let o = std::env::args().nth(1).unwrap();
            move |ui| save(ui, &format!("{o}/end-of-100k.png"))
        }),
        Box::new(|_| {
            slint::quit_event_loop().unwrap();
        }),
    ];
    let i = std::cell::Cell::new(0);
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(700),
        move || {
            if let (Some(ui), Some(step)) = (w.upgrade(), steps.get(i.get())) {
                step(&ui);
            }
            i.set(i.get() + 1);
        },
    );
    ui.run().unwrap();
}
