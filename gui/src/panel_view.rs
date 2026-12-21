//! Turns the panel's state into what the Slint panel shows.
use crate::inspector::{by_kind, hist64, mode_string, tiles};
use crate::panel::Panel;
use crate::{KV, MoveRow, PanelData, PlanRow, Seg, TileV};
use files_core::columns::{ColumnId, cell};
use files_core::entry::Entry;
use files_core::footprint::{self, human};
use slint::{ModelRc, SharedString, VecModel};
use std::path::Path;

/// Width and height of the space map, in logical pixels.
pub const MAP: (f32, f32) = (290.0, 180.0);

fn m<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn kv(k: &str, v: impl Into<SharedString>) -> KV {
    KV {
        k: k.into(),
        v: v.into(),
    }
}

fn kind_index(k: &str) -> i32 {
    ["code", "media", "models", "archives", "cache", "apps"]
        .iter()
        .position(|x| *x == k)
        .map_or(6, |i| i as i32)
}

fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn tilde(p: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| p.strip_prefix(h).ok()) {
        Some(r) if r.as_os_str().is_empty() => "~".into(),
        Some(r) => format!("~/{}", r.display()),
        None => p.display().to_string(),
    }
}

/// `count`: the number of items when the folder is listed on screen.
pub fn data(p: &Panel, e: Option<&Entry>, count: Option<usize>) -> PanelData {
    let mut d = PanelData::default();
    let Some(e) = e else { return d };
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    d.has_target = true;
    d.is_dir = e.is_dir();
    d.title = e.display_name().into();
    let node = p.node_for(&e.path);
    let size = node.map(|n| n.size).unwrap_or(e.size);
    d.sub = if e.is_dir() {
        let mut s = "Folder".to_string();
        if let Some(c) = count {
            s += &format!(" · {c} items");
        }
        if let Some(n) = node {
            s += &format!(" · {}", human(n.size as f64));
        }
        s.into()
    } else {
        format!("{} · {}", cell(ColumnId::Mime, e), human(e.size as f64)).into()
    };
    let mut info = vec![kv(
        "where",
        tilde(e.path.parent().unwrap_or(Path::new("/")), home.as_deref()),
    )];
    if !e.is_dir() || node.is_some() {
        info.push(kv("size", format!("{} bytes", grouped(size))));
    }
    info.push(kv("modified", cell(ColumnId::Modified, e)));
    if e.btime.is_some() {
        info.push(kv("created", cell(ColumnId::Created, e)));
    }
    info.push(kv("mode", mode_string(e.mode)));
    info.push(kv(
        "owner",
        format!("{}:{}", cell(ColumnId::Owner, e), cell(ColumnId::Group, e)),
    ));
    d.info = m(info);
    if let Some(r) = &p.report {
        d.sig = r.signature.clone().into();
        d.verdict = format!(
            "{} ({:.2} bits per byte, first {})",
            r.verdict,
            r.bits,
            human(r.sampled as f64)
        )
        .into();
        d.hist = m(hist64(&r.counts));
        d.look = m(r.look.iter().take(10).map(SharedString::from).collect());
    }
    d.sums = m(p.sums.iter().map(|(k, v)| kv(k, v.as_str())).collect());
    d.sums_busy = p.sums_busy;
    d.measuring = p.measuring;
    if let Some(n) = node.filter(|_| e.is_dir()) {
        d.measured = true;
        d.tiles = m(tiles(n, MAP.0, MAP.1, 14)
            .into_iter()
            .map(|t| TileV {
                x: t.x,
                y: t.y,
                w: t.w,
                h: t.h,
                name: t.name.into(),
                size: human(t.size as f64).into(),
                kind: kind_index(t.kind),
            })
            .collect());
        let total = n.size.max(1) as f32;
        d.kinds = m(by_kind(n)
            .into_iter()
            .map(|(k, s)| Seg {
                label: k.into(),
                size: human(s as f64).into(),
                frac: s as f32 / total,
                kind: kind_index(k),
            })
            .collect());
        let then = footprint::previous(&n.path, files_sift::now() - 1.0);
        if let Some(c) = footprint::change(n, then.as_ref())
            .filter(|c| c.unsigned_abs() >= 10 * footprint::SMALL)
        {
            d.grew = format!("{}{}", if c > 0 { "+" } else { "−" }, human(c as f64)).into();
        }
        d.tips = m(footprint::suggestions(n)
            .iter()
            .map(|t| kv(&human(t.size as f64), t.title))
            .collect());
    }
    let store_home = home.clone().unwrap_or_default();
    d.rules = m(p
        .rules
        .iter()
        .map(|r| {
            SharedString::from(format!(
                "{}{}",
                if r.enabled { "" } else { "(off) " },
                r.sentence(&store_home)
            ))
        })
        .collect());
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    d.plan = m(p
        .plan
        .iter()
        .filter(|s| s.rule.is_some())
        .take(8)
        .map(|s| PlanRow {
            name: name(&s.source).into(),
            to: tilde(&s.target, home.as_deref()).into(),
            ok: true,
        })
        .collect());
    d.can_run = p.plan.iter().any(|s| s.rule.is_some());
    d.moves = m(p
        .moves
        .iter()
        .map(|mv| MoveRow {
            id: mv.id.as_str().into(),
            text: format!("{} → {}", name(&mv.from), tilde(&mv.to, home.as_deref())).into(),
            undone: mv.undone,
        })
        .collect());
    d.note = p.note.as_str().into();
    d
}
