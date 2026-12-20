use slint::ComponentHandle;

fn main() {
    // The software renderer is the default: it runs on any GPU, or none.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        // SAFETY: single-threaded at this point.
        unsafe { std::env::set_var("SLINT_BACKEND", "winit-software") };
    }
    let start = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(Into::into))
        .unwrap_or_else(|| "/".into());
    let ui = stoa_files::AppWindow::new().expect("window");
    stoa_files::wiring::setup(&ui, start);
    ui.run().expect("event loop");
}
