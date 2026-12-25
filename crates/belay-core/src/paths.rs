//! Where a tool's config file and cache directory live. The database path has
//! the same shape and is resolved by `belay-sqlite` with [`xdg_base`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{Categorize, Category, Env, ToolInfo};

/// Why a config file or cache directory could not be located.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PathError {
    #[error("cannot locate the config file: set --config, {variable}, XDG_CONFIG_HOME or HOME")]
    Config { variable: String },
    #[error("cannot locate the cache directory: set {variable}, XDG_CACHE_HOME or HOME")]
    Cache { variable: String },
}

impl Categorize for PathError {
    fn category(&self) -> Category {
        Category::Storage
    }
}

/// The base directory of an XDG kind: `$<xdg_var>` if it is set to an absolute
/// path, else `$HOME/<home_suffix>` if `HOME` is set to an absolute path. An
/// empty value counts as unset. A relative path is ignored, as the XDG Base
/// Directory specification says, so the next source is tried. A tool adds its
/// own name below the result.
pub fn xdg_base(env: &Env, xdg_var: &str, home_suffix: &str) -> Option<PathBuf> {
    let absolute = |name: &str| {
        env.get_os(name)
            .map(Path::new)
            .filter(|path| path.is_absolute())
    };
    absolute(xdg_var)
        .map(Path::to_owned)
        .or_else(|| absolute("HOME").map(|home| home.join(home_suffix)))
}

/// The config file of `tool`: the first of `flag`, `<PREFIX>_CONFIG`,
/// `$XDG_CONFIG_HOME/<name>/config.toml` and `$HOME/.config/<name>/config.toml`.
/// An empty value counts as unset. A path from the flag or the variable is used
/// as given; the XDG and `HOME` paths must be absolute. `flag` is the tool's own
/// `--config` option, which belay does not define.
pub fn config_path(tool: &ToolInfo, flag: Option<&Path>, env: &Env) -> Result<PathBuf, PathError> {
    let variable = format!("{}_CONFIG", tool.env_prefix);
    let stated = flag
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| env.get_os(&variable).map(Path::new));
    if let Some(path) = stated {
        return Ok(path.to_owned());
    }
    xdg_base(env, "XDG_CONFIG_HOME", ".config")
        .map(|base| base.join(tool.name).join("config.toml"))
        .ok_or(PathError::Config { variable })
}

/// The cache directory of `tool`: the first of `<PREFIX>_CACHE`,
/// `$XDG_CACHE_HOME/<name>` and `$HOME/.cache/<name>`. Empty and relative
/// values follow the rules of [`config_path`]. There is no flag.
pub fn cache_dir(tool: &ToolInfo, env: &Env) -> Result<PathBuf, PathError> {
    let variable = format!("{}_CACHE", tool.env_prefix);
    if let Some(path) = env.get_os(&variable) {
        return Ok(PathBuf::from(path));
    }
    xdg_base(env, "XDG_CACHE_HOME", ".cache")
        .map(|base| base.join(tool.name))
        .ok_or(PathError::Cache { variable })
}

/// The most links [`follow_links`] follows, the limit Linux puts on a lookup.
const MAX_LINKS: usize = 40;

/// The file that `path` names, following `path` while it is itself a symbolic
/// link, so that every link to one file gives the same answer.
///
/// Use it for any name derived from a database path, such as a lock or a
/// socket beside the database: SQLite follows a link to the database file, so
/// a name built from the link would differ between two processes that share the
/// database.
///
/// Only links at the end of the path are resolved. A path that is not a link
/// comes back as given: relative stays relative, and a linked directory above
/// the file stays, because a name beside the file is in the same directory
/// either way. Nothing needs to exist, so the answer for a database is the
/// same before and after it, or a directory above it, is created. Links that
/// form a loop give `path` as given, and opening it then fails.
///
/// Hard links are not covered; SQLite does not support them either.
pub fn follow_links(path: &Path) -> PathBuf {
    let mut current = path.to_owned();
    for _ in 0..MAX_LINKS {
        // Fails for anything that is not a link, a missing file included.
        let Ok(target) = fs::read_link(&current) else {
            return current;
        };
        // A relative target starts at the link's directory, and an absolute one
        // replaces it.
        current = current.parent().unwrap_or(Path::new("")).join(target);
    }
    path.to_owned()
}
