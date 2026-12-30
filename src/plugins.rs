use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::editor::{byte_to_char_idx, char_to_byte_idx};

/// Built-in productivity plug-ins available out of the box in the `Plug-ins` menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinPlugin {
    InsertToc,
    InsertFrontMatter,
    InsertTableTemplate,
    InsertMermaidFlowchart,
    InsertGraphvizDot,
    FormatMarkdownTables,
    SortSelectedLines,
    StripTrailingWhitespace,
}

impl BuiltinPlugin {
    pub const ALL: &'static [Self] = &[
        Self::InsertToc,
        Self::InsertFrontMatter,
        Self::InsertTableTemplate,
        Self::InsertMermaidFlowchart,
        Self::InsertGraphvizDot,
        Self::FormatMarkdownTables,
        Self::SortSelectedLines,
        Self::StripTrailingWhitespace,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::InsertToc => "Insert Table of Contents ([TOC])",
            Self::InsertFrontMatter => "Insert Jekyll Front-Matter",
            Self::InsertTableTemplate => "Insert Markdown Table (3×3)",
            Self::InsertMermaidFlowchart => "Insert Mermaid Flowchart",
            Self::InsertGraphvizDot => "Insert Graphviz Diagram",
            Self::FormatMarkdownTables => "Format & Align Markdown Tables",
            Self::SortSelectedLines => "Sort Selected Lines (A → Z)",
            Self::StripTrailingWhitespace => "Strip Trailing Whitespace",
        }
    }

    pub fn apply(self, text: &mut String, selection: (usize, usize)) -> (usize, usize) {
        let (c_start, c_end) = if selection.0 <= selection.1 {
            selection
        } else {
            (selection.1, selection.0)
        };
        let b_start = char_to_byte_idx(text, c_start);
        let b_end = char_to_byte_idx(text, c_end);

        match self {
            Self::InsertToc => insert_snippet(text, b_start, b_end, c_start, "\n[TOC]\n\n"),
            Self::InsertFrontMatter => {
                let snippet = "---\ntitle: \"Document Title\"\nauthor: \"\"\ndate: 2026-12-30\ntags: [markdown, notes]\n---\n\n";
                text.insert_str(0, snippet);
                let added = snippet.chars().count();
                (c_start + added, c_end + added)
            }
            Self::InsertTableTemplate => insert_snippet(
                text,
                b_start,
                b_end,
                c_start,
                "\n| Column 1 | Column 2 | Column 3 |\n|:---------|:--------:|---------:|\n| Cell A1  | Cell B1  |      100 |\n| Cell A2  | Cell B2  |      250 |\n\n",
            ),
            Self::InsertMermaidFlowchart => insert_snippet(
                text,
                b_start,
                b_end,
                c_start,
                "\n```mermaid\nflowchart LR\n    Start([Start]) --> Parse[Parse Markdown]\n    Parse --> Render{Live Preview?}\n    Render -->|Yes| GPU[Native GPU View]\n    Render -->|Export| Out[HTML & PDF]\n```\n\n",
            ),
            Self::InsertGraphvizDot => insert_snippet(
                text,
                b_start,
                b_end,
                c_start,
                "\n```graphviz\ndigraph Architecture {\n    rankdir=LR;\n    Editor -> Parser [label=\"UTF-8\"];\n    Parser -> Preview [label=\"AST\"];\n    Parser -> Exporter [label=\"HTML / PDF\"];\n}\n```\n\n",
            ),
            Self::FormatMarkdownTables => {
                let formatted = align_all_markdown_tables(text);
                *text = formatted;
                let max_c = text.chars().count();
                (c_start.min(max_c), c_end.min(max_c))
            }
            Self::SortSelectedLines => {
                let (range_b_start, range_b_end) = if c_start == c_end {
                    (0, text.len())
                } else {
                    let ls = text[..b_start].rfind('\n').map_or(0, |p| p + 1);
                    let le = text[b_end..].find('\n').map_or(text.len(), |p| b_end + p);
                    (ls, le)
                };
                let mut lines: Vec<&str> = text[range_b_start..range_b_end].lines().collect();
                lines.sort_by_key(|a| a.to_lowercase());
                let joined = lines.join("\n");
                let start_c = byte_to_char_idx(text, range_b_start);
                let end_c = start_c + joined.chars().count();
                text.replace_range(range_b_start..range_b_end, &joined);
                (start_c, end_c)
            }
            Self::StripTrailingWhitespace => {
                let has_trailing_nl = text.ends_with('\n');
                let mut cleaned: String = text
                    .lines()
                    .map(|l| {
                        // Preserve intentional Markdown two-space hard line breaks? No, explicit strip plugin trims trailing spaces/tabs
                        l.trim_end_matches([' ', '\t'])
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if has_trailing_nl {
                    cleaned.push('\n');
                }
                *text = cleaned;
                let max_c = text.chars().count();
                (c_start.min(max_c), c_end.min(max_c))
            }
        }
    }
}

fn insert_snippet(
    text: &mut String,
    b_start: usize,
    b_end: usize,
    c_start: usize,
    snippet: &str,
) -> (usize, usize) {
    text.replace_range(b_start..b_end, snippet);
    let pos = c_start + snippet.chars().count();
    (pos, pos)
}

fn align_all_markdown_tables(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    let mut in_fence = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            out.push(lines[i].to_string());
            i += 1;
            continue;
        }
        if !in_fence
            && lines[i].contains('|')
            && i + 1 < lines.len()
            && is_table_delimiter_row(lines[i + 1])
        {
            let start = i;
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                i += 1;
            }
            out.extend(format_single_table(&lines[start..i]));
        } else {
            out.push(lines[i].to_string());
            i += 1;
        }
    }

    let mut joined = out.join("\n");
    if input.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn is_table_delimiter_row(line: &str) -> bool {
    let t = line.trim();
    t.contains('|')
        && t.contains('-')
        && t.chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn format_single_table(table_lines: &[&str]) -> Vec<String> {
    let rows: Vec<Vec<String>> = table_lines
        .iter()
        .map(|line| {
            let t = line.trim().trim_start_matches('|').trim_end_matches('|');
            t.split('|').map(|c| c.trim().to_string()).collect()
        })
        .collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return table_lines.iter().map(|s| (*s).to_string()).collect();
    }

    let mut widths = vec![3usize; cols];
    for (r_idx, row) in rows.iter().enumerate() {
        if r_idx == 1 {
            continue;
        }
        for (c_idx, cell) in row.iter().enumerate() {
            widths[c_idx] = widths[c_idx].max(cell.chars().count().max(3));
        }
    }

    rows.iter()
        .enumerate()
        .map(|(r_idx, row)| {
            let mut formatted_cells = Vec::with_capacity(cols);
            for (c_idx, &w) in widths.iter().enumerate() {
                let cell = row.get(c_idx).map_or("", String::as_str);
                if r_idx == 1 {
                    let left_colon = cell.starts_with(':');
                    let right_colon = cell.ends_with(':');
                    let dashes = "-".repeat(w.saturating_sub(usize::from(left_colon) + usize::from(right_colon)).max(1));
                    formatted_cells.push(format!(
                        "{}{dashes}{}",
                        if left_colon { ":" } else { "" },
                        if right_colon { ":" } else { "" }
                    ));
                } else {
                    formatted_cells.push(format!("{cell:<w$}"));
                }
            }
            format!("| {} |", formatted_cells.join(" | "))
        })
        .collect()
}

