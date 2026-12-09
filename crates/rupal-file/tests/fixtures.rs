//! Golden fixtures from PHP Drupal 12.0.0-rc1 (`tests/fixtures/file.json`,
//! made by `tests/fixtures/generate.sh` on the DDEV reference site).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use base64::Engine;
use rupal_file::file_system::check_filename_bytes;
use rupal_file::stream_wrapper::external_url_for;
use rupal_file::upload::{
    FileCandidate, FileConstraint, FilenameSanitization, SanitizeConfig, format_size,
    sanitize_filename, validate,
};
use rupal_file::{
    FileExists, FileSystem, FileUrlGenerator, StreamWrapperKind, StreamWrapperManager, UrlContext,
};
use rupal_kernel::Settings;
use serde_json::Value as Json;
use std::path::PathBuf;
use std::sync::Arc;

fn fixture() -> Json {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/file.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A string, or the bytes of `{"base64": ...}`.
fn bytes(v: &Json) -> Vec<u8> {
    match v {
        Json::String(s) => s.as_bytes().to_vec(),
        Json::Object(o) => base64::engine::general_purpose::STANDARD
            .decode(o["base64"].as_str().unwrap())
            .unwrap(),
        other => panic!("not a string: {other}"),
    }
}

fn opt_str(v: &Json) -> Option<&str> {
    match v {
        Json::Bool(false) => None,
        Json::String(s) => Some(s),
        other => panic!("not a string or false: {other}"),
    }
}

struct Site {
    root: PathBuf,
    fs: FileSystem,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn site(name: &str, data: &Json) -> Site {
    let root = std::env::temp_dir().join(format!("rupal-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let public = root.join(data["public_path"].as_str().unwrap());
    std::fs::create_dir_all(&public).unwrap();
    std::fs::create_dir_all(root.join("tmp")).unwrap();
    let settings = Settings {
        file_temp_path: Some(root.join("tmp")),
        ..Settings::default()
    };
    let wrappers = Arc::new(StreamWrapperManager::from_settings(&settings, &root));
    let fs = FileSystem::new(wrappers, &settings);
    Site { root, fs }
}

#[test]
fn uri_scheme_target_and_validity() {
    let data = fixture();
    let s = site("uri", &data);
    let w = s.fs.stream_wrappers();
    let mut n = 0;
    for row in data["uri"].as_array().unwrap() {
        let uri = row["uri"].as_str().unwrap();
        assert_eq!(
            StreamWrapperManager::get_scheme(uri),
            opt_str(&row["scheme"]),
            "scheme {uri}"
        );
        assert_eq!(
            StreamWrapperManager::get_target(uri).as_deref(),
            opt_str(&row["target"]),
            "target {uri}"
        );
        assert_eq!(
            w.is_valid_uri(uri),
            row["valid"].as_bool().unwrap(),
            "valid {uri}"
        );
        n += 1;
    }
    for row in data["normalize"].as_array().unwrap() {
        let uri = row["uri"].as_str().unwrap();
        assert_eq!(
            w.normalize_uri(uri),
            row["normalized"].as_str().unwrap(),
            "{uri}"
        );
        n += 1;
    }
    for row in data["dirname"].as_array().unwrap() {
        let uri = row["uri"].as_str().unwrap();
        assert_eq!(s.fs.dirname(uri), row["dirname"].as_str().unwrap(), "{uri}");
        n += 1;
    }
    for row in data["basename"].as_array().unwrap() {
        let uri = row["uri"].as_str().unwrap();
        let suffix = row["suffix"].as_str();
        assert_eq!(
            FileSystem::basename(uri, suffix),
            row["basename"].as_str().unwrap(),
            "{uri} {suffix:?}"
        );
        n += 1;
    }
    assert_eq!(n, 78);
}

/// PHP result: a string, `false`, or `{"exception", "message"}`.
fn compare_result(got: Result<Option<String>, rupal_file::FileError>, expected: &Json, what: &str) {
    match (got, expected) {
        (Ok(Some(s)), e) if !e.is_object() && e != &Json::Bool(false) => {
            assert_eq!(s.as_bytes(), bytes(e).as_slice(), "{what}");
        }
        (Ok(None), Json::Bool(false)) => {}
        (Err(err), Json::Object(o)) if o.contains_key("exception") => {
            assert_eq!(err.php_class(), o["exception"].as_str().unwrap(), "{what}");
            assert_eq!(
                err.to_string(),
                String::from_utf8_lossy(&bytes(&o["message"])),
                "{what}"
            );
        }
        (got, e) => panic!("{what}: got {got:?}, PHP {e}"),
    }
}

#[test]
fn destination_and_create_filename_with_existing_files() {
    let data = fixture();
    let s = site("dest", &data);
    let dir = data["fixture_dir"].as_str().unwrap();
    let local = s
        .root
        .join(data["public_path"].as_str().unwrap())
        .join(dir.strip_prefix("public://").unwrap());
    std::fs::create_dir_all(&local).unwrap();
    for name in data["existing"].as_array().unwrap() {
        std::fs::write(local.join(name.as_str().unwrap()), "x").unwrap();
    }
    for name in data["existing_dirs"].as_array().unwrap() {
        std::fs::create_dir(local.join(name.as_str().unwrap())).unwrap();
    }
    // The PHP results come from a case-sensitive file system (Linux). On a
    // case-insensitive one (the default of macOS and Windows) a name that
    // differs from an existing file only by case is taken, so those rows have
    // another, equally correct result: they are not compared there.
    let existing: Vec<String> = data["existing"]
        .as_array()
        .unwrap()
        .iter()
        .chain(data["existing_dirs"].as_array().unwrap())
        .map(|name| name.as_str().unwrap().to_owned())
        .collect();
    std::fs::write(local.join("rupal-case-probe"), "x").unwrap();
    let case_insensitive = local.join("RUPAL-CASE-PROBE").exists();
    std::fs::remove_file(local.join("rupal-case-probe")).unwrap();
    let case_only_collision = |name: &[u8]| {
        let name = String::from_utf8_lossy(name);
        let name = name.rsplit('/').next().unwrap_or_default();
        case_insensitive
            && !existing.iter().any(|e| e == name)
            && existing
                .iter()
                .any(|e| e.to_lowercase() == name.to_lowercase())
    };
    let mut n = 0;
    for row in data["create_filename"].as_array().unwrap() {
        let directory = row["directory"].as_str().unwrap();
        let basename = bytes(&row["basename"]);
        n += 1;
        if case_only_collision(&basename) {
            continue;
        }
        let got = check_filename_bytes(&basename)
            .and_then(|b| s.fs.create_filename(b, directory))
            .map(Some);
        compare_result(
            got,
            &row["result"],
            &format!("create {basename:?} in {directory}"),
        );
    }
    for row in data["destination"].as_array().unwrap() {
        let destination = bytes(&row["destination"]);
        n += 1;
        if case_only_collision(&destination) {
            continue;
        }
        let mode = match row["mode"].as_str().unwrap() {
            "Rename" => FileExists::Rename,
            "Replace" => FileExists::Replace,
            _ => FileExists::Error,
        };
        let got =
            check_filename_bytes(&destination).and_then(|d| s.fs.get_destination_filename(d, mode));
        compare_result(got, &row["result"], &format!("{destination:?} {mode:?}"));
    }
    assert_eq!(n, 85);
}

#[test]
fn external_and_generated_urls() {
    let data = fixture();
    let s = site("url", &data);
    let ctx = UrlContext::new(data["base_url"].as_str().unwrap());
    assert_eq!(ctx.base_path, data["base_path"].as_str().unwrap());
    let w = s.fs.stream_wrappers();
    let generator = FileUrlGenerator::new(w, &ctx);
    let mut n = 0;
    for row in data["url"].as_array().unwrap() {
        let uri = row["uri"].as_str().unwrap();
        if let Some(external) = row.get("external") {
            let got = match StreamWrapperManager::get_scheme(uri) {
                Some("private") => external_url_for(w, StreamWrapperKind::Private, uri, &ctx),
                _ => w.external_url(uri, &ctx).unwrap(),
            };
            assert_eq!(got, external.as_str().unwrap(), "external {uri}");
            n += 1;
        }
        if let Some(relative) = row.get("relative") {
            assert_eq!(
                generator.generate_string(uri).unwrap(),
                relative.as_str().unwrap(),
                "relative {uri}"
            );
            assert_eq!(
                generator.generate_absolute_string(uri).unwrap(),
                row["absolute"].as_str().unwrap(),
                "absolute {uri}"
            );
            n += 2;
        }
    }
    assert_eq!(n, 45);
}

fn sanitize_config(v: &Json) -> SanitizeConfig {
    let f = &v["filename_sanitization"];
    SanitizeConfig {
        filename_sanitization: FilenameSanitization {
            transliterate: f["transliterate"].as_bool().unwrap(),
            replace_whitespace: f["replace_whitespace"].as_bool().unwrap(),
            replace_non_alphanumeric: f["replace_non_alphanumeric"].as_bool().unwrap(),
            deduplicate_separators: f["deduplicate_separators"].as_bool().unwrap(),
            lowercase: f["lowercase"].as_bool().unwrap(),
            replacement_character: f["replacement_character"].as_str().unwrap().to_owned(),
        },
        allow_insecure_uploads: v["allow_insecure_uploads"].as_bool().unwrap(),
    }
}

#[test]
fn upload_filename_sanitization() {
    let data = fixture();
    let settings = data["sanitize_settings"].as_object().unwrap();
    let (mut pass, mut failures) = (0, Vec::new());
    for row in data["sanitize"].as_array().unwrap() {
        let variant = row["variant"].as_str().unwrap();
        let config = sanitize_config(&settings[variant]);
        let input = row["input"].as_str().unwrap();
        let extensions = row["extensions"].as_str().unwrap();
        // PHP uses the TYPE_CONTENT language: `en` on the reference site.
        let translit = |text: &str, unknown: &str| {
            rupal_component::transliteration::transliterate(text, "en", unknown, None)
        };
        let got = sanitize_filename(input, extensions, &config, Some(&translit));
        let ok = match (&got, row.get("error")) {
            (Err(_), Some(_)) => true,
            (Ok(r), None) => {
                r.filename == row["filename"].as_str().unwrap()
                    && r.security_rename == row["security_rename"].as_bool().unwrap()
            }
            _ => false,
        };
        if ok {
            pass += 1;
        } else {
            failures.push(format!(
                "{variant} {input:?} [{extensions}]: got {got:?}, PHP {row}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(pass, 1600);
}

#[test]
fn upload_names_that_are_not_utf8() {
    let data = fixture();
    let config = sanitize_config(&data["sanitize_settings"]["default"]);
    let mut n = 0;
    for row in data["sanitize_bytes"].as_array().unwrap() {
        let input = base64::engine::general_purpose::STANDARD
            .decode(row["input"].as_str().unwrap())
            .unwrap();
        let got = rupal_file::upload::sanitize_filename_bytes(&input, "", &config, None).unwrap();
        assert_eq!(got.filename, row["filename"].as_str().unwrap(), "{input:?}");
        assert_eq!(
            got.security_rename,
            row["security_rename"].as_bool().unwrap(),
            "{input:?}"
        );
        n += 1;
    }
    assert_eq!(n, 10);
}

#[test]
fn validation_constraints_and_byte_sizes() {
    let data = fixture();
    let mut n = 0;
    for row in data["validate"].as_array().unwrap() {
        let name = row["filename"].as_str().unwrap();
        let mut constraints = Vec::new();
        for (id, options) in row["validators"].as_object().unwrap() {
            constraints.push(match id.as_str() {
                "FileExtension" => {
                    FileConstraint::Extension(options["extensions"].as_str().unwrap().to_owned())
                }
                "FileSizeLimit" => FileConstraint::SizeLimit {
                    file_limit: options["fileLimit"].as_u64().unwrap_or(0),
                    user_limit: options.get("userLimit").and_then(Json::as_u64).unwrap_or(0),
                },
                "FileNameLength" => FileConstraint::NameLength(
                    options
                        .get("maxLength")
                        .and_then(Json::as_u64)
                        .map_or(240, |m| m as usize),
                ),
                other => panic!("{other}"),
            });
        }
        let file = FileCandidate {
            filename: name.to_owned(),
            uri: format!("temporary://{name}"),
            size: row["size"].as_u64().unwrap(),
            temporary: true,
            new: true,
            space_used: 0,
        };
        let expected: Vec<String> = row["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(validate(&file, &constraints), expected, "{name}");
        n += 1;
    }
    for row in data["format_size"].as_array().unwrap() {
        let size = row["size"].as_f64().unwrap();
        assert_eq!(format_size(size), row["text"].as_str().unwrap(), "{size}");
        n += 1;
    }
    assert_eq!(n, 46);
}

/// The `ops` sequence of `generate.php`: prepareDirectory, saveData, copy,
/// move, delete, deleteRecursive with their results and exceptions.
#[test]
fn file_operations_sequence() {
    use rupal_file::FileError;
    use rupal_file::PrepareDirectory as P;
    type R = Result<Json, FileError>;
    let data = fixture();
    let s = site("ops", &data);
    let fs = &s.fs;
    let o = data["ops_dir"].as_str().unwrap().to_owned();
    let tmp = data["ops_tmp_dir"].as_str().unwrap().to_owned();
    let public_real = fs
        .realpath("public://")
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let random = regex::Regex::new(r"(temporary://|/)file[A-Za-z0-9]{19}\b").unwrap();
    let clean = |v: String| {
        random
            .replace_all(&v.replace(&public_real, "{public}"), "${1}fileXXXXXX")
            .into_owned()
    };
    let to_json = |r: R| match r {
        Ok(Json::String(v)) => Json::String(clean(v)),
        Ok(v) => v,
        Err(e) => {
            serde_json::json!({"exception": e.php_class(), "message": clean(e.to_string())})
        }
    };
    let listing = || -> R {
        let Some(base) = fs.realpath(&o).filter(|p| p.is_dir()) else {
            return Ok(serde_json::json!([]));
        };
        let mut out = Vec::new();
        let mut stack = vec![base.clone()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                let rel = p
                    .strip_prefix(&base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if p.is_dir() {
                    out.push(format!("{rel}/"));
                    stack.push(p);
                } else {
                    let body = std::fs::read_to_string(&p).unwrap();
                    out.push(clean(format!("/{rel}={body}"))[1..].to_owned());
                }
            }
        }
        out.sort();
        Ok(serde_json::json!(out))
    };
    let uri = |r: Result<String, FileError>| -> R { r.map(Json::String) };
    let unit = |r: Result<(), FileError>| -> R { r.map(|()| Json::Bool(true)) };
    let prep =
        |d: &str, opt: P| -> R { Ok(Json::Bool(fs.prepare_directory(&mut d.to_owned(), opt))) };
    let f = format!("{o}/f.txt");
    let (rename, replace, error) = (FileExists::Rename, FileExists::Replace, FileExists::Error);
    let mut results: Vec<(&str, R)> = Vec::new();
    results.push(("prepareDirectory(ops, 0)", prep(&o, P::NONE)));
    results.push((
        "prepareDirectory(ops, CREATE)",
        prep(&o, P::CREATE_DIRECTORY),
    ));
    results.push((
        "prepareDirectory(ops/a/b, CREATE|MODIFY)",
        prep(
            &format!("{o}/a/b"),
            P::CREATE_DIRECTORY | P::MODIFY_PERMISSIONS,
        ),
    ));
    results.push((
        "prepareDirectory(tmp, CREATE)",
        prep(&tmp, P::CREATE_DIRECTORY),
    ));
    results.push((
        "saveData(f.txt, Rename)",
        uri(fs.save_data(b"one", &f, rename)),
    ));
    results.push((
        "saveData(f.txt, Rename) again",
        uri(fs.save_data(b"two", &f, rename)),
    ));
    results.push(("saveData(f.txt, Error)", uri(fs.save_data(b"x", &f, error))));
    results.push((
        "saveData(f.txt, Replace)",
        uri(fs.save_data(b"three", &f, replace)),
    ));
    results.push((
        "saveData(dir a)",
        uri(fs.save_data(b"four", &format!("{o}/a"), rename)),
    ));
    results.push((
        "copy(f.txt, a)",
        uri(fs.copy(&f, &format!("{o}/a"), rename)),
    ));
    results.push((
        "copy(f.txt, a/)",
        uri(fs.copy(&f, &format!("{o}/a/"), rename)),
    ));
    let g = format!("{o}/a/g.txt");
    results.push(("copy(f.txt, a/g.txt, Error)", uri(fs.copy(&f, &g, error))));
    results.push((
        "copy(f.txt, a/g.txt, Error) again",
        uri(fs.copy(&f, &g, error)),
    ));
    results.push((
        "copy(f.txt, itself, Replace)",
        uri(fs.copy(&f, &f, replace)),
    ));
    results.push(("copy(f.txt, itself, Rename)", uri(fs.copy(&f, &f, rename))));
    results.push((
        "copy(missing)",
        uri(fs.copy(&format!("{o}/missing.txt"), &format!("{o}/x.txt"), rename)),
    ));
    results.push((
        "copy(no dir)",
        uri(fs.copy(&f, &format!("{o}/nodir/x.txt"), rename)),
    ));
    results.push((
        "copy(../escape)",
        uri(fs.copy(&f, "public://../escape.txt", rename)),
    ));
    results.push((
        "move(f_0.txt, tmp)",
        uri(fs.move_file(&format!("{o}/f_0.txt"), &tmp, rename)),
    ));
    let af = format!("{o}/a/f.txt");
    results.push((
        "move(a/f.txt, itself, Rename)",
        uri(fs.move_file(&af, &af, rename)),
    ));
    results.push((
        "move(tmp/f_0.txt, ops/a/b/m.txt)",
        uri(fs.move_file(&format!("{tmp}/f_0.txt"), &format!("{o}/a/b/m.txt"), rename)),
    ));
    results.push(("listing", listing()));
    results.push(("delete(a)", unit(fs.delete(&format!("{o}/a")))));
    results.push(("delete(missing)", unit(fs.delete(&format!("{o}/zzz")))));
    results.push(("delete(a/g.txt)", unit(fs.delete(&g))));
    results.push((
        "createFilename(f.txt) after ops",
        uri(fs.create_filename("f.txt", &o)),
    ));
    results.push(("listing after delete", listing()));
    let rec = |p: &str| -> R { fs.delete_recursive(p, &mut |_| {}).map(Json::Bool) };
    results.push(("deleteRecursive(ops)", rec(&o)));
    results.push(("deleteRecursive(tmp)", rec(&tmp)));
    results.push(("deleteRecursive(missing)", rec(&format!("{o}/none"))));
    results.push(("listing after deleteRecursive", listing()));
    let php = data["ops"].as_array().unwrap();
    assert_eq!(results.len(), php.len());
    for ((name, got), row) in results.into_iter().zip(php) {
        assert_eq!(name, row[0].as_str().unwrap());
        assert_eq!(to_json(got), row[1], "{name}");
    }
}
