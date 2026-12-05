# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.14.1] - 2026-12-05

### Fixed
- `--hot` is much faster in repositories with large changing files. Counting lines changed meant diffing every changed file of every commit, and large generated files dominated that: in a repository with a 14 MB generated JSON that changed by ~200,000 lines per commit, `--hot` took 22.7 s; it now takes 1.4 s. Files over 1 MiB are no longer diffed: like binary files, they count their commits but not lines changed.

## [0.14.0] - 2026-12-05

### Added
- Directories now show hot spot totals too: `src/  (21 commits/90d)` counts the commits that touched anything beneath the directory (each commit once). With `-L`, directories at the depth limit still report their hidden contents, and the "Hot spots" ranking lists files below the limit; previously both stopped at the depth limit. The filters still decide which files count. In the terminal the ten hottest directories are marked with 🔥 like files.
- `--hot-top N` shows only the N hottest files and the directories leading to them; with `-c` only their contents are included.
- `--sort hot` orders each directory's entries hottest first (directories still before files).
- `--hot-metric {commits,recency,churn,risk}` chooses what makes a file hot for the ranking, the 🔥 marks, `--hot-top` and `--sort hot`: number of commits (default), commits weighted by age (half-life 30 days), lines changed, or lines changed × file size.
- `--hot-top`, `--sort hot` and `--hot-metric` imply `--hot`.
- With `--hot`, `-c --max-chars` (head mode) gives files that changed more a larger share of the budget: a file keeps `1 + log2(1 + commits)` times the lines of an unchanged one.
- The "Hot spots" ranking shows how many authors changed each file (counted by email, respecting `.mailmap`; emails are not printed).

### Changed
- Hot spot history follows renames: commits made before a file was renamed now count toward its current name, including renames inside skipped bulk commits (a moved directory). Previously a rename started the file's history over.

### Security
- Releases are published to crates.io with trusted publishing: the release workflow exchanges its GitHub OIDC token for a crates.io token valid for that job only, instead of using a long-lived API token stored in the repository.

## [0.13.0] - 2026-12-05

### Added
- `--hot` shows the hot spots of a git repository: each file that changed within the window is annotated with its commit count (`main.rs  (140 lines, 3 commits/90d)`), and a "Hot spots" section after the stats ranks the ten most changed files with lines added/removed and the age of the last change. In the terminal those ten files are marked with 🔥 in the tree. `--hot-since SPAN` sets the window (`30d`, `12w`, `6m`, `1y`; default `90d`) and implies `--hot`. Only files shown in the tree are counted, so filters and the safety preset apply. Lockfiles, changelogs, merge commits and commits touching more than 50 files are left out. Outside a git repository the tree is shown with a warning.

## [0.12.1] - 2026-10-26

### Security
- The safety filter now excludes secret files at any depth. Only a root-level `.env` / `.env.*` was excluded, so files such as `apps/web/.env` or `backend/.env.local` were listed and, with `-c`, printed in full into AI context. Also excluded by default now: common credential files — `.envrc`, `.npmrc`, `.pypirc`, `.netrc` / `_netrc`, `.git-credentials`, `.docker/config.json`, `.kube/config` / `kubeconfig`, `*.tfstate`, `.pgpass`, `.my.cnf`, `*.ppk`, `.gnupg/` — and PHP / web-hosting secrets: Composer `auth.json`, `wp-config.php`, `.htpasswd`. `.DS_Store`, `Thumbs.db` and `desktop.ini` are now excluded at any depth too. Use `-I` to include a specific file, or `--unsafe` to disable the filter. If you have run `tree2md -c` on a tree with such files and shared the output, consider rotating the secrets in them.
- Release archives come with signed build provenance attestations; verify a download with `gh attestation verify <archive> --repo zawakin/tree2md`.

