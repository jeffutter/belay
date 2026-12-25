use std::{ffi::OsString, fs, os::unix::fs::symlink, path::Path};

use belay_core::{Categorize, Category, Env, ToolInfo, cache_dir, config_path, follow_links};

const TOOL: ToolInfo = ToolInfo {
    name: "tool",
    env_prefix: "TOOL",
    human_role: None,
    version: "1",
};

fn env(vars: &[(&str, &str)]) -> Env {
    Env {
        vars: vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect(),
        ..Env::default()
    }
}

#[test]
fn the_config_path_comes_from_the_first_source_that_is_set() {
    let all = [
        ("TOOL_CONFIG", "/env.toml"),
        ("XDG_CONFIG_HOME", "/xdg"),
        ("HOME", "/home/u"),
    ];
    let flag = Some(Path::new("/flag.toml"));
    assert_eq!(
        config_path(&TOOL, flag, &env(&all)).unwrap(),
        Path::new("/flag.toml")
    );
    assert_eq!(
        config_path(&TOOL, None, &env(&all)).unwrap(),
        Path::new("/env.toml")
    );
    assert_eq!(
        config_path(&TOOL, None, &env(&all[1..])).unwrap(),
        Path::new("/xdg/tool/config.toml")
    );
    assert_eq!(
        config_path(&TOOL, None, &env(&all[2..])).unwrap(),
        Path::new("/home/u/.config/tool/config.toml")
    );
    let error = config_path(&TOOL, None, &env(&[])).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    assert_eq!(
        error.to_string(),
        "cannot locate the config file: set --config, TOOL_CONFIG, XDG_CONFIG_HOME or HOME"
    );
}

#[test]
fn an_empty_config_source_counts_as_unset() {
    let vars = env(&[
        ("TOOL_CONFIG", ""),
        ("XDG_CONFIG_HOME", ""),
        ("HOME", "/home/u"),
    ]);
    assert_eq!(
        config_path(&TOOL, Some(Path::new("")), &vars).unwrap(),
        Path::new("/home/u/.config/tool/config.toml")
    );
    assert!(config_path(&TOOL, None, &env(&[("HOME", "")])).is_err());
}

#[test]
fn relative_bases_are_ignored_but_stated_paths_are_not() {
    assert_eq!(
        config_path(
            &TOOL,
            None,
            &env(&[("XDG_CONFIG_HOME", "rel"), ("HOME", "/home/u")])
        )
        .unwrap(),
        Path::new("/home/u/.config/tool/config.toml")
    );
    assert!(config_path(&TOOL, None, &env(&[("HOME", "home")])).is_err());
    assert_eq!(
        config_path(&TOOL, None, &env(&[("TOOL_CONFIG", "rel.toml")])).unwrap(),
        Path::new("rel.toml")
    );
    assert_eq!(
        config_path(&TOOL, Some(Path::new("rel.toml")), &env(&[])).unwrap(),
        Path::new("rel.toml")
    );
    assert_eq!(
        cache_dir(&TOOL, &env(&[("TOOL_CACHE", "rel")])).unwrap(),
        Path::new("rel")
    );
}

#[test]
fn the_cache_directory_comes_from_the_first_source_that_is_set() {
    let all = [
        ("TOOL_CACHE", "/env"),
        ("XDG_CACHE_HOME", "/xdg"),
        ("HOME", "/home/u"),
    ];
    assert_eq!(cache_dir(&TOOL, &env(&all)).unwrap(), Path::new("/env"));
    assert_eq!(
        cache_dir(&TOOL, &env(&all[1..])).unwrap(),
        Path::new("/xdg/tool")
    );
    assert_eq!(
        cache_dir(&TOOL, &env(&all[2..])).unwrap(),
        Path::new("/home/u/.cache/tool")
    );
    let error = cache_dir(&TOOL, &env(&[])).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    assert_eq!(
        error.to_string(),
        "cannot locate the cache directory: set TOOL_CACHE, XDG_CACHE_HOME or HOME"
    );
}

#[test]
fn an_empty_or_relative_cache_source_falls_through() {
    let vars = env(&[
        ("TOOL_CACHE", ""),
        ("XDG_CACHE_HOME", "rel"),
        ("HOME", "/home/u"),
    ]);
    assert_eq!(
        cache_dir(&TOOL, &vars).unwrap(),
        Path::new("/home/u/.cache/tool")
    );
    assert!(cache_dir(&TOOL, &env(&[("XDG_CACHE_HOME", "")])).is_err());
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_kept() {
    use std::os::unix::ffi::OsStringExt;
    let raw = OsString::from_vec(b"/x\xff".to_vec());
    let mut vars = env(&[]);
    vars.vars.insert("TOOL_CONFIG".to_owned(), raw.clone());
    assert_eq!(config_path(&TOOL, None, &vars).unwrap(), Path::new(&raw));
}

#[test]
fn a_path_that_is_not_a_link_is_kept_as_given() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tool.db");
    let below_missing = dir.path().join("sub/tool.db");

    assert_eq!(follow_links(&file), file);
    assert_eq!(follow_links(&below_missing), below_missing);
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(&below_missing, []).unwrap();
    assert_eq!(follow_links(&below_missing), below_missing);
    assert_eq!(
        follow_links(Path::new("no/such.db")),
        Path::new("no/such.db")
    );
    assert_eq!(follow_links(Path::new("")), Path::new(""));
}

#[test]
fn a_linked_directory_above_the_file_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("real")).unwrap();
    symlink("real", dir.path().join("alias")).unwrap();
    let through = dir.path().join("alias/tool.db");

    assert_eq!(follow_links(&through), through);
}

#[test]
fn chains_of_links_end_at_the_file_even_when_it_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("links")).unwrap();
    // Relative, then absolute, then a target in a directory not yet made.
    symlink("second", root.join("links/first")).unwrap();
    symlink(root.join("third"), root.join("links/second")).unwrap();
    symlink("data/tool.db", root.join("third")).unwrap();
    let target = root.join("data/tool.db");

    assert_eq!(follow_links(&root.join("links/first")), target);
    fs::create_dir(root.join("data")).unwrap();
    fs::write(&target, []).unwrap();
    assert_eq!(follow_links(&root.join("links/first")), target);
}

#[test]
fn a_relative_link_stays_relative() {
    let dir = tempfile::tempdir_in(".").unwrap();
    let relative = Path::new(".").join(dir.path().file_name().unwrap());
    symlink("tool.db", relative.join("link.db")).unwrap();

    assert_eq!(
        follow_links(&relative.join("link.db")),
        relative.join("tool.db")
    );
}

#[test]
fn a_loop_of_links_is_left_as_given() {
    let dir = tempfile::tempdir().unwrap();
    symlink("b", dir.path().join("a")).unwrap();
    symlink("a", dir.path().join("b")).unwrap();

    assert_eq!(follow_links(&dir.path().join("a")), dir.path().join("a"));
}
