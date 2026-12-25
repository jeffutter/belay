//! Writing a set of files below a directory the caller chose, as `get --out`
//! does.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use belay_core::{Categorize, Category};
use rustix::fs::{
    AtFlags, CWD, FileType, Gid, Mode, OFlags, Stat, fchmod, fchown, fstat, mkdirat, openat,
    renameat, statat, unlinkat,
};
use rustix::io::Errno;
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
    /// Two entries have the same path.
    #[error("refusing to write: {0:?} is given more than once")]
    Duplicate(String),
    /// Two names differ, but the file system takes them for one, as one that
    /// ignores case or Unicode normalization does.
    #[error("refusing to write: the file system takes {0:?} and {1:?} for one name")]
    Alias(String, String),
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

/// How a directory is opened, to name what is inside it. Linux can do that
/// without permission to list the directory; elsewhere it has to be readable.
#[cfg(any(target_os = "linux", target_os = "android"))]
const DIRECTORY: OFlags = OFlags::PATH.union(OFlags::DIRECTORY).union(OFlags::CLOEXEC);
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// What goes in one directory: the bytes of a file, or `None` for a directory.
type Entries<'a> = BTreeMap<&'a str, Option<&'a [u8]>>;

/// The directories `files` need, by their path below the target ("" is the
/// target itself), refusing paths that cannot all be written.
fn layout<'a>(files: &[TreeFile<'a>]) -> Result<BTreeMap<&'a str, Entries<'a>>, TreeError> {
    let mut tree = BTreeMap::from([("", Entries::new())]);
    for f in files {
        if !safe(f.path) {
            return Err(TreeError::UnsafePath(f.path.to_string()));
        }
        let mut below = "";
        let mut start = 0;
        while let Some(i) = f.path[start..].find('/') {
            let end = start + i;
            let entries: &mut Entries = tree.entry(below).or_default();
            if entries
                .insert(&f.path[start..end], None)
                .flatten()
                .is_some()
            {
                return Err(TreeError::Clash(f.path[..end].to_string()));
            }
            below = &f.path[..end];
            start = end + 1;
        }
        match tree
            .entry(below)
            .or_default()
            .insert(&f.path[start..], Some(f.bytes))
        {
            None => {}
            Some(None) => return Err(TreeError::Clash(f.path.to_string())),
            Some(Some(_)) => return Err(TreeError::Duplicate(f.path.to_string())),
        }
    }
    Ok(tree)
}

/// Those of `names` that a file system might take for another of them: names
/// that match when case is ignored, and all that are not ASCII, whose rules
/// only the file system knows.
fn could_be_one<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Vec<&'a str> {
    // Upper case first, which also brings letters such as the long s to ASCII.
    let fold = |name: &str| name.to_uppercase().to_lowercase();
    let mut count = HashMap::new();
    for name in names.clone() {
        *count.entry(fold(name)).or_insert(0) += 1;
    }
    names
        .filter(|name| !name.is_ascii() || count[&fold(name)] > 1)
        .collect()
}

/// Refuse two names for one among those that could be, before anything is
/// written. They are tried out below `dir`, which is made if it is missing, so
/// that nothing is put outside it. A refusal removes what was made.
fn refuse_aliases(dir: &Path, tree: &BTreeMap<&str, Entries>) -> Result<(), TreeError> {
    let doubtful: Vec<_> = tree
        .iter()
        .map(|(below, entries)| (*below, could_be_one(entries.keys().copied())))
        .filter(|(_, names)| names.len() > 1)
        .collect();
    if doubtful.is_empty() {
        return Ok(());
    }
    let missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .collect();
    let result = std::fs::create_dir_all(dir)
        .map_err(|source| TreeError::Io {
            path: dir.to_path_buf(),
            source,
        })
        .and_then(|()| {
            doubtful
                .into_iter()
                .try_for_each(|(below, names)| probe(dir, below, names))
        });
    if result.is_err() {
        // Deepest first. One that another process has filled stays.
        for made in missing {
            let _ = std::fs::remove_dir(made);
        }
    }
    result
}

