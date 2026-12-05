use crate::cli::{Args, ContentsMode};
use crate::content::io::is_binary_extension;
use crate::content::truncate::{
    collapse_at_indent, find_head_n_weighted, find_nest_threshold, truncate_head_lines,
};
use crate::fs_tree::{LocCounter, Node};
use crate::hotspot::{self, FileHeat, HotSpots};
use crate::language::detect_lang;
use crate::output::hotspots::{commits_label, render_hot_spots};
use crate::output::stats::Stats;
use crate::profile::EmojiMapper;
use crate::render::pipeline::{build_ir, AggregationContext, IrDir, IrFile};
use crate::render::renderer::{OutputFormat, Renderer};

/// Pipe renderer for non-TTY output.
/// Produces plain tree characters with optional line counts and file contents.
pub struct PipeRenderer<'a> {
    args: &'a Args,
    emoji_mapper: EmojiMapper,
    stats: Stats,
    loc_counter: LocCounter,
    hot: Option<&'a HotSpots>,
    output: String,
}

impl<'a> PipeRenderer<'a> {
    pub fn new(args: &'a Args) -> Self {
        Self {
            args,
            emoji_mapper: EmojiMapper::new(false), // no emoji in pipe mode
            stats: Stats::new(),
            loc_counter: LocCounter::new(args.loc.clone()),
            hot: None,
            output: String::new(),
        }
    }

    /// Annotate files and directories with their git change history (`--hot`).
    pub fn with_hot_spots(mut self, hot: Option<&'a HotSpots>) -> Self {
        self.hot = hot;
        self
    }

    /// `N commits/90d` for a file or directory that changed in the window.
    fn commits_note(&self, heat: Option<FileHeat>) -> Option<String> {
        let (heat, hot) = (heat?, self.hot?);
        Some(format!(
            "{}/{}",
            commits_label(heat.commits),
            hot.map.span.label
        ))
    }

    fn render_ir_dir(&mut self, dir: &IrDir, prefix: &str) {
        let total = dir.dirs.len() + dir.files.len();
        let mut idx = 0;

        // Render subdirectories first
        for subdir in &dir.dirs {
            idx += 1;
            let is_last = idx == total;
            let branch = if is_last { "└── " } else { "├── " };
            let continuation = if is_last { "    " } else { "│   " };

            self.output
                .push_str(&format!("{}{}{}/", prefix, branch, subdir.name));
            if let Some(note) = self.commits_note(subdir.heat) {
                self.output.push_str(&format!("  ({})", note));
            }
            self.output.push('\n');

            let new_prefix = format!("{}{}", prefix, continuation);
            self.render_ir_dir(subdir, &new_prefix);
        }

        // Then render files
        for file in &dir.files {
            idx += 1;
            let is_last = idx == total;
            let branch = if is_last { "└── " } else { "├── " };

            self.output.push_str(prefix);
            self.output.push_str(branch);
            self.output.push_str(&file.name);

            let mut notes = Vec::new();
            if let Some(loc) = file.loc {
                notes.push(format!("{} lines", loc));
            }
            notes.extend(self.commits_note(file.heat));
            if !notes.is_empty() {
                self.output.push_str(&format!("  ({})", notes.join(", ")));
            }

            self.output.push('\n');
        }
    }

    fn render_contents(&mut self, dir: &IrDir) {
        match self.args.max_chars {
            Some(max_chars) => self.render_contents_with_budget(dir, max_chars),
            None => self.render_contents_unlimited(dir),
        }
    }

    fn render_contents_unlimited(&mut self, dir: &IrDir) {
        for subdir in &dir.dirs {
            self.render_contents_unlimited(subdir);
        }
        for file in &dir.files {
            self.render_file_content(file, None);
        }
    }

