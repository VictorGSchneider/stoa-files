use files_core::history::History;

#[test]
fn folders_rank_by_visits_and_recency() {
    let t = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        t.path().join("alpha"),
        t.path().join("beta"),
        t.path().join("alps"),
    );
    for d in [&a, &b, &c] {
        std::fs::create_dir(d).unwrap();
    }
    let h = History::open(&t.path().join("views.db")).unwrap();
    let now = 1_000_000.0;
    for _ in 0..3 {
        h.visit(&a, now - 30.0 * 86400.0); // often, a month ago
    }
    h.visit(&b, now - 60.0); // once, a minute ago
    h.visit(&c, now - 60.0);
    let top = h.top("", 10, now);
    assert_eq!(top.len(), 3);
    assert_eq!(
        top[2], a,
        "three visits a month ago rank under one a minute ago"
    );
    assert_eq!(
        h.top("alp", 10, now),
        vec![c.clone(), a.clone()],
        "matches the name, best first"
    );
    std::fs::remove_dir(&c).unwrap();
    assert_eq!(h.top("alp", 10, now), vec![a], "gone folders drop out");
}