/// An external user script/executable discovered in `PlugIns/` (porting `MPPlugInController`).
#[derive(Debug, Clone)]
pub struct ExternalPlugin {
    pub name: String,
    pub path: PathBuf,
}

impl ExternalPlugin {
    pub fn discover(plugins_dir: &Path) -> Vec<Self> {
        let Ok(entries) = fs::read_dir(plugins_dir) else {
            return Vec::new();
        };
        let mut plugins = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            plugins.push(Self {
                name: stem.to_string(),
                path,
            });
        }
        plugins.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        plugins
    }

    /// Execute external plugin by piping `input` to `stdin` and capturing `stdout`.
    pub fn run(&self, input: &str, current_file: Option<&Path>) -> Result<String, String> {
        let ext = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let mut cmd = match ext.as_str() {
            "py" => {
                let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
                c.arg(&self.path);
                c
            }
            "sh" => {
                let mut c = Command::new("sh");
                c.arg(&self.path);
                c
            }
            "ps1" => {
                let mut c = Command::new("pwsh");
                c.args(["-NoProfile", "-File"]).arg(&self.path);
                c
            }
            "bat" | "cmd" if cfg!(windows) => {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(&self.path);
                c
            }
            _ => Command::new(&self.path),
        };

        if let Some(fp) = current_file {
            cmd.env("WINDOWN_FILE_PATH", fp);
        }

        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed launching plugin '{}': {e}", self.name))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for plugin '{}': {e}", self.name))?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let err = String::from_utf8_lossy(&output.stderr);
            Err(format!("Plugin '{}' exited with error: {}", self.name, err.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_aligns_markdown_pipe_tables() {
        let mut md = "| A | Long Header |\n| :--- | ---: |\n| x | 42 |\n".to_string();
        BuiltinPlugin::FormatMarkdownTables.apply(&mut md, (0, 0));
        assert!(md.contains("| A   | Long Header |"));
        assert!(md.contains("| :-- | ----------: |"));
    }
}
