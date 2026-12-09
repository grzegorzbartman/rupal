//! Security review 2026-12 follow-up (docs/security/review-2026-12-follow-up.md):
//! the archive upload of `ConfigImportForm` (`extract_yml()`).
//!
//! - S-13: an entry that inflates past [`MAX_EXTRACTED_ENTRY`] is refused and
//!   leaves no file; it is never read into memory whole (a 300 KB upload
//!   inflating to 300 MB raised the server's peak RSS from 99 MB to 1.6 GB).
//! - Path traversal, absolute paths, hidden names, symlinks and hard links
//!   are skipped (checked, no finding).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use flate2::Compression;
use flate2::write::GzEncoder;
use rupal_config::archive::{MAX_EXTRACTED_ENTRY, extract_yml};
use std::io::Read;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("rupal-archive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Zeros, without holding them in memory.
struct Zeros(u64);

impl Read for Zeros {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = usize::try_from(self.0.min(buf.len() as u64)).unwrap();
        buf[..n].fill(0);
        self.0 -= n as u64;
        Ok(n)
    }
}

fn regular(path: &str, size: u64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_path(path).unwrap();
    h.set_size(size);
    h.set_mode(0o600);
    h.set_entry_type(tar::EntryType::Regular);
    h.set_cksum();
    h
}

#[test]
fn an_entry_that_inflates_too_far_is_refused() {
    let size = MAX_EXTRACTED_ENTRY + 1;
    let mut b = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::best()));
    b.append(&regular("system.site.yml", size), Zeros(size))
        .unwrap();
    let gz = b.into_inner().unwrap().finish().unwrap();
    assert!(gz.len() < 64 * 1024, "the bomb is small: {}", gz.len());
    let d = dir("bomb");
    let r = extract_yml(gz.as_slice(), &d);
    let e = r.expect_err("a 16 MiB + 1 entry was extracted");
    assert!(e.to_string().contains("inflates to more than"), "{e}");
    assert!(!d.join("system.site.yml").exists());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn unsafe_entries_are_skipped() {
    let mut b = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    // Names the tar crate's own `set_path()` refuses are written raw.
    for name in [
        "../escape.yml",
        "/abs.yml",
        "a/../../escape2.yml",
        ".hidden.yml",
    ] {
        let mut h = tar::Header::new_gnu();
        let bytes = name.as_bytes();
        h.as_old_mut().name[..bytes.len()].copy_from_slice(bytes);
        h.set_size(2);
        h.set_mode(0o600);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        b.append(&h, &b"x\n"[..]).unwrap();
    }
    let mut link = tar::Header::new_gnu();
    link.set_entry_type(tar::EntryType::Symlink);
    link.set_size(0);
    b.append_link(&mut link, "link.yml", "/etc/passwd").unwrap();
    let mut hard = tar::Header::new_gnu();
    hard.set_entry_type(tar::EntryType::Link);
    hard.set_size(0);
    b.append_link(&mut hard, "hard.yml", "/etc/passwd").unwrap();
    b.append(&regular("ok.yml", 3), &b"a: 1"[..3]).unwrap();
    let gz = b.into_inner().unwrap().finish().unwrap();
    let parent = dir("unsafe");
    let d = parent.join("sync");
    std::fs::create_dir_all(&d).unwrap();
    let got = extract_yml(gz.as_slice(), &d).unwrap();
    assert_eq!(got, ["ok.yml"]);
    assert!(!parent.join("escape.yml").exists());
    assert!(!d.join("link.yml").exists());
    assert!(!d.join("hard.yml").exists());
    std::fs::remove_dir_all(parent).unwrap();
}
