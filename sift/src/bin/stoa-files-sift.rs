//! stoa-files-sift — the stoa-sift commands without the window, same files.
//!
//!     stoa-files-sift list             the rules, in words
//!     stoa-files-sift preview [FOLDER] what the rules that are on would do now
//!     stoa-files-sift run              do it once
//!     stoa-files-sift undo [ID]        put the last moved file back (or that one)
//!     stoa-files-sift watch            keep doing it (for the stoa-sift user service)
//!
//! Never overwrites, never deletes. Rules: ~/.config/stoa/sift.json.
use files_sift::*;
use std::path::PathBuf;

const HELP: &str = "usage: stoa-files-sift list | preview [FOLDER] | run | undo [ID] | watch";

fn main() {
    std::process::exit(cli(std::env::args().skip(1).collect()));
}

fn cli(argv: Vec<String>) -> i32 {
    let store = Store::from_env();
    let home = store.home.clone();
    let t = |p: &std::path::Path| tilde(&p.to_string_lossy(), &home);
    match argv.first().map(String::as_str) {
        Some("list") => {
            for r in store.load() {
                println!(
                    "[{}] {} — {}",
                    if r.enabled { "on " } else { "off" },
                    r.name,
                    r.sentence(&home)
                );
            }
            0
        }
        Some("preview") => {
            let rules: Vec<Rule> = store.load().into_iter().filter(|r| r.enabled).collect();
            let mut folders: Vec<PathBuf> = vec![];
            match argv.get(1) {
                Some(f) => {
                    folders.push(std::path::absolute(expand(f, &home)).unwrap_or_else(|_| f.into()))
                }
                None => {
                    for r in &rules {
                        let f = expand(&r.folder, &home);
                        if !folders.contains(&f) {
                            folders.push(f);
                        }
                    }
                }
            }
            for f in folders {
                for s in plan(&rules, &f, now(), &home) {
                    match s.rule {
                        Some(_) => println!("{}  → {}", t(&s.source), t(&s.target)),
                        None => println!("{}  ·  {}", t(&s.source), s.why_not),
                    }
                }
            }
            0
        }
        Some("run") => {
            let (done, problems) = store.run_enabled(SETTLE);
            for m in &done {
                println!("{} → {}", t(&m.from), t(&m.to));
            }
            for p in &problems {
                eprintln!("{p}");
            }
            i32::from(!problems.is_empty())
        }
        Some("undo") => {
            let id = argv.get(1).cloned().or_else(|| {
                store
                    .history(usize::MAX)
                    .into_iter()
                    .find(|m| !m.undone && m.failed.is_empty())
                    .map(|m| m.id)
            });
            match store.undo(&id.unwrap_or_default()) {
                Ok(p) => {
                    println!("Back at {}", t(&p));
                    0
                }
                Err(e) => {
                    eprintln!("stoa-files-sift: {}", e.0);
                    1
                }
            }
        }
        Some("watch") => watch(&store, std::time::Duration::from_secs(5)),
        Some("-h" | "--help") => {
            println!("{HELP}");
            0
        }
        _ => {
            eprintln!("{HELP}");
            2
        }
    }
}
