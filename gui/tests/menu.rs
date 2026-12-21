use files_core::columns::ColumnId;
use files_core::view::ViewConfig;
use stoa_files::state::{new_folder_name, sorted_by};

#[test]
fn new_folder_names_never_clash() {
    let t = tempfile::tempdir().unwrap();
    assert_eq!(new_folder_name(t.path()), t.path().join("New folder"));
    std::fs::create_dir(t.path().join("New folder")).unwrap();
    std::fs::write(t.path().join("New folder 2"), b"").unwrap();
    assert_eq!(new_folder_name(t.path()), t.path().join("New folder 3"));
}

#[test]
fn sort_from_the_menu() {
    let v = sorted_by(&ViewConfig::default(), ColumnId::Size);
    assert_eq!(v.sort.col, ColumnId::Size);
    assert!(v.sort.desc, "biggest first, as Phosphor does");
    let n = sorted_by(&v, ColumnId::Name);
    assert_eq!(n.sort.col, ColumnId::Name);
    assert!(!n.sort.desc);
}

#[test]
fn quick_look_lists_a_folder_and_peeks_into_a_file() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("sub")).unwrap();
    std::fs::write(t.path().join("a.txt"), b"hello\nworld\n").unwrap();
    let (sub, lines) = stoa_files::state::quick_look(t.path());
    assert_eq!(sub, "2 items");
    assert!(
        lines[0].starts_with("drwx") && lines[0].ends_with("sub/"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].starts_with("-rw") && lines[1].ends_with("a.txt"),
        "{}",
        lines[1]
    );
    let (sub, lines) = stoa_files::state::quick_look(&t.path().join("a.txt"));
    assert!(sub.contains("text"), "{sub}");
    assert_eq!(lines, vec!["hello", "world"]);
}

#[test]
fn image_preview_fits_the_box_and_keeps_the_shape() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("wide.png");
    image::RgbaImage::from_pixel(400, 100, image::Rgba([196, 154, 92, 255]))
        .save(&p)
        .unwrap();
    let (w, h, px) = stoa_files::state::preview(&p, 200, 200).unwrap();
    assert_eq!((w, h), (200, 50));
    assert_eq!(px.len(), (w * h * 4) as usize);
    assert_eq!(&px[..4], &[196, 154, 92, 255]);
    let small = t.path().join("small.png");
    image::RgbaImage::new(10, 10).save(&small).unwrap();
    assert_eq!(
        stoa_files::state::preview(&small, 200, 200).unwrap().0,
        10,
        "never enlarged"
    );
    std::fs::write(t.path().join("x.png"), b"not a png").unwrap();
    assert!(stoa_files::state::preview(&t.path().join("x.png"), 200, 200).is_none());
}
