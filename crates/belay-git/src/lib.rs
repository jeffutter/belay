//! Which repository a directory belongs to: none, a root checkout or a linked
//! worktree. The `git` program does the detection; nothing here parses `.git`.

use std::{
    ffi::OsString,
    fs, io,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
};

use belay_core::{Categorize, Category, ScopeReport};

/// The part of the file system a directory is scoped to. [`detect`] returns
/// canonical paths, which on Unix may be any bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// No root checkout: see [`detect`].
    None,
    /// The root checkout of a repository.
    Checkout { root: PathBuf },
    /// A linked worktree; `root` is the repository's root checkout, or the
    /// parent of a bare repository at `<dir>/.git` (see [`detect`]).
    Worktree { root: PathBuf, worktree: PathBuf },
}

impl Scope {
    /// The scope as diagnostics show it. A byte of a path that is not UTF-8
    /// becomes U+FFFD, so a shown path cannot always be passed back.
    pub fn report(&self) -> ScopeReport {
        let (kind, root, worktree) = match self {
            Self::None => ("none", None, None),
            Self::Checkout { root } => ("checkout", Some(root), None),
            Self::Worktree { root, worktree } => ("worktree", Some(root), Some(worktree)),
        };
        let shown = |path: &PathBuf| path.to_string_lossy().into_owned();
        ScopeReport {
            kind,
            root: root.map(shown),
            worktree: worktree.map(shown),
        }
    }
}

/// Why the scope of a directory could not be decided.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Git could not be started in `dir`.
    #[error("cannot run git in {}", dir.display())]
    Run {
        dir: PathBuf,
        #[source]
        source: io::Error,
    },
    /// A path git reported cannot be made canonical.
    #[error("cannot resolve {}", path.display())]
    Path {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::Run { .. } | Self::Path { .. } => Category::Storage,
        }
    }
}

/// The scope of `dir`. A submodule is its own project.
///
/// `Ok(Scope::None)` means git ran and there is no root checkout to name: git
/// exited non-zero (outside a repository or any other refusal), `dir` is inside
/// a git directory or a bare repository, or `dir` is in a linked worktree whose
/// root checkout git does not record: the shared git directory is not named
/// `.git` and `core.worktree` is not set, as with a separate git directory or a
/// bare repository under another name.
///
/// The exception for bare repositories: a linked worktree of one at
/// `<dir>/.git` is a [`Scope::Worktree`] with root `<dir>`, although nothing is
/// checked out there. `<dir>` itself and the bare directory give
/// [`Scope::None`].
///
/// An error means the answer is unknown: git could not be started (it is not
/// installed, or `dir` is missing), or a path it reported cannot be made
/// canonical, which includes a path that contains a newline.
///
/// Git inherits the environment, so `GIT_DIR` and `GIT_WORK_TREE` apply.
pub fn detect(dir: &Path) -> Result<Scope, Error> {
    let bare = git(dir, &["rev-parse", "--is-bare-repository"])?;
    if bare.as_deref() != Some(b"false") {
        return Ok(Scope::None);
    }
    let Some(paths) = git(
        dir,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ],
    )?
    else {
        return Ok(Scope::None);
    };
    // Git prints one path to a line without quoting, so more than three lines
    // means a path holds a newline and no piece can be trusted.
    let lines: Vec<&[u8]> = paths.split(|&byte| byte == b'\n').collect();
    let &[top, git_dir, common] = lines.as_slice() else {
        return Err(Error::Path {
            path: path_from(paths),
            source: io::Error::new(
                io::ErrorKind::InvalidData,
                "git did not report one path to a line",
            ),
        });
    };
    let top = canonical(path_from(top.to_vec()))?;
    let git_dir = canonical(path_from(git_dir.to_vec()))?;
    let common = canonical(path_from(common.to_vec()))?;

    // The git directory is the common directory only in the root checkout.
    if git_dir == common {
        return Ok(Scope::Checkout { root: top });
    }
    // A submodule or a separate git directory records its root checkout in
    // `core.worktree`, relative to the common directory. Otherwise a common
    // directory named `.git` sits in the root checkout.
    let configured =
        git(&common, &["config", "--get", "core.worktree"])?.filter(|value| !value.is_empty());
    let root = match configured {
        Some(value) => canonical(common.join(path_from(value)))?,
        None => match common.parent() {
            Some(parent) if common.ends_with(".git") => parent.to_path_buf(),
            _ => return Ok(Scope::None),
        },
    };
    Ok(if root == top {
        Scope::Checkout { root }
    } else {
        Scope::Worktree {
            root,
            worktree: top,
        }
    })
}

/// Runs git in `dir` and returns its standard output without the final
/// newline, or `None` when it exits non-zero. Its standard error is discarded.
fn git(dir: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, Error> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|source| Error::Run {
            dir: dir.to_path_buf(),
            source,
        })?;
    if !output.status.success() {
        return Ok(None);
    }
    let mut stdout = output.stdout;
    if stdout.last() == Some(&b'\n') {
        stdout.pop();
    }
    Ok(Some(stdout))
}

fn path_from(bytes: Vec<u8>) -> PathBuf {
    OsString::from_vec(bytes).into()
}

fn canonical(path: PathBuf) -> Result<PathBuf, Error> {
    fs::canonicalize(&path).map_err(|source| Error::Path { path, source })
}
