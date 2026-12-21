use files_core::footprint::Node;
use std::path::PathBuf;
use stoa_files::inspector::{by_kind, hist64, mode_string, tiles};

fn node(name: &str, size: u64, dir: bool) -> Node {
    Node {
        path: PathBuf::from("/r").join(name),
        size,
        is_dir: dir,
        ..Default::default()
    }
}

#[test]
fn modes_like_ls() {
    assert_eq!(mode_string(0o100644), "-rw-r--r-- 644");
    assert_eq!(mode_string(0o40750), "drwxr-x--- 750");
    assert_eq!(mode_string(0o120777), "lrwxrwxrwx 777");
}

#[test]
fn histogram_in_64_bars() {
    let mut c = [0u64; 256];
    c[0] = 8;
    c[255] = 2;
    let h = hist64(&c);
    assert_eq!(h.len(), 64);
    assert_eq!(h[0], 1.0);
    assert_eq!(h[63], 0.25);
    assert!(hist64(&[0; 256]).iter().all(|&x| x == 0.0));
}

#[test]
fn tiles_cover_the_box_and_keep_small_files() {
    let mut root = node("", 100, true);
    root.children = vec![node("big", 60, true), node("mid", 30, false)];
    root.small = 10;
    let t = tiles(&root, 300.0, 200.0, 12);
    assert_eq!(t.len(), 3);
    assert_eq!(t[0].name, "big/");
    assert_eq!(t[2].name, "files under 1 MiB");
    let area: f32 = t.iter().map(|x| x.w * x.h).sum();
    assert!((area - 60000.0).abs() < 1.0, "{area}");
}

#[test]
fn space_by_kind() {
    let mut root = node("", 100, true);
    root.children = vec![
        node("node_modules", 50, true),
        node("a.gguf", 30, false),
        node("x", 5, true),
    ];
    root.small = 15;
    let k = by_kind(&root);
    assert_eq!(k[0], ("code", 50));
    assert_eq!(k[1], ("models", 30));
    assert_eq!(k.iter().find(|x| x.0 == "other").unwrap().1, 20);
}
