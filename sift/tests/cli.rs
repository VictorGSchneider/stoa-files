use std::process::Command;

fn sift(base: &std::path::Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_stoa-files-sift"))
        .args(args)
        .env("HOME", base.join("home"))
        .env("XDG_CONFIG_HOME", base.join("cfg"))
        .env("XDG_STATE_HOME", base.join("state"))
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr),
    )
}

#[test]
fn list_preview_run_and_undo_from_the_command_line() {
    let t = tempfile::tempdir().unwrap();
    let b = t.path();
    let inbox = b.join("home/in");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::create_dir_all(b.join("cfg/stoa")).unwrap();
    std::fs::write(
        b.join("cfg/stoa/sift.json"),
        r#"{"rules": [{"name": "pdfs", "folder": "~/in", "types": ["pdf"], "move_to": "Docs", "enabled": true}]}"#,
    )
    .unwrap();
    let f = inbox.join("a.pdf");
    std::fs::write(&f, b"x").unwrap();
    let (c, out) = sift(b, &["list"]);
    assert_eq!(c, 0);
    assert!(out.starts_with("[on ] pdfs — "), "{out}");
    // Just written: it waits to settle, like the Python version.
    let (_, out) = sift(b, &["preview"]);
    assert!(out.contains("~/in/a.pdf  ·  just changed"), "{out}");
    let (c, out) = sift(b, &["run"]);
    assert_eq!((c, out.as_str()), (0, ""));
    assert!(f.exists());
    // Moved by the library, put back by the command.
    let store = files_sift::Store {
        config: b.join("cfg/stoa/sift.json"),
        state: b.join("state/stoa/sift"),
        home: b.join("home"),
    };
    assert_eq!(store.run_enabled(-1.0).0.len(), 1);
    assert!(inbox.join("Docs/a.pdf").exists() && !f.exists());
    let (c, out) = sift(b, &["undo"]);
    assert_eq!(c, 0, "{out}");
    assert_eq!(out.trim(), "Back at ~/in/a.pdf");
    assert!(f.exists());
    let (c, out) = sift(b, &["undo"]);
    assert_eq!(c, 1, "nothing left to undo: {out}");
    assert_eq!(sift(b, &["frob"]).0, 2);
}
