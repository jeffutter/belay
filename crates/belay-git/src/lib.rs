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
///
/// Closed: a directory is in no repository, a root checkout or a linked worktree.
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
    /// The root checkout of the repository, or `None` outside one.
    pub fn root(&self) -> Option<&Path> {
        match self {
            Self::None => None,
            Self::Checkout { root } | Self::Worktree { root, .. } => Some(root),
        }
    }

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
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Git could not be started in `dir`.
    #[error("cannot run git in {}", dir.display())]
    Run {
        dir: PathBuf,
        #[source]
        source: io::Error,
    },
    /// `dir` was removed or cannot be entered.
    #[error("cannot use directory {}", dir.display())]
    Dir {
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
            Self::Run { .. } => Category::Unavailable,
            Self::Dir { .. } | Self::Path { .. } => Category::Storage,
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
/// A `dir` that does not exist has no scope: it gives `Ok(Scope::None)`, so a
/// caller can name a directory that has been removed.
///
/// An error means the answer is unknown: git could not be started (it is not
/// installed), `dir` cannot be entered (it was removed after the check, or
/// has no execute permission), or a path it reported cannot be made canonical, which includes
/// a path that contains a newline.
///
/// Git inherits the environment, so `GIT_DIR` and `GIT_WORK_TREE` apply.
pub fn detect(dir: &Path) -> Result<Scope, Error> {
    if !dir.is_dir() {
        return Ok(Scope::None);
    }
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

/// The commit a checkout is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// The full commit hash.
    pub sha: String,
    /// The branch, `None` when HEAD is detached.
    pub branch: Option<String>,
}

/// HEAD of the checkout that contains `dir`. `None` when there is none: `dir`
/// does not exist or is outside a repository, or the repository has no commits.
/// An error means git could not be started, or `dir` cannot be entered.
pub fn head(dir: &Path) -> Result<Option<Head>, Error> {
    let Some(sha) = git_text(dir, &["rev-parse", "--verify", "-q", "HEAD^{commit}"])? else {
        return Ok(None);
    };
    let branch = git_text(dir, &["symbolic-ref", "--short", "-q", "HEAD"])?;
    Ok(Some(Head { sha, branch }))
}

/// The full hash of the commit that `rev` names in the repository that
/// contains `dir`. `None` when `rev` names no commit, starts with `-` (so it
/// cannot be read as an option), or `dir` is missing or outside a repository.
pub fn resolve_commit(dir: &Path, rev: &str) -> Result<Option<String>, Error> {
    if rev.starts_with('-') {
        return Ok(None);
    }
    git_text(
        dir,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )
}

/// The worktrees of the repository that contains `root`, the root checkout
/// included, as canonical paths. A worktree whose directory is gone and that
/// git marks prunable is left out; a locked one is kept. Empty when `root` does
/// not exist or is outside a repository. A path that holds a newline is not
/// reported faithfully by git's line format.
pub fn worktrees(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let Some(listing) = git(root, &["worktree", "list", "--porcelain"])? else {
        return Ok(Vec::new());
    };
    let mut open = Vec::new();
    // Blocks of lines, separated by a blank line; the first line of each is
    // `worktree <path>`.
    for block in listing
        .split(|&byte| byte == b'\n')
        .collect::<Vec<_>>()
        .split(|line| line.is_empty())
    {
        let Some(path) = block
            .first()
            .and_then(|line| line.strip_prefix(b"worktree "))
        else {
            continue;
        };
        let prunable = block
            .iter()
            .any(|line| *line == b"prunable" || line.starts_with(b"prunable "));
        if prunable {
            continue;
        }
        let path = path_from(path.to_vec());
        open.push(fs::canonicalize(&path).unwrap_or(path));
    }
    Ok(open)
}

/// [`git`] as text with the surrounding blank space removed. `None` when git
/// exits non-zero or prints nothing.
fn git_text(dir: &Path, args: &[&str]) -> Result<Option<String>, Error> {
    Ok(git(dir, args)?
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
        .filter(|text| !text.is_empty()))
}

/// Runs git in `dir` and returns its standard output without the final
/// newline, or `None` when it exits non-zero or `dir` is not a directory. Its
/// standard error is discarded.
fn git(dir: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, Error> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|source| spawn_error(dir, source))?;
    if !output.status.success() {
        return Ok(None);
    }
    let mut stdout = output.stdout;
    if stdout.last() == Some(&b'\n') {
        stdout.pop();
    }
    Ok(Some(stdout))
}

/// Why starting git in `dir` failed. std reports a missing program and a bad
/// working directory alike (`NotFound` for both), so the error kind cannot tell
/// them apart. A stat of `dir/.` needs search permission on `dir` and fails when
/// `dir` is gone: if it fails, the directory is the problem, otherwise git is.
fn spawn_error(dir: &Path, source: io::Error) -> Error {
    match fs::metadata(dir.join(".")) {
        Err(probe) => Error::Dir {
            dir: dir.to_path_buf(),
            source: probe,
        },
        Ok(_) => Error::Run {
            dir: dir.to_path_buf(),
            source,
        },
    }
}

fn path_from(bytes: Vec<u8>) -> PathBuf {
    OsString::from_vec(bytes).into()
}

fn canonical(path: PathBuf) -> Result<PathBuf, Error> {
    fs::canonicalize(&path).map_err(|source| Error::Path { path, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_spawn_in_a_removed_directory_is_a_directory_error() {
        let temp = tempfile::tempdir().unwrap();
        let gone = temp.path().join("gone");
        let error = spawn_error(&gone, io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(error, Error::Dir { .. }), "{error:?}");
        assert_eq!(error.category(), Category::Storage);
    }

    #[test]
    fn a_failed_spawn_in_an_existing_directory_is_a_run_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = spawn_error(temp.path(), io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(error, Error::Run { .. }), "{error:?}");
        assert_eq!(error.category(), Category::Unavailable);
    }
}
