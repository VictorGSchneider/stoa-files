use files_core::columns::ColumnId;
use stoa_files::command::*;

#[test]
fn parses_what_phosphor_offers() {
    assert_eq!(parse("cd ~/Docs"), Ok(Cmd::Cd("~/Docs".into())));
    assert_eq!(
        parse("  mkdir  New stuff "),
        Ok(Cmd::Mkdir("New stuff".into()))
    );
    assert_eq!(parse("sort size"), Ok(Cmd::Sort(ColumnId::Size)));
    assert_eq!(parse("sha abc"), Ok(Cmd::Sha(Some("abc".into()))));
    assert_eq!(parse("tab"), Ok(Cmd::Tab(None)));
    assert_eq!(parse("rm"), Ok(Cmd::Rm));
    assert!(parse("mkdir").is_err());
    assert!(parse("mv a/b").is_err(), "a name, not a path");
    assert!(parse("sort colour").is_err());
    assert!(parse("frobnicate").is_err());
}

#[test]
fn suggestions_by_prefix() {
    let s = suggest("m");
    assert!(s.iter().any(|x| x.0.starts_with("mkdir")) && s.iter().any(|x| x.0.starts_with("mv")));
    assert!(s.iter().all(|x| x.0.starts_with('m')));
    assert_eq!(suggest("").len(), COMMANDS.len());
}

#[test]
fn file_operations_never_replace() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let made = make_dir(d, "x").unwrap();
    assert!(made.is_dir());
    let f = touch(d, "a.txt").unwrap();
    assert!(touch(d, "a.txt").is_err(), "exists");
    std::fs::write(&f, b"one").unwrap();
    touch(d, "b.txt").unwrap();
    assert!(rename(&f, "b.txt").is_err(), "b.txt is there");
    let r = rename(&f, "c.txt").unwrap();
    assert_eq!(std::fs::read(&r).unwrap(), b"one");
    let c = duplicate(&r, "d.txt").unwrap();
    assert_eq!(std::fs::read(&c).unwrap(), b"one");
    assert!(duplicate(&r, "d.txt").is_err());
}

#[test]
fn undo_puts_things_back() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let f = touch(d, "a").unwrap();
    let r = rename(&f, "b").unwrap();
    undo(&Undo::Renamed {
        from: f.clone(),
        to: r.clone(),
    })
    .unwrap();
    assert!(f.exists() && !r.exists());
    undo(&Undo::Created(f.clone())).unwrap();
    assert!(!f.exists());
    let x = make_dir(d, "x").unwrap();
    std::fs::write(x.join("inside"), b"").unwrap();
    assert!(
        undo(&Undo::Created(x.clone())).is_err(),
        "not empty any more: left alone"
    );
}
