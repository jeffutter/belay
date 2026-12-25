//! Which repository a directory belongs to: none, a root checkout or a linked
//! worktree. The `git` program does the detection; nothing here parses `.git`.
//!
//! Git 2.31 or later is needed, for `rev-parse --path-format` and the
//! `prunable` mark of `worktree list --porcelain`.
//!
//! Every function answers for the directory it is given. Git is run without the
//! inherited variables that choose a repository, an index or an object store,
//! which git sets for its hooks: `GIT_DIR`, `GIT_WORK_TREE`,
//! `GIT_IMPLICIT_WORK_TREE`, `GIT_COMMON_DIR`, `GIT_INDEX_FILE`,
//! `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_CONFIG`,
//! `GIT_GRAFT_FILE`, `GIT_SHALLOW_FILE`, `GIT_NO_REPLACE_OBJECTS`,
//! `GIT_REPLACE_REF_BASE` and `GIT_PREFIX`. So a `pre-receive` hook cannot see
//! the objects it holds in quarantine through this crate.
//!
//! These are the variables of `git rev-parse --local-env-vars`, except
//! `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT`, which stay: they carry
//! settings that the caller chose, such as `git -c safe.directory=...`. Every
//! other variable is inherited too.

use std::{
    ffi::OsString,
    fs, io,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use belay_core::{Categorize, Category, ScopeReport};

/// The inherited variables that git is run without: see the crate
/// documentation.
const REPOSITORY_VARIABLES: [&str; 13] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_GRAFT_FILE",
    "GIT_SHALLOW_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
];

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
    /// Git ran and failed for a reason other than being outside a repository:
    /// a refusal such as `safe.directory`, a repository it cannot read, or a
    /// `git` that does not work. `message` is what git wrote, or says that git
    /// is too old or that `core.worktree` names no directory.
    #[error("git failed in {}: {message}", dir.display())]
    Git { dir: PathBuf, message: String },
    /// `dir` cannot be looked up, was removed or cannot be entered.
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
            Self::Run { .. } | Self::Git { .. } => Category::Unavailable,
            Self::Dir { .. } | Self::Path { .. } => Category::Storage,
        }
    }
}

