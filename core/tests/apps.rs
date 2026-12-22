use files_core::apps::{App, apps_for, command, parse_desktop};
use std::ffi::OsString;
use std::path::Path;

fn app(id: &str, mimes: &str) -> App {
    parse_desktop(
        id,
        &format!("[Desktop Entry]\nType=Application\nName={id}\nExec={id} %f\nMimeType={mimes}\n"),
    )
    .unwrap()
}

#[test]
fn parses_an_entry_and_skips_hidden_ones() {
    let a = parse_desktop(
        "ed.desktop",
        "# c\n[Desktop Entry]\nType=Application\nName=Editor\nName[pt_BR]=Editor BR\nExec=ed %F\nTerminal=true\nMimeType=text/plain;text/x-rust;\n[Desktop Action new]\nExec=other\n",
    )
    .unwrap();
    assert_eq!(
        (a.name.as_str(), a.exec.as_str(), a.terminal),
        ("Editor", "ed %F", true)
    );
    assert_eq!(a.mimes, vec!["text/plain", "text/x-rust"]);
    for bad in ["NoDisplay=true", "Hidden=true", "Type=Link"] {
        let t = format!("[Desktop Entry]\nType=Application\nName=x\nExec=x\n{bad}\n");
        assert!(parse_desktop("x.desktop", &t).is_none(), "{bad}");
    }
}

#[test]
fn default_first_then_added_then_the_rest_and_removed_drop_out() {
    let apps = vec![
        app("a.desktop", "image/png;"),
        app("b.desktop", "image/png;"),
        app("c.desktop", "image/png;"),
        app("t.desktop", "text/plain;"),
        app("z.desktop", ""),
    ];
    let lists = vec![
        "[Default Applications]\nimage/png=c.desktop;\n[Removed Associations]\nimage/png=a.desktop\n".to_string(),
        "[Added Associations]\nimage/png=z.desktop;\n".to_string(),
    ];
    let ids: Vec<_> = apps_for("image/png", &apps, &lists)
        .into_iter()
        .map(|a| a.id)
        .collect();
    assert_eq!(ids, vec!["c.desktop", "z.desktop", "b.desktop"]);
    let ids: Vec<_> = apps_for("text/x-rust", &apps, &[])
        .into_iter()
        .map(|a| a.id)
        .collect();
    assert_eq!(ids, vec!["t.desktop"], "text/* falls back to text/plain");
}

#[test]
fn exec_splits_quotes_and_expands_field_codes() {
    let p = Path::new("/tmp/a b.txt");
    let c = command(r#""/opt/my app/run" --x=%% %i %U"#, p);
    let want: Vec<OsString> = vec![
        "/opt/my app/run".into(),
        "--x=%".into(),
        "file:///tmp/a%20b.txt".into(),
    ];
    assert_eq!(c, want);
    assert_eq!(
        command(r#"sh -c "echo \"\$1\"" %f"#, p),
        vec![
            OsString::from("sh"),
            "-c".into(),
            r#"echo "$1""#.into(),
            "/tmp/a b.txt".into()
        ]
    );
}
