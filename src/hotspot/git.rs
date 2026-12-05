//! Reading change history from `git log`.

use super::{is_noise, BULK_COMMIT_FILES};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A counted commit (inside the window, not a bulk commit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommitMeta {
    /// Committer time, in Unix seconds.
    pub time: i64,
}

/// The counted commits that touched one file, and the lines they changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileLog {
    /// Indices into `Log::commits`.
    pub commits: Vec<u32>,
    pub added: u64,
    pub deleted: u64,
}

/// Parsed `git log`: counted commits and, per file, which of them touched it.
#[derive(Debug, Default)]
pub struct Log {
    pub commits: Vec<CommitMeta>,
    pub files: HashMap<PathBuf, FileLog>,
    /// Commits left out because they touched more than `BULK_COMMIT_FILES` files.
    pub skipped_bulk: usize,
}

/// Read the change history of `dir` within the last `days` days.
///
/// Fails when `dir` is not a directory in a git work tree, when git is
/// missing, or when the repository has no commits yet. Returns the log and
/// whether the repository is a shallow clone.
pub fn read_log(dir: &Path, days: u32) -> Result<(Log, bool), String> {
    if !dir.is_dir() {
        return Err("the target is not a directory".to_string());
    }
    let output = git(dir)
        .args([
            "log",
            "--no-merges",
            "--no-renames",
            "--no-color",
            "--no-textconv",
            "--no-ext-diff",
            "--numstat",
            "-z",
            "--relative",
            "--format=%x01%ct",
        ])
        .arg(format!("--since={}.days.ago", days))
        .args(["--", "."])
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "git was not found".to_string(),
            _ => format!("could not run git: {}", e),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().trim_start_matches("fatal: ").to_string())
            .unwrap_or_else(|| format!("git log exited with {}", output.status));
        return Err(reason);
    }
    Ok((parse_log(&output.stdout), is_shallow(dir)))
}

/// A git command in `dir` that ignores user settings which would change
/// `git log`'s output: signatures printed into it, or `--follow` applied to
/// the single `.` pathspec.
fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["-c", "log.showSignature=false", "-c", "log.follow=false"])
        .stdin(Stdio::null());
    cmd
}

fn is_shallow(dir: &Path) -> bool {
    git(dir)
        .args(["rev-parse", "--is-shallow-repository"])
        .output()
        .map(|o| o.status.success() && o.stdout.trim_ascii() == b"true")
        .unwrap_or(false)
}

/// Parse `git log --numstat -z --format=%x01%ct` output.
///
/// The output is a NUL-separated token stream: a commit header `\x01<time>`
/// followed by one `<added>\t<deleted>\t<path>` token per file (the first one
/// prefixed by a newline). Binary files report `-` for both counts.
pub fn parse_log(out: &[u8]) -> Log {
    let mut log = Log::default();
    let mut commit: Option<Commit> = None;

    for token in out.split(|b| *b == 0) {
        if let Some(header) = token.strip_prefix(b"\x01") {
            if let Some(done) = commit.take() {
                log.record(done);
            }
            let time = std::str::from_utf8(header)
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            commit = Some(Commit {
                time,
                entries: Vec::new(),
            });
            continue;
        }
        let token = token.strip_prefix(b"\n").unwrap_or(token);
        if let (Some(commit), Some(entry)) = (commit.as_mut(), parse_numstat(token)) {
            commit.entries.push(entry);
        }
    }
    if let Some(done) = commit {
        log.record(done);
    }
    log
}

/// One commit of the log: its committer time and `(path, added, deleted)` per file.
struct Commit {
    time: i64,
    entries: Vec<(PathBuf, u64, u64)>,
}

impl Log {
    fn record(&mut self, commit: Commit) {
        if commit.entries.len() > BULK_COMMIT_FILES {
            self.skipped_bulk += 1;
            return;
        }
        let entries: Vec<_> = commit
            .entries
            .into_iter()
            .filter(|(path, _, _)| !is_noise(path))
            .collect();
        if entries.is_empty() {
            return;
        }
        let id = self.commits.len() as u32;
        self.commits.push(CommitMeta { time: commit.time });
        for (path, added, deleted) in entries {
            let file = self.files.entry(path).or_default();
            // A path listed twice in one commit still counts the commit once.
            if file.commits.last() != Some(&id) {
                file.commits.push(id);
            }
            file.added += added;
            file.deleted += deleted;
        }
    }
}

