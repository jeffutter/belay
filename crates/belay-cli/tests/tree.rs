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

#[test]
fn a_target_directory_that_is_a_file_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("file");
    std::fs::write(&file, "keep").unwrap();
    for dir in [file.clone(), file.join("below")] {
        for list in [&[("f", "x")][..], &[]] {
            let err = write(&dir, list).unwrap_err();
            assert!(
                matches!(err, TreeError::NotDirectory(ref p) if *p == file),
                "{err:?}"
            );
            assert_eq!(err.category(), Category::Refused);
        }
    }
    assert_eq!(read(&file), "keep");
}

#[test]
fn a_name_as_long_as_the_file_system_takes_is_written() {
    let d = tempfile::tempdir().unwrap();
    let name = "n".repeat(255);
    write(d.path(), &[(&name, "one")]).unwrap();
    write(d.path(), &[(&name, "two")]).unwrap();
    assert_eq!(read(d.path().join(&name)), "two");
    assert_eq!(names(d.path()), [name]);
}

/// Another process that can write in the directory swaps a subdirectory with a
/// symlink while `write_tree` runs. Each write either lands below the directory
/// or fails; none may follow the link out of it.
#[test]
fn a_symlink_swapped_in_while_writing_is_not_followed() {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use std::sync::atomic::{AtomicBool, Ordering};

    let d = tempfile::tempdir().unwrap();
    let victim = d.path().join("victim");
    std::fs::create_dir(&victim).unwrap();
    let out = d.path().join("out");
    std::fs::create_dir_all(out.join("sub")).unwrap();
    let link = d.path().join("link");
    symlink(&victim, &link).unwrap();

    let list: Vec<String> = (0..16).map(|i| format!("sub/f{i}")).collect();
    let list: Vec<(&str, &str)> = list.iter().map(|p| (p.as_str(), "x")).collect();
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                renameat_with(CWD, out.join("sub"), CWD, &link, RenameFlags::EXCHANGE).unwrap();
            }
        });
        for _ in 0..500 {
            let _ = write(&out, &list);
            if !names(&victim).is_empty() {
                break;
            }
        }
        done.store(true, Ordering::Relaxed);
    });
    assert!(names(&victim).is_empty(), "{:?}", names(&victim));
}

fn mode(p: impl AsRef<Path>) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o7777
}

fn set_mode(p: impl AsRef<Path>, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_replaced_file_keeps_its_permission_bits() {
    let d = tempfile::tempdir().unwrap();
    // Narrower and wider than any usual umask would make a new file.
    for (name, bits) in [
        ("secret", 0o600),
        ("run", 0o755),
        ("shared", 0o666),
        ("ro", 0o400),
    ] {
        write(d.path(), &[(name, "old")]).unwrap();
        set_mode(d.path().join(name), bits);
        write(d.path(), &[(name, "new")]).unwrap();
        assert_eq!(read(d.path().join(name)), "new");
        assert_eq!(mode(d.path().join(name)), bits, "{name}");
    }
}

#[test]
fn a_new_file_gets_the_mode_any_new_file_gets() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("plain"), "x").unwrap();
    write(d.path(), &[("f", "x")]).unwrap();
    assert_eq!(mode(d.path().join("f")), mode(d.path().join("plain")));
}

#[test]
fn a_replaced_file_keeps_its_group() {
    use std::os::unix::fs::{MetadataExt, chown};

    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("f");
    write(d.path(), &[("f", "old")]).unwrap();
    let own = std::fs::metadata(&f).unwrap().gid();
    // Any other group this user belongs to; there may be none.
    let Some(other) = rustix::process::getgroups()
        .unwrap()
        .into_iter()
        .map(|g| g.as_raw())
        .find(|&g| g != own && chown(&f, None, Some(g)).is_ok())
    else {
        return;
    };
    set_mode(&f, 0o640);
    write(d.path(), &[("f", "new")]).unwrap();
    assert_eq!(std::fs::metadata(&f).unwrap().gid(), other);
    assert_eq!(mode(&f), 0o640);
}

#[test]
fn a_path_given_twice_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out");
    let err = write(&out, &[("a/b", "one"), ("c", "x"), ("a/b", "two")]).unwrap_err();
    assert!(err.to_string().contains("\"a/b\""), "{err}");
    assert_eq!(err.category(), Category::Refused);
    assert!(!out.exists());
}

/// Does the file system under `dir` take `a` and `b` for one name?
fn one_name(dir: &Path, a: &str, b: &str) -> bool {
    let probe = tempfile::tempdir_in(dir).unwrap();
    std::fs::write(probe.path().join(a), "").unwrap();
    probe.path().join(b).exists()
}

/// Pairs that case-insensitive or normalizing file systems take for one.
const LOOK_ALIKE: [(&str, &str); 5] = [
    ("A.js", "a.js"),
    ("\u{e9}", "e\u{301}"),
    ("ß", "SS"),
    // Each is one letter outside ASCII and one inside.
    ("\u{17f}", "s"),
    ("\u{212a}", "k"),
];

#[test]
fn names_the_file_system_takes_for_one_are_refused_before_anything_is_written() {
    for (a, b) in LOOK_ALIKE {
        for (first, second) in [
            (a.to_string(), b.to_string()),
            (format!("sub/{a}"), format!("sub/{b}")),
            (format!("{a}/x"), format!("{b}/x")),
            (a.to_string(), format!("{b}/x")),
        ] {
            // Below a directory that is missing, and one that is there.
            for exists in [false, true] {
                let d = tempfile::tempdir().unwrap();
                let out = d.path().join("out");
                if exists {
                    std::fs::create_dir_all(out.join("sub")).unwrap();
                }
                let before = names(d.path());
                let result = write(&out, &[("ok", "0"), (&first, "1"), (&second, "2")]);
                // `a` against `b/x` also clashes where the two are one.
                if one_name(d.path(), a, b) {
                    let err = result.unwrap_err();
                    assert_eq!(err.category(), Category::Refused, "{err:?}");
                    assert_eq!(names(d.path()), before, "{first:?} {second:?}");
                } else {
                    result.unwrap();
                    assert_eq!(read(out.join(&first)), "1");
                    assert_eq!(read(out.join(&second)), "2");
                }
            }
        }
    }
}

/// The names cannot be tried out in a directory that takes no new entry, so
/// the clash shows only while writing. It is still not a success.
#[test]
fn an_alias_that_cannot_be_foreseen_does_not_pass_for_success() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out");
    std::fs::create_dir_all(out.join("sub")).unwrap();
    if !one_name(d.path(), "sub", "SUB") {
        return;
    }
    set_mode(&out, 0o555);
    let result = write(&out, &[("sub/x", "1"), ("SUB/x", "2")]);
    set_mode(&out, 0o755);
    let err = result.unwrap_err();
    assert_eq!(err.category(), Category::Refused, "{err:?}");
    assert_eq!(read(out.join("sub/x")), "1");
}
