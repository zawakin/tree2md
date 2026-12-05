mod fixtures;

use fixtures::{p, run_tree2md, FixtureBuilder};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

const DAY: i64 = 86_400;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// Run git in `dir`, isolated from the user's and system git config, with
/// author and committer dated `days_ago` days back.
fn git(dir: &Path, days_ago: i64, args: &[&str]) {
    let date = format!("{} +0000", now() - days_ago * DAY);
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Write `content` to each of `paths` and commit them together.
fn commit(root: &Path, days_ago: i64, paths: &[&str], content: &str) {
    for path in paths {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }
    let mut add = vec!["add", "--"];
    add.extend_from_slice(paths);
    git(root, days_ago, &add);
    git(root, days_ago, &["commit", "-q", "-m", "edit"]);
}

/// A repository whose files were added 200 days ago, outside the default
/// 90-day window. Since then `src/hot.rs` changed 3 times (10 days ago) and
/// `src/warm.rs` once (5 days ago); `src/cold.rs` was not touched.
fn repo() -> (TempDir, PathBuf) {
    let (tmp, root) = FixtureBuilder::new()
        .file("src/hot.rs", "fn hot() {}\n")
        .file("src/warm.rs", "fn warm() {}\n")
        .file("src/cold.rs", "fn cold() {}\n")
        .build();
    git(&root, 200, &["init", "-q"]);
    git(&root, 200, &["add", "."]);
    git(&root, 200, &["commit", "-q", "-m", "initial"]);
    for i in 1..=3 {
        commit(
            &root,
            10,
            &["src/hot.rs"],
            &format!("fn hot() {{ {} }}\n", i),
        );
    }
    commit(&root, 5, &["src/warm.rs"], "fn warm() { 1 }\n");
    (tmp, root)
}

fn run_ok(args: &[String]) -> (String, String) {
    let (stdout, stderr, success) = run_tree2md(args);
    assert!(success, "tree2md failed: {}", stderr);
    (stdout, stderr)
}

#[test]
fn hot_annotates_changed_files_with_their_commit_count() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(out.contains("hot.rs  (1 lines, 3 commits/90d)"), "{}", out);
    assert!(out.contains("warm.rs  (1 lines, 1 commit/90d)"), "{}", out);
    // Changed only before the window: no annotation.
    assert!(out.contains("cold.rs  (1 lines)\n"), "{}", out);
}

#[test]
fn hot_spots_section_ranks_the_most_changed_files_first() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(
        out.contains(
            "**Hot spots** (commits in the last 90d):\n1. src/hot.rs: 3 commits, +3/-3, 10d ago\n2. src/warm.rs: 1 commit, +1/-1, 5d ago\n"
        ),
        "{}",
        out
    );
    assert!(!out.contains("src/cold.rs:"), "{}", out);
}

#[test]
fn hot_since_sets_the_window_and_implies_hot() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root), "--hot-since".into(), "1y".into()]);

    // The initial commit is now inside the window.
    assert!(out.contains("hot.rs  (1 lines, 4 commits/1y)"), "{}", out);
    assert!(out.contains("cold.rs  (1 lines, 1 commit/1y)"), "{}", out);
    assert!(out.contains("**Hot spots** (commits in the last 1y):"));

    let (out, _) = run_ok(&[p(&root), "--hot-since".into(), "1w".into()]);
    assert!(out.contains("hot.rs  (1 lines)\n"), "{}", out);
    assert!(out.contains("warm.rs  (1 lines, 1 commit/1w)"), "{}", out);
}

#[test]
fn without_hot_the_output_has_no_history() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root)]);

    assert!(!out.contains("commit"), "{}", out);
    assert!(!out.contains("Hot spots"), "{}", out);
}

