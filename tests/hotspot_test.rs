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
    git_as(dir, days_ago, "test@example.com", args);
}

/// Like `git`, committing as `author` (an email).
fn git_as(dir: &Path, days_ago: i64, author: &str, args: &[&str]) {
    let date = format!("{} +0000", now() - days_ago * DAY);
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", author)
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
            "**Hot spots** (commits in the last 90d):\n1. src/hot.rs: 3 commits, 1 author, +3/-3, 10d ago\n2. src/warm.rs: 1 commit, 1 author, +1/-1, 5d ago\n"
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
    for flag in ["--hot-since", "--hot-top", "--hot-metric", "--sort"] {
        assert!(long.contains(flag), "{} missing:\n{}", flag, long);
    }
    assert!(long.contains("HOT SPOTS:"), "{}", long);
}

#[test]
fn directories_count_each_commit_beneath_them_once() {
    let (_tmp, root) = repo();
    // One commit touching two files under src/ counts once for src/.
    commit(&root, 2, &["src/hot.rs", "src/warm.rs"], "fn both() {}\n");
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(
        out.contains("├── src/  (5 commits/90d)\n") || out.contains("└── src/  (5 commits/90d)\n"),
        "{}",
        out
    );
}

#[test]
fn depth_limit_still_counts_and_ranks_deeper_files() {
    let (_tmp, root) = repo();
    let (out, _) = run_ok(&[p(&root), "--hot".into(), "-L".into(), "1".into()]);

    // src/ is shown without its files, but its total and the ranking cover them.
    assert!(out.contains("src/  (4 commits/90d)"), "{}", out);
    assert!(!out.contains("hot.rs  ("), "{}", out);
    assert!(out.contains("1. src/hot.rs: 3 commits"), "{}", out);
}

#[test]
fn depth_limit_keeps_filtered_files_out_of_totals() {
    let (_tmp, root) = repo();
    for i in 0..5 {
        commit(&root, 1, &["src/.env"], &format!("KEY={}\n", i));
    }
    let (out, _) = run_ok(&[p(&root), "--hot".into(), "-L".into(), "1".into()]);

    assert!(out.contains("src/  (4 commits/90d)"), "{}", out);
    assert!(!out.contains(".env"), "{}", out);
}

#[test]
fn depth_limit_works_with_paths_from_stdin() {
    let (_tmp, root) = repo();
    let out = Command::new(assert_cmd::cargo::cargo_bin("tree2md"))
        .current_dir(&root)
        .args([".", "--paths-from", "-", "-L", "1", "--hot"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"src/hot.rs\n")?;
            child.wait_with_output()
        })
        .expect("run tree2md");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = String::from_utf8_lossy(&out.stdout);

    // The walk without the depth limit reuses the list read from stdin: had
    // it read stdin again (now empty), nothing would be ranked.
    assert!(
        out.contains("**Hot spots** (commits in the last 90d):\n1. src/hot.rs: 3 commits"),
        "{}",
        out
    );
    assert!(!out.contains("warm.rs"), "{}", out);
}

#[test]
fn sort_hot_orders_hottest_first_and_implies_hot() {
    let (_tmp, root) = repo();
    commit(&root, 1, &["docs/guide.md"], "# Guide\n");
    let (out, _) = run_ok(&[p(&root), "--sort".into(), "hot".into()]);

    let pos = |needle: &str| {
        out.find(needle)
            .unwrap_or_else(|| panic!("{} missing:\n{}", needle, out))
    };
    assert!(pos("src/") < pos("docs/"), "{}", out);
    assert!(pos("hot.rs  (") < pos("warm.rs  ("), "{}", out);
    assert!(pos("warm.rs  (") < pos("cold.rs  ("), "{}", out);
}

#[test]
fn hot_top_shows_only_the_hottest_files() {
    let (_tmp, root) = repo();
    commit(&root, 1, &["docs/guide.md"], "# Guide\n");
    let (out, _) = run_ok(&[p(&root), "--hot-top".into(), "1".into()]);

    assert!(out.contains("hot.rs  (1 lines, 3 commits/90d)"), "{}", out);
    for gone in ["warm.rs", "cold.rs", "docs/", "guide.md"] {
        assert!(!out.contains(gone), "{} should be pruned:\n{}", gone, out);
    }
    assert!(out.contains("1. src/hot.rs"), "{}", out);
    assert!(!out.contains("2. "), "{}", out);
}

