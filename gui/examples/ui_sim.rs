//! Drives the window with real pointer and key events (no direct calls) and
//! checks what each gesture did. Exits 1 if any check fails.
//! SLINT_BACKEND=headless cargo run -p stoa-files --example ui_sim --features slint/mcp
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, SharedString};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use stoa_files::{AppWindow, Drag};

type Check = Box<dyn Fn(&AppWindow, &Ctx) -> Result<(), String>>;
type Act = Box<dyn Fn(&AppWindow, &Ctx)>;
struct Ctx {
    home: PathBuf,
    big: PathBuf,
}

fn at(x: f32, y: f32) -> LogicalPosition {
    LogicalPosition::new(x, y)
}
fn press(ui: &AppWindow, p: LogicalPosition) {
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: p,
        button: PointerEventButton::Left,
    });
}
fn release(ui: &AppWindow, p: LogicalPosition) {
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: p,
        button: PointerEventButton::Left,
    });
}
fn moved(ui: &AppWindow, p: LogicalPosition) {
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position: p });
}
/// The view button's menu: 0 icons, 1 list, 2 compact, 3 columns.
fn view(ui: &AppWindow, k: usize) {
    click(ui, 157.0, 89.0);
    click(ui, 200.0, VIEW0 + 28.0 * k as f32);
}
const VIEW0: f32 = 124.0;
fn click(ui: &AppWindow, x: f32, y: f32) {
    moved(ui, at(x, y));
    press(ui, at(x, y));
    release(ui, at(x, y));
}
fn dclick(ui: &AppWindow, x: f32, y: f32) {
    click(ui, x, y);
    click(ui, x, y);
}
fn key_text(ui: &AppWindow, t: &str) {
    let t: SharedString = t.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: t });
}
fn key(ui: &AppWindow, k: Key) {
    key_text(ui, &SharedString::from(k));
}
fn ctrl(ui: &AppWindow, t: &str) {
    let c: SharedString = Key::Control.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: c.clone() });
    key_text(ui, t);
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: c });
}
fn ctrl_shift(ui: &AppWindow, t: &str) {
    let s: SharedString = Key::Shift.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: s.clone() });
    ctrl(ui, t);
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: s });
}
fn right(ui: &AppWindow, x: f32, y: f32) {
    let p = at(x, y);
    moved(ui, p);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: p,
        button: PointerEventButton::Right,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: p,
        button: PointerEventButton::Right,
    });
}
/// Saves the window as $SIM_SHOT/<name>.png, for a person to look at.
fn shot(ui: &AppWindow, name: &str) {
    if let Ok(d) = std::env::var("SIM_SHOT") {
        let d = std::path::Path::new(&d).join(format!("{name}.png"));
        let img = ui.window().take_snapshot().unwrap();
        let f = std::fs::File::create(d).unwrap();
        let mut enc = png::Encoder::new(f, img.width(), img.height());
        enc.set_color(png::ColorType::Rgba);
        enc.write_header()
            .unwrap()
            .write_image_data(img.as_bytes())
            .unwrap();
    }
}
fn type_str(ui: &AppWindow, s: &str) {
    for ch in s.chars() {
        key_text(ui, &ch.to_string());
    }
}
fn path(ui: &AppWindow) -> String {
    ui.get_path().to_string()
}
fn expect(ok: bool, what: String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what) }
}

// Layout of the 980x640 window (see app-window.slint).
const ROW0: f32 = 144.0; // first list row, centre
const ROW_H: f32 = 24.0;
const LIST_X: f32 = 320.0;
const MX: f32 = 300.0; // first Miller column
fn row_y(k: usize) -> f32 {
    ROW0 + ROW_H * k as f32
}

thread_local! { static TRASHED: RefCell<String> = RefCell::default(); }

