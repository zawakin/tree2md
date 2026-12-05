# tree2md

[![Crates.io](https://img.shields.io/crates/v/tree2md.svg)](https://crates.io/crates/tree2md)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

**Visualize your codebase structure for humans and AI agents.**

```bash
tree2md                        # Pretty tree in terminal
tree2md | pbcopy               # Pipe-friendly tree for clipboard
tree2md -c -I "*.rs" -L 2     # Tree + file contents for AI context
tree2md -c --max-chars 30000   # Fit contents within token budget
```

---

## Output Modes

Output format is auto-detected based on TTY:

| Mode | When | What |
|------|------|------|
| **TTY** | Terminal | Emoji, LOC bars, stats, tree characters |
| **Pipe** | `\| pbcopy`, redirect, etc. | Plain tree + `(N lines)` |
| **Pipe + `-c`** | AI context | Tree + code-fenced file contents |

### TTY (terminal)

```
├── 📁 src/
│   ├── 🦀 cli.rs          [██████████]    156 (M)
│   ├── 🦀 main.rs         [████······]     65 (S)
│   └── 📁 render/
│       ├── 🦀 pipe.rs     [█████████·]    148 (M)
│       └── 🦀 terminal.rs [██████████]    247 (M) ★
└── Cargo.toml              [█·········]     36 (S)

**Totals**: 📂 3 dirs • 📄 5 files • 🧾 ~652 LOC
```

### Pipe

```
.
├── src/
│   ├── cli.rs  (156 lines)
│   ├── main.rs  (65 lines)
│   └── render/
│       ├── pipe.rs  (148 lines)
│       └── terminal.rs  (247 lines)
└── Cargo.toml  (36 lines)
```

### Pipe + `-c` (AI context)

```
.
├── src/
│   └── main.rs  (65 lines)
└── Cargo.toml  (36 lines)

## src/main.rs

```rust
fn main() {
    println!("Hello, world!");
}
```

## Cargo.toml

```toml
[package]
name = "example"
```
```

---

## Installation

```bash
cargo install tree2md
```

Or from source:

```bash
git clone https://github.com/zawakin/tree2md
cd tree2md
cargo install --path .
```

Prebuilt binaries are on [GitHub Releases](https://github.com/zawakin/tree2md/releases). From v0.12.1 on, each archive has a signed build provenance attestation. Verify a download before running it:

```bash
gh attestation verify tree2md-aarch64-apple-darwin.tar.gz --repo zawakin/tree2md
```

This checks that the file was built by this repository's release workflow from the tagged commit. A replaced archive fails, even if its `.sha256` was replaced too.

---

## CLI Options

### Filtering

| Flag | Description |
|------|-------------|
| `-L, --level <N>` | Limit traversal depth |
| `-I, --include <GLOB>` | Include patterns (repeatable) |
| `-X, --exclude <GLOB>` | Exclude patterns (repeatable) |
| `--use-gitignore {auto\|never\|always}` | Respect `.gitignore` |
| `-l, --follow-links` | Follow symbolic links (default: symlinks are skipped) |
| `--paths-from <FILE>` | Include only the paths listed in FILE, one per line (`-` = stdin). Literal paths, no globs; a listed directory includes its contents |
| `--files0-from <FILE>` | Same as `--paths-from`, NUL-separated (`find -print0`, `git ls-files -z`, `fd -0`) |

`-I`/`-X` can be combined with a path list to refine it — rules are applied on top with the usual last-match-wins order (`--paths-from list -X build` prunes `build/` inside listed directories).

### Contents

| Flag | Description |
|------|-------------|
| `-c, --contents` | Append file contents as code blocks |
| `--max-chars <N>` | Limit total content to N characters (requires `-c`) |
| `--contents-mode {head\|nest}` | Truncation strategy (default: `head`) |

### Statistics

| Flag | Description |
|------|-------------|
| `--stats {off\|min\|full}` | Statistics display (default: `full`) |
| `--loc {off\|fast\|accurate}` | Line counting mode (default: `fast`) |

### Hot spots

| Flag | Description |
|------|-------------|
| `--hot` | Mark the files that changed most often in git history |
| `--hot-since <SPAN>` | History window: `30d`, `12w`, `6m`, `1y` (default: `90d`). Implies `--hot` |
| `--hot-top <N>` | Show only the N hottest files and their directories. Implies `--hot` |
| `--sort {name\|hot}` | Order within each directory; `hot` puts the most changed first. Implies `--hot` |
| `--hot-metric <METRIC>` | What makes a file hot: `commits` (default), `recency`, `churn`, `risk`. Implies `--hot` |

See [Hot spots](#hot-spots) below.

### Fun & Style

| Flag | Description |
|------|-------------|
| `--fun {auto\|on\|off}` | Emojis and animations (default: `auto`) |
| `--emoji <MAPPING>` | Custom emoji (e.g., `--emoji ".rs=🚀"`) |
| `--emoji-map <FILE>` | Load emoji mappings from TOML file |
| `--no-anim` | Disable animations |

### Safety

| Flag | Description |
|------|-------------|
| `--safe` | Apply safety filters (default) |
| `--unsafe` | Disable all safety filters |

---

## Hot spots

`--hot` reads the target's git history and shows where the code is being edited:

```bash
tree2md --hot                  # last 90 days
tree2md src --hot-since 6m     # a subdirectory, last 6 months
```

Each changed file and directory gets its commit count, and a ranked list follows the stats:

```
├── fs_tree/  (9 commits/1y)
├── cli.rs  (478 lines, 10 commits/1y)
└── main.rs  (195 lines, 4 commits/1y)

**Hot spots** (commits in the last 1y):
1. cli.rs: 10 commits, 1 author, +280/-305, today
2. fs_tree/build.rs: 8 commits, 2 authors, +233/-130, 1mo ago
```

A directory's count is the number of commits that touched anything beneath it, so with `-L` the directories at the depth limit still show how busy their hidden contents are, and the ranking still lists files below the limit. In the terminal the ten hottest files and directories are marked with 🔥 and their commit count.

Narrow it down or reorder it:

```bash
tree2md --hot-top 10           # only the 10 hottest files (and their directories)
tree2md --sort hot             # hottest first within each directory
tree2md -c --hot-top 5         # contents of the 5 hottest files, for an AI agent
```

With `-c --max-chars`, the budget favors what is being edited: in the default `head` mode a file keeps `1 + log2(1 + commits)` times the lines an unchanged file keeps (1 commit → 2×, 3 → 3×, 7 → 4×). Combine with `--sort hot` to also put the hottest files first.

`--hot-metric` decides what "hot" means for the ranking, the 🔥 marks, `--hot-top` and `--sort hot`:

| Metric | Ranks by |
|--------|----------|
| `commits` | Number of commits (default) |
| `recency` | Commits weighted by age: a commit's weight halves every 30 days |
| `churn` | Lines added + deleted |
| `risk` | Lines changed × file size: big files that keep changing, the usual refactoring candidates (directories rank by churn) |

- Only files the filters show are counted and ranked: `-I`/`-X`, `--paths-from`, gitignore and the safety filter apply as usual, so an excluded secret file never appears however often it changed.
- Lockfiles (`Cargo.lock`, `package-lock.json`, `go.sum`, …) and changelogs are left out: they change with every dependency bump or release.
- Commits that touch more than 50 files (mass reformatting, renames, vendoring) are skipped and the count of skipped commits is shown in the header.
- History follows renames: commits made under a file's old name count toward its current name. Merge commits are not counted.
- Files over 1 MiB, like binary files, count their commits but not lines changed: git does not diff them, which keeps `--hot` fast in repositories with large generated files.
- Authors are counted by email (respecting `.mailmap`); emails are never printed.
- Outside a git repository `--hot` prints a warning and the tree is shown without it. In a shallow clone only the fetched history is counted.

---

## Safety Defaults

Excluded by default (at any depth):

- `.env`, `.env.*`, `.envrc`, `.ssh/**`, `*.pem`, `*.key`, `credentials`, `secrets`
- Tokens and passwords: `.npmrc`, `.pypirc`, `.netrc`, `.git-credentials`, `.docker/config.json`, `.kube/config`, `*.tfstate`, `.pgpass`, `.my.cnf`, `*.ppk`, `.gnupg/**`
- PHP / web hosting: Composer `auth.json`, `wp-config.php`, `.htpasswd`
- `node_modules/`, `target/`, `dist/`, `build/`
- `.git/**`, `.DS_Store`, `Thumbs.db`

Use `-I` to selectively include, or `--unsafe` to disable filters.

---

## Use Cases

**Copy structure to clipboard**

```bash
tree2md . -L 3 | pbcopy
```

**Feed codebase to AI agent**

```bash
tree2md . -c -I "*.rs" -I "*.toml" | pbcopy
```

**Fit contents within token budget**

```bash
tree2md . -c --max-chars 30000 | pbcopy
```

**Find where the code is being edited**

```bash
tree2md . --hot-since 30d
```

**Quick project overview**

```bash
tree2md . -L 2 --stats min
```

**Rust files only, 3 levels deep**

```bash
tree2md src/ -L 3 -I "*.rs"
```

**Select directories by a condition tree2md can't express** — compute the
path set with your favourite tool and pipe it in:

```bash
# only projects whose project.json says "active"
for d in projects/*/; do
  jq -e '.status == "active"' "$d/project.json" >/dev/null && printf '%s\0' "$d"
done | tree2md -c --files0-from -

# tracked files only
git ls-files -z | tree2md --files0-from -

# files changed on this branch, with contents, for a review prompt
git diff --name-only main... | tree2md -c --paths-from - | pbcopy
```

---

## Build from Source

```bash
git clone https://github.com/zawakin/tree2md
cd tree2md
cargo build --release
cargo test
```

---

## Contributing

PRs welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
mise run verify   # fmt + clippy + tests
mise run fix      # auto-format + clippy fix
```

---

## License

MIT License — see [LICENSE](LICENSE).
