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

fn by_type() -> ViewConfig {
    let mut v = ViewConfig::default();
    v.sort.col = files_core::columns::ColumnId::Mime;
    v
}

fn many() -> Vec<Entry> {
    (0..100_000)
        .map(|i| ent(&format!("file {i}.{}", ["txt", "pdf", "jpg", "md"][i % 4])))
        .collect()
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing only means something in release")]
fn sort_by_type_is_fast() {
    let all = many();
    let t = std::time::Instant::now();
    let mut r = Rows::new(&by_type());
    for chunk in all.chunks(500) {
        r.extend(chunk.to_vec());
    }
    assert!(t.elapsed().as_millis() < 1000, "{:?}", t.elapsed());
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing only means something in release")]
fn width_change_does_not_resort() {
    let mut r = Rows::new(&by_type());
    r.extend(many());
    let t = std::time::Instant::now();
    for w in 0..200 {
        let mut v = by_type();
        v.columns[0].width = 100 + w;
        r.set_view(&v);
    }
    assert!(t.elapsed().as_millis() < 100, "{:?}", t.elapsed());
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing only means something in release")]
fn small_change_is_cheap() {
    let mut r = Rows::new(&by_type());
    r.extend(many());
    let t = std::time::Instant::now();
    for i in 0..100 {
        r.apply(vec![ent(&format!("new {i}.txt"))], &[]);
    }
    assert!(t.elapsed().as_millis() < 200, "{:?}", t.elapsed());
    assert_eq!(r.len(), 100_100);
}

#[test]
fn replace_all() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(vec![ent("a"), ent("b")]);
    r.replace(vec![ent("c")]);
    assert_eq!(names(&r), ["c"]);
}

#[test]
fn apply_updates_in_place() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(vec![ent("a"), ent("b"), ent("c")]);
    let mut b = ent("b");
    b.size = 7;
    r.apply(vec![b], &["/nonexistent-stoa/c".into()]);
    assert_eq!(names(&r), ["a", "b"]);
    assert_eq!(r.entry(1).unwrap().size, 7);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing only means something in release")]
fn switching_sort_to_type_is_fast() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(many());
    let t = std::time::Instant::now();
    r.set_view(&by_type());
    eprintln!("switch to type: {:?}", t.elapsed());
    assert!(t.elapsed().as_millis() < 100, "{:?}", t.elapsed());
}

#[test]
fn type_switch_matches_full_sort() {
    let all: Vec<Entry> = ["b.txt", "a10.pdf", "a2.pdf", "Z.txt", "c.md", "x"]
        .iter()
        .map(|n| ent(n))
        .collect();
    let mut switched = Rows::new(&ViewConfig::default());
    switched.extend(all.clone());
    switched.set_view(&by_type());
    let mut direct = Rows::new(&by_type());
    direct.extend(all);
    assert_eq!(names(&switched), names(&direct));
}

#[test]
fn hiding_dotfiles_again_keeps_the_rest() {
    let mut r = Rows::new(&ViewConfig::default());
    r.extend(vec![ent(".x"), ent("a"), ent("b")]);
    let on = ViewConfig {
        show_hidden: true,
        ..ViewConfig::default()
    };
    r.set_view(&on);
    r.set_view(&ViewConfig::default());
    assert_eq!(names(&r), ["a", "b"]);
}

#[test]
fn a_change_without_counts_keeps_the_known_ones() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("d")).unwrap();
    let mut e = files_core::entry::Entry::from_path(&t.path().join("d"));
    let mut rows = files_app::rows::Rows::new(&files_core::view::ViewConfig::default());
    e.items = Some(4);
    e.deep = Some(900);
    rows.apply(vec![e.clone()], &[]);
    e.items = None;
    e.deep = None;
    rows.apply(vec![e], &[]);
    let got = rows.entry(0).unwrap();
    assert_eq!((got.items, got.deep), (Some(4), Some(900)));
}