fn steps() -> Vec<(&'static str, Act, Check)> {
    vec![
        (
            "double-click opens a folder in the list",
            Box::new(|ui, _| dclick(ui, LIST_X, row_y(0))),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "back button",
            Box::new(|ui, _| click(ui, 21.0, 89.0)),
            Box::new(|ui, c| expect(path(ui) == c.home.to_string_lossy(), path(ui))),
        ),
        (
            "forward button",
            Box::new(|ui, _| click(ui, 55.0, 89.0)),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "up button",
            Box::new(|ui, _| click(ui, 89.0, 89.0)),
            Box::new(|ui, c| expect(path(ui) == c.home.to_string_lossy(), path(ui))),
        ),
        (
            "header click sorts by size",
            Box::new(|ui, _| click(ui, 560.0, 120.0)),
            Box::new(|ui, _| {
                let c = ui.get_columns();
                expect(
                    c.row_data(1).is_some_and(|h| h.sorted),
                    "Size not sorted".into(),
                )
            }),
        ),
        (
            "header click on Name sorts back",
            Box::new(|ui, _| click(ui, 260.0, 120.0)),
            Box::new(|ui, _| {
                let c = ui.get_columns();
                expect(
                    c.row_data(0).is_some_and(|h| h.sorted),
                    "Name not sorted".into(),
                )
            }),
        ),
        (
            "drag widens the Name column",
            Box::new(|ui, _| {
                let (x0, y) = (190.0 + 8.0 + 320.0 - 3.0, 120.0);
                moved(ui, at(x0, y));
                press(ui, at(x0, y));
                for d in 1..=8 {
                    moved(ui, at(x0 + 10.0 * d as f32, y));
                }
                release(ui, at(x0 + 80.0, y));
            }),
            Box::new(|ui, _| {
                let w = ui.get_columns().row_data(0).map_or(0.0, |h| h.width);
                expect(w >= 390.0, format!("width {w}"))
            }),
        ),
        (
            "arrow down then Enter opens the selected folder",
            Box::new(|ui, _| {
                click(ui, LIST_X, row_y(1));
                key(ui, Key::UpArrow);
                key(ui, Key::Return);
            }),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "Backspace goes up",
            Box::new(|ui, _| key(ui, Key::Backspace)),
            Box::new(|ui, c| expect(path(ui) == c.home.to_string_lossy(), path(ui))),
        ),
        (
            "single click selects the row under the pointer",
            Box::new(|ui, _| click(ui, LIST_X, row_y(2))),
            Box::new(|ui, _| {
                let r = ui.get_rows();
                expect(
                    r.row_data(2).is_some_and(|x| x.selected) && !r.row_data(0).unwrap().selected,
                    format!(
                        "selected {:?}",
                        (0..r.row_count())
                            .filter(|&i| r.row_data(i).unwrap().selected)
                            .collect::<Vec<_>>()
                    ),
                )
            }),
        ),
        (
            "Ctrl+H shows hidden files",
            Box::new(|ui, _| ctrl(ui, "h")),
            Box::new(|ui, _| expect(ui.get_total() == 5, format!("total {}", ui.get_total()))),
        ),
        (
            "Ctrl+H hides them again",
            Box::new(|ui, _| ctrl(ui, "h")),
            Box::new(|ui, _| expect(ui.get_total() == 4, format!("total {}", ui.get_total()))),
        ),
        (
            "path bar: click, type ~/Beta, Enter",
            Box::new(|ui, _| {
                click(ui, 470.0, 89.0);
                for _ in 0..80 {
                    key(ui, Key::Backspace);
                }
                type_str(ui, "~/Beta");
                key(ui, Key::Return);
            }),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Beta").to_string_lossy(), path(ui))),
        ),
        (
            "another folder keeps its own width",
            Box::new(|_, _| {}),
            Box::new(|ui, _| {
                let w = ui.get_columns().row_data(0).map_or(0.0, |h| h.width);
                expect(w == 320.0, format!("width {w}"))
            }),
        ),
        (
            "sidebar Home",
            Box::new(|ui, _| {
                let i = (0..ui.get_places().row_count())
                    .find(|&i| ui.get_places().row_data(i).unwrap().name == "Home")
                    .unwrap();
                click(ui, 90.0, 127.0 + 27.0 * i as f32);
            }),
            Box::new(|ui, c| expect(path(ui) == c.home.to_string_lossy(), path(ui))),
        ),
        (
            "the widened column was saved on release",
            Box::new(|_, _| {}),
            Box::new(|ui, _| {
                let w = ui.get_columns().row_data(0).map_or(0.0, |h| h.width);
                expect(w >= 390.0, format!("width {w}"))
            }),
        ),
        (
            "Ctrl+T opens a second tab",
            Box::new(|ui, _| ctrl(ui, "t")),
            Box::new(|ui, _| {
                expect(
                    ui.get_tabs().row_count() == 2 && ui.get_current_tab() == 1,
                    format!("tabs {}", ui.get_tabs().row_count()),
                )
            }),
        ),
        (
            "click the first tab",
            Box::new(|ui, _| click(ui, 80.0, 57.0)),
            Box::new(|ui, _| {
                expect(
                    ui.get_current_tab() == 0,
                    format!("current {}", ui.get_current_tab()),
                )
            }),
        ),
        (
            "click × closes the second tab",
            Box::new(|ui, _| click(ui, 6.0 + 182.0 + 165.0, 57.0)),
            Box::new(|ui, _| {
                expect(
                    ui.get_tabs().row_count() == 1,
                    format!("tabs {}", ui.get_tabs().row_count()),
                )
            }),
        ),
        (
            "icons button",
            Box::new(|ui, _| view(ui, 0)),
            Box::new(|ui, _| expect(ui.get_mode() == 1, format!("mode {}", ui.get_mode()))),
        ),
        (
            "double-click a tile opens it",
            Box::new(|ui, _| dclick(ui, 190.0 + 4.0 + 50.0, 108.0 + 44.0)),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "up from the tile view",
            Box::new(|ui, _| click(ui, 89.0, 89.0)),
            Box::new(|ui, c| {
                expect(
                    path(ui) == c.home.to_string_lossy() && ui.get_mode() == 1,
                    format!("{} mode {}", path(ui), ui.get_mode()),
                )
            }),
        ),
        (
            "compact button",
            Box::new(|ui, _| view(ui, 2)),
            Box::new(|ui, _| expect(ui.get_mode() == 2, format!("mode {}", ui.get_mode()))),
        ),
        (
            "list button",
            Box::new(|ui, _| view(ui, 1)),
            Box::new(|ui, _| expect(ui.get_mode() == 0, format!("mode {}", ui.get_mode()))),
        ),
        (
            "columns button",
            Box::new(|ui, _| view(ui, 3)),
            Box::new(|ui, _| {
                expect(
                    ui.get_mode() == 3 && ui.get_mcols().row_count() == 1,
                    format!("mode {} cols {}", ui.get_mode(), ui.get_mcols().row_count()),
                )
            }),
        ),
        (
            "click a folder opens its column",
            Box::new(|ui, _| click(ui, MX, row_y(0))),
            Box::new(|ui, c| {
                expect(
                    ui.get_mcols().row_count() == 2
                        && path(ui) == c.home.join("Alpha").to_string_lossy(),
                    format!("cols {} {}", ui.get_mcols().row_count(), path(ui)),
                )
            }),
        ),
        (
            "click a file closes it",
            Box::new(|ui, _| click(ui, MX, row_y(2))),
            Box::new(|ui, _| {
                expect(
                    ui.get_mcols().row_count() == 1,
                    format!("cols {}", ui.get_mcols().row_count()),
                )
            }),
        ),
        (
            "↑ onto a folder opens it after a pause",
            Box::new(|ui, _| {
                key(ui, Key::UpArrow);
                key(ui, Key::UpArrow);
            }),
            Box::new(|ui, c| {
                expect(
                    ui.get_mcols().row_count() == 2
                        && path(ui) == c.home.join("Alpha").to_string_lossy(),
                    format!("cols {} {}", ui.get_mcols().row_count(), path(ui)),
                )
            }),
        ),
        (
            "→ goes into the column and opens what it lands on",
            Box::new(|ui, _| key(ui, Key::RightArrow)),
            Box::new(|ui, c| {
                let m = ui.get_mcols();
                expect(
                    m.row_count() == 3
                        && m.row_data(1).unwrap().focused
                        && path(ui) == c.home.join("Alpha/inner").to_string_lossy(),
                    format!("cols {} {}", m.row_count(), path(ui)),
                )
            }),
        ),
        (
            "← comes back, columns stay",
            Box::new(|ui, _| key(ui, Key::LeftArrow)),
            Box::new(|ui, _| {
                let m = ui.get_mcols();
                expect(
                    m.row_data(0).unwrap().focused && m.row_count() == 3,
                    format!("cols {}", m.row_count()),
                )
            }),
        ),
        (
            "double-click in the second column goes in",
            Box::new(|ui, _| dclick(ui, MX + 263.0, row_y(0))),
            Box::new(|ui, _| {
                let m = ui.get_mcols();
                expect(
                    m.row_data(1).unwrap().focused,
                    format!("cols {}", m.row_count()),
                )
            }),
        ),
        (
            "back to the list",
            Box::new(|ui, _| view(ui, 1)),
            Box::new(|ui, _| expect(ui.get_mode() == 0, format!("mode {}", ui.get_mode()))),
        ),
        (
            "column picker opens",
            Box::new(|ui, _| click(ui, 925.0, 89.0)),
            Box::new(|ui, _| {
                shot(ui, "picker");
                expect(ui.get_picker_open(), "picker closed".into())
            }),
        ),
        (
            "picker checkbox shows Created",
            Box::new(|ui, _| {
                // Picker at x = 980-260-12, y = 114; rows from y = 74+8+24+2, 28 apart; Created is row 4.
                click(
                    ui,
                    980.0 - 260.0 - 12.0 + 8.0 + 11.0,
                    114.0 + 8.0 + 24.0 + 2.0 + 13.0 + 28.0 * 4.0,
                );
            }),
            Box::new(|ui, _| {
                let cols: Vec<String> = (0..ui.get_columns().row_count())
                    .map(|i| ui.get_columns().row_data(i).unwrap().title.to_string())
                    .collect();
                expect(cols.contains(&"Created".to_string()), format!("{cols:?}"))
            }),
        ),
        (
            "picker ↓ moves Name after Size",
            Box::new(|ui, _| {
                click(
                    ui,
                    980.0 - 12.0 - 8.0 - 10.0,
                    114.0 + 8.0 + 24.0 + 2.0 + 13.0,
                );
            }),
            Box::new(|ui, _| {
                let t: Vec<String> = (0..2)
                    .map(|i| ui.get_columns().row_data(i).unwrap().title.to_string())
                    .collect();
                expect(t == ["Size", "Name"], format!("{t:?}"))
            }),
        ),
        (
            "picker ↑ moves it back",
            Box::new(|ui, _| {
                click(
                    ui,
                    980.0 - 12.0 - 8.0 - 10.0 - 26.0,
                    114.0 + 8.0 + 24.0 + 2.0 + 13.0 + 28.0,
                );
            }),
            Box::new(|ui, _| {
                let t: Vec<String> = (0..2)
                    .map(|i| ui.get_columns().row_data(i).unwrap().title.to_string())
                    .collect();
                expect(t == ["Name", "Size"], format!("{t:?}"))
            }),
        ),
        (
            "Escape closes the picker",
            Box::new(|ui, _| {
                click(ui, LIST_X, row_y(6));
                key(ui, Key::Escape);
            }),
            Box::new(|ui, _| expect(!ui.get_picker_open(), "picker still open".into())),
        ),
        (
            "Ctrl+K, type, Enter runs a command",
            Box::new(|ui, _| {
                ctrl(ui, "k");
                type_str(ui, "view icons");
                key(ui, Key::Return);
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_mode() == 1 && !ui.get_palette_open(),
                    format!("mode {} open {}", ui.get_mode(), ui.get_palette_open()),
                )
            }),
        ),
        (
            "Ctrl+K arrows pick the second item",
            Box::new(|ui, _| {
                ctrl(ui, "k");
                type_str(ui, "view: ");
                key(ui, Key::DownArrow);
                key(ui, Key::DownArrow);
                key(ui, Key::Return);
            }),
            Box::new(|ui, _| expect(ui.get_mode() == 2, format!("mode {}", ui.get_mode()))),
        ),
        (
            "Escape closes the palette without running",
            Box::new(|ui, _| {
                ctrl(ui, "k");
                type_str(ui, "view list");
                key(ui, Key::Escape);
            }),
            Box::new(|ui, _| {
                expect(
                    !ui.get_palette_open() && ui.get_mode() == 2,
                    format!("open {} mode {}", ui.get_palette_open(), ui.get_mode()),
                )
            }),
        ),
        (
            "back to list via palette",
            Box::new(|ui, _| {
                ctrl(ui, "k");
                type_str(ui, "view list");
                key(ui, Key::Return);
            }),
            Box::new(|ui, _| expect(ui.get_mode() == 0, format!("mode {}", ui.get_mode()))),
        ),
        (
            "right click selects the row and opens the menu",
            Box::new(|ui, _| {
                let p = at(LIST_X, row_y(3));
                moved(ui, p);
                ui.window().dispatch_event(WindowEvent::PointerPressed {
                    position: p,
                    button: PointerEventButton::Right,
                });
                ui.window().dispatch_event(WindowEvent::PointerReleased {
                    position: p,
                    button: PointerEventButton::Right,
                });
            }),
            Box::new(|ui, _| {
                let r = ui.get_rows();
                expect(
                    r.row_data(3).is_some_and(|x| x.selected),
                    "row 3 not selected".into(),
                )
            }),
        ),
        (
            "Escape clears any overlay first",
            Box::new(|ui, _| key(ui, Key::Escape)),
            Box::new(|_, _| Ok(())),
        ),
        (
            "i opens the panel",
            Box::new(|ui, _| key_text(ui, "i")),
            Box::new(|ui, _| {
                expect(
                    ui.get_panel_open() && ui.get_panel().has_target,
                    "panel closed".into(),
                )
            }),
        ),
        (
            "the panel follows the cursor to a file",
            Box::new(|ui, _| click(ui, LIST_X - 60.0, row_y(2))),
            Box::new(|ui, _| {
                let d = ui.get_panel();
                expect(
                    d.title == "a.txt" && d.sig == "none — text",
                    format!("{} / {}", d.title, d.sig),
                )
            }),
        ),
        (
            "Measure on a folder draws the space map",
            Box::new(|ui, _| {
                click(ui, LIST_X - 60.0, row_y(0));
                click(ui, 819.0, 315.0);
            }),
            Box::new(|ui, _| {
                let d = ui.get_panel();
                expect(
                    d.title == "Alpha" && d.measured,
                    format!("{} measured {}", d.title, d.measured),
                )
            }),
        ),
        (
            "i closes the panel",
            Box::new(|ui, _| key_text(ui, "i")),
            Box::new(|ui, _| expect(!ui.get_panel_open(), "panel open".into())),
        ),
        (
            "a folder's arrow expands it in place",
            Box::new(|ui, _| click(ui, 204.0, row_y(0))),
            Box::new(|ui, _| {
                let r = ui.get_rows().row_data(0).unwrap();
                expect(
                    r.expanded,
                    format!("not expanded; total {}", ui.get_total()),
                )
            }),
        ),
        (
            "the arrow again collapses it",
            Box::new(|ui, _| click(ui, 204.0, row_y(0))),
            Box::new(|ui, _| {
                expect(
                    !ui.get_rows().row_data(0).unwrap().expanded,
                    "still expanded".into(),
                )
            }),
        ),
        (
            "menu: New folder",
            Box::new(|ui, _| {
                right(ui, LIST_X, row_y(3));
                click(ui, 400.0, 333.0);
            }),
            Box::new(|_, c| expect(c.home.join("New folder").is_dir(), "no folder".into())),
        ),
        (
            "menu: Show dotfiles",
            Box::new(|ui, _| {
                right(ui, LIST_X, row_y(3));
                click(ui, 400.0, 621.0);
            }),
            Box::new(|ui, _| expect(ui.get_total() == 6, format!("total {}", ui.get_total()))),
        ),
        (
            "menu: Sort by opens its submenu",
            Box::new(|ui, _| {
                right(ui, LIST_X, row_y(3));
                click(ui, 400.0, 589.0);
            }),
            Box::new(|ui, _| {
                shot(ui, "menu");
                Ok(())
            }),
        ),
        (
            "menu: Sort by > Size",
            Box::new(|ui, _| click(ui, 680.0, 554.0)),
            Box::new(|ui, _| {
                let c = ui.get_columns();
                expect(
                    c.row_data(1).is_some_and(|h| h.sorted && h.desc),
                    "Size not sorted".into(),
                )
            }),
        ),
        (
            "keys work again after the menu",
            Box::new(|ui, _| ctrl(ui, "h")),
            Box::new(|ui, _| {
                expect(
                    !ui.get_menu_hidden() && ui.get_total() == 5 && ui.get_rows().row_count() == 5,
                    format!(
                        "Ctrl+H: hidden {} total {} rows {}",
                        ui.get_menu_hidden(),
                        ui.get_total(),
                        ui.get_rows().row_count()
                    ),
                )
            }),
        ),
        (
            ": mkdir makes a folder",
            Box::new(|ui, _| {
                key_text(ui, ":");
                type_str(ui, "mkdir zed");
                key(ui, Key::Return);
            }),
            Box::new(|ui, c| {
                expect(
                    c.home.join("zed").is_dir() && !ui.get_cmd_open(),
                    format!("open {}", ui.get_cmd_open()),
                )
            }),
        ),
        (
            ": undo takes it back",
            Box::new(|ui, _| {
                key_text(ui, ":");
                type_str(ui, "undo");
                key(ui, Key::Return);
            }),
            Box::new(|_, c| expect(!c.home.join("zed").exists(), "zed still there".into())),
        ),
        (
            ": a wrong command keeps the line open with why",
            Box::new(|ui, _| {
                key_text(ui, ":");
                type_str(ui, "frob");
                key(ui, Key::Return);
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_cmd_open() && ui.get_cmd_error().contains("no such command"),
                    format!("{}", ui.get_cmd_error()),
                )
            }),
        ),
        (
            ": Escape closes the line",
            Box::new(|ui, _| key(ui, Key::Escape)),
            Box::new(|ui, _| expect(!ui.get_cmd_open(), "still open".into())),
        ),
        (
            ": mv renames the selection",
            Box::new(|ui, c| {
                let i = (0..ui.get_rows().row_count())
                    .find(|&i| {
                        ui.get_rows()
                            .row_data(i)
                            .unwrap()
                            .cells
                            .row_data(0)
                            .unwrap()
                            == "b.txt"
                    })
                    .unwrap();
                let _ = c;
                click(ui, LIST_X, row_y(i));
                key_text(ui, ":");
                type_str(ui, "mv bee.txt");
                key(ui, Key::Return);
            }),
            Box::new(|_, c| {
                expect(
                    c.home.join("bee.txt").exists() && !c.home.join("b.txt").exists(),
                    "not renamed".into(),
                )
            }),
        ),
        (
            "? shows the keys sheet",
            Box::new(|ui, _| key_text(ui, "?")),
            Box::new(|ui, _| {
                shot(ui, "keys");
                expect(ui.get_keys_open(), "closed".into())
            }),
        ),
        (
            "Escape closes it",
            Box::new(|ui, _| key(ui, Key::Escape)),
            Box::new(|ui, _| expect(!ui.get_keys_open(), "open".into())),
        ),
        (
            "space: quick look at the file just renamed",
            Box::new(|ui, _| {
                key_text(ui, " ");
            }),
            Box::new(|ui, _| {
                shot(ui, "quicklook");
                expect(
                    ui.get_ql_open()
                        && ui.get_ql_title() == "bee.txt"
                        && ui.get_ql_lines().row_count() == 1,
                    format!("{} {}", ui.get_ql_title(), ui.get_ql_lines().row_count()),
                )
            }),
        ),
        (
            "space closes it",
            Box::new(|ui, _| key_text(ui, " ")),
            Box::new(|ui, _| expect(!ui.get_ql_open(), "open".into())),
        ),
        (
            "j and k move like the arrows",
            Box::new(|ui, _| {
                key(ui, Key::Home);
                key_text(ui, "j");
                key_text(ui, "j");
                key_text(ui, "k");
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_rows().row_data(1).is_some_and(|r| r.selected),
                    "row 1 not selected".into(),
                )
            }),
        ),
        (
            "menu: Move to Trash puts it in the desktop's Trash",
            Box::new(|ui, _| {
                let name = ui
                    .get_rows()
                    .row_data(3)
                    .unwrap()
                    .cells
                    .row_data(0)
                    .unwrap();
                TRASHED.with(|t| *t.borrow_mut() = name.to_string());
                right(ui, LIST_X, row_y(3));
                click(ui, 400.0, 557.0);
            }),
            Box::new(|_, c| {
                let name = TRASHED.with(|t| t.borrow().clone());
                let bin = c.home.parent().unwrap().join("share/Trash");
                expect(
                    !c.home.join(&name).exists()
                        && bin.join("files").join(&name).exists()
                        && bin.join("info").join(format!("{name}.trashinfo")).exists(),
                    format!("{name} not in the Trash"),
                )
            }),
        ),
        (
            "a picture appears in the folder",
            Box::new(|_, c| {
                image::RgbaImage::from_pixel(600, 300, image::Rgba([196, 154, 92, 255]))
                    .save(c.home.join("pic.png"))
                    .unwrap();
            }),
            Box::new(|ui, _| {
                expect(
                    (0..ui.get_rows().row_count()).any(|i| {
                        ui.get_rows()
                            .row_data(i)
                            .unwrap()
                            .cells
                            .row_data(0)
                            .unwrap()
                            == "pic.png"
                    }),
                    "not listed".into(),
                )
            }),
        ),
        (
            "space on a picture shows the picture",
            Box::new(|ui, _| {
                let i = (0..ui.get_rows().row_count())
                    .find(|&i| {
                        ui.get_rows()
                            .row_data(i)
                            .unwrap()
                            .cells
                            .row_data(0)
                            .unwrap()
                            == "pic.png"
                    })
                    .unwrap();
                click(ui, LIST_X, row_y(i));
                key_text(ui, " ");
            }),
            Box::new(|ui, _| {
                shot(ui, "picture");
                expect(
                    ui.get_ql_has_picture() && ui.get_ql_sub().contains("600×300"),
                    format!("{}", ui.get_ql_sub()),
                )
            }),
        ),
        (
            "space closes the picture",
            Box::new(|ui, _| key_text(ui, " ")),
            Box::new(|ui, _| expect(!ui.get_ql_open(), "open".into())),
        ),
        (
            "open the big folder by typing it",
            Box::new(|ui, c| {
                click(ui, 470.0, 89.0);
                for _ in 0..80 {
                    key(ui, Key::Backspace);
                }
                type_str(ui, &c.big.to_string_lossy());
                key(ui, Key::Return);
            }),
            Box::new(|ui, _| expect(ui.get_total() == 5000, format!("total {}", ui.get_total()))),
        ),
        (
            "mouse wheel scrolls the list",
            Box::new(|ui, _| {
                for _ in 0..5 {
                    ui.window().dispatch_event(WindowEvent::PointerScrolled {
                        position: at(LIST_X, row_y(3)),
                        delta_x: 0.0,
                        delta_y: -40.0,
                    });
                }
            }),
            Box::new(|ui, _| expect(ui.get_first() > 0, format!("first {}", ui.get_first()))),
        ),
        (
            "scrollbar drag reaches the end",
            Box::new(|ui, _| {
                let x = 975.0;
                moved(ui, at(x, 140.0));
                press(ui, at(x, 140.0));
                for y in (120..=640).step_by(40) {
                    moved(ui, at(x, y as f32));
                }
                release(ui, at(x, 615.0));
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_first() as usize + ui.get_rows().row_count() >= 5000,
                    format!(
                        "first {} rows {}",
                        ui.get_first(),
                        ui.get_rows().row_count()
                    ),
                )
            }),
        ),
        (
            "hovering a place shows its path right under it",
            Box::new(|ui, _| moved(ui, at(60.0, 127.0))),
            Box::new(|ui, c| {
                let t = ui.global::<stoa_files::Tip>();
                expect(
                    t.get_text() == c.home.to_string_lossy() && t.get_y() > 100.0,
                    format!("{:?} y {}", t.get_text(), t.get_y()),
                )
            }),
        ),
        (
            "hovering the settings button says what it does",
            Box::new(|ui, _| moved(ui, at(959.0, 89.0))),
            Box::new(|ui, _| {
                shot(ui, "tooltip");
                let t = ui.global::<stoa_files::Tip>().get_text();
                expect(t == "Settings", format!("{t:?}"))
            }),
        ),
        (
            "settings: clicking the phosphor row turns it on",
            Box::new(|ui, _| {
                click(ui, 959.0, 89.0);
                click(ui, 700.0, 200.0);
            }),
            Box::new(|ui, _| {
                shot(ui, "settings");
                expect(
                    ui.global::<stoa_files::Theme>().get_phosphor(),
                    "phosphor still off".into(),
                )
            }),
        ),
        (
            "settings: and off again",
            Box::new(|ui, _| {
                click(ui, 700.0, 200.0);
                key(ui, Key::Escape);
            }),
            Box::new(|ui, _| {
                expect(
                    !ui.global::<stoa_files::Theme>().get_phosphor(),
                    "phosphor still on".into(),
                )
            }),
        ),
        (
            "Ctrl+Shift+N asks for a name, Enter makes the folder",
            Box::new(|ui, _| {
                ctrl_shift(ui, "N");
                key(ui, Key::Return);
            }),
            Box::new(|_, c| {
                let made = std::fs::read_dir(&c.big).is_ok_and(|rd| {
                    rd.flatten()
                        .any(|e| e.file_name().to_string_lossy().starts_with("New folder"))
                });
                expect(made, "no New folder".into())
            }),
        ),
        (
            "End then Home keys",
            Box::new(|ui, _| {
                click(ui, LIST_X, row_y(2));
                key(ui, Key::Home);
            }),
            Box::new(|ui, _| expect(ui.get_first() == 0, format!("first {}", ui.get_first()))),
        ),
        (
            "dragging the Name header past Modified moves the column",
            Box::new(|ui, _| {
                moved(ui, at(300.0, 120.0));
                press(ui, at(300.0, 120.0));
                for x in (320..=700).step_by(40) {
                    moved(ui, at(x as f32, 120.0));
                }
                release(ui, at(700.0, 120.0));
            }),
            Box::new(|ui, _| {
                let c: Vec<String> = (0..ui.get_columns().row_count())
                    .map(|i| ui.get_columns().row_data(i).unwrap().title.to_string())
                    .collect();
                expect(
                    c.first().is_some_and(|t| t != "Name") && c.contains(&"Name".to_string()),
                    format!("{c:?}"),
                )
            }),
        ),
        (
            "right click on a header lists the columns",
            Box::new(|ui, _| {
                right(ui, 300.0, 120.0);
                click(ui, 380.0, 268.0);
            }),
            Box::new(|ui, _| {
                let c: Vec<String> = (0..ui.get_columns().row_count())
                    .map(|i| ui.get_columns().row_data(i).unwrap().title.to_string())
                    .collect();
                shot(ui, "moved-name");
                expect(c.contains(&"Created".to_string()), format!("{c:?}"))
            }),
        ),
        (
            "dragging a file onto a folder moves it there",
            Box::new(|ui, _| {
                key(ui, Key::Escape);
                moved(ui, at(600.0, row_y(1)));
                press(ui, at(600.0, row_y(1)));
                for k in 0..=8 {
                    moved(ui, at(600.0, row_y(1) - 3.0 * k as f32));
                }
                release(ui, at(600.0, row_y(0)));
            }),
            Box::new(|_, c| {
                let there = c.big.join("New folder/f00000").exists();
                expect(
                    there && !c.big.join("f00000").exists(),
                    format!("moved: {there}"),
                )
            }),
        ),
        (
            "(the list drops the moved file)",
            Box::new(|_, _| {}),
            Box::new(|ui, _| {
                let names: Vec<String> = (0..3)
                    .filter_map(|i| ui.get_rows().row_data(i))
                    .map(|r| {
                        r.cells
                            .iter()
                            .map(|c| c.to_string())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect();
                expect(
                    !names.iter().any(|n| n.contains("f00000")),
                    format!("{names:?}"),
                )
            }),
        ),
        (
            "a drag resting on a path bar button opens that folder",
            Box::new(|ui, _| {
                moved(ui, at(600.0, row_y(1)));
                press(ui, at(600.0, row_y(1)));
                for k in 1..=10 {
                    let f = k as f32 / 10.0;
                    moved(ui, at(600.0 - 315.0 * f, row_y(1) + (89.0 - row_y(1)) * f));
                }
            }),
            Box::new(|ui, _| expect(ui.global::<Drag>().get_active(), "no drag".into())),
        ),
        (
            "(the drag rests)",
            Box::new(|ui, _| moved(ui, at(286.0, 89.0))),
            // No snapshot here: rendering inside this timer swallows the spring timer.
            Box::new(|_, _| Ok(())),
        ),
        (
            "(the folder opened)",
            Box::new(|ui, _| moved(ui, at(285.0, 89.0))),
            Box::new(|ui, c| {
                let parent = c.big.parent().unwrap().to_string_lossy().into_owned();
                expect(path(ui) == parent, path(ui))
            }),
        ),
        (
            "and the drop lands in the folder it opened",
            Box::new(|ui, _| {
                for k in 1..=10 {
                    moved(
                        ui,
                        at(
                            285.0 + 31.5 * k as f32,
                            89.0 + (row_y(6) - 89.0) * k as f32 / 10.0,
                        ),
                    );
                }
                release(ui, at(600.0, row_y(6)));
            }),
            Box::new(|ui, c| {
                let there = c.big.parent().unwrap().join("f00001").exists();
                expect(
                    there && !ui.global::<Drag>().get_active(),
                    format!(
                        "moved: {there}, active {}, rows {}, status {}",
                        ui.global::<Drag>().get_active(),
                        ui.get_rows().row_count(),
                        ui.get_status()
                    ),
                )
            }),
        ),
        (
            "a place's arrow lists its subfolders in the sidebar",
            Box::new(|ui, _| click(ui, 14.0, 127.0)),
            Box::new(|ui, _| {
                let n = ui.get_side_items().row_count();
                let deep = (0..n)
                    .filter_map(|i| ui.get_side_items().row_data(i))
                    .filter(|r| r.depth == 1)
                    .count();
                shot(ui, "side-tree");
                expect(
                    deep > 0 && ui.get_side_items().row_data(0).unwrap().expanded,
                    format!("{n} lines, {deep} inside"),
                )
            }),
        ),
        (
            "the arrow again hides them",
            Box::new(|ui, _| click(ui, 14.0, 127.0)),
            Box::new(|ui, _| {
                let deep = (0..ui.get_side_items().row_count())
                    .filter_map(|i| ui.get_side_items().row_data(i))
                    .filter(|r| r.depth > 0)
                    .count();
                expect(deep == 0, format!("{deep} still inside"))
            }),
        ),
        (
            "right click on a place offers what to do with it",
            Box::new(|ui, _| {
                right(ui, 60.0, 127.0);
                click(ui, 140.0, 179.0);
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_tabs().row_count() == 2,
                    format!("tabs {}", ui.get_tabs().row_count()),
                )
            }),
        ),
        (
            "Tab in the path bar completes a folder",
            Box::new(|ui, c| {
                ctrl(ui, "l");
                type_str(ui, &format!("{}/al", c.home.display()));
            }),
            Box::new(|ui, _| {
                expect(
                    ui.get_path_suggest().row_count() > 0,
                    "no suggestions".into(),
                )
            }),
        ),
        (
            "(and Enter goes there)",
            Box::new(|ui, _| {
                key(ui, Key::Tab);
                key(ui, Key::Return);
            }),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "(up to the home, pick its second row)",
            Box::new(|ui, _| click(ui, 88.0, 89.0)),
            Box::new(|ui, c| expect(path(ui) == c.home.to_string_lossy(), path(ui))),
        ),
        (
            "(select it, then go back)",
            Box::new(|ui, _| {
                click(ui, 600.0, row_y(1));
                click(ui, 20.0, 89.0);
            }),
            Box::new(|ui, c| expect(path(ui) == c.home.join("Alpha").to_string_lossy(), path(ui))),
        ),
        (
            "coming back to a folder selects what was selected there",
            Box::new(|ui, _| click(ui, 54.0, 89.0)),
            Box::new(|ui, c| {
                let sel: Vec<usize> = (0..ui.get_rows().row_count())
                    .filter(|&i| ui.get_rows().row_data(i).unwrap().selected)
                    .collect();
                expect(
                    path(ui) == c.home.to_string_lossy() && sel == [1],
                    format!("{} {sel:?}", path(ui)),
                )
            }),
        ),
        (
            "a path bar button goes to that folder",
            Box::new(|ui, _| {
                key(ui, Key::Escape);
                click(ui, 222.0, 89.0);
            }),
            Box::new(|ui, _| expect(path(ui) == "/tmp", path(ui))),
        ),
    ]
}