### Fixed
- Large trees with many directories no longer take quadratic time to assemble. Building the tree scanned every collected node once per directory, so a repository with 16,000 directories / 80,000 files took ~74 s; it now takes ~4 s (I/O-bound). Generic includes such as `-I '*.rs'` were hit too, because every directory is collected before empty ones are dropped: 10 matching files in that same tree took ~9.5 s and now take ~0.7 s.
- Excluded directories are no longer read. Pruning decisions (`-I`/`-X`, gitignore, safety preset, nested repositories, `.git`) only skipped the entries beneath a directory while the walker still descended into it, so `target/`, `node_modules/` and `.git/` were read in full on every run. Pruning now happens inside the walker: in this repository `tree2md -I 'src/**' --use-gitignore never .` went from 0.10 s to 0.009 s (same as `tree2md src`), and the time no longer grows with the size of excluded directories.
- Nested `.gitignore` files are no longer collected by a separate scan of the whole tree. That pre-scan ran whenever gitignore was respected (the default inside a repository) and ignored `-L`, `-I`, gitignore and the safety preset, so even `tree2md -L 1` read every directory. Each directory's `.gitignore` is now loaded when the walk enters it; in this repository `tree2md -L 1 .` went from 0.084 s to 0.008 s.
- With `-l` / `--follow-links`, a `.gitignore` inside a followed directory now applies to the entries shown beneath the link path, the same as for a real directory. Previously such files were skipped, so a link to a directory inside the scanned root showed files that the same directory's `.gitignore` hid at its real path. `-I` still overrides it.
- Fewer filesystem calls per entry. With a relative target — including the default `.` — every entry was matched by canonicalizing both it and the root, plus once more to store its path; without `--follow-links` these paths are now derived from the canonical root instead. `tree2md` on a mid-sized repository (~2,700 entries) went from 0.18 s to 0.10 s, and a ~100,000-file tree from 6.0 s to 2.2 s; absolute targets gain ~1.2–1.5x.
- The "By type" stats list is now stable across runs. File types with equal counts followed HashMap iteration order, so both their order and which ones made the top-8 cut changed from run to run, making the output non-reproducible (e.g. in diffs or AI context snapshots). Ties are now ordered by name.

## [0.12.0] - 2026-08-25

### Added
- `--paths-from FILE` and `--files0-from FILE` (`-` = stdin) restrict the tree to an explicit list of paths — newline- or NUL-separated, no glob interpretation. This is the extension point for selections tree2md can't express itself: compute the set with `find`, `fd`, `git ls-files`, `jq`, … and pipe it in. Entries are resolved relative to the current directory (as those tools print them) and re-based onto `TARGET`; a listed directory includes everything beneath it, ancestor directories are shown automatically, and explicitly listed paths override gitignore/safety filters. `-I`/`-X` rules still apply on top with last-match-wins, so `--paths-from list -X build` prunes `build/` inside listed directories.

## [0.11.0] - 2026-06-30

### Added
- `-l` / `--follow-links` opt-in flag to follow symbolic links. By default symlinks are still skipped entirely (unchanged). When enabled, symlinked files and directories are traversed and shown under their *logical* link path, including links whose targets resolve outside the scanned root — the common case for shared/vendored directories. Symlink cycles are detected and terminate safely. Note: with `-c`, following a link reads the target's real content, so escaping links can pull in out-of-tree files; name-based safety filters still apply.

### Changed
- `-h` now prints a tightened, single-screen help summary, and usage errors are followed by a short block of runnable next commands so a failed invocation points straight at the fix.

## [0.10.2] - 2026-05-16

### Fixed
- `-I path/to/dir` and `-I path/to/dir/` now include the contents of that directory. Previously the pattern was left as a literal path that only matched the directory entry itself, so the output was empty. A path-shaped pattern whose last segment looks like a bare directory name (no `.`, no glob metacharacter) now has `/**` appended automatically, mirroring the behaviour of the bare-name form (`-I dir` → `**/dir/**`).

## [0.10.1] - 2026-05-16

### Fixed
- `-I` / `-X` patterns containing non-ASCII characters (e.g. Japanese directory names) silently matched nothing in v0.10.0. Both `fix_double_star` and `brace_expand` iterated over `bytes()` and re-encoded each UTF-8 continuation byte as its own `char`, garbling the pattern. Both now iterate by `char` and slice only at ASCII boundaries.
- `tree2md --version` now reports the actual crate version. A stale hard-coded constant in `src/cli.rs` had been printing `0.9.2` regardless of the released version. The constant is now sourced from `CARGO_PKG_VERSION` so it stays in sync automatically.

