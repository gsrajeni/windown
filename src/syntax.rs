use std::sync::LazyLock;

use egui::Color32;
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style, Theme, ThemeSet};
use syntect::html::{IncludeBackground, styled_line_to_highlighted_html};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

use crate::assets::resolve_language_alias;

pub static SYNTAX_SET: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
pub static THEME_SET: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

#[derive(Debug, Clone)]
pub struct HighlightedSpan {
    pub text: String,
    pub fg: Color32,
    pub bold: bool,
    pub italic: bool,
}

/// List all built-in code block syntax highlighting themes (for Rendering Preferences).
pub fn available_highlighting_themes() -> Vec<String> {
    let mut names: Vec<String> = THEME_SET.themes.keys().cloned().collect();
    names.sort();
    names
}

pub fn resolve_theme(theme_name: &str, prefer_dark: bool) -> &'static Theme {
    if !theme_name.trim().is_empty()
        && let Some(t) = THEME_SET.themes.get(theme_name)
    {
        return t;
    }
    // Match case-insensitively or fall back to dark/light default
    for (k, v) in &THEME_SET.themes {
        if k.eq_ignore_ascii_case(theme_name.trim()) {
            return v;
        }
    }
    let fallback = if prefer_dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    THEME_SET
        .themes
        .get(fallback)
        .or_else(|| THEME_SET.themes.values().next())
        .expect("syntect has built-in themes")
}

fn find_syntax(lang: &str) -> &'static SyntaxReference {
    let normalized = resolve_language_alias(lang);
    if normalized.is_empty() || normalized == "none" || normalized == "text" || normalized == "plain"
    {
        return SYNTAX_SET.find_syntax_plain_text();
    }

    // Extra common aliases beyond MacDown's syntax_highlighting.json
    let mapped = match normalized.as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "javascript",
        "jsx" => "javascript",
        "yml" => "yaml",
        "md" | "markdown" => "markdown",
        "bash" | "zsh" | "shell" | "console" => "sh",
        "powershell" | "pwsh" | "ps1" => "sh",
        "dockerfile" => "Makefile",
        "markup" => "html",
        other => other,
    };

    SYNTAX_SET
        .find_syntax_by_token(mapped)
        .or_else(|| SYNTAX_SET.find_syntax_by_extension(mapped))
        .or_else(|| SYNTAX_SET.find_syntax_by_name(mapped))
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text())
}

/// Highlight a code block into per-line `HighlightedSpan` vectors for native GPU rendering.
pub fn highlight_code_lines(
    code: &str,
    lang: &str,
    theme_name: &str,
    prefer_dark: bool,
) -> Vec<Vec<HighlightedSpan>> {
    let syntax = find_syntax(lang);
    let theme = resolve_theme(theme_name, prefer_dark);
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut lines_out = Vec::new();

    for line in LinesWithEndings::from(code) {
        let ranges: Vec<(Style, &str)> = highlighter
            .highlight_line(line, &SYNTAX_SET)
            .unwrap_or_else(|_| vec![(Style::default(), line)]);
        let mut spans = Vec::with_capacity(ranges.len());
        for (style, piece) in ranges {
            let clean = piece.trim_end_matches(['\r', '\n']);
            if clean.is_empty() {
                continue;
            }
            let mut fg =
                Color32::from_rgb(style.foreground.r, style.foreground.g, style.foreground.b);
            // Ensure dark-colored punctuation tokens remain readable if a light syntect theme
            // is paired with a dark preview CSS stylesheet.
            if prefer_dark && crate::theme::color_luminance(fg) < 0.25 {
                fg = Color32::from_rgb(0xd8, 0xe0, 0xed);
            }
            spans.push(HighlightedSpan {
                text: clean.to_string(),
                fg,
                bold: style.font_style.contains(FontStyle::BOLD),
                italic: style.font_style.contains(FontStyle::ITALIC),
            });
        }
        lines_out.push(spans);
    }

    if lines_out.is_empty() && !code.is_empty() {
        lines_out.push(vec![]);
    }
    lines_out
}

/// Highlight code into standalone HTML `<span>` lines (with optional line numbers).
pub fn highlight_code_to_html(
    code: &str,
    lang: &str,
    theme_name: &str,
    prefer_dark: bool,
    line_numbers: bool,
) -> String {
    let syntax = find_syntax(lang);
    let theme = resolve_theme(theme_name, prefer_dark);
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut html = String::with_capacity(code.len() * 2);

    for (idx, line) in LinesWithEndings::from(code).enumerate() {
        if line_numbers {
            html.push_str(&format!(
                "<span class=\"windown-ln\" style=\"user-select:none;opacity:0.5;display:inline-block;min-width:2.5em;padding-right:1em;text-align:right;\">{}</span>",
                idx + 1
            ));
        }
        match highlighter.highlight_line(line, &SYNTAX_SET) {
            Ok(ranges) => {
                if let Ok(highlighted) =
                    styled_line_to_highlighted_html(&ranges[..], IncludeBackground::No)
                {
                    html.push_str(&highlighted);
                } else {
                    html.push_str(&escape_html(line));
                }
            }
            Err(_) => html.push_str(&escape_html(line)),
        }
    }

    html
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_rust_and_python_code() {
        let themes = available_highlighting_themes();
        assert!(!themes.is_empty());

        let lines = highlight_code_lines("fn main() {\n    println!(\"hi\");\n}", "rs", "", false);
        assert_eq!(lines.len(), 3);
        assert!(!lines[0].is_empty());

        let html = highlight_code_to_html("def add(a, b):\n    return a + b\n", "py", "", false, true);
        assert!(html.contains("windown-ln"));
        assert!(html.contains("<span"));
    }
}