/// Ask the file system whether it takes two of the `names` that go in
/// `dir/below` for one: create each in a scratch directory there, or in the
/// nearest directory above that exists, up to `dir`, then remove it all again.
///
/// Where no scratch directory can be made, nothing is learnt, and writing finds
/// an alias when it comes to it.
fn probe(dir: &Path, below: &str, names: Vec<&str>) -> Result<(), TreeError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let shown = dir.join(below);
    let io = |p: &Path, e: Errno| TreeError::Io {
        path: p.to_path_buf(),
        source: e.into(),
    };

    let mut parent = openat(CWD, or_dot(dir), DIRECTORY, Mode::empty()).map_err(|e| io(dir, e))?;
    for comp in below.split('/').filter(|c| !c.is_empty()) {
        match openat(&parent, comp, DIRECTORY | OFlags::NOFOLLOW, Mode::empty()) {
            Ok(next) => parent = next,
            Err(Errno::NOENT) => break,
            Err(e) => return Err(io(&shown, e)),
        }
    }

    let scratch = loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let scratch = format!(".belay-probe-{}-{n}", std::process::id());
        match mkdirat(&parent, &scratch, Mode::RWXU) {
            Ok(()) => break scratch,
            Err(Errno::EXIST) => {}
            Err(Errno::ACCESS | Errno::PERM | Errno::ROFS) => return Ok(()),
            Err(e) => return Err(io(&shown, e)),
        }
    };
    let mut made = Vec::new();
    let result = openat(
        &parent,
        &scratch,
        DIRECTORY | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(|e| io(&shown, e))
    .and_then(|inside| {
        let result = names.into_iter().try_for_each(|name| {
            let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
            match openat(&inside, name, flags, Mode::RUSR | Mode::WUSR) {
                Ok(_) => {
                    made.push(name);
                    Ok(())
                }
                Err(Errno::EXIST) => {
                    let id =
                        |n: &str| statat(&inside, n, AtFlags::SYMLINK_NOFOLLOW).map(|s| s.st_ino);
                    let taken = id(name).map_err(|e| io(&shown.join(name), e))?;
                    let first = made.iter().find(|m| id(m).is_ok_and(|i| i == taken));
                    let below = Path::new(below);
                    let full = |n: &str| below.join(n).to_string_lossy().into_owned();
                    Err(TreeError::Alias(
                        full(first.copied().unwrap_or(name)),
                        full(name),
                    ))
                }
                Err(e) => Err(io(&shown.join(name), e)),
            }
        });
        for name in &made {
            let _ = unlinkat(&inside, *name, AtFlags::empty());
        }
        result
    });
    let _ = unlinkat(&parent, &scratch, AtFlags::REMOVEDIR);
    result
}

/// Write `files` below `dir`, creating directories as needed.
///
/// Everything is checked before the first write, so a refusal leaves the disk
/// as it was: the paths must be safe and must not clash or repeat, the file
/// system must not take two of their names for one, and no symlink, and no
/// directory where a file goes, may lie beneath `dir`. `dir` itself may be a
/// symlink, because the caller chose it.
///
/// Whether two names are one, under the file system's rules for case and
/// Unicode, is found by creating them in a short-lived scratch directory below
/// `dir`. This is done for names that match when case is ignored and for names
/// that are not ASCII. An [`TreeError::Alias`] that this does not foresee, or
/// one in a directory that takes no new entry, shows only while writing, after
/// other files may have been written; no file written by the call is ever
/// replaced by it.
///
/// A signal that ends the process during the call can leave behind, in `dir` or
/// below it, a scratch directory `.belay-probe-*` with empty files or a
/// temporary file `.belay-tmp-*`, and the directories the call had made,
/// parents of `dir` included.
///
/// An existing regular file is replaced, so writing into the same directory
/// again refreshes it. Each file is written to a new temporary file beside its
/// destination and renamed into place, so a failed write leaves the old file
/// intact. It keeps the permission bits of the file it replaces, and its group
/// where the caller may set it; where not, group and others get only what both
/// had. Nobody can read it more widely than the old file while it is written.
/// Nothing else is carried over, such as an ACL or extended attributes. A new
/// file gets mode `0o666` less the umask.
///
/// No write follows a symlink below `dir`, not even one that another process
/// puts there after the checks: each directory is opened from the one above it
/// without following links, and files are created and renamed relative to it.
/// Such a change can stop the call after some files are written.
/// Outside Linux, `dir` and every directory below it on the way to a file has
/// to be readable, not only writable.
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

    let tree = layout(&files)?;

    // `dir` or the nearest part of it that exists has to be a directory.
    for a in dir.ancestors() {
        match std::fs::metadata(a) {
            Ok(m) if m.is_dir() => break,
            Ok(_) => return Err(TreeError::NotDirectory(a.to_path_buf())),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) => {}
            Err(e) => return Err(io(a, e)),
        }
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

    refuse_aliases(dir, &tree)?;

    std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    // `dir` is opened following links, because the caller chose it.
    let root = openat(CWD, or_dot(dir), DIRECTORY, Mode::empty()).map_err(|e| io(dir, e.into()))?;
    // The files written so far, by what the disk knows them as.
    let mut written = HashMap::new();
    for f in &files {
        let (parents, name) = match f.path.rsplit_once('/') {
            Some((parents, name)) => (Some(parents), name),
            None => (None, f.path),
        };
        let mut cur = dir.to_path_buf();
        let mut below: Option<OwnedFd> = None;
        for comp in parents.into_iter().flat_map(|p| p.split('/')) {
            cur.push(comp);
            let parent = below.as_ref().map_or(root.as_fd(), AsFd::as_fd);
            below = Some(make_directory(parent, comp, &cur)?);
        }
        let parent = below.as_ref().map_or(root.as_fd(), AsFd::as_fd);
        let dest = dir.join(f.path);
        // Never replace a file of this call: its name and this one are one.
        match statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(s) => {
                if let Some(&first) = written.get(&(s.st_dev, s.st_ino)) {
                    return Err(TreeError::Alias(String::from(first), f.path.to_string()));
                }
            }
            Err(Errno::NOENT) => {}
            Err(e) => return Err(io(&dest, e.into())),
        }
        let new = write_file(parent, name, f.bytes).map_err(|e| io(&dest, e))?;
        written.insert((new.st_dev, new.st_ino), f.path);
    }
    Ok(())
}

