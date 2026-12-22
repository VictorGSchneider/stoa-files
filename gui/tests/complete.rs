use stoa_files::state::complete_dirs;

#[test]
fn typing_a_path_offers_the_folders_that_start_with_it() {
    let t = tempfile::tempdir().unwrap();
    for d in ["Docs", "downloads", "Desk", ".dots"] {
        std::fs::create_dir(t.path().join(d)).unwrap();
    }
    std::fs::write(t.path().join("dfile"), b"").unwrap();
    let typed = format!("{}/d", t.path().display());
    let got: Vec<String> = complete_dirs(&typed)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        got,
        ["Desk", "Docs", "downloads"],
        "folders only, case ignored, no dotfiles"
    );
    let dot = format!("{}/.d", t.path().display());
    assert_eq!(complete_dirs(&dot).len(), 1, "a leading dot asks for them");
}