## [0.10.0] - 2026-05-16

### Changed (breaking)
- `-I` and `-X` are now evaluated in argv order with **last-match-wins** semantics. The previous rule "path-specific `-I` overrides `-X`" silently dropped excludes after an include and is removed. For example, `-I "projects/foo/**" -X build` now correctly prunes `projects/foo/build/`. To recreate the old "include carves out an excluded subtree" behaviour, write the carve-out after the exclude: `-X vendor -I "vendor/**/*.py"`.

### Fixed
- `**.ext` patterns (no slash before `**`) are now silently normalized to `**/*.ext`. Previously `-X **.test.ts` matched nothing and the user had to know the globset quirk.
- `-X build` (and any bare `-X NAME`) now actually prunes the directory even when used together with a path-specific `-I` like `-I "projects/foo/**"`.
- Brace patterns like `-I "packages/foo-{a,b}/**/*.ts"` correctly keep their ancestor directories alive for traversal.

### Internal
- Filter logic moved to `src/domain/filter/` and is now driven by a single ordered rule list (`FilterRule`), making the matching engine straightforward to test and reason about.

## [0.9.4] - 2026-02-26

### Fixed
- Prune nested git repositories, worktrees, and submodules — directories containing a `.git` entry are now automatically excluded as separate repository boundaries
- Support `.git/info/exclude` patterns for per-repo local excludes

### Improved
- Make `--max-chars` explicit in help and README

## [0.9.3] - 2026-02-25

### Fixed
- Normalize trailing slash in `-I`/`-X` patterns — `hoge/` and `hoge` now behave identically
- Gitignore/safety now always prune directories before generic include patterns, matching `rg`/`fd` semantics — `-I src` no longer traverses into gitignored directories like `target/`

## [0.9.2] - 2026-02-25