/// The scope of `dir`. A submodule is its own project.
///
/// `Ok(Scope::None)` means there is no root checkout to name: `dir` is outside
/// a repository, inside a git directory or a bare repository, or in a linked
/// worktree whose root checkout git does not record: the shared git directory is
/// not named `.git` and `core.worktree` is not set, as with a separate git
/// directory or a bare repository under another name.
///
/// The exception for bare repositories: a linked worktree of one at
/// `<dir>/.git` is a [`Scope::Worktree`] with root `<dir>`, although nothing is
/// checked out there. `<dir>` itself and the bare directory give
/// [`Scope::None`].
///
/// A `dir` that does not exist has no scope: it gives `Ok(Scope::None)`, so a
/// caller can name a directory that has been removed.
///
/// A `core.worktree` that names no directory, relative or absolute, is an error
/// ([`Error::Git`]) when asked from the root checkout or its git directory. A
/// linked worktree treats it as unset.
///
/// An error means the answer is unknown: git could not be started (it is not
/// installed), git failed for a reason other than being outside a repository
/// ([`Error::Git`]), `dir` cannot be entered (it was removed after the check, or
/// has no execute permission), or a path git reported cannot be made canonical,
/// which includes a path that contains a newline.
pub fn detect(dir: &Path) -> Result<Scope, Error> {
    if !is_directory(dir)? {
        return Ok(Scope::None);
    }
    let inside = git(
        dir,
        &["rev-parse", "--is-bare-repository", "--is-inside-work-tree"],
    )?;
    // Git directories and bare repositories have no work tree around them.
    if inside.as_deref() != Some(b"false\ntrue") {
        if inside.as_deref() == Some(b"false\nfalse") {
            check_root_record(dir)?;
        }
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
    if paths.starts_with(b"--path-format") {
        return Err(Error::Git {
            dir: dir.to_path_buf(),
            message: "git 2.31 or later is needed, for `rev-parse --path-format`".to_owned(),
        });
    }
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
    let Some(root) = recorded_root(&common)? else {
        return Ok(Scope::None);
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
    /// The branch name without `refs/heads/`, `None` when HEAD is detached or
    /// points at a ref that is not a branch.
    pub branch: Option<String>,
}

/// The root checkout that the shared git directory `common` records, or `None`
/// when it records none.
fn recorded_root(common: &Path) -> Result<Option<PathBuf>, Error> {
    // A submodule or a separate git directory records its root checkout in
    // `core.worktree`, relative to the common directory. Otherwise a common
    // directory named `.git` sits in the root checkout.
    // A value that names no directory counts as unset: git cannot even read a
    // relative one, and an absolute one is treated alike.
    if let Some(root) = core_worktree(common)?
        && is_directory(&root)?
    {
        return canonical(root).map(Some);
    }
    Ok(match common.parent() {
        Some(parent) if common.ends_with(".git") => Some(parent.to_path_buf()),
        _ => None,
    })
}

/// Fails when `dir` belongs to the root checkout, or its git directory, and
/// `core.worktree` names no directory. Git itself fails there when the value is
/// relative, but only says that `dir` is outside the work tree when it is
/// absolute.
fn check_root_record(dir: &Path) -> Result<(), Error> {
    let Some(paths) = git(dir, &["rev-parse", "--git-dir", "--git-common-dir"])? else {
        return Ok(());
    };
    // Relative paths start at `dir`.
    let mut lines = paths.split(|&byte| byte == b'\n');
    let (Some(git_dir), Some(common)) = (lines.next(), lines.next()) else {
        return Ok(());
    };
    let common = canonical(dir.join(path_from(common.to_vec())))?;
    if canonical(dir.join(path_from(git_dir.to_vec())))? != common {
        return Ok(());
    }
    match core_worktree(&common)? {
        Some(root) if !is_directory(&root)? => Err(Error::Git {
            dir: dir.to_path_buf(),
            message: format!(
                "core.worktree names {}, which is not a directory",
                root.display()
            ),
        }),
        _ => Ok(()),
    }
}

/// The directory that `core.worktree` of the git directory `common` names.
/// `None` when it is not set, or git cannot read any setting because a relative
/// value names no directory.
fn core_worktree(common: &Path) -> Result<Option<PathBuf>, Error> {
    let output = run(common, &["config", "--get", "core.worktree"])?;
    if output.status.success() {
        let value = without_newline(output.stdout);
        Ok((!value.is_empty()).then(|| common.join(path_from(value))))
    } else if output.status.code() == Some(1)
        || output.stderr.starts_with(b"fatal: cannot chdir to ")
    {
        Ok(None)
    } else {
        Err(failure(common, &output))
    }
}

/// HEAD of the checkout that contains `dir`. `None` when there is none: `dir`
/// does not exist or is outside a repository, or the repository has no commits.
/// An error means git could not be started or failed, as with a `safe.directory`
/// refusal ([`Error::Git`]), or `dir` cannot be entered.
pub fn head(dir: &Path) -> Result<Option<Head>, Error> {
    let Some(sha) = query(dir, &["rev-parse", "--verify", "-q", "HEAD^{commit}"])? else {
        return Ok(None);
    };
    // The full name: git's short form gains a `heads/` when a tag shares it.
    let branch = query(dir, &["symbolic-ref", "-q", "HEAD"])?
        .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_string));
    Ok(Some(Head { sha, branch }))
}

/// The full hash of the commit that `rev` names in the repository that
/// contains `dir`. `None` when `rev` names no commit, or `dir` is missing or
/// outside a repository. A `rev` that starts with `-` (an option) or `^` (an
/// exclusion), or holds a NUL byte, names no commit. An error is as for
/// [`head`].
pub fn resolve_commit(dir: &Path, rev: &str) -> Result<Option<String>, Error> {
    if rev.starts_with(['-', '^']) || rev.contains('\0') {
        return Ok(None);
    }
    let found = query(
        dir,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )?;
    Ok(found.filter(|sha| sha.bytes().all(|byte| byte.is_ascii_hexdigit())))
}

