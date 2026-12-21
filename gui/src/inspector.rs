//! The right-hand panel's arithmetic: no UI and no threads here.
use files_core::footprint::{Node, kind, squarify};

/// "drwxr-x--- 750", as `ls -l` and `stat` show it.
pub fn mode_string(mode: u32) -> String {
    let t = match mode & 0o170000 {
        0o040000 => 'd',
        0o120000 => 'l',
        0o020000 => 'c',
        0o060000 => 'b',
        0o010000 => 'p',
        0o140000 => 's',
        _ => '-',
    };
    let rwx: String = (0..9)
        .map(|i| {
            let bit = 1 << (8 - i);
            if mode & bit == 0 {
                '-'
            } else {
                ['r', 'w', 'x'][i % 3]
            }
        })
        .collect();
    format!("{t}{rwx} {:o}", mode & 0o777)
}

/// The byte histogram in 64 bars, the tallest at 1.0.
pub fn hist64(counts: &[u64; 256]) -> Vec<f32> {
    let cells: Vec<u64> = counts.chunks(4).map(|c| c.iter().sum()).collect();
    let top = *cells.iter().max().unwrap_or(&0);
    cells
        .iter()
        .map(|&c| if top == 0 { 0.0 } else { c as f32 / top as f32 })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub name: String,
    pub size: u64,
    pub kind: &'static str,
    /// Index in `root.children`, or None for the small files.
    pub child: Option<usize>,
}

/// The space map: the biggest `max` children and the small files, squarified.
pub fn tiles(root: &Node, w: f32, h: f32, max: usize) -> Vec<Tile> {
    let mut items: Vec<(String, u64, &'static str, Option<usize>)> = root
        .children
        .iter()
        .enumerate()
        .take(max)
        .map(|(i, c)| {
            (
                if c.is_dir {
                    format!("{}/", c.name())
                } else {
                    c.name()
                },
                c.size,
                kind(c, "other"),
                Some(i),
            )
        })
        .collect();
    let rest: u64 = root.children.iter().skip(max).map(|c| c.size).sum::<u64>() + root.small;
    if rest > 0 {
        let name = if root.children.len() > max {
            "the rest".to_string()
        } else {
            "files under 1 MiB".to_string()
        };
        items.push((name, rest, "other", None));
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.1));
    let sizes: Vec<f64> = items.iter().map(|i| i.1 as f64).collect();
    squarify(&sizes, 0.0, 0.0, w as f64, h as f64)
        .into_iter()
        .zip(items)
        .map(|((x, y, tw, th), (name, size, kind, child))| Tile {
            x: x as f32,
            y: y as f32,
            w: tw as f32,
            h: th as f32,
            name,
            size,
            kind,
            child,
        })
        .collect()
}

/// Where the space goes, by Footprint's kinds, biggest first.
pub fn by_kind(root: &Node) -> Vec<(&'static str, u64)> {
    let mut sums: Vec<(&'static str, u64)> = vec![];
    let mut add = |k: &'static str, s: u64| match sums.iter_mut().find(|x| x.0 == k) {
        Some(x) => x.1 += s,
        None => sums.push((k, s)),
    };
    for c in &root.children {
        add(kind(c, "other"), c.size);
    }
    if root.small > 0 {
        add("other", root.small);
    }
    sums.sort_by_key(|x| std::cmp::Reverse(x.1));
    sums
}