    fn render_contents_with_budget(&mut self, dir: &IrDir, max_chars: usize) {
        // Collect all readable files in DFS order
        let files = collect_files(dir);

        // Read all file contents
        let contents: Vec<Option<String>> = files
            .iter()
            .map(|f| {
                if is_binary_extension(&f.path) {
                    None
                } else {
                    std::fs::read_to_string(&f.path).ok()
                }
            })
            .collect();

        // Check if total fits within budget
        let total_chars: usize = contents
            .iter()
            .map(|c| c.as_ref().map_or(0, |s| s.len()))
            .sum();
        if total_chars <= max_chars {
            for (file, content) in files.iter().zip(contents.iter()) {
                if let Some(content) = content {
                    self.emit_file_section(file, content, 0);
                }
            }
            return;
        }

        // Collect only the readable contents as &str for uniform parameter search
        let readable_strs: Vec<&str> = contents.iter().filter_map(|c| c.as_deref()).collect();

        match &self.args.contents_mode {
            ContentsMode::Head => self.emit_heads(&files, &contents, max_chars),
            ContentsMode::Nest => {
                let threshold = find_nest_threshold(&readable_strs, max_chars);
                match threshold {
                    Some(t) => {
                        for (file, content) in files.iter().zip(contents.iter()) {
                            if let Some(content) = content {
                                let lines: Vec<&str> = content.lines().collect();
                                let (collapsed, omitted) = collapse_at_indent(&lines, t);
                                self.emit_file_section(file, &collapsed, omitted);
                            }
                        }
                    }
                    None => {
                        // Nest couldn't fit even at threshold=0, fall back to head
                        self.emit_heads(&files, &contents, max_chars);
                    }
                }
            }
        }
    }

    /// Emit the first lines of each readable file, as many as fit in
    /// `max_chars`. With `--hot`, a file that changed more keeps more lines:
    /// its share is weighted by `head_weight`.
    fn emit_heads(&mut self, files: &[&IrFile], contents: &[Option<String>], max_chars: usize) {
        let readable: Vec<(&IrFile, &str)> = files
            .iter()
            .zip(contents)
            .filter_map(|(f, c)| Some((*f, c.as_deref()?)))
            .collect();
        let texts: Vec<&str> = readable.iter().map(|(_, c)| *c).collect();
        let weights: Vec<usize> = readable.iter().map(|(f, _)| self.head_weight(f)).collect();
        let n = find_head_n_weighted(&texts, &weights, max_chars);
        for ((file, content), weight) in readable.into_iter().zip(weights) {
            let (truncated, omitted) = truncate_head_lines(content, n.saturating_mul(weight));
            self.emit_file_section(file, &truncated, omitted);
        }
    }

    /// Head budget weight of a file: `1 + log2(1 + commits)` with `--hot`
    /// (1 commit → 2, 3 → 3, 7 → 4, …), 1 otherwise.
    fn head_weight(&self, file: &IrFile) -> usize {
        match (self.hot, file.heat) {
            (Some(_), Some(heat)) => 1 + (heat.commits as usize + 1).ilog2() as usize,
            _ => 1,
        }
    }

    fn render_file_content(&mut self, file: &IrFile, _max_chars: Option<usize>) {
        if is_binary_extension(&file.path) {
            return;
        }
        if let Ok(content) = std::fs::read_to_string(&file.path) {
            self.emit_file_section(file, &content, 0);
        }
    }

    fn emit_file_section(&mut self, file: &IrFile, content: &str, omitted_lines: usize) {
        let file_name = file
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let lang_hint = detect_lang(&file_name).map(|l| l.name).unwrap_or("");

        self.output.push_str(&format!(
            "\n## {}\n\n```{}\n",
            file.display_path.display(),
            lang_hint
        ));
        self.output.push_str(content);
        if !content.ends_with('\n') {
            self.output.push('\n');
        }
        if omitted_lines > 0 {
            self.output
                .push_str(&format!("... ({} lines omitted)\n", omitted_lines));
        }
        self.output.push_str("```\n");
    }
}

/// Collect all files in DFS order from an IrDir tree.
fn collect_files(dir: &IrDir) -> Vec<&IrFile> {
    let mut result = Vec::new();
    collect_files_rec(dir, &mut result);
    result
}

