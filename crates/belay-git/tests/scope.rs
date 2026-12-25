//! `detect` on real repositories.

use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

use belay_core::{Categorize, Category};
use belay_git::{Error, Scope, detect, head, resolve_commit, worktrees};
use tempfile::TempDir;

const ISOLATED: &str = "BELAY_GIT_TEST_ISOLATED";

/// The variables that would point git at another repository than the one a
/// test means, as a git hook exports them.
const LOCAL: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_CONFIG",
];

/// Removes what the developer's environment would change about git.
fn clean(command: &mut Command) -> &mut Command {
    for name in LOCAL {
        command.env_remove(name);
    }
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
}

/// `detect` inherits the environment of this process, which a test cannot
/// change safely. So the test named `name` runs again in a child with a clean
/// environment; `true` tells the caller that the child has done its work.
fn ran_isolated(name: &str) -> bool {
    ran_with_env(name, &[])
}

/// [`ran_isolated`], with these variables added to the child's environment.
fn ran_with_env(name: &str, variables: &[(&str, &Path)]) -> bool {
    if env::var_os(ISOLATED).is_some() {
        return false;
    }
    let mut command = Command::new(env::current_exe().unwrap());
    clean(&mut command);
    command.args([name, "--exact"]).env(ISOLATED, "1");
    command.envs(variables.iter().copied());
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("1 passed"), "{name} did not run: {stdout}");
    true
}

