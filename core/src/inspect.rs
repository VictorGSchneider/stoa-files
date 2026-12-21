//! What a file really is, down to its bytes: a port of StoaLinux's
//! `stoa-inspect.py`. Reads the first 64 KiB only, except for the checksums.
use std::io::Read;
use std::path::Path;

pub const HEAD: usize = 65536;

const MAGIC: &[(usize, &[u8], &str)] = &[
    (0, b"\x7fELF", "ELF program or library"),
    (0, b"\x89PNG\r\n\x1a\n", "PNG image"),
    (0, b"\xff\xd8\xff", "JPEG image"),
    (0, b"GIF8", "GIF image"),
    (0, b"%PDF-", "PDF document"),
    (257, b"ustar", "tar archive"),
    (0, b"PK\x03\x04", "ZIP container"),
    (0, b"7z\xbc\xaf\x27\x1c", "7-Zip archive"),
    (0, b"Rar!\x1a\x07", "RAR archive"),
    (0, b"\x1f\x8b", "gzip data"),
    (0, b"BZh", "bzip2 data"),
    (0, b"\xfd7zXZ\x00", "XZ data"),
    (0, b"\x28\xb5\x2f\xfd", "Zstandard data"),
    (0, b"SQLite format 3\x00", "SQLite database"),
    (0, b"GGUF", "GGUF model"),
    (0, b"\x1aE\xdf\xa3", "Matroska/WebM video"),
    (0, b"fLaC", "FLAC audio"),
    (0, b"OggS", "Ogg media"),
    (0, b"ID3", "MP3 audio"),
    (0, b"\x00asm", "WebAssembly module"),
    (0, b"MZ", "Windows program (PE/DOS)"),
    (0, b"LUKS\xba\xbe", "LUKS encrypted volume"),
    (0, b"hsqs", "SquashFS image"),
    (0, b"\xca\xfe\xba\xbe", "Java class or Mach-O"),
    (0, b"wOF2", "WOFF2 font"),
    (0, b"OTTO", "OpenType font"),
    (0, b"\x00\x01\x00\x00\x00", "TrueType font"),
    (0, b"-----BEGIN ", "PEM key or certificate"),
    (0, b"#!", "script"),
    (0, b"<?xml", "XML"),
];

fn at(h: &[u8], a: usize, b: usize) -> &[u8] {
    &h[a.min(h.len())..b.min(h.len())]
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

pub fn signature(head: &[u8]) -> String {
    if at(head, 4, 8) == b"ftyp" {
        return format!(
            "ISO media ({})",
            String::from_utf8_lossy(at(head, 8, 12)).trim()
        );
    }
    if at(head, 0, 4) == b"RIFF" {
        return match at(head, 8, 12) {
            b"WEBP" => "WebP image",
            b"WAVE" => "WAV audio",
            b"AVI " => "AVI video",
            _ => "RIFF media",
        }
        .into();
    }
    if at(head, 0, 4) == b"PK\x03\x04" {
        let zone = at(head, 30, 200);
        if let Some(rest) = zone.strip_prefix(b"mimetype") {
            let printable = |s: &[u8]| s.iter().all(|b| (0x20..=0x7e).contains(b));
            if let Some(i) = (5..=80.min(rest.len().saturating_sub(2)))
                .find(|&i| rest[i..].starts_with(b"PK") && printable(&rest[..i]))
            {
                return format!("ZIP container ({})", String::from_utf8_lossy(&rest[..i]));
            }
        }
        for (mark, what) in [
            (&b"word/"[..], "Word document"),
            (b"xl/", "Excel workbook"),
            (b"ppt/", "PowerPoint"),
        ] {
            if find(head, mark) {
                return format!("ZIP container ({what})");
            }
        }
    }
    for &(off, magic, name) in MAGIC {
        if at(head, off, off + magic.len()) == magic {
            if name == "script" {
                let line = head.split(|&b| b == b'\n').next().unwrap_or(&[]);
                let line = String::from_utf8_lossy(&line[2.min(line.len())..]).into_owned();
                let last = line.split_whitespace().last().unwrap_or("?");
                let base = last.rsplit('/').next().unwrap_or(last);
                return format!("script for {base}");
            }
            return name.into();
        }
    }
    String::new()
}

pub fn is_text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    if let Err(e) = std::str::from_utf8(head)
        && e.valid_up_to() + 4 < head.len()
    {
        return false;
    }
    let ctrl = head
        .iter()
        .filter(|&&b| b < 32 && ![9, 10, 12, 13, 27].contains(&b))
        .count();
    ctrl <= head.len() / 100
}