### Fixed
- Support nested `.gitignore` files in subdirectories — previously only root-level `.gitignore` was respected (#22)
- Auto-detection now walks up parent directories to find `.git`, so `tree2md src/` inside a repo correctly respects `.gitignore`
- Check `~/.config/git/ignore` (Git 2.20+ default) before legacy `~/.gitignore` for global gitignore

## [0.9.1] - 2026-02-25

### Fixed
- Correct `-I`/`-X` priority and wildcard pattern bugs (#19)

### Changed
- Migrate release process from command to skill (#20)

## [0.9.0] - 2026-02-25

### Breaking Changes
- **Removed HTML and Markdown renderers** — Removed `src/render/html.rs`, `src/render/markdown.rs`, `src/output/html_tree.rs`, `src/output/links.rs`
- **Removed injection and stamp modules** — `src/injection/`, `src/stamp/`
- **Removed CLI options**: `--output`, `--preset`, `--fold`, `--links`, `--github`, `--inject`, `--tag-start`, `--tag-end`, `--dry-run`, `--restrict-root`, `--stamp*`, `--no-stats`, and related enums

### Added
- **Agent-optimized output modes** with auto-detection:
  - TTY: pretty output with emoji, LOC bars, stats, tree characters
  - Pipe: plain tree + line counts — ideal for `pbcopy`/LLM pipes
  - Pipe + `-c`: tree + code-fenced file contents for full AI context
- **`--max-chars` content truncation** — limits total content characters when using `-c`, with proportional budget allocation across files
  - `head` mode (default): keeps first N chars at line boundaries
  - `nest` mode: progressively collapses deeply-indented blocks
- `src/render/pipe.rs` — PipeRenderer with tree chars and optional contents
- SIGPIPE handling on Unix to avoid panics when piping to `head`/`less`

### Changed
- Pivoted from multi-format document tool to agent-optimized codebase viewer

## [0.8.1] - 2025-09-03
### Documentation
- Enhanced README with improved above-the-fold section
- Added compelling one-liner examples showcasing terminal and GitHub modes
- Added screenshot for immediate visual context
- Updated tagline to highlight multiple output formats
- Improved key features to reflect actual capabilities
- Reorganized Quick Start examples with terminal-first approach
- Added CONTRIBUTING.md with comprehensive development guidelines

## [0.8.0] - 2025-09-03
### Added
- **Major Architecture Overhaul**: Complete refactoring with modular architecture
- **Multiple Output Formats**: 
  - HTML tree visualization with interactive features
  - Terminal output with progress animations and colors
  - Enhanced Markdown rendering with multiple styles
- **New Modules**:
  - `injection`: Smart README injection and content updating
  - `stamp`: Provenance tracking with version, date, and commit info
  - `profile`: Language-specific file type detection with emoji support
  - `output`: Statistics, link generation, and HTML tree creation
  - `render`: Flexible rendering pipeline for multiple output formats
  - `terminal`: Advanced terminal detection and animation capabilities
  - `safety`: Preset configurations and content validation
- **Enhanced CLI Options**:
  - New presets for common use cases (e.g., `--preset rust`, `--preset python`)
  - `--stamp` option for adding metadata (version/date/commit)
  - `--output-format` for choosing between markdown, html, and terminal
  - `--emoji` support for file type indicators
  - `--stats` for displaying file statistics
  - `--links` for generating file links
- **Comprehensive Test Suite**: 
  - Complete test overhaul with modular integration tests
  - Added tests for emoji, filtering, HTML output, links, presets, safety, and more
  - Improved test fixtures and helper utilities

### Changed
- **Refactored Core Modules**: 
  - Restructured `fs_tree` module with better separation of concerns
  - Improved `matcher` engine with enhanced performance
  - Modularized content reading and I/O operations
- **Enhanced Performance**:
  - Progress tracking for large directory traversals
  - Optimized file reading with better memory management
  - Improved glob pattern matching efficiency
- **Better Error Handling**: More informative error messages and validation

### Fixed
- Improved path handling and normalization
- Enhanced glob pattern matching accuracy
- Better handling of edge cases in file traversal

### Developer Experience
- Added `scripts/update-readme-embeds.sh` for README maintenance
- Improved code organization and modularity
- Better separation of concerns across modules
- Enhanced documentation and code comments

## [0.7.0] - 2025-08-29
### Changed
- **BREAKING**: Changed default behavior for hidden files
  - Hidden files and directories are now shown by default
  - Removed `--all` flag (no longer needed)
  - Added `--exclude-hidden` flag to hide dotfiles when needed
  - This aligns with the principle that `.gitignore` is authoritative for exclusions
- **BREAKING**: `.gitignore` is now respected by default
  - Previously required explicit opt-in
  - Use `--no-gitignore` to disable gitignore processing
- **BREAKING**: Removed multiple CLI options for simplification
  - Removed `--stdin0`, `--stdin-mode`, `--keep-order` (stdin simplification)
  - Removed `--base`, `--display-root`, `--show-root`, `--no-root` (display simplification)  
  - Removed `--respect-gitignore` (now default behavior)
- Simple glob patterns (e.g., `*.rs`) are now recursive by default
  - Matches common user expectations
  - `*.rs` now finds all Rust files in the tree, not just current directory

### Added
- `--exclude-hidden` flag to exclude hidden files and directories
- `.git/` directory is now always excluded for safety and cleanliness
- Comprehensive integration test suite

### Fixed
- Correct glob pattern matching behavior for single asterisk
- Stdin mode base directory resolution and gitignore handling
- Gitignore handling in stdin expand mode
- `--flat` option now works correctly

### Improved
- Refactored to MatcherEngine architecture for better performance
- Restructured codebase into modular architecture
- Optimized path matching and filtering
- Delegated hidden file filtering to WalkBuilder for efficiency
- Simplified CLI interface by removing redundant options
- Better code quality and consistency throughout

## [0.6.0] - 2025-08-28
### Added
- Comprehensive gitignore support using `ignore::WalkBuilder`
  - Support for nested `.gitignore` files in subdirectories
  - Support for `.git/info/exclude` patterns
  - Support for global gitignore configuration
  - Support for `.ignore` files
  - Improved performance with efficient pattern matching
- Binary file detection and handling
  - Automatically detect binary files (NULL bytes and control characters)
  - Display "Binary file (size)" with human-readable sizes (B, KB, MB, GB)
  - Prevent garbled output from binary files

### Changed
- Directory names now display with trailing `/` for clearer distinction
- Improved Cargo.toml description to match README tagline
- Enhanced gitignore processing with better caching and performance

### Fixed
- Critical stdin double-read issue when using `--display-path input`
  - Introduced `StdinResult` struct to capture both canonical paths and original inputs
  - Process stdin only once and maintain proper mapping
- Multi-byte character handling in byte truncation
  - Use `char_indices()` to find safe UTF-8 boundaries
  - Prevent character corruption at truncation points
- JSON truncation annotations
  - Print truncation message outside code block for JSON files
  - JSON doesn't support comments, avoiding syntax errors
- GitHub Actions release workflow to include CHANGELOG in release notes

## [0.5.0] - 2025-08-28
### Changed
- **BREAKING**: Removed file name comments from code blocks
  - File names are no longer duplicated as comments inside code blocks
  - Markdown headers already provide file identification
  - Improves copy-paste usability and reduces token count for LLM usage
- **BREAKING**: Removed `--pure-json` option
  - JSON files now always use standard `json` language tag
  - Simplifies output format and removes unnecessary complexity
- Enhanced README documentation
  - Added feature comparison table vs `tree` command
  - Improved structure with table of contents
  - Added Quick Start section with clipboard examples
  - Added crates.io and license badges

### Notes
- This release contains breaking changes to the output format
- The cleaner output aligns with industry standards (GitHub, GitLab)
- Tests added to ensure proper output formatting

## [0.4.1] - 2025-08-28
### Added
- Display path control options for improved output flexibility
  - `--display-path` option: Choose between relative (default), absolute, or input paths
  - `--display-root` option: Specify custom root for relative path calculation (default: auto-detect via LCA)
  - `--strip-prefix` option: Remove specified prefix from display paths
  - `--show-root` flag: Show the display root at the beginning of output
- Root node display control
  - `--no-root` flag: Don't show root node in tree (default for stdin mode)
  - `--root-label <LABEL>` option: Custom label for root node (e.g., ".", "PROJECT_ROOT")
  - Stdin mode now defaults to no root display for better portability
- JSON output improvements
  - Automatic `jsonc` language detection for JSON files with comments
  - `--pure-json` flag to keep JSON output pure (no comments)
- Better path handling for stdin mode
  - Relative paths by default instead of absolute paths
  - LCA (Lowest Common Ancestor) auto-detection for display root
  - Original input preservation for `--display-path input` mode

### Fixed
- Absolute paths no longer shown in headers and comments by default
- Improved privacy by not exposing system paths in output
- Stdin mode no longer exposes CWD name by default

## [0.4.0] - 2025-08-28
### Added
- Stdin input mode with `--stdin` and `--stdin0` options
  - Read file paths from stdin for precise control
  - Support for null-delimited input (`--stdin0`) for paths with spaces
  - `--stdin-mode` option for authoritative or merge modes
  - `--keep-order` to preserve input order from stdin
  - `--base` for resolving relative paths
  - `--restrict-root` for security boundary enforcement
  - `--expand-dirs` to expand directories found in stdin
  - `--flat` output format for discrete file collections
- New `stdin` module for input processing
- Integration tests for stdin functionality

### Changed
- Default `.gitignore` respect behavior differs in stdin mode (off by default in authoritative mode)
- Enhanced release process with Claude-driven automation

### Fixed
- Markdown code block escaping in README examples

### Notes
- No breaking changes - all existing functionality preserved
- Stdin mode is completely optional and backward compatible

## [0.3.2] - 2025-01-27
### Changed
- Major code refactoring for better maintainability
  - Extract language definitions to separate module (`src/language.rs`)
  - Extract utility functions to separate module (`src/utils.rs`)
  - Reduce main.rs from 729 to 516 lines (~29% reduction)
- Improved code organization and modularity
- Better test structure with module-specific tests

### Fixed
- Add `allow(dead_code)` for `format_size` function (will be used in future features)

## [0.3.1] - 2025-01-25
### Changed
- Sort directories before files in output for better readability
- Show warnings for skipped non-UTF8 paths instead of failing silently
- Simplify release process to single-command automation
- Integrate crates.io publishing into the main release workflow

### Fixed
- Improve error handling for non-UTF8 file paths
- Normalize path separators on Windows for pattern matching
- Handle `canonicalize` failures for symlinks and special files
- Add fallback when root path canonicalization fails

## [0.3.0] - 2025-01-25
### Added
- Wildcard pattern support with `-f/--find`
- Glob patterns (e.g., `*.rs`, `src/**/*.go`)
- Multiple pattern support（`-f`を複数回指定可能）
- Add `glob` crate dependency for pattern matching

### Changed
- Update README with wildcard examples

## [0.2.0] - 2025-01-17 — Rust Version
### Added
- Complete rewrite in Rust
- Cross-platform binary distribution
- GitHub Actions CI/CD
- crates.io support

### Changed
- Migrate from Go implementation to Rust
- Faster execution
- More robust `.gitignore` handling (using `ignore` crate)

### Maintained
- CLI options compatibility with Go version
- Same output format

---

### Legacy (Go)
> The following entries document the legacy Go implementation history.

## [0.1.6] - 2025-01-22
### Added
- `--respect-gitignore` flag
- File exclusion based on `.gitignore`
- Support for directories, wildcards, and negation patterns

## [0.1.5] - 2025-01-15
### Added
- `--max-lines` option and line limit for file contents
- Display detailed truncation info

### Fixed
- Update version string

## [0.1.4] - 2024-12-31
### Added
- Version information display (`-v`, `--version`)

## [0.1.3] - 2024-12-31
### Added
- HTML language support

## [0.1.2] - 2024-12-08
### Changed
- Change default mode

## [0.1.1] - 2024-12-08
### Added
- MIT License

## [0.1.0] - 2024-12-08
### Added
- Initial release: Markdown directory tree
- Code block display
- Extension filtering
- Hidden file support
- Multi-language support (English/Japanese)

[Unreleased]: https://github.com/zawakin/tree2md/compare/v0.14.1...HEAD
[0.14.1]: https://github.com/zawakin/tree2md/compare/v0.14.0...v0.14.1
[0.14.0]: https://github.com/zawakin/tree2md/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/zawakin/tree2md/compare/v0.12.1...v0.13.0
[0.12.1]: https://github.com/zawakin/tree2md/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/zawakin/tree2md/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/zawakin/tree2md/compare/v0.10.2...v0.11.0
[0.10.2]: https://github.com/zawakin/tree2md/compare/v0.10.1...v0.10.2
[0.10.1]: https://github.com/zawakin/tree2md/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/zawakin/tree2md/compare/v0.9.4...v0.10.0
[0.9.4]: https://github.com/zawakin/tree2md/compare/v0.9.3...v0.9.4
[0.9.3]: https://github.com/zawakin/tree2md/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/zawakin/tree2md/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/zawakin/tree2md/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/zawakin/tree2md/compare/v0.8.2...v0.9.0
[0.8.2]: https://github.com/zawakin/tree2md/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/zawakin/tree2md/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/zawakin/tree2md/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/zawakin/tree2md/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/zawakin/tree2md/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/zawakin/tree2md/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/zawakin/tree2md/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/zawakin/tree2md/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/zawakin/tree2md/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/zawakin/tree2md/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/zawakin/tree2md/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/zawakin/tree2md/compare/v0.1.6...v0.2.0
[0.1.6]: https://github.com/zawakin/tree2md/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/zawakin/tree2md/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/zawakin/tree2md/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/zawakin/tree2md/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/zawakin/tree2md/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/zawakin/tree2md/compare/v0.1.0...v0.1.1
