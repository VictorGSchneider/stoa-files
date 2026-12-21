use files_core::inspect::*;

#[test]
fn signatures() {
    assert_eq!(signature(b"\x89PNG\r\n\x1a\n...."), "PNG image");
    assert_eq!(signature(b"\x7fELF\x02\x01"), "ELF program or library");
    assert_eq!(
        signature(b"#!/usr/bin/env python3\nprint()"),
        "script for python3"
    );
    assert_eq!(signature(b"RIFF\0\0\0\0WEBPVP8 "), "WebP image");
    assert_eq!(signature(b"\0\0\0\x18ftypisom\0\0"), "ISO media (isom)");
    let mut docx = b"PK\x03\x04".to_vec();
    docx.extend(vec![0u8; 40]);
    docx.extend(b"word/document.xml");
    assert_eq!(signature(&docx), "ZIP container (Word document)");
    let mut tar = vec![0u8; 300];
    tar[257..262].copy_from_slice(b"ustar");
    assert_eq!(signature(&tar), "tar archive");
    let mut odt = b"PK\x03\x04".to_vec();
    odt.extend(vec![0u8; 26]);
    odt.extend(b"mimetypeapplication/vnd.oasis.opendocument.textPK\x03\x04");
    assert_eq!(
        signature(&odt),
        "ZIP container (application/vnd.oasis.opendocument.text)"
    );
    assert_eq!(signature(b"hello"), "");
}

#[test]
fn text_or_binary() {
    assert!(is_text("olá, mundo\n".as_bytes()));
    assert!(!is_text(b"ab\0cd"));
    assert!(
        is_text(&"é".as_bytes()[..1]),
        "a cut at the end of the sample is fine"
    );
}

#[test]
fn entropy_and_verdict() {
    let mut zeros = [0u64; 256];
    zeros[0] = 4096;
    assert_eq!(entropy(&zeros), 0.0);
    let flat = [16u64; 256];
    assert!((entropy(&flat) - 8.0).abs() < 1e-9);
    assert_eq!(verdict(&[], 0.0, false), "The file is empty");
    assert_eq!(
        verdict(&[0; 10], 0.0, false),
        "Only zeros so far: a blank image or an unfinished download"
    );
    assert_eq!(
        verdict(&[1; 5000], 7.95, false),
        "Near-random bytes: compressed or encrypted"
    );
}

#[test]
fn first_look() {
    let l = look(b"a\tb\nsecond\n", true);
    assert_eq!(l, vec!["a   b".to_string(), "second".to_string()]);
    let h = look(&[0x41; 20], false);
    assert_eq!(h.len(), 2);
    assert!(h[0].starts_with("0000  41 41"), "{}", h[0]);
    assert!(h[0].ends_with("AAAAAAAAAAAAAAAA"));
}

#[test]
fn report_and_sums() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("abc");
    std::fs::write(&f, b"abc").unwrap();
    let r = inspect_file(&f).unwrap();
    assert_eq!(r.signature, "none — text");
    assert_eq!(r.counts[b'a' as usize], 1);
    let s = sums(&f, &|| false).unwrap();
    let get = |n: &str| s.iter().find(|x| x.0 == n).unwrap().1.clone();
    assert_eq!(get("MD5"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(get("SHA-1"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(
        get("SHA-256"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(get("BLAKE2b").starts_with("ba80a53f981c4d0d"));
    assert!(sums(&f, &|| true).is_err(), "cancelled");
}
