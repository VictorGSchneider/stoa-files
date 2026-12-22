use files_ops::{Job, Undo};
use std::path::PathBuf;
use stoa_files::state::touched;

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn a_job_touches_its_sources_and_its_destination() {
    let copy = Job::Copy {
        sources: vec![p("/a/f")],
        dest: p("/b"),
    };
    assert_eq!(
        touched(&copy),
        vec![p("/b")],
        "a copy leaves the sources as they were"
    );
    let mv = Job::Move {
        sources: vec![p("/a/f")],
        dest: p("/b"),
    };
    assert_eq!(touched(&mv), vec![p("/a/f"), p("/b")]);
    assert_eq!(touched(&Job::Trash(vec![p("/a/f")])), vec![p("/a/f")]);
    let u = Undo {
        made: vec![p("/b/f")],
        moved: vec![(p("/a/g"), p("/c/g"))],
        trashed: vec![(p("/a/h"), p("/t/h"))],
    };
    assert_eq!(
        touched(&Job::Undo(u)),
        vec![p("/b/f"), p("/a/g"), p("/c/g"), p("/a/h")]
    );
}
