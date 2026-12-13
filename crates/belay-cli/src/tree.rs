//! Writing a set of files below a directory the caller chose, as `get --out`
//! does.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use belay_core::{Categorize, Category};
use thiserror::Error;

/// One file to write: a path relative to the directory, and its bytes.
#[derive(Debug, Clone, Copy)]
pub struct TreeFile<'a> {
    pub path: &'a str,
    pub bytes: &'a [u8],
}

/// Why [`write_tree`] wrote nothing, or stopped.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum TreeError {
    /// A path is empty, absolute, or has an empty, `.` or `..` component, a
    /// backslash or a NUL.
    #[error("refusing to write: path {0:?} is not a safe relative path")]
    UnsafePath(String),
    /// A path is a file in one entry and a directory in another (`a.js` and
    /// `a.js/b.css`).
    #[error("refusing to write: {0:?} is both a file and a directory")]
    Clash(String),
    /// A symbolic link lies on the way to a file, or is the file.
    #[error("refusing to write: {} is a symlink", .0.display())]
    Symlink(PathBuf),
    /// A directory lies where a file goes.
    #[error("refusing to write: {} is an existing directory", .0.display())]
    ExistingDirectory(PathBuf),
    /// A file lies where a directory goes.
    #[error("refusing to write: {} is not a directory", .0.display())]
    NotDirectory(PathBuf),
    /// The disk refused.
    #[error("cannot write {}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl Categorize for TreeError {
    fn category(&self) -> Category {
        match self {
            Self::Io { .. } => Category::Storage,
            _ => Category::Refused,
        }
    }
}

/// Is `p` a relative path that stays below the directory it is joined to?
fn safe(p: &str) -> bool {
    !p.is_empty()
        && !p.contains(['\\', '\0'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// Write `files` below `dir`, creating directories as needed.
///
/// Everything is checked before the first write, so a refusal leaves the disk
/// as it was: the paths must be safe and must not clash, and no symlink, and
/// no directory where a file goes, may lie beneath `dir`. `dir` itself may be
/// a symlink, because the caller chose it.
///
/// An existing regular file is replaced, so writing into the same directory
/// again refreshes it. Each file is written to a new temporary file beside its
/// destination and renamed into place, so a failed write leaves the old file
/// intact and the rename never follows a symlink raced into place after the
/// checks.
///
/// # Errors
///
/// A refusal ([`Category::Refused`]) or [`TreeError::Io`] ([`Category::Storage`]).
pub fn write_tree<'a>(
    dir: &Path,
    files: impl IntoIterator<Item = TreeFile<'a>>,
) -> Result<(), TreeError> {
    let files: Vec<TreeFile> = files.into_iter().collect();
    let io = |p: &Path, e: io::Error| TreeError::Io {
        path: p.to_path_buf(),
        source: e,
    };

    // File-set checks: safe paths, and no path both a file and a directory.
    let mut file_paths = BTreeSet::new();
    let mut dir_paths = BTreeSet::new();
    for f in &files {
        if !safe(f.path) {
            return Err(TreeError::UnsafePath(f.path.to_string()));
        }
        file_paths.insert(f.path);
        let mut end = 0;
        while let Some(i) = f.path[end..].find('/') {
            end += i;
            dir_paths.insert(&f.path[..end]);
            end += 1;
        }
    }
    if let Some(clash) = file_paths.intersection(&dir_paths).next() {
        return Err(TreeError::Clash((*clash).to_string()));
    }

    // Disk checks: walk each destination for symlinks and for what is in the
    // way. A missing component ends the walk, since nothing below it exists.
    for f in &files {
        let mut cur = dir.to_path_buf();
        let n = f.path.split('/').count();
        for (i, comp) in f.path.split('/').enumerate() {
            cur.push(comp);
            let meta = match std::fs::symlink_metadata(&cur) {
                Ok(m) => m,
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                Err(e) => return Err(io(&cur, e)),
            };
            let last = i + 1 == n;
            if meta.file_type().is_symlink() {
                return Err(TreeError::Symlink(cur));
            }
            if last && meta.is_dir() {
                return Err(TreeError::ExistingDirectory(cur));
            }
            if !last && !meta.is_dir() {
                return Err(TreeError::NotDirectory(cur));
            }
        }
    }

    std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    for f in &files {
        let dest = dir.join(f.path);
        let comps: Vec<&str> = f.path.split('/').collect();
        // One component at a time with `create_dir`, not `create_dir_all`, so
        // that a symlink raced in after the checks is refused.
        let mut cur = dir.to_path_buf();
        for comp in &comps[..comps.len() - 1] {
            cur.push(comp);
            match std::fs::create_dir(&cur) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let m = std::fs::symlink_metadata(&cur).map_err(|e| io(&cur, e))?;
                    if m.file_type().is_symlink() || !m.is_dir() {
                        return Err(TreeError::NotDirectory(cur));
                    }
                }
                Err(e) => return Err(io(&cur, e)),
            }
        }
        write_file(&dest, f.bytes).map_err(|e| io(&dest, e))?;
    }
    Ok(())
}

/// Write `bytes` to a new temporary file next to `dest`, then rename it over
/// `dest`. The temporary file is removed when anything fails.
fn write_file(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let base = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (tmp, mut handle) = loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = dest.with_file_name(format!(".{base}.belay-tmp-{}-{n}", std::process::id()));
        // `create_new` never opens an existing file or follows a symlink.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(h) => break (tmp, h),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    };
    let done = handle.write_all(bytes).and_then(|()| {
        drop(handle);
        std::fs::rename(&tmp, dest)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}