/// A temporary directory and its canonical path.
fn sandbox() -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let base = canonical(temp.path());
    (temp, base)
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let output = clean(&mut Command::new("git"))
        .current_dir(dir)
        .args(["-c", "init.defaultBranch=main"])
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// What `git` prints for `args` in `dir`, without the final newline.
fn git_output(dir: &Path, args: &[&str]) -> String {
    let output = clean(&mut Command::new("git"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_string()
}

fn commit(repository: &Path) {
    git(repository, &["commit", "--allow-empty", "-m", "first"]);
}

/// A new repository with one commit in `base/name`.
fn repository(base: &Path, name: &str) -> PathBuf {
    let path = base.join(name);
    git(base, &["init", name]);
    commit(&path);
    path
}

/// A new linked worktree of `repository` in `path`.
fn linked(repository: &Path, path: &Path) {
    git(
        repository,
        &["worktree", "add", "--detach", path.to_str().unwrap()],
    );
}

/// A repository in `base/checkout` whose git directory is `base/gitdir`, with
/// a linked worktree in `base/linked`.
fn separate(base: &Path) -> (PathBuf, PathBuf) {
    git(base, &["init", "--separate-git-dir", "gitdir", "checkout"]);
    let checkout = base.join("checkout");
    commit(&checkout);
    let worktree = base.join("linked");
    linked(&checkout, &worktree);
    (checkout, worktree)
}

/// A repository with a submodule; returns the submodule's directory.
fn submodule(base: &Path) -> PathBuf {
    repository(base, "library");
    let parent = repository(base, "parent");
    git(&parent, &["submodule", "add", "../library", "sub"]);
    parent.join("sub")
}

fn scope(dir: &Path) -> Scope {
    detect(dir).unwrap()
}

fn checkout(root: &Path) -> Scope {
    Scope::Checkout {
        root: canonical(root),
    }
}

fn worktree(root: &Path, worktree: &Path) -> Scope {
    Scope::Worktree {
        root: canonical(root),
        worktree: canonical(worktree),
    }
}

#[test]
fn outside_a_repository_has_no_scope() {
    if ran_isolated("outside_a_repository_has_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    assert_eq!(scope(&base), Scope::None);
}

#[test]
fn inside_the_git_directory_has_no_scope() {
    if ran_isolated("inside_the_git_directory_has_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    assert_eq!(scope(&main.join(".git")), Scope::None);
    assert_eq!(scope(&main.join(".git/refs")), Scope::None);
}

#[test]
fn a_main_checkout_and_its_subdirectory_are_a_checkout() {
    if ran_isolated("a_main_checkout_and_its_subdirectory_are_a_checkout") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    let subdirectory = main.join("a/b");
    fs::create_dir_all(&subdirectory).unwrap();
    assert_eq!(scope(&main), checkout(&main));
    assert_eq!(scope(&subdirectory), checkout(&main));
}

#[test]
fn a_linked_worktree_names_the_main_root() {
    if ran_isolated("a_linked_worktree_names_the_main_root") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    let other = base.join("linked");
    linked(&main, &other);
    assert_eq!(scope(&other), worktree(&main, &other));
}

#[test]
fn a_submodule_is_a_checkout_of_itself() {
    if ran_isolated("a_submodule_is_a_checkout_of_itself") {
        return;
    }
    let (_temp, base) = sandbox();
    let sub = submodule(&base);
    assert_eq!(scope(&sub), checkout(&sub));
}

#[test]
fn a_linked_worktree_of_a_submodule_names_the_submodule_root() {
    if ran_isolated("a_linked_worktree_of_a_submodule_names_the_submodule_root") {
        return;
    }
    let (_temp, base) = sandbox();
    let sub = submodule(&base);
    let other = base.join("linked");
    linked(&sub, &other);
    assert_eq!(scope(&other), worktree(&sub, &other));
}

#[test]
fn a_bare_repository_and_its_worktree_have_no_scope() {
    if ran_isolated("a_bare_repository_and_its_worktree_have_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    repository(&base, "main");
    git(&base, &["clone", "--bare", "main", "bare.git"]);
    let bare = base.join("bare.git");
    let other = base.join("linked");
    linked(&bare, &other);
    assert_eq!(scope(&bare), Scope::None);
    assert_eq!(scope(&other), Scope::None);
}

#[test]
fn a_worktree_of_a_bare_dot_git_repository_names_its_parent() {
    if ran_isolated("a_worktree_of_a_bare_dot_git_repository_names_its_parent") {
        return;
    }
    let (_temp, base) = sandbox();
    repository(&base, "main");
    git(&base, &["clone", "--bare", "main", "dir/.git"]);
    let dir = base.join("dir");
    let bare = dir.join(".git");
    let other = dir.join("linked");
    linked(&bare, &other);
    assert_eq!(scope(&other), worktree(&dir, &other));
    assert_eq!(scope(&dir), Scope::None);
    assert_eq!(scope(&bare), Scope::None);
}

#[test]
fn a_separate_git_directory_leaves_the_main_checkout_a_checkout() {
    if ran_isolated("a_separate_git_directory_leaves_the_main_checkout_a_checkout") {
        return;
    }
    let (_temp, base) = sandbox();
    let (main, _) = separate(&base);
    assert_eq!(scope(&main), checkout(&main));
}

#[test]
fn a_separate_git_directory_without_core_worktree_gives_its_worktree_no_scope() {
    if ran_isolated("a_separate_git_directory_without_core_worktree_gives_its_worktree_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    let (_, other) = separate(&base);
    assert_eq!(scope(&other), Scope::None);
}

#[test]
fn core_worktree_names_the_root_of_a_separate_git_directory() {
    if ran_isolated("core_worktree_names_the_root_of_a_separate_git_directory") {
        return;
    }
    let (_temp, base) = sandbox();
    let (main, other) = separate(&base);
    let configure = |value: &str| {
        git(&base.join("gitdir"), &["config", "core.worktree", value]);
    };

    configure(main.to_str().unwrap());
    assert_eq!(scope(&other), worktree(&main, &other));

    configure("../checkout");
    assert_eq!(scope(&other), worktree(&main, &other));
}

#[test]
fn a_missing_core_worktree_counts_as_unset_only_in_a_linked_worktree() {
    if ran_isolated("a_missing_core_worktree_counts_as_unset_only_in_a_linked_worktree") {
        return;
    }
    let (_temp, base) = sandbox();
    let (main, other) = separate(&base);
    let gitdir = base.join("gitdir");
    let below = main.join("below");
    fs::create_dir(&below).unwrap();
    let absolute = base.join("missing");
    let file = base.join("file");
    fs::write(&file, "").unwrap();
    // Git cannot read any setting while the value is relative, so it is
    // written to the file directly.
    let configure = |value: &str| {
        let config = gitdir.join("config");
        let args = ["config", "--file", config.to_str().unwrap()];
        git(&base, &[args[0], args[1], args[2], "core.worktree", value]);
    };

    for value in [
        "../missing",
        absolute.to_str().unwrap(),
        "../file",
        file.to_str().unwrap(),
    ] {
        configure(value);
        for dir in [&main, &below, &gitdir] {
            let result = detect(dir);
            assert!(
                matches!(result, Err(Error::Git { .. })),
                "{value} from {}: {result:?}",
                dir.display()
            );
        }
        assert_eq!(scope(&other), Scope::None, "{value}");
        assert_eq!(scope(&gitdir.join("worktrees/linked")), Scope::None);
    }
}

#[test]
fn a_linked_worktree_ignores_a_missing_core_worktree_beside_dot_git() {
    if ran_isolated("a_linked_worktree_ignores_a_missing_core_worktree_beside_dot_git") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    let other = base.join("linked");
    linked(&main, &other);
    let config = main.join(".git/config");
    let absolute = base.join("missing");

    for value in ["../../missing", absolute.to_str().unwrap()] {
        let file = config.to_str().unwrap();
        git(&base, &["config", "--file", file, "core.worktree", value]);
        assert_eq!(scope(&other), worktree(&main, &other), "{value}");
        assert_failure(detect(&main), "");
    }
}

#[test]
fn a_directory_outside_an_existing_core_worktree_has_no_scope() {
    if ran_isolated("a_directory_outside_an_existing_core_worktree_has_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    let elsewhere = base.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    git(
        &main,
        &["config", "core.worktree", elsewhere.to_str().unwrap()],
    );
    assert_eq!(scope(&main), Scope::None);
}

#[test]
fn paths_through_a_symlink_are_canonical() {
    if ran_isolated("paths_through_a_symlink_are_canonical") {
        return;
    }
    let (_temp, base) = sandbox();
    let real = base.join("real");
    fs::create_dir(&real).unwrap();
    let main = repository(&real, "main");
    let other = real.join("linked");
    linked(&main, &other);
    let alias = base.join("alias");
    symlink(&real, &alias).unwrap();
    assert_eq!(scope(&alias.join("main")), checkout(&main));
    assert_eq!(scope(&alias.join("linked")), worktree(&main, &other));
}

/// Linux only: macOS file systems refuse a name that is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn path_bytes_are_kept_as_they_are() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    if ran_isolated("path_bytes_are_kept_as_they_are") {
        return;
    }
    let (_temp, base) = sandbox();
    // Not UTF-8, and ends in white space.
    let parent = base.join(OsStr::from_bytes(b"caf\xe9 "));
    fs::create_dir(&parent).unwrap();
    git(&parent, &["init"]);
    assert_eq!(scope(&parent), checkout(&parent));
}

#[test]
fn a_newline_in_a_path_is_an_error() {
    if ran_isolated("a_newline_in_a_path_is_an_error") {
        return;
    }
    let (_temp, base) = sandbox();
    let parent = base.join("two\nlines");
    fs::create_dir(&parent).unwrap();
    git(&parent, &["init"]);
    let error = detect(&parent).unwrap_err();
    assert!(matches!(error, Error::Path { .. }), "{error:?}");
    assert_eq!(error.category(), Category::Storage);
}

#[test]
fn a_missing_directory_has_no_scope() {
    if ran_isolated("a_missing_directory_has_no_scope") {
        return;
    }
    let (_temp, base) = sandbox();
    assert_eq!(scope(&base.join("missing")), Scope::None);
    // A file is not a directory either.
    let file = base.join("file");
    fs::write(&file, "").unwrap();
    assert_eq!(scope(&file), Scope::None);
    assert_eq!(scope(&file.join("below")), Scope::None);
}

#[test]
fn head_is_the_commit_and_branch() {
    if ran_isolated("head_is_the_commit_and_branch") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    let sha = git_output(&repo, &["rev-parse", "HEAD"]);
    let found = head(&repo).unwrap().unwrap();
    assert_eq!(found.sha, sha);
    assert_eq!(found.branch.as_deref(), Some("main"));
    // A subdirectory belongs to the same checkout.
    fs::create_dir(repo.join("sub")).unwrap();
    assert_eq!(head(&repo.join("sub")).unwrap().unwrap(), found);
    // A detached HEAD has a commit and no branch.
    git(&repo, &["checkout", "--detach"]);
    let detached = head(&repo).unwrap().unwrap();
    assert_eq!((detached.sha, detached.branch), (sha, None));
}

#[test]
fn a_branch_that_shares_its_name_with_a_tag_keeps_its_name() {
    if ran_isolated("a_branch_that_shares_its_name_with_a_tag_keeps_its_name") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    git(&repo, &["tag", "main"]);
    let found = head(&repo).unwrap().unwrap();
    assert_eq!(found.branch.as_deref(), Some("main"));
    // A HEAD that points outside the branches is on none.
    git(&repo, &["update-ref", "refs/other/place", "HEAD"]);
    git(&repo, &["symbolic-ref", "HEAD", "refs/other/place"]);
    assert_eq!(head(&repo).unwrap().unwrap().branch, None);
}

#[test]
fn head_is_none_without_a_commit_or_a_repository() {
    if ran_isolated("head_is_none_without_a_commit_or_a_repository") {
        return;
    }
    let (_temp, base) = sandbox();
    assert_eq!(head(&base).unwrap(), None);
    assert_eq!(head(&base.join("missing")).unwrap(), None);
    git(&base, &["init", "empty"]);
    assert_eq!(head(&base.join("empty")).unwrap(), None);
}

#[test]
fn a_commit_resolves_to_its_full_hash() {
    if ran_isolated("a_commit_resolves_to_its_full_hash") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    let sha = git_output(&repo, &["rev-parse", "HEAD"]);
    for rev in ["HEAD", "main", &sha[..8], &sha] {
        assert_eq!(
            resolve_commit(&repo, rev).unwrap().as_deref(),
            Some(sha.as_str()),
            "{rev}"
        );
    }
    // `^rev` excludes a commit and names none; a NUL cannot reach a program.
    for rev in ["nope", "--all", "-h", "", "^HEAD", "^main", "HE\0AD"] {
        assert_eq!(resolve_commit(&repo, rev).unwrap(), None, "{rev:?}");
    }
    assert_eq!(resolve_commit(&base.join("missing"), "HEAD").unwrap(), None);
    assert_eq!(resolve_commit(&base, "HEAD").unwrap(), None);
}

#[test]
fn worktrees_lists_the_root_and_the_linked_ones() {
    if ran_isolated("worktrees_lists_the_root_and_the_linked_ones") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    let first = base.join("first");
    let second = base.join("second");
    linked(&repo, &first);
    linked(&repo, &second);
    git(&repo, &["worktree", "lock", first.to_str().unwrap()]);
    let mut expected = vec![canonical(&repo), canonical(&first), canonical(&second)];
    expected.sort();
    let sorted = |dir: &Path| {
        let mut found = worktrees(dir).unwrap();
        found.sort();
        found
    };
    // From the root and from a linked worktree; a locked one is kept.
    assert_eq!(sorted(&repo), expected);
    assert_eq!(sorted(&second), expected);
}

#[test]
fn a_prunable_worktree_is_left_out() {
    if ran_isolated("a_prunable_worktree_is_left_out") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    let gone = base.join("gone");
    linked(&repo, &gone);
    fs::remove_dir_all(&gone).unwrap();
    assert_eq!(worktrees(&repo).unwrap(), vec![canonical(&repo)]);
}

#[test]
fn worktrees_names_the_root_checkout_of_a_submodule() {
    if ran_isolated("worktrees_names_the_root_checkout_of_a_submodule") {
        return;
    }
    let (_temp, base) = sandbox();
    let sub = submodule(&base);
    let other = base.join("linked");
    linked(&sub, &other);
    let expected = [canonical(&sub), canonical(&other)];
    assert_eq!(worktrees(&sub).unwrap(), expected);
    assert_eq!(worktrees(&other).unwrap(), expected);
}

#[test]
fn worktrees_of_a_separate_git_directory_names_the_checkout_when_it_is_known() {
    if ran_isolated("worktrees_of_a_separate_git_directory_names_the_checkout_when_it_is_known") {
        return;
    }
    let (_temp, base) = sandbox();
    let (main, other) = separate(&base);
    assert_eq!(
        worktrees(&main).unwrap(),
        [canonical(&main), canonical(&other)]
    );
    // Without `core.worktree` nothing records where the checkout is.
    assert_eq!(worktrees(&other).unwrap(), [canonical(&other)]);
    git(
        &base.join("gitdir"),
        &["config", "core.worktree", "../checkout"],
    );
    assert_eq!(
        worktrees(&other).unwrap(),
        [canonical(&main), canonical(&other)]
    );
}

#[test]
fn worktrees_of_a_bare_repository_keeps_its_directory() {
    if ran_isolated("worktrees_of_a_bare_repository_keeps_its_directory") {
        return;
    }
    let (_temp, base) = sandbox();
    repository(&base, "main");
    git(&base, &["clone", "--bare", "main", "dir/.git"]);
    let bare = base.join("dir/.git");
    let other = base.join("linked");
    linked(&bare, &other);
    // Git names it without the final `.git`.
    assert_eq!(
        worktrees(&other).unwrap(),
        [canonical(&base.join("dir")), canonical(&other)]
    );
}

#[test]
fn worktrees_is_empty_without_a_repository() {
    if ran_isolated("worktrees_is_empty_without_a_repository") {
        return;
    }
    let (_temp, base) = sandbox();
    assert!(worktrees(&base).unwrap().is_empty());
    assert!(worktrees(&base.join("missing")).unwrap().is_empty());
}

#[test]
fn the_directory_decides_the_repository_not_the_environment() {
    const NAME: &str = "the_directory_decides_the_repository_not_the_environment";
    const BASE: &str = "BELAY_GIT_TEST_BASE";
    let Some(base) = env::var_os(BASE).map(PathBuf::from) else {
        let (_temp, base) = sandbox();
        let other = repository(&base, "other");
        let own = repository(&base, "own");
        git(&own, &["commit", "--allow-empty", "-m", "second"]);
        linked(&own, &base.join("linked"));
        fs::create_dir(own.join("sub")).unwrap();
        let git_dir = other.join(".git");
        let variables = [
            (BASE, base.as_path()),
            ("GIT_DIR", &git_dir),
            ("GIT_WORK_TREE", &other),
            ("GIT_COMMON_DIR", &git_dir),
            ("GIT_INDEX_FILE", &git_dir.join("index")),
            ("GIT_OBJECT_DIRECTORY", &git_dir.join("objects")),
            ("GIT_CONFIG", &git_dir.join("config")),
        ];
        assert!(ran_with_env(NAME, &variables));
        return;
    };
    let own = base.join("own");
    let other = base.join("linked");
    assert_eq!(scope(&own.join("sub")), checkout(&own));
    assert_eq!(scope(&other), worktree(&own, &other));
    assert_eq!(scope(&base), Scope::None);
    let sha = git_output(&own, &["rev-parse", "HEAD"]);
    assert_eq!(head(&own).unwrap().unwrap().sha, sha);
    assert_eq!(resolve_commit(&own, "HEAD").unwrap(), Some(sha));
    assert_eq!(head(&base).unwrap(), None);
    let mut found = worktrees(&own).unwrap();
    found.sort();
    assert_eq!(found, [other, own]);
}

/// `error` is git's own refusal or failure, with a message that says `word`.
fn assert_failure<T: std::fmt::Debug>(result: Result<T, Error>, word: &str) {
    let error = result.unwrap_err();
    assert!(matches!(error, Error::Git { .. }), "{error:?}");
    assert_eq!(error.category(), Category::Unavailable);
    assert!(error.to_string().contains(word), "{error}");
}

#[test]
fn a_refusal_of_git_is_an_error() {
    const NAME: &str = "a_refusal_of_git_is_an_error";
    const BASE: &str = "BELAY_GIT_TEST_BASE";
    let Some(base) = env::var_os(BASE).map(PathBuf::from) else {
        let (_temp, base) = sandbox();
        repository(&base, "repo");
        // What `safe.directory` guards against, without a second user.
        let variables = [
            (BASE, base.as_path()),
            ("GIT_TEST_ASSUME_DIFFERENT_OWNER", Path::new("1")),
            ("GIT_CONFIG_NOSYSTEM", Path::new("1")),
        ];
        assert!(ran_with_env(NAME, &variables));
        return;
    };
    let repo = base.join("repo");
    assert_failure(detect(&repo), "safe.directory");
    assert_failure(head(&repo), "safe.directory");
    assert_failure(resolve_commit(&repo, "HEAD"), "safe.directory");
    assert_failure(worktrees(&repo), "safe.directory");
}

#[test]
fn a_git_that_only_fails_is_an_error() {
    const NAME: &str = "a_git_that_only_fails_is_an_error";
    const BASE: &str = "BELAY_GIT_TEST_BASE";
    let Some(base) = env::var_os(BASE).map(PathBuf::from) else {
        let (_temp, base) = sandbox();
        fake_git(&base, "exit 1");
        assert!(ran_with_env(NAME, &[(BASE, &base), ("PATH", &base)]));
        return;
    };
    assert_failure(detect(&base), "exit status");
    assert_failure(head(&base), "exit status");
    assert_failure(resolve_commit(&base, "HEAD"), "exit status");
    assert_failure(worktrees(&base), "exit status");
}

/// An executable `dir/git` that runs the shell commands of `body`.
fn fake_git(dir: &Path, body: &str) {
    let path = dir.join("git");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_git_older_than_2_31_is_named_as_the_cause() {
    const NAME: &str = "a_git_older_than_2_31_is_named_as_the_cause";
    const BASE: &str = "BELAY_GIT_TEST_BASE";
    let Some(base) = env::var_os(BASE).map(PathBuf::from) else {
        let (_temp, base) = sandbox();
        // An older git prints an option it does not know back as a line.
        fake_git(
            &base,
            r#"case "$*" in
*--path-format*) printf '%s\n' --path-format=absolute /r /r/.git .git ;;
*) printf 'false\ntrue\n' ;;
esac"#,
        );
        assert!(ran_with_env(NAME, &[(BASE, &base), ("PATH", &base)]));
        return;
    };
    assert_failure(detect(&base), "git 2.31 or later");
}

#[test]
fn a_link_to_a_repository_that_is_gone_is_an_error() {
    if ran_isolated("a_link_to_a_repository_that_is_gone_is_an_error") {
        return;
    }
    let (_temp, base) = sandbox();
    let main = repository(&base, "main");
    let other = base.join("linked");
    linked(&main, &other);
    fs::remove_dir_all(&main).unwrap();
    assert_failure(detect(&other), "valid repository");
    assert_failure(head(&other), "valid repository");
}

#[test]
fn the_language_of_git_does_not_matter() {
    const NAME: &str = "the_language_of_git_does_not_matter";
    let german = Path::new("de_DE.UTF-8");
    let variables = [("LANG", german), ("LC_ALL", german), ("LANGUAGE", german)];
    if ran_with_env(NAME, &variables) {
        return;
    }
    let (_temp, base) = sandbox();
    assert_eq!(scope(&base), Scope::None);
}

#[test]
fn an_unknown_revision_is_none_however_git_reports_it() {
    if ran_isolated("an_unknown_revision_is_none_however_git_reports_it") {
        return;
    }
    let (_temp, base) = sandbox();
    let repo = repository(&base, "repo");
    // Git dies on these instead of only exiting 1.
    for rev in ["HEAD@{10}", "HEAD:../../x"] {
        assert_eq!(resolve_commit(&repo, rev).unwrap(), None, "{rev}");
    }
}

#[test]
fn a_report_names_the_kind_and_the_paths() {
    let parts = |scope: Scope| {
        let report = scope.report();
        (report.kind, report.root, report.worktree)
    };
    let root = PathBuf::from("/repository");
    let other = PathBuf::from("/linked");
    assert_eq!(parts(Scope::None), ("none", None, None));
    assert_eq!(
        parts(Scope::Checkout { root: root.clone() }),
        ("checkout", Some("/repository".to_owned()), None)
    );
    assert_eq!(
        parts(Scope::Worktree {
            root,
            worktree: other
        }),
        (
            "worktree",
            Some("/repository".to_owned()),
            Some("/linked".to_owned())
        )
    );
}

#[test]
fn root_is_the_root_checkout_or_none() {
    let root = PathBuf::from("/repo");
    assert_eq!(Scope::None.root(), None);
    assert_eq!(
        Scope::Checkout { root: root.clone() }.root(),
        Some(root.as_path())
    );
    let worktree = Scope::Worktree {
        root: root.clone(),
        worktree: PathBuf::from("/repo-wt"),
    };
    assert_eq!(worktree.root(), Some(root.as_path()));
}

#[test]
fn a_missing_git_is_unavailable() {
    let (_temp, base) = sandbox();
    let empty = base.join("empty");
    let work = base.join("work");
    fs::create_dir(&empty).unwrap();
    fs::create_dir(&work).unwrap();
    if ran_with_env("a_missing_git_is_unavailable", &[("PATH", &empty)]) {
        return;
    }
    let error = detect(&work).unwrap_err();
    assert!(matches!(error, Error::Run { .. }), "{error:?}");
    assert_eq!(error.category(), Category::Unavailable);
}

#[test]
fn a_directory_that_cannot_be_looked_up_is_a_directory_error() {
    let (_temp, base) = sandbox();
    let locked = base.join("locked");
    let inside = locked.join("inside");
    fs::create_dir_all(&inside).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Root searches any directory, so the test has nothing to show.
    let searchable = fs::metadata(&inside).is_ok();
    let detected = detect(&inside);
    let at_head = head(&inside);
    let listed = worktrees(&inside);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if searchable {
        return;
    }
    for error in [
        detected.unwrap_err(),
        at_head.unwrap_err(),
        listed.unwrap_err(),
    ] {
        assert!(matches!(error, Error::Dir { .. }), "{error:?}");
        assert_eq!(error.category(), Category::Storage);
    }
}

#[test]
fn a_directory_without_execute_permission_is_a_directory_error() {
    let (_temp, base) = sandbox();
    let locked = base.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Root enters any directory, so the test has nothing to show.
    let enterable = fs::metadata(locked.join(".")).is_ok();
    let result = detect(&locked);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if enterable {
        return;
    }
    let error = result.unwrap_err();
    assert!(matches!(error, Error::Dir { .. }), "{error:?}");
    assert_eq!(error.category(), Category::Storage);
}