/// `.` for the empty path, which means the working directory when joined to
/// but names nothing when opened.
fn or_dot(p: &Path) -> &Path {
    if p.as_os_str().is_empty() {
        Path::new(".")
    } else {
        p
    }
}

/// Open the directory `name` in `parent`, creating it if it is missing. A
/// symlink is refused, wherever it leads. `path` is for errors.
fn make_directory(parent: BorrowedFd, name: &str, path: &Path) -> Result<OwnedFd, TreeError> {
    let io = |e: Errno| TreeError::Io {
        path: path.to_path_buf(),
        source: e.into(),
    };
    match mkdirat(parent, name, Mode::from_raw_mode(0o777)) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(e) => return Err(io(e)),
    }
    openat(parent, name, DIRECTORY | OFlags::NOFOLLOW, Mode::empty()).map_err(|e| match e {
        // Which of the two a symlink gives depends on the system.
        Errno::NOTDIR | Errno::LOOP => TreeError::NotDirectory(path.to_path_buf()),
        e => io(e),
    })
}

/// Write `bytes` to a new temporary file in `dir`, then rename it to `name`.
/// The temporary file is removed when anything fails. Returns the status of the
/// new file.
fn write_file(dir: BorrowedFd, name: &str, bytes: &[u8]) -> io::Result<Stat> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // The file that is being replaced, if there is one.
    let old = match statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(s) if FileType::from_raw_mode(s.st_mode) == FileType::RegularFile => Some(s),
        Ok(_) | Err(Errno::NOENT) => None,
        Err(e) => return Err(e.into()),
    };
    let permissions = Mode::RWXU | Mode::RWXG | Mode::RWXO;
    let kept = old.map(|s| (Mode::from_raw_mode(s.st_mode) & permissions, s.st_gid));
    // A replacement is its owner's alone until its bytes are in.
    let create = kept.map_or(Mode::from_raw_mode(0o666), |(mode, _)| {
        mode & (Mode::RUSR | Mode::WUSR)
    });
    let (tmp, handle) = loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        // Without the destination's name, which may already be as long as a
        // name can be.
        let tmp = format!(".belay-tmp-{}-{n}", std::process::id());
        // `EXCL` never opens an existing file or follows a symlink.
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        match openat(dir, &tmp, flags, create) {
            Ok(h) => break (tmp, h),
            Err(Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
    };
    let mut handle = std::fs::File::from(handle);
    let done = handle.write_all(bytes).and_then(|()| {
        if let Some((mode, group)) = kept {
            keep_access(&handle, mode, group)?;
        }
        let new = fstat(&handle)?;
        drop(handle);
        renameat(dir, &tmp, dir, name)?;
        Ok(new)
    });
    if done.is_err() {
        let _ = unlinkat(dir, &tmp, AtFlags::empty());
    }
    done
}

/// Give `file` the permission bits and group of the file it replaces.
fn keep_access(file: &std::fs::File, mut mode: Mode, group: u32) -> io::Result<()> {
    if fstat(file)?.st_gid != group && fchown(file, None, Some(Gid::from_raw(group))).is_err() {
        // The group stays another one, whose members were "others" before,
        // while members of the old group are "others" now.
        let bits = mode.as_raw_mode();
        let shared = (bits >> 3) & bits & 0o7;
        mode = Mode::from_raw_mode((bits & 0o700) | (shared << 3) | shared);
    }
    Ok(fchmod(file, mode)?)
}

#[cfg(test)]
mod tests {
    use super::could_be_one;

    #[test]
    fn only_names_that_could_be_one_are_tried_out() {
        let names = ["a.js", "b.js", "A.js", "s", "\u{17f}", "\u{e9}", "plain"];
        assert_eq!(
            could_be_one(names.into_iter()),
            ["a.js", "A.js", "s", "\u{17f}", "\u{e9}"]
        );
    }
}
