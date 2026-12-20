use files_app::rows::Rows;
use files_core::entry::{Entry, Kind};
use files_core::view::ViewConfig;
use std::path::Path;

fn ent(name: &str) -> Entry {
    let mut e = Entry::from_path(&Path::new("/nonexistent-stoa").join(name));
    e.error = None;
    e.kind = Kind::File;
    e
}

fn names(r: &Rows) -> Vec<String> {
    r.window(0, r.len())
        .into_iter()
        .map(|c| c[0].clone())
        .collect()
}

#[test]
fn window_end() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend((0..100_000).map(|i| ent(&format!("f{i}"))).collect());
    assert_eq!(r.window(99_990, 50).len(), 10);
}

#[test]
fn hidden_filtered() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(vec![ent(".x"), ent("a")]);
    assert_eq!(names(&r), ["a"]);
    r.set_view(&ViewConfig {
        show_hidden: true,
        ..ViewConfig::default()
    });
    assert_eq!(names(&r), [".x", "a"]);
}

#[test]
fn apply_keeps_order() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(vec![ent("z"), ent("a")]);
    r.apply(vec![ent("m")], &[]);
    assert_eq!(r.index_of(Path::new("/nonexistent-stoa/m")), Some(1));
    r.apply(vec![], &["/nonexistent-stoa/a".into()]);
    assert_eq!(names(&r), ["m", "z"]);
}

#[test]
fn cells_follow_visible_columns() {
    let mut v = ViewConfig::default();
    v.columns[1].visible = false; // Size
    let mut r = Rows::new(&v);
    r.extend(vec![ent("a")]);
    assert_eq!(r.window(0, 1)[0].len(), 3);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing only means something in release")]
fn extend_perf() {
    let all: Vec<Entry> = (0..100_000)
        .map(|i| ent(&format!("file {} {i}", i % 97)))
        .collect();
    let t = std::time::Instant::now();
    let mut r = Rows::new(&ViewConfig::default());
    for chunk in all.chunks(500) {
        r.extend(chunk.to_vec());
        let _ = r.window(0, 40);
    }
    assert!(t.elapsed().as_millis() < 1000, "{:?}", t.elapsed());
}