#[test]
fn hot_metric_changes_the_ranking() {
    let (_tmp, root) = repo();
    let big: String = (0..40).map(|i| format!("line {}\n", i)).collect();
    commit(&root, 1, &["src/big.rs"], &big);

    let (out, _) = run_ok(&[p(&root), "--hot".into()]);
    assert!(out.contains("1. src/hot.rs"), "{}", out);

    let (out, _) = run_ok(&[p(&root), "--hot-metric".into(), "churn".into()]);
    assert!(
        out.contains("**Hot spots** (last 90d, by lines changed):\n1. src/big.rs: 1 commit, 1 author, +40/-0, 1d ago\n"),
        "{}",
        out
    );

    let (out, _) = run_ok(&[p(&root), "--hot-metric".into(), "risk".into()]);
    assert!(
        out.contains("1. src/big.rs: 1 commit, 1 author, +40/-0, 40 lines, 1d ago"),
        "{}",
        out
    );

    let (out, _) = run_ok(&[p(&root), "--hot-metric".into(), "recency".into()]);
    // warm.rs (5 days ago) outweighs nothing; hot.rs has three commits 10 days ago.
    assert!(out.contains("by recency"), "{}", out);
    assert!(
        out.contains("1. src/hot.rs: 3 commits, 1 author, +3/-3, score "),
        "{}",
        out
    );
}

#[test]
fn hot_options_reject_invalid_values() {
    for args in [
        ["--hot-top", "0"],
        ["--hot-top", "x"],
        ["--hot-metric", "size"],
        ["--sort", "size"],
    ] {
        let (_, err, success) = run_tree2md(["."].into_iter().chain(args));
        assert!(!success, "{:?} should fail", args);
        assert!(err.contains(args[0]), "{:?}: {}", args, err);
    }
}

#[test]
fn history_follows_a_renamed_file() {
    let (_tmp, root) = repo();
    git(&root, 1, &["mv", "src/hot.rs", "src/renamed.rs"]);
    git(&root, 1, &["commit", "-q", "-m", "rename"]);
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    // The three edits made as hot.rs, plus the rename itself.
    assert!(
        out.contains("renamed.rs  (1 lines, 4 commits/90d)"),
        "{}",
        out
    );
    assert!(out.contains("1. src/renamed.rs: 4 commits"), "{}", out);
    assert!(!out.contains("hot.rs"), "{}", out);
}

#[test]
fn ranking_counts_distinct_authors() {
    let (_tmp, root) = repo();
    fs::write(root.join("src/hot.rs"), "fn hot() { 4 }\n").unwrap();
    git_as(
        &root,
        1,
        "other@example.com",
        &["commit", "-q", "-am", "edit"],
    );
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(
        out.contains("1. src/hot.rs: 4 commits, 2 authors, "),
        "{}",
        out
    );
    assert!(
        out.contains("2. src/warm.rs: 1 commit, 1 author, "),
        "{}",
        out
    );
    assert!(!out.contains("example.com"), "{}", out);
}

#[test]
fn max_chars_gives_hot_files_more_of_the_budget() {
    let lines: String = (1..=20).map(|i| format!("line {:02}\n", i)).collect();
    let (_tmp, root) = FixtureBuilder::new()
        .file("a_cold.txt", &lines)
        .file("b_hot.txt", "")
        .build();
    git(&root, 200, &["init", "-q"]);
    git(&root, 200, &["add", "."]);
    git(&root, 200, &["commit", "-q", "-m", "initial"]);
    // 7 commits: weight 1 + log2(8) = 4, against 1 for the unchanged file.
    for i in 1..=7 {
        let body = if i == 7 {
            lines.clone()
        } else {
            format!("draft {}\n", i)
        };
        commit(&root, 2, &["b_hot.txt"], &body);
    }
    let args = |hot: bool| {
        let mut a = vec![p(&root), "-c".into(), "--max-chars".into(), "100".into()];
        if hot {
            a.push("--hot".into());
        }
        a
    };

    let (out, _) = run_ok(&args(true));
    assert!(out.contains("line 08\n... (12 lines omitted)"), "{}", out);
    assert!(out.contains("line 02\n... (18 lines omitted)"), "{}", out);

    // Without --hot both files get the same share.
    let (out, _) = run_ok(&args(false));
    assert_eq!(out.matches("... (14 lines omitted)").count(), 2, "{}", out);
}

#[test]
fn files_over_the_diff_size_limit_count_commits_but_not_lines() {
    // Over 1 MiB, git does not diff the file: diffing large generated files
    // is what made `--hot` slow on big repositories.
    let big = |tag: &str| -> String {
        (0..100_000)
            .map(|i| format!("{} line {:06}\n", tag, i))
            .collect()
    };
    assert!(big("a").len() > 1024 * 1024);
    let (_tmp, root) = repo();
    commit(&root, 2, &["gen/big.json"], &big("a"));
    commit(&root, 1, &["gen/big.json"], &big("b"));
    let (out, _) = run_ok(&[p(&root), "--hot".into()]);

    assert!(
        out.contains("src/hot.rs: 3 commits, 1 author, +3/-3"),
        "{}",
        out
    );
    assert!(
        out.contains("gen/big.json: 2 commits, 1 author, +0/-0"),
        "{}",
        out
    );
}

/// A line that differs between calls, so each commit has a real change.
fn rand_line() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    format!("line {}", N.fetch_add(1, Ordering::Relaxed))
}