/// The worktrees of the repository that contains `root`, the root checkout
/// included, as canonical paths. The root checkout comes first and is named as
/// [`detect`] names it; it is left out when nothing records where it is, as
/// when asking from a linked worktree of a separate git directory without
/// `core.worktree`. A bare repository has no root checkout, and the list starts
/// with the repository directory as git names it, which for `<dir>/.git` is
/// `<dir>`. A linked worktree whose directory is
/// gone and that git marks prunable is left out; a locked one is kept. Empty
/// when `root` does not exist or is outside a repository. A path that holds a
/// newline is not reported faithfully by git's line format. An error is as for
/// [`detect`].
pub fn worktrees(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let Some(listing) = git(root, &["worktree", "list", "--porcelain"])? else {
        return Ok(Vec::new());
    };
    let mut open = Vec::new();
    // Blocks of lines, separated by a blank line; the first line of each is
    // `worktree <path>`.
    for (index, block) in listing
        .split(|&byte| byte == b'\n')
        .collect::<Vec<_>>()
        .split(|line| line.is_empty())
        .enumerate()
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
        // Git lists the main worktree first. For a submodule or a separate git
        // directory it names the git directory there, not the checkout.
        if index == 0 && !block.contains(&b"bare".as_slice()) {
            open.extend(root_checkout(root)?);
            continue;
        }
        let path = path_from(path.to_vec());
        open.push(fs::canonicalize(&path).unwrap_or(path));
    }
    Ok(open)
}

/// The root checkout of the repository, with a work tree, that contains `dir`.
fn root_checkout(dir: &Path) -> Result<Option<PathBuf>, Error> {
    // `detect` also knows the checkout it is asked from.
    if let Some(root) = detect(dir)?.root() {
        return Ok(Some(root.to_path_buf()));
    }
    // It names none inside a git directory, where the record still holds.
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    match git(dir, &args)? {
        Some(common) => recorded_root(&canonical(path_from(common))?),
        None => Ok(None),
    }
}

/// Whether there is a directory at `dir`. An error when that cannot be known,
/// as when a parent directory cannot be searched.
fn is_directory(dir: &Path) -> Result<bool, Error> {
    match fs::metadata(dir) {
        Ok(found) => Ok(found.is_dir()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(source) => Err(Error::Dir {
            dir: dir.to_path_buf(),
            source,
        }),
    }
}

/// Asks git a question that it may answer with "no" by exiting non-zero: the
/// answer as text without the surrounding blank space. `None` for "no", for an
/// empty answer, and when `dir` is not in a repository.
fn query(dir: &Path, args: &[&str]) -> Result<Option<String>, Error> {
    if !is_directory(dir)? {
        return Ok(None);
    }
    let output = run(dir, args)?;
    if !output.status.success() {
        // A "no" and a failure can share an exit status, so ask whether git
        // can open the repository at all.
        git(dir, &["rev-parse", "--git-dir"])?;
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(Some(text).filter(|text| !text.is_empty()))
}

/// Runs git in `dir` and returns its standard output without the final
/// newline, or `None` when `dir` is not a directory or not in a repository.
fn git(dir: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, Error> {
    if !is_directory(dir)? {
        return Ok(None);
    }
    let output = run(dir, args)?;
    if output.status.success() {
        return Ok(Some(without_newline(output.stdout)));
    }
    // Only this message means that there is no repository. Git's exit status is
    // the same for every fatal error, and `run` fixes the language. A link to
    // a repository that is gone has a different one.
    let outside = output
        .stderr
        .split(|&byte| byte == b'\n')
        .any(|line| line.starts_with(b"fatal: not a git repository (or any "));
    if outside {
        Ok(None)
    } else {
        Err(failure(dir, &output))
    }
}

/// Runs git in `dir`, without the variables that choose a repository.
fn run(dir: &Path, args: &[&str]) -> Result<Output, Error> {
    let mut command = Command::new("git");
    for name in REPOSITORY_VARIABLES {
        command.env_remove(name);
    }
    command
        // Untranslated messages.
        .env("LC_ALL", "C")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|source| spawn_error(dir, source))
}

/// The error for a run of git that failed.
fn failure(dir: &Path, output: &Output) -> Error {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let message = if stderr.is_empty() {
        output.status.to_string()
    } else {
        stderr
    };
    Error::Git {
        dir: dir.to_path_buf(),
        message,
    }
}

fn without_newline(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    bytes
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
    fn every_variable_git_calls_local_is_removed_or_kept_on_purpose() {
        let output = Command::new("git")
            .args(["rev-parse", "--local-env-vars"])
            .output()
            .unwrap();
        assert!(output.status.success());
        for name in String::from_utf8(output.stdout).unwrap().lines() {
            let kept = ["GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"].contains(&name);
            assert!(kept || REPOSITORY_VARIABLES.contains(&name), "{name}");
        }
    }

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
