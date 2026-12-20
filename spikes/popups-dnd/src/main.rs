//! Throwaway spike: context submenus, 100k ListView, internal and external drag-and-drop.
//! SLINT_BACKEND=winit-software cargo run --manifest-path spikes/popups-dnd/Cargo.toml
slint::slint! {
import { ListView } from "std-widgets.slint";
export component Spike inherits Window {
    width: 600px; height: 500px;
    in-out property <string> log: "right-click the list; drag the bronze box onto the green one; drop a file from Thunar on the green box";
    VerticalLayout {
        Text { text: log; wrap: word-wrap; height: 60px; }
        ContextMenuArea {
            Menu {
                MenuItem { title: "Open"; activated => { log = "menu: Open"; } }
                Menu { title: "Tools";
                    MenuItem { title: "Rename"; activated => { log = "submenu: Rename"; } }
                    Menu { title: "Archive";
                        MenuItem { title: "Compress"; activated => { log = "sub-submenu: Compress"; } }
                    }
                }
            }
            ListView { height: 250px;
                for i in 100000 : Text { height: 22px; text: "row " + i; }
            }
        }
        HorizontalLayout { spacing: 20px; height: 120px;
            DragArea { allow-copy: true; data: payload();
                Rectangle { background: #b08d57; Text { text: "drag me"; } }
            }
            DropArea {
                can-drop(e) => { return e.proposed-action; }
                dropped(e) => { log = "dropped: " + describe(e.data); return e.proposed-action; }
                Rectangle { background: parent.has-drag ? #6a8f5a : #3d5a33; Text { text: "drop here"; } }
            }
        }
    }
    pure callback describe(data-transfer) -> string;
    pure callback payload() -> data-transfer;
}
}

fn main() {
    let ui = Spike::new().unwrap();
    ui.on_describe(|d| {
        if let Ok(p) = d.file_paths() { return format!("files {:?}", p.collect::<Vec<_>>()).into(); }
        d.plain_text().map(|t| format!("text {t}").into()).unwrap_or_else(|e| format!("unreadable: {e:?}").into())
    });
    ui.on_payload(|| { let mut d = slint::DataTransfer::default(); d.set_plain_text("internal-payload".into()); d });
    ui.run().unwrap();
}
