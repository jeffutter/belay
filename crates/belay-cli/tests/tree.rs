//! `write_tree`: what it writes, and what it refuses before it writes anything.

use std::os::unix::fs::symlink;
use std::path::Path;

use belay_cli::{TreeError, TreeFile, write_tree};
use belay_core::{Categorize, Category};

fn files<'a>(list: &'a [(&'a str, &'a str)]) -> Vec<TreeFile<'a>> {
    list.iter()
        .map(|(path, text)| TreeFile {
            path,
            bytes: text.as_bytes(),
        })
        .collect()
}

fn write(dir: &Path, list: &[(&str, &str)]) -> Result<(), TreeError> {
    write_tree(dir, files(list))
}

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).unwrap()
}

/// Every name below `dir`, so a test sees stray temporary files.
fn names(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() && !p.is_symlink() {
                stack.push(p.clone());
            }
            out.push(p.strip_prefix(dir).unwrap().to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

#[test]
fn nested_files_are_written_into_new_directories() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out");
    write(&out, &[("index.html", "<h1>"), ("css/a/b.css", "p{}")]).unwrap();
    assert_eq!(read(out.join("index.html")), "<h1>");
    assert_eq!(read(out.join("css/a/b.css")), "p{}");
    assert_eq!(names(&out), ["css", "css/a", "css/a/b.css", "index.html"]);
}

#[test]
fn an_empty_file_is_written() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), &[("e", "")]).unwrap();
    assert_eq!(read(d.path().join("e")), "");
}

#[test]
fn writing_again_replaces_the_files_and_leaves_no_temporary_file() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), &[("a/x", "one")]).unwrap();
    write(d.path(), &[("a/x", "two")]).unwrap();
    assert_eq!(read(d.path().join("a/x")), "two");
    assert_eq!(names(d.path()), ["a", "a/x"]);
}

#[test]
fn the_directory_may_be_a_symlink() {
    let d = tempfile::tempdir().unwrap();
    let real = d.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = d.path().join("link");
    symlink(&real, &link).unwrap();
    write(&link, &[("f", "x")]).unwrap();
    assert_eq!(read(real.join("f")), "x");
}

#[test]
fn unsafe_paths_are_refused_and_nothing_is_written() {
    for bad in [
        "", "/a", "a//b", "../a", "a/..", "./a", "a\\b", "a/", "a\0b",
    ] {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("out");
        let err = write(&out, &[("ok", "x"), (bad, "y")]).unwrap_err();
        assert!(matches!(err, TreeError::UnsafePath(_)), "{bad:?}: {err}");
        assert_eq!(err.category(), Category::Refused);
        assert!(!out.exists(), "{bad:?} created the directory");
    }
}

#[test]
fn a_path_that_is_a_file_and_a_directory_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out");
    let err = write(&out, &[("a.js", "x"), ("a.js/b.css", "y")]).unwrap_err();
    assert!(
        matches!(err, TreeError::Clash(ref p) if p == "a.js"),
        "{err}"
    );
    assert!(!out.exists());
}

#[test]
fn a_symlinked_file_is_refused_and_its_target_left_alone() {
    let d = tempfile::tempdir().unwrap();
    let target = d.path().join("target");
    std::fs::write(&target, "keep").unwrap();
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    symlink(&target, out.join("f")).unwrap();
    let err = write(&out, &[("g", "new"), ("f", "x")]).unwrap_err();
    assert!(matches!(err, TreeError::Symlink(_)), "{err}");
    assert_eq!(read(&target), "keep");
    assert!(
        !out.join("g").exists(),
        "nothing is written after a refusal"
    );
}

#[test]
fn a_symlinked_directory_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let elsewhere = d.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    symlink(&elsewhere, out.join("sub")).unwrap();
    let err = write(&out, &[("sub/f", "x")]).unwrap_err();
    assert!(matches!(err, TreeError::Symlink(_)), "{err}");
    assert!(names(&elsewhere).is_empty());
}

#[test]
fn a_directory_where_a_file_goes_is_refused() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("f")).unwrap();
    let err = write(d.path(), &[("f", "x")]).unwrap_err();
    assert!(matches!(err, TreeError::ExistingDirectory(_)), "{err}");
}

#[test]
fn a_file_where_a_directory_goes_is_refused() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("f"), "x").unwrap();
    let err = write(d.path(), &[("f/g", "y")]).unwrap_err();
    assert!(matches!(err, TreeError::NotDirectory(_)), "{err}");
    assert_eq!(read(d.path().join("f")), "x");
}

#[test]
fn a_failed_write_is_storage_and_keeps_the_old_file() {
    let d = tempfile::tempdir().unwrap();
    // A read-only directory: the temporary file cannot be created in it.
    use std::os::unix::fs::PermissionsExt;
    let out = d.path().join("out");
    write(&out, &[("f", "old")]).unwrap();
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = write(&out, &[("f", "new")]);
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755)).unwrap();
    if let Err(err) = result {
        assert!(matches!(err, TreeError::Io { .. }), "{err}");
        assert_eq!(err.category(), Category::Storage);
        assert_eq!(read(out.join("f")), "old");
        assert_eq!(names(&out), ["f"]);
    }
    // As root the directory mode does not stop the write; nothing to assert.
}