#[test]
fn hot_ignores_lockfiles_and_changelogs() {
    let (_tmp, root) = repo();
    for _ in 0..3 {
        commit(
            &root,
            1,
            &["Cargo.lock", "CHANGELOG.md", "web/package-lock.json"],
            &format!("{}\n", rand_line()),
        );
    }
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    for line in out.lines() {
        if line.contains("Cargo.lock") || line.contains("CHANGELOG") || line.contains("lock.json") {
            assert!(!line.contains("commit"), "noise file ranked: {}", line);
        }
    }
    assert!(out.contains("1. src/hot.rs: 3 commits"), "{}", out);
}

#[test]
fn hot_skips_bulk_commits() {
    let (_tmp, root) = repo();
    let paths: Vec<String> = (0..51).map(|i| format!("gen/f{}.txt", i)).collect();
    let paths: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
    commit(&root, 1, &paths, "generated\n");
    commit(&root, 1, &["gen/f0.txt"], "edited\n");

    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(
        out.contains(
            "**Hot spots** (commits in the last 90d; skipped 1 bulk commit of over 50 files):"
        ),
        "{}",
        out
    );
    // Only the ordinary commit counts for f0; the rest were only in the bulk one.
    assert!(out.contains("f0.txt  (1 lines, 1 commit/90d)"), "{}", out);
    assert!(out.contains("f1.txt  (1 lines)\n"), "{}", out);
}

#[test]
fn hot_never_lists_files_hidden_by_the_safety_filter() {
    let (_tmp, root) = repo();
    for i in 0..5 {
        commit(
            &root,
            1,
            &[".env", "config/.env.local"],
            &format!("KEY={}\n", i),
        );
    }
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(!out.contains(".env"), "{}", out);
    assert!(out.contains("1. src/hot.rs: 3 commits"), "{}", out);
}

#[test]
fn hot_on_a_subdirectory_uses_paths_relative_to_it() {
    let (_tmp, root) = repo();
    commit(&root, 1, &["docs/guide.md"], "# Guide\n");
    let (out, _) = run_ok(&[p(root.join("src")), "--hot".into()]);

    assert!(out.contains("1. hot.rs: 3 commits"), "{}", out);
    assert!(out.contains("2. warm.rs: 1 commit"), "{}", out);
    assert!(!out.contains("guide.md"), "{}", out);
}

#[test]
fn hot_outside_a_git_repository_warns_and_still_renders() {
    let (_tmp, root) = FixtureBuilder::new()
        .file("main.rs", "fn main() {}\n")
        .build();
    let (out, err) = run_ok(&[p(&root), "--hot".into()]);

    assert!(err.contains("Warning: --hot:"), "{}", err);
    assert!(err.contains("hot spots skipped"), "{}", err);
    assert!(out.contains("main.rs  (1 lines)"), "{}", out);
    assert!(!out.contains("Hot spots"), "{}", out);
}

#[test]
fn hot_since_rejects_an_invalid_window() {
    for bad in ["3x", "0d", "90"] {
        let (_, err, success) = run_tree2md([".", "--hot-since", bad]);
        assert!(!success, "--hot-since {} should fail", bad);
        assert!(err.contains("--hot-since"), "--hot-since {}: {}", bad, err);
    }
}

#[test]
fn stats_off_keeps_annotations_but_drops_the_section() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root), "--hot".into(), "--stats".into(), "off".into()]);

    assert!(out.contains("hot.rs  (1 lines, 3 commits/90d)"), "{}", out);
    assert!(!out.contains("Hot spots"), "{}", out);
}

#[test]
fn hot_flags_are_documented_in_help() {
    let (short, _, _) = run_tree2md(["-h"]);
    assert!(short.contains("--hot"), "{}", short);

    let (long, _, _) = run_tree2md(["--help"]);
    assert!(long.contains("--hot-since"), "{}", long);
    assert!(long.contains("HOT SPOTS:"), "{}", long);
}

/// A line that differs between calls, so each commit has a real change.
fn rand_line() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("line {}", N.fetch_add(1, Ordering::Relaxed))
}