fn collect_files_rec<'a>(dir: &'a IrDir, out: &mut Vec<&'a IrFile>) {
    for subdir in &dir.dirs {
        collect_files_rec(subdir, out);
    }
    for file in &dir.files {
        out.push(file);
    }
}

impl<'a> Renderer for PipeRenderer<'a> {
    fn render_tree(&mut self, root: &Node) -> String {
        self.output.clear();
        self.stats.reset();

        if !root.children.is_empty() {
            self.stats.add_directory();
        }

        let mut ctx = AggregationContext {
            emoji_mapper: &self.emoji_mapper,
            stats: &mut self.stats,
            loc_counter: &self.loc_counter,
            heat: self.hot.map(|h| &h.map),
        };

        let ir = build_ir(root, &mut ctx);

        // Render tree structure
        self.output.push_str(".\n");
        self.render_ir_dir(&ir, "");

        // Append stats if enabled
        if self.args.should_show_stats() {
            self.output.push('\n');
            self.output.push_str(&self.render_stats(&self.stats));
            if let Some(hot) = self.hot {
                self.output.push('\n');
                self.output.push_str(&render_hot_spots(hot, hotspot::now()));
            }
        }

        // Append file contents if -c is enabled
        if self.args.contents {
            self.render_contents(&ir);
        }

        self.output.clone()
    }

    fn render_stats(&self, stats: &Stats) -> String {
        stats.generate_output(self.args.stats.clone(), false)
    }

    fn output_format(&self) -> OutputFormat {
        OutputFormat::Pipe
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{ContentsMode, FunMode, LocMode, StatsMode};
    use crate::fs_tree::Node;
    use std::path::PathBuf;

    fn create_test_args() -> Args {
        Args {
            target: ".".to_string(),
            level: None,
            include: vec![],
            exclude: vec![],
            use_gitignore: crate::cli::UseGitignoreMode::Auto,
            follow_links: false,
            paths_from: None,
            files0_from: None,
            emoji: vec![],
            emoji_map: None,
            fun: FunMode::Off,
            no_anim: false,
            stats: StatsMode::Off,
            loc: LocMode::Off,
            contents: false,
            max_chars: None,
            contents_mode: ContentsMode::Head,
            hot: false,
            hot_since: None,
            hot_top: None,
            hot_metric: None,
            sort: crate::cli::SortOrder::Name,
            safe: true,
            unsafe_mode: false,
            filter_rules: vec![],
        }
    }

    #[test]
    fn test_pipe_renderer_basic_tree() {
        let args = create_test_args();
        let mut renderer = PipeRenderer::new(&args);

        let root = Node {
            name: "test".to_string(),
            path: PathBuf::from("test"),
            is_dir: true,
            display_path: PathBuf::from("."),
            children: vec![
                Node {
                    name: "src".to_string(),
                    path: PathBuf::from("test/src"),
                    is_dir: true,
                    display_path: PathBuf::from("src"),
                    children: vec![Node {
                        name: "main.rs".to_string(),
                        path: PathBuf::from("test/src/main.rs"),
                        is_dir: false,
                        display_path: PathBuf::from("src/main.rs"),
                        children: vec![],
                    }],
                },
                Node {
                    name: "Cargo.toml".to_string(),
                    path: PathBuf::from("test/Cargo.toml"),
                    is_dir: false,
                    display_path: PathBuf::from("Cargo.toml"),
                    children: vec![],
                },
            ],
        };

        let output = renderer.render_tree(&root);
        assert!(output.starts_with(".\n"));
        assert!(output.contains("src/"));
        assert!(output.contains("main.rs"));
        assert!(output.contains("Cargo.toml"));
        assert!(output.contains("├── ") || output.contains("└── "));
    }

    #[test]
    fn test_pipe_renderer_output_format() {
        let args = create_test_args();
        let renderer = PipeRenderer::new(&args);
        assert_eq!(renderer.output_format(), OutputFormat::Pipe);
    }
}