pub fn entropy(counts: &[u64; 256]) -> f64 {
    let n: u64 = counts.iter().sum();
    if n == 0 {
        return 0.0;
    }
    let s: f64 = counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / n as f64;
            p * p.log2()
        })
        .sum();
    if s == 0.0 { 0.0 } else { -s }
}

pub fn verdict(head: &[u8], bits: f64, text: bool) -> &'static str {
    if head.is_empty() {
        "The file is empty"
    } else if head.iter().all(|&b| b == 0) {
        "Only zeros so far: a blank image or an unfinished download"
    } else if text {
        "Plain text"
    } else if head.len() >= 4096 && bits > 7.9 {
        "Near-random bytes: compressed or encrypted"
    } else if bits > 7.0 {
        "Dense binary data, partly compressed"
    } else {
        "Structured binary data"
    }
}

/// A first look: 14 lines of text, or 10 rows of hex dump.
pub fn look(head: &[u8], text: bool) -> Vec<String> {
    if text {
        return String::from_utf8_lossy(head)
            .lines()
            .take(14)
            .map(|l| {
                let l = expand_tabs(l, 4);
                l.chars()
                    .filter(|c| !matches!(*c as u32, 0..=8 | 0x0b..=0x1f | 0x7f..=0x9f))
                    .take(96)
                    .collect()
            })
            .collect();
    }
    head[..head.len().min(160)]
        .chunks(16)
        .enumerate()
        .map(|(i, c)| {
            let hex: Vec<String> = c.iter().map(|b| format!("{b:02x}")).collect();
            let asc: String = c
                .iter()
                .map(|&b| {
                    if (32..127).contains(&b) {
                        b as char
                    } else {
                        '·'
                    }
                })
                .collect();
            format!("{:04x}  {:47}  {asc}", i * 16, hex.join(" "))
        })
        .collect()
}

fn expand_tabs(s: &str, w: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    for c in s.chars() {
        if c == '\t' {
            let n = w - col % w;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col = if c == '\n' { 0 } else { col + 1 };
        }
    }
    out
}

pub struct FileReport {
    pub signature: String,
    pub verdict: &'static str,
    pub bits: f64,
    pub sampled: usize,
    pub counts: [u64; 256],
    pub text: bool,
    pub look: Vec<String>,
}

pub fn inspect_file(path: &Path) -> std::io::Result<FileReport> {
    let mut head = Vec::with_capacity(HEAD);
    std::fs::File::open(path)?
        .take(HEAD as u64)
        .read_to_end(&mut head)?;
    let mut counts = [0u64; 256];
    head.iter().for_each(|&b| counts[b as usize] += 1);
    let (bits, text) = (entropy(&counts), is_text(&head));
    let sig = signature(&head);
    Ok(FileReport {
        signature: if !sig.is_empty() {
            sig
        } else if text {
            "none — text".into()
        } else {
            "not a known one".into()
        },
        verdict: verdict(&head, bits, text),
        bits,
        sampled: head.len(),
        counts,
        text,
        look: look(&head, text),
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// MD5, SHA-1, SHA-256 and BLAKE2b of the whole file. `cancel` is polled per MiB.
pub fn sums(
    path: &Path,
    cancel: &dyn Fn() -> bool,
) -> std::io::Result<Vec<(&'static str, String)>> {
    use sha2::Digest;
    let (mut md5, mut s1, mut s256, mut b2) = (
        md5::Md5::new(),
        sha1::Sha1::new(),
        sha2::Sha256::new(),
        blake2::Blake2b512::new(),
    );
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        md5.update(&buf[..n]);
        s1.update(&buf[..n]);
        s256.update(&buf[..n]);
        b2.update(&buf[..n]);
    }
    Ok(vec![
        ("MD5", hex(&md5.finalize())),
        ("SHA-1", hex(&s1.finalize())),
        ("SHA-256", hex(&s256.finalize())),
        ("BLAKE2b", hex(&b2.finalize())),
    ])
}
