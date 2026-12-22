use files_core::sizes::{SizeCache, measure};

#[test]
fn a_known_folder_is_not_measured_again_until_something_inside_changes() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("d");
    std::fs::create_dir_all(d.join("x/y")).unwrap();
    std::fs::write(d.join("x/y/f"), vec![0u8; 4000]).unwrap();
    let cache = SizeCache::open(&t.path().join("views.db")).unwrap();
    let first = measure(&d, &cache, &|| false).unwrap();
    assert!(first >= 4000);
    // Same tree: the cached number comes back, proven by planting a fake one.
    let (_, stamp) = cache.get(&d).unwrap();
    cache.put(&d, 1, stamp);
    assert_eq!(measure(&d, &cache, &|| false).unwrap(), 1);
    // A new file deep inside changes that folder's mtime: measured again.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(d.join("x/y/g"), vec![0u8; 6000]).unwrap();
    assert!(measure(&d, &cache, &|| false).unwrap() >= 10_000);
}