fn main() {
    let tmp = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("cfg"));
        std::env::set_var("XDG_STATE_HOME", tmp.path().join("state"));
        std::env::set_var("XDG_DATA_HOME", tmp.path().join("share"));
        std::env::set_var("HOME", tmp.path().join("home"));
    }
    let home = tmp.path().join("home");
    for d in ["Alpha/inner", "Beta"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    for f in ["a.txt", "b.txt", ".hidden"] {
        std::fs::write(home.join(f), b"x").unwrap();
    }
    let big = tmp.path().join("big");
    std::fs::create_dir(&big).unwrap();
    for i in 0..5000 {
        std::fs::File::create(big.join(format!("f{i:05}"))).unwrap();
    }
    let ctx = Ctx {
        home: home.clone(),
        big,
    };

    let ui = AppWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(980, 640));
    stoa_files::wiring::setup(&ui, home);
    let steps = steps();
    let state = Rc::new(RefCell::new((0usize, false, Vec::<String>::new())));
    let w = ui.as_weak();
    let t = slint::Timer::default();
    t.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            let ui = w.upgrade().unwrap();
            let mut s = state.borrow_mut();
            let (i, acted) = (s.0, s.1);
            if i == 0 && !acted {
                s.1 = true;
                return;
            } // let the first folder load
            let k = if i == 0 { 0 } else { i - 1 };
            if acted && i > 0 {
                let (name, _, check) = &steps[k];
                match check(&ui, &ctx) {
                    Ok(()) => println!("ok    {name}"),
                    Err(e) => {
                        println!("FAIL  {name}: {e}");
                        s.2.push(name.to_string());
                    }
                }
            }
            if i == steps.len() {
                println!(
                    "{} of {} gestures passed",
                    steps.len() - s.2.len(),
                    steps.len()
                );
                std::process::exit(if s.2.is_empty() { 0 } else { 1 });
            }
            (steps[i].1)(&ui, &ctx);
            s.0 = i + 1;
            s.1 = true;
        },
    );
    ui.run().unwrap();
}
