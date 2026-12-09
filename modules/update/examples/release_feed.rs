//! Writes and checks the Rupal release feed entry of a release (`docs/guides/release.md`). Used by `scripts/release.sh` and
//! `.github/workflows/release.yml`.
//!
//! ```text
//! release_feed entry --version 0.1.0 --date <unix> --release-link <url> \
//!     [--type "New features"]... --file <url>=<local path>... \
//!     --link <project url> --out-dir <dir>
//! release_feed check <feed document>
//! ```
//!
//! `entry` writes `<dir>/rupal-release-<version>.xml` (the `<release>`
//! element to add on top of `<releases>` of the published feed) and
//! `<dir>/rupal-current-<version>.xml` (a feed document with this release
//! only), and checks the document like `check`. `check` reads a document
//! the way a Rupal site reads `<feed>/rupal/current` and prints its
//! versions.

use rupal_module_update::feed::{
    FeedFile, FeedRelease, branch_of, feed_document, validate_document,
};
use std::error::Error;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn usage() -> Box<dyn Error> {
    "usage: release_feed entry --version V --date UNIX --release-link URL [--type T]... \
     --file URL=PATH... --link URL --out-dir DIR | release_feed check FILE"
        .into()
}

fn entry(args: &[String]) -> Result<()> {
    let mut version = None;
    let mut date = None;
    let mut release_link = None;
    let mut types = Vec::new();
    let mut files = Vec::new();
    let mut link = None;
    let mut out_dir = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(usage)?.clone();
        match flag.as_str() {
            "--version" => version = Some(value),
            "--date" => date = Some(value.parse::<i64>()?),
            "--release-link" => release_link = Some(value),
            "--type" => types.push(value),
            "--file" => files.push(value),
            "--link" => link = Some(value),
            "--out-dir" => out_dir = Some(PathBuf::from(value)),
            _ => return Err(usage()),
        }
    }
    let (Some(version), Some(date), Some(release_link), Some(link), Some(out_dir)) =
        (version, date, release_link, link, out_dir)
    else {
        return Err(usage());
    };
    if types.is_empty() {
        types.push("New features".to_owned());
    }
    let mut feed_files = Vec::new();
    for f in files {
        let (url, path) = f.split_once('=').ok_or_else(usage)?;
        let size = std::fs::metadata(path)
            .map_err(|e| format!("{path}: {e}"))?
            .len();
        feed_files.push(FeedFile {
            url: url.to_owned(),
            archive_type: if path.ends_with(".tar.gz") {
                "tar.gz".to_owned()
            } else {
                path.rsplit('.').next().unwrap_or_default().to_owned()
            },
            size,
            filedate: date,
        });
    }
    let release = FeedRelease {
        version: version.clone(),
        date,
        release_link,
        files: feed_files,
        release_types: types,
    };
    let element = release.to_xml()?;
    let document = feed_document(
        &link,
        &[branch_of(&version)],
        std::slice::from_ref(&element),
    );
    let versions = validate_document(&document)?;
    std::fs::create_dir_all(&out_dir)?;
    let entry_path = out_dir.join(format!("rupal-release-{version}.xml"));
    let doc_path = out_dir.join(format!("rupal-current-{version}.xml"));
    std::fs::write(&entry_path, format!("{element}\n"))?;
    std::fs::write(&doc_path, document)?;
    println!("feed entry   : {}", entry_path.display());
    println!("feed document: {}", doc_path.display());
    println!(
        "checked      : {} (read back by the update module)",
        versions.join(", ")
    );
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("release_feed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((cmd, rest)) if cmd == "entry" => entry(rest),
        Some((cmd, [file])) if cmd == "check" => {
            let raw = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            let versions = validate_document(&raw)?;
            println!(
                "{file}: valid Rupal feed, releases: {}",
                versions.join(", ")
            );
            Ok(())
        }
        _ => Err(usage()),
    }
}