fn parse_numstat(token: &[u8]) -> Option<(PathBuf, u64, u64)> {
    let mut parts = token.splitn(3, |b| *b == b'\t');
    let added = parts.next()?;
    let deleted = parts.next()?;
    let path = parts.next().filter(|p| !p.is_empty())?;
    // `-` marks a binary file: it changed, but has no line counts.
    let count = |field: &[u8]| std::str::from_utf8(field).ok()?.parse::<u64>().ok();
    let path = PathBuf::from(std::str::from_utf8(path).ok()?);
    Some((path, count(added).unwrap_or(0), count(deleted).unwrap_or(0)))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Build `git log` output: per commit, its time and numstat entries.
    pub fn log_bytes(commits: &[(i64, &[&str])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (time, entries) in commits {
            out.extend_from_slice(format!("\x01{}\0\n", time).as_bytes());
            // Only the first entry of a commit follows a newline.
            for entry in entries.iter() {
                out.extend_from_slice(entry.as_bytes());
                out.push(0);
            }
        }
        out
    }

    fn file<'a>(log: &'a Log, path: &str) -> &'a FileLog {
        &log.files[Path::new(path)]
    }

    #[test]
    fn parse_log_records_commits_per_file() {
        let log = parse_log(&log_bytes(&[
            (300, &["5\t2\tsrc/a.rs", "1\t0\tsrc/b.rs"]),
            (200, &["3\t3\tsrc/a.rs"]),
            (100, &["-\t-\tlogo.png"]),
        ]));
        assert_eq!(log.skipped_bulk, 0);
        assert_eq!(
            log.commits.iter().map(|c| c.time).collect::<Vec<_>>(),
            [300, 200, 100]
        );

        let a = file(&log, "src/a.rs");
        assert_eq!(
            (a.commits.as_slice(), a.added, a.deleted),
            (&[0, 1][..], 8, 5)
        );
        assert_eq!(file(&log, "src/b.rs").commits, [0]);
        let logo = file(&log, "logo.png");
        assert_eq!((logo.commits.as_slice(), logo.added), (&[2][..], 0));
    }

    #[test]
    fn parse_log_keeps_tabs_in_paths() {
        let log = parse_log(&log_bytes(&[(1, &["1\t1\tweird\tname.txt"])]));
        assert!(log.files.contains_key(Path::new("weird\tname.txt")));
    }

    #[test]
    fn parse_log_skips_bulk_commits() {
        let bulk: Vec<String> = (0..=BULK_COMMIT_FILES)
            .map(|i| format!("1\t1\tf{}.rs", i))
            .collect();
        let bulk: Vec<&str> = bulk.iter().map(|s| s.as_str()).collect();
        let log = parse_log(&log_bytes(&[(2, &bulk), (1, &["1\t0\tf0.rs"])]));
        assert_eq!(log.skipped_bulk, 1);
        assert_eq!(log.commits.len(), 1);
        assert_eq!(file(&log, "f0.rs").commits, [0]);
        assert!(!log.files.contains_key(Path::new("f1.rs")));
    }

    #[test]
    fn parse_log_ignores_noise_files() {
        let log = parse_log(&log_bytes(&[
            (
                2,
                &[
                    "1\t1\tCargo.lock",
                    "1\t1\tweb/package-lock.json",
                    "1\t1\tCHANGELOG.md",
                    "1\t1\tsrc/main.rs",
                ],
            ),
            // A commit that only touched noise files is not counted at all.
            (1, &["1\t1\tCargo.lock"]),
        ]));
        assert_eq!(log.files.len(), 1);
        assert!(log.files.contains_key(Path::new("src/main.rs")));
        assert_eq!(log.commits.len(), 1);
    }

    #[test]
    fn parse_log_handles_empty_output() {
        let log = parse_log(b"");
        assert!(log.files.is_empty());
        assert!(log.commits.is_empty());
    }
}
