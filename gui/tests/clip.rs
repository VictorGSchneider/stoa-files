use std::path::PathBuf;
use stoa_files::clip::{Clip, from_system, parse_uri_list, uri_list};

#[test]
fn uri_list_round_trips_odd_names() {
    let ps = vec![PathBuf::from("/a b/ç%.txt"), PathBuf::from("/x")];
    let t = uri_list(&ps);
    assert!(t.starts_with("file:///a%20b/"));
    assert_eq!(parse_uri_list(&t), ps);
    assert_eq!(
        parse_uri_list("# c\r\nfile://localhost/y\r\nhttps://e.com/z\r\n"),
        vec![PathBuf::from("/y")]
    );
}

#[test]
fn what_a_paste_takes() {
    let ours = Clip {
        paths: vec!["/a".into()],
        cut: true,
    };
    let gnome =
        |t: &str| (t == "x-special/gnome-copied-files").then(|| "cut\nfile:///g".to_string());
    let c = from_system(&["x-special/gnome-copied-files".into()], gnome, Some(&ours)).unwrap();
    assert_eq!((c.paths, c.cut), (vec![PathBuf::from("/g")], true));
    // Our own list keeps our cut flag; someone else's list is a copy.
    let mine = |_: &str| Some("file:///a\r\n".to_string());
    assert!(
        from_system(&["text/uri-list".into()], mine, Some(&ours))
            .unwrap()
            .cut
    );
    let other = |_: &str| Some("file:///b\r\n".to_string());
    assert!(
        !from_system(&["text/uri-list".into()], other, Some(&ours))
            .unwrap()
            .cut
    );
    assert!(from_system(&["text/plain".into()], other, None).is_none());
}
