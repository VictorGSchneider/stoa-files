use files_core::sizes::{SizeCache, measure};

const NOW: f64 = 1_000_000.0;

#[test]
fn a_known_folder_is_not_measured_again_until_something_inside_changes() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir_all(d.join("x/y")).unwrap();
    std::fs::write(d.join("x/y/f"), vec![0u8; 4000]).unwrap();
    let cache = SizeCache::open(&t.path().join("views.db")).unwrap();
    let first = measure(&d, &cache, &|| false, NOW).unwrap();
    assert!(first >= 4000);
    // Same tree: the cached number comes back, proven by planting a fake one.
    let (_, stamp, _) = cache.get(&d).unwrap();
    cache.put(&d, 1, stamp, NOW);
    assert_eq!(measure(&d, &cache, &|| false, NOW).unwrap(), 1);
    // A new file deep inside changes that folder's mtime: measured again.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(d.join("x/y/g"), vec![0u8; 6000]).unwrap();
    assert!(measure(&d, &cache, &|| false, NOW).unwrap() >= 10_000);
}

#[test]
fn a_day_old_size_is_measured_again() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir(&d).unwrap();
    std::fs::write(d.join("f"), vec![0u8; 2000]).unwrap();
    let cache = SizeCache::open(&t.path().join("views.db")).unwrap();
    measure(&d, &cache, &|| false, NOW).unwrap();
    let (_, stamp, _) = cache.get(&d).unwrap();
    cache.put(&d, 1, stamp, NOW);
    assert_eq!(
        measure(&d, &cache, &|| false, NOW + 3600.0).unwrap(),
        1,
        "an hour later it holds"
    );
    assert!(
        measure(&d, &cache, &|| false, NOW + 2.0 * 86400.0).unwrap() >= 2000,
        "two days later it does not"
    );
}

#[test]
fn forgetting_a_folder_forgets_the_folders_above_it() {
    let t = tempfile::tempdir().unwrap();
    let cache = SizeCache::open(&t.path().join("views.db")).unwrap();
    for p in ["/a", "/a/b", "/a/b/c", "/a/x"] {
        cache.put(std::path::Path::new(p), 5, 0, NOW);
    }
    cache.forget_up(std::path::Path::new("/a/b/c/file"));
    assert!(cache.get(std::path::Path::new("/a")).is_none());
    assert!(cache.get(std::path::Path::new("/a/b/c")).is_none());
    assert!(
        cache.get(std::path::Path::new("/a/x")).is_some(),
        "a sibling keeps its size"
    );
}
