use std::collections::HashMap;
use std::sync::LazyLock;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use regex::Regex;

use crate::assets::resolve_language_alias;
use crate::preferences::{AppPaths, CodeBlockAccessory, Preferences};
use crate::syntax::{escape_html, highlight_code_to_html};

/// Column alignment in rendered tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

/// Supported native diagram types (porting MacDown's Mermaid and Graphviz extensions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramKind {
    Mermaid,
    Graphviz,
}

/// Recursive YAML front-matter value (porting MacDown's `NSObject+HTMLTabularize`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrontMatterValue {
    Scalar(String),
    List(Vec<FrontMatterValue>),
    Map(Vec<(String, FrontMatterValue)>),
}

impl FrontMatterValue {
    pub fn to_html_table(&self) -> String {
        match self {
            Self::Scalar(s) => escape_html(s),
            Self::List(items) => {
                let mut s = String::from("<table class=\"front-matter\"><tbody><tr>");
                for item in items {
                    s.push_str("<td>");
                    s.push_str(&item.to_html_table());
                    s.push_str("</td>");
                }
                s.push_str("</tr></tbody></table>");
                s
            }
            Self::Map(entries) => {
                let mut s = String::from("<table class=\"front-matter\"><thead><tr>");
                for (k, _) in entries {
                    s.push_str("<th>");
                    s.push_str(&escape_html(k));
                    s.push_str("</th>");
                }
                s.push_str("</tr></thead><tbody><tr>");
                for (_, v) in entries {
                    s.push_str("<td>");
                    s.push_str(&v.to_html_table());
                    s.push_str("</td>");
                }
                s.push_str("</tr></tbody></table>");
                s
            }
        }
    }
}

/// Styled inline spans inside paragraphs, headings, table cells, list items, and blockquotes.
#[derive(Debug, Clone, PartialEq)]
pub enum InlineSpan {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
        strikethrough: bool,
        highlight: bool,
        superscript: bool,
        quote: bool,
    },
    Code(String),
    MathInline(String),
    Link {
        label: Vec<InlineSpan>,
        url: String,
        title: String,
    },
    Image {
        alt: String,
        url: String,
        title: String,
    },
    FootnoteRef {
        label: String,
        number: usize,
    },
    LineBreak,
}

/// A single list item (supporting nested blocks and optional task-list checkbox).
#[derive(Debug, Clone, PartialEq)]
pub struct ListItemNode {
    pub task: Option<TaskCheckbox>,
    pub blocks: Vec<PreviewBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskCheckbox {
    pub checked: bool,
    /// Approximate 0-based source line index so clicking in preview can toggle `[ ]` <-> `[x]`.
    pub source_line: Option<usize>,
    /// Ordinal index of task checkbox in the document.
    pub task_index: usize,
}

/// High-level semantic blocks for native GPU preview & vector PDF rendering.
#[derive(Debug, Clone, PartialEq)]
pub enum PreviewBlock {
    FrontMatter(Vec<(String, FrontMatterValue)>),
    Heading {
        level: u8,
        anchor_id: String,
        spans: Vec<InlineSpan>,
        source_line: usize,
    },
    Paragraph(Vec<InlineSpan>),
    CodeBlock {
        language: String,
        accessory_label: Option<String>,
        code: String,
    },
    Diagram {
        kind: DiagramKind,
        source: String,
    },
    MathBlock(String),
    BlockQuote(Vec<PreviewBlock>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItemNode>,
    },
    Table {
        alignments: Vec<TableAlign>,
        headers: Vec<Vec<InlineSpan>>,
        rows: Vec<Vec<Vec<InlineSpan>>>,
    },
    Toc,
    HorizontalRule,
    FootnotesSection(Vec<FootnoteEntry>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FootnoteEntry {
    pub label: String,
    pub number: usize,
    pub blocks: Vec<PreviewBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub level: u8,
    pub title: String,
    pub anchor_id: String,
    pub source_line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WordCounts {
    pub words: usize,
    pub characters: usize,
    pub characters_no_spaces: usize,
    pub lines: usize,
}

/// Complete parsed & rendered representation of a Markdown document.
#[derive(Debug, Clone)]
pub struct RenderedDocument {
    pub title: Option<String>,
    pub blocks: Vec<PreviewBlock>,
    pub outline: Vec<OutlineEntry>,
    pub counts: WordCounts,
    pub body_html: String,
    pub uses_math: bool,
    pub uses_mermaid: bool,
    pub uses_graphviz: bool,
}

/// Options matching MacDown's HTML Export panel (`Include styles`, `Include highlighting`).
#[derive(Debug, Clone, Copy)]
pub struct HtmlExportOptions {
    pub include_styles: bool,
    pub include_highlighting: bool,
}

impl Default for HtmlExportOptions {
    fn default() -> Self {
        Self {
            include_styles: true,
            include_highlighting: true,
        }
    }
}

// Private sentinel tokens used during pre-processing so pulldown-cmark preserves
// Hoedown-specific constructs cleanly without escaping or mangling inner math/markup.
const SENTINEL_UNDERLINE_OPEN: &str = "\u{E001}UO\u{E002}";
const SENTINEL_UNDERLINE_CLOSE: &str = "\u{E001}UC\u{E002}";
const SENTINEL_HIGHLIGHT_OPEN: &str = "\u{E001}HO\u{E002}";
const SENTINEL_HIGHLIGHT_CLOSE: &str = "\u{E001}HC\u{E002}";
const SENTINEL_SUP_OPEN: &str = "\u{E001}SO\u{E002}";
const SENTINEL_SUP_CLOSE: &str = "\u{E001}SC\u{E002}";
const SENTINEL_QUOTE_OPEN: &str = "\u{E001}QO\u{E002}";
const SENTINEL_QUOTE_CLOSE: &str = "\u{E001}QC\u{E002}";
const SENTINEL_MATH_BLOCK_PREFIX: &str = "\u{E001}MB:";
const SENTINEL_MATH_INLINE_PREFIX: &str = "\u{E001}MI:";
const SENTINEL_END: &str = "\u{E002}";

static AUTOLINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<url>https?://[^\s<>)\]]+|www\.[^\s<>)\]]+)")
        .expect("autolink regex")
});
static INTRA_STAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([A-Za-z0-9])\*([^\s*][^*]*?)\*([A-Za-z0-9])").expect("intra star regex")
});
static INTRA_UNDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([A-Za-z0-9])_([^\s_][^_]*?)_([A-Za-z0-9])").expect("intra under regex")
});
static UNDERLINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<pre>^|[^A-Za-z0-9_\\])_(?P<body>[^\s_](?:[^_\n]*?[^\s_])?)_(?P<post>[^A-Za-z0-9_]|$)")
        .expect("underline regex")
});
static HIGHLIGHT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"==([^\n=]+?)==").expect("highlight regex"));
static SUP_PAREN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\^\(([^)\n]+)\)").expect("sup paren regex"));
static SUP_WORD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?P<pre>^|[^\[\\])\^(?P<body>[A-Za-z0-9+\-]+)").expect("sup word regex"));
static QUOTE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?P<pre>^|[\s(\[{])"(?P<body>[^"\n]+)"(?P<post>[\s.,;:!?)\]}]|$)"#)
        .expect("quote regex")
});

/// Parse and render a Markdown document according to all active MacDown `Preferences`.
pub fn parse_markdown(markdown: &str, prefs: &Preferences) -> RenderedDocument {
    parse_markdown_with_options(markdown, prefs, prefs.html_syntax_highlighting)
}

pub fn parse_markdown_with_options(
    markdown: &str,
    prefs: &Preferences,
    enable_syntax_highlighting: bool,
) -> RenderedDocument {
    let normalized = markdown.replace("\r\n", "\n");
    let total_lines = normalized.lines().count().max(1);

    // 1. Optional Jekyll YAML front-matter extraction (`--- ... ---` at start of file).
    let (front_matter, body_src, body_line_offset) = if prefs.html_detect_front_matter {
        extract_front_matter(&normalized)
    } else {
        (None, normalized.as_str(), 0)
    };

    let front_matter_title = front_matter.as_ref().and_then(|entries| {
        entries.iter().find_map(|(k, v)| {
            if k.eq_ignore_ascii_case("title")
                && let FrontMatterValue::Scalar(s) = v
                && !s.trim().is_empty()
            {
                Some(s.trim().to_string())
            } else {
                None
            }
        })
    });

    // 2. Pre-process math blocks/spans & Hoedown inline extensions outside fenced/inline code.
    let mut math_store: Vec<String> = Vec::new();
    let preprocessed = preprocess_hoedown_extensions(body_src, prefs, &mut math_store);

    // 3. Configure pulldown-cmark options based on Preferences.
    let mut opts = Options::empty();
    if prefs.extension_tables {
        opts.insert(Options::ENABLE_TABLES);
    }
    if prefs.extension_strikethrough {
        opts.insert(Options::ENABLE_STRIKETHROUGH);
    }
    if prefs.extension_footnotes {
        opts.insert(Options::ENABLE_FOOTNOTES);
    }
    if prefs.html_task_list {
        opts.insert(Options::ENABLE_TASKLISTS);
    }
    // Quote takes precedence over SmartyPants if both are enabled (MacDown spec).
    if prefs.extension_smartypants && !prefs.extension_quote {
        opts.insert(Options::ENABLE_SMART_PUNCTUATION);
    }

    // Collect source line positions of headings and task checkboxes for sync scrolling & clicks.
    let heading_lines = scan_heading_source_lines(body_src, body_line_offset);
    let task_lines = scan_task_checkbox_lines(body_src, body_line_offset);

    let parser = Parser::new_ext(&preprocessed, opts);
    let events: Vec<Event<'_>> = parser.collect();

    let mut builder = AstBuilder::new(
        prefs,
        &math_store,
        heading_lines,
        task_lines,
        enable_syntax_highlighting,
    );
    if let Some(entries) = front_matter {
        builder
            .root_blocks
            .push(PreviewBlock::FrontMatter(entries));
    }
    builder.process_events(events);
    builder.finalize(front_matter_title, total_lines)
}

/// Build a full standalone HTML document using MacDown's Handlebars template (`Default.handlebars`).
pub fn render_standalone_html(
    markdown: &str,
    explicit_title: Option<&str>,
    prefs: &Preferences,
    paths: &AppPaths,
    export_opts: HtmlExportOptions,
) -> String {
    let doc = parse_markdown_with_options(
        markdown,
        prefs,
        prefs.html_syntax_highlighting && export_opts.include_highlighting,
    );

    let title = explicit_title
        .filter(|t| !t.trim().is_empty())
        .map(str::to_string)
        .or_else(|| doc.title.clone())
        .unwrap_or_default();

    let title_tag = if title.is_empty() {
        String::new()
    } else {
        format!("<title>{}</title>", escape_html(&title))
    };

    let mut style_tags = Vec::new();
    if export_opts.include_styles
        && let Some(css) = paths.read_style_css(&prefs.html_style_name)
    {
        style_tags.push(format!("<style type=\"text/css\">\n{css}\n</style>"));
    }
    // Task list, code-block accessory badge, and TOC helper rules matching MacDown's Extensions/*.css
    if export_opts.include_styles {
        style_tags.push(
            "<style type=\"text/css\">\n\
             li.task-list-item { list-style-type: none; }\n\
             li.task-list-item input[type=\"checkbox\"] { margin: 0 0.5em 0.15em -1.4em; vertical-align: middle; }\n\
             pre[data-information] { position: relative; padding-top: 2.1em; }\n\
             pre[data-information]::before { content: attr(data-information); position: absolute; top: 0; right: 0; padding: 2px 8px; font-size: 11px; opacity: 0.75; border-bottom-left-radius: 4px; background: rgba(127,127,127,0.18); }\n\
             table.front-matter { border-collapse: collapse; margin-bottom: 1.2em; }\n\
             table.front-matter th, table.front-matter td { border: 1px solid rgba(127,127,127,0.35); padding: 6px 10px; }\n\
             .windown-diagram svg { max-width: 100%; height: auto; display: block; margin: 1em auto; }\n\
             </style>"
                .to_string(),
        );
    }

    let mut script_tags = Vec::new();
    if prefs.html_mathjax && doc.uses_math {
        let inline_delims = if prefs.html_mathjax_inline_dollar {
            r#"[['$','$'], ['\\(','\\)']]"#
        } else {
            r#"[['\\(','\\)']]"#
        };
        script_tags.push(format!(
            "<script type=\"text/x-mathjax-config\">\n\
             MathJax.Hub.Config({{ tex2jax: {{ inlineMath: {inline_delims}, displayMath: [['$$','$$'], ['\\\\[','\\\\]']], processEscapes: true }} }});\n\
             </script>\n\
             <script type=\"text/javascript\" async src=\"https://cdnjs.cloudflare.com/ajax/libs/mathjax/2.7.9/MathJax.js?config=TeX-AMS-MML_HTMLorMML\"></script>"
        ));
    }

    let template = paths.read_html_template(&prefs.html_template_name);
    render_handlebars_template(&template, &title, &title_tag, &style_tags, &doc.body_html, &script_tags)
}

fn parse_fence_marker(trimmed_start: &str) -> Option<&'static str> {
    if trimmed_start.starts_with("```") {
        let ticks = trimmed_start.bytes().take_while(|&b| b == b'`').count();
        let info = &trimmed_start[ticks..];
        // CommonMark spec §4.5: backtick code fence info strings cannot contain backticks
        // (distinguishing ` ```` inline ```` ` from a fenced code block).
        if !info.contains('`') {
            return Some("```");
        }
    } else if trimmed_start.starts_with("~~~") {
        return Some("~~~");
    }
    None
}

/// Toggle the Nth task list checkbox (`[ ]` <-> `[x]`) in raw Markdown source and return updated text.
pub fn toggle_task_checkbox_in_markdown(markdown: &str, target_task_index: usize) -> Option<String> {
    static TASK_LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(\s*(?:[*+\-]|\d+\.)\s+\[)([ xX])(\])").expect("task line regex")
    });

    let mut current_idx = 0usize;
    let mut changed = false;
    let has_crlf = markdown.contains("\r\n");
    let normalized = markdown.replace("\r\n", "\n");
    let mut in_fence = false;
    let mut out_lines = Vec::new();

    for line in normalized.lines() {
        let trimmed = line.trim_start();
        if parse_fence_marker(trimmed).is_some() {
            in_fence = !in_fence;
            out_lines.push(line.to_string());
            continue;
        }
        if !in_fence
            && let Some(caps) = TASK_LINE_RE.captures(line)
        {
            if current_idx == target_task_index {
                let mark = if &caps[2] == " " { "x" } else { " " };
                let rest = &line[caps.get(0).unwrap().end()..];
                out_lines.push(format!("{}{}{}{}", &caps[1], mark, &caps[3], rest));
                changed = true;
            } else {
                out_lines.push(line.to_string());
            }
            current_idx += 1;
            continue;
        }
        out_lines.push(line.to_string());
    }

    if !changed {
        return None;
    }
    let sep = if has_crlf { "\r\n" } else { "\n" };
    let mut joined = out_lines.join(sep);
    if markdown.ends_with('\n') {
        joined.push_str(sep);
    }
    Some(joined)
}

/// Suggest a default filename stem from front-matter title or first Markdown heading
/// (porting `[MPDocument presumedFileName]`).
pub fn presumed_file_name(markdown: &str, prefs: &Preferences) -> String {
    let doc = parse_markdown(markdown, prefs);
    let candidate = doc
        .title
        .or_else(|| doc.outline.first().map(|h| h.title.clone()))
        .unwrap_or_else(|| "Untitled".to_string());
    let sanitized: String = candidate
        .chars()
        .map(|c| match c {
            '/' | '\\' | '|' | ':' | '*' | '?' | '"' | '<' | '>' => '-',
            other => other,
        })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

// ---------------------------------------------------------------------------
// Internal YAML Front-Matter Parser
// ---------------------------------------------------------------------------

fn extract_front_matter(text: &str) -> (Option<Vec<(String, FrontMatterValue)>>, &str, usize) {
    let Some(after_open) = text.strip_prefix("---\n") else {
        return (None, text, 0);
    };

    let mut offset = 0usize;
    let mut lines_consumed = 1usize;
    for line in after_open.split_inclusive('\n') {
        lines_consumed += 1;
        let trimmed = line.trim_end_matches('\n').trim_end_matches('\r');
        if trimmed == "---" || trimmed == "..." {
            let yaml_slice = &after_open[..offset];
            let remainder = &after_open[offset + line.len()..];
            let parsed = parse_yaml_front_matter(yaml_slice);
            if !parsed.is_empty() {
                return (Some(parsed), remainder, lines_consumed);
            }
            break;
        }
        offset += line.len();
    }

    (None, text, 0)
}

fn parse_yaml_front_matter(yaml: &str) -> Vec<(String, FrontMatterValue)> {
    let lines: Vec<&str> = yaml.lines().collect();
    parse_yaml_map(&lines, &mut 0, 0)
}

fn parse_yaml_map(lines: &[&str], idx: &mut usize, min_indent: usize) -> Vec<(String, FrontMatterValue)> {
    let mut entries = Vec::new();
    while *idx < lines.len() {
        let raw = lines[*idx];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            *idx += 1;
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent < min_indent || trimmed.starts_with("- ") {
            break;
        }

        let Some((key_raw, val_raw)) = trimmed.split_once(':') else {
            *idx += 1;
            continue;
        };
        let key = unquote_yaml_scalar(key_raw.trim());
        let val = val_raw.trim();
        *idx += 1;

        if !val.is_empty() {
            if let Some(inline_list) = val.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let items = inline_list
                    .split(',')
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .map(|p| FrontMatterValue::Scalar(unquote_yaml_scalar(p)))
                    .collect();
                entries.push((key, FrontMatterValue::List(items)));
            } else {
                entries.push((key, FrontMatterValue::Scalar(unquote_yaml_scalar(val))));
            }
        } else {
            // Inspect next non-empty line for nested list or nested map
            let mut look = *idx;
            while look < lines.len() && (lines[look].trim().is_empty() || lines[look].trim().starts_with('#')) {
                look += 1;
            }
            if look < lines.len() {
                let next_indent = lines[look].len() - lines[look].trim_start().len();
                let next_trimmed = lines[look].trim();
                if next_indent > indent && next_trimmed.starts_with("- ") {
                    let list = parse_yaml_list(lines, idx, next_indent);
                    entries.push((key, FrontMatterValue::List(list)));
                    continue;
                } else if next_indent > indent {
                    let submap = parse_yaml_map(lines, idx, next_indent);
                    entries.push((key, FrontMatterValue::Map(submap)));
                    continue;
                }
            }
            entries.push((key, FrontMatterValue::Scalar(String::new())));
        }
    }
    entries
}

fn parse_yaml_list(lines: &[&str], idx: &mut usize, min_indent: usize) -> Vec<FrontMatterValue> {
    let mut items = Vec::new();
    while *idx < lines.len() {
        let raw = lines[*idx];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            *idx += 1;
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent < min_indent {
            break;
        }
        if let Some(item_val) = trimmed.strip_prefix("- ") {
            items.push(FrontMatterValue::Scalar(unquote_yaml_scalar(item_val.trim())));
            *idx += 1;
        } else {
            break;
        }
    }
    items
}

fn unquote_yaml_scalar(s: &str) -> String {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        return s[1..s.len() - 1].to_string();
    }
    s.to_string()
}

// ---------------------------------------------------------------------------
// Hoedown Extensions Preprocessor
// ---------------------------------------------------------------------------

fn preprocess_hoedown_extensions(
    input: &str,
    prefs: &Preferences,
    math_store: &mut Vec<String>,
) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    let mut in_fence: Option<&str> = None;
    let mut in_math_block_delim: Option<&str> = None;
    let mut math_block_buf = String::new();

    for line in input.split_inclusive('\n') {
        let trimmed = line.trim();

        // Handle multi-line block math `$$ ... $$` or `\[ ... \]`
        if let Some(end_delim) = in_math_block_delim {
            if let Some(pos) = trimmed.find(end_delim) {
                math_block_buf.push_str(&trimmed[..pos]);
                let id = math_store.len();
                math_store.push(math_block_buf.trim().to_string());
                out.push_str(&format!(
                    "\n{SENTINEL_MATH_BLOCK_PREFIX}{id}{SENTINEL_END}\n\n"
                ));
                math_block_buf.clear();
                in_math_block_delim = None;
            } else {
                math_block_buf.push_str(line);
            }
            continue;
        }

        // Handle fenced code blocks (or disable them if `extension_fenced_code == false`)
        if let Some(marker) = parse_fence_marker(trimmed) {
            if !prefs.extension_fenced_code {
                out.push_str("\\");
                out.push_str(line);
                continue;
            }
            if let Some(open_marker) = in_fence {
                if open_marker == marker {
                    in_fence = None;
                }
            } else {
                in_fence = Some(marker);
            }
            out.push_str(line);
            continue;
        }

        if in_fence.is_some() {
            out.push_str(line);
            continue;
        }

        // Indented code block (4 spaces or tab): leave untouched unless inside list
        if (line.starts_with("    ") || line.starts_with('\t'))
            && !trimmed.starts_with('*')
            && !trimmed.starts_with('-')
            && !trimmed.starts_with('+')
        {
            out.push_str(line);
            continue;
        }

        // Single-line or opening multi-line block math when MathJax is enabled
        if prefs.html_mathjax {
            if trimmed.starts_with("$$") {
                let after = &trimmed[2..];
                if let Some(end_pos) = after.find("$$") {
                    let expr = after[..end_pos].trim().to_string();
                    let id = math_store.len();
                    math_store.push(expr);
                    out.push_str(&format!(
                        "\n{SENTINEL_MATH_BLOCK_PREFIX}{id}{SENTINEL_END}\n\n"
                    ));
                    continue;
                } else {
                    in_math_block_delim = Some("$$");
                    math_block_buf.push_str(after);
                    if !after.is_empty() {
                        math_block_buf.push('\n');
                    }
                    continue;
                }
            }
            for (open_d, close_d) in [("\\\\[", "\\\\]"), ("\\[", "\\]")] {
                if let Some(after) = trimmed.strip_prefix(open_d) {
                    if let Some(end_pos) = after.find(close_d) {
                        let expr = after[..end_pos].trim().to_string();
                        let id = math_store.len();
                        math_store.push(expr);
                        out.push_str(&format!(
                            "\n{SENTINEL_MATH_BLOCK_PREFIX}{id}{SENTINEL_END}\n\n"
                        ));
                        math_block_buf.clear();
                        in_math_block_delim = Some(""); // marker for handled
                        break;
                    } else {
                        in_math_block_delim = Some(close_d);
                        math_block_buf.push_str(after);
                        if !after.is_empty() {
                            math_block_buf.push('\n');
                        }
                        break;
                    }
                }
            }
            if in_math_block_delim == Some("") {
                in_math_block_delim = None;
                continue;
            } else if in_math_block_delim.is_some() {
                continue;
            }
        }

        // Process inline segments outside backtick code spans
        let processed_line = transform_line_outside_code_spans(line, prefs, math_store);
        out.push_str(&processed_line);
    }

    if in_math_block_delim.is_some() && !math_block_buf.is_empty() {
        let id = math_store.len();
        math_store.push(math_block_buf.trim().to_string());
        out.push_str(&format!(
            "\n{SENTINEL_MATH_BLOCK_PREFIX}{id}{SENTINEL_END}\n\n"
        ));
    }

    out
}

fn transform_line_outside_code_spans(
    line: &str,
    prefs: &Preferences,
    math_store: &mut Vec<String>,
) -> String {
    let mut result = String::with_capacity(line.len() + 16);
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;

    while i < bytes.len() {
        if bytes[i] == b'`' {
            if plain_start < i {
                result.push_str(&transform_plain_inline_segment(
                    &line[plain_start..i],
                    prefs,
                    math_store,
                ));
            }
            let tick_start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            let tick_count = i - tick_start;
            let ticks = &line[tick_start..i];
            if let Some(close_rel) = line[i..].find(ticks) {
                let end_idx = i + close_rel + tick_count;
                result.push_str(&line[tick_start..end_idx]);
                i = end_idx;
                plain_start = i;
            } else {
                result.push_str(ticks);
                plain_start = i;
            }
        } else {
            i += 1;
        }
    }

    if plain_start < line.len() {
        result.push_str(&transform_plain_inline_segment(
            &line[plain_start..],
            prefs,
            math_store,
        ));
    }
    result
}

fn transform_plain_inline_segment(
    seg: &str,
    prefs: &Preferences,
    math_store: &mut Vec<String>,
) -> String {
    let mut s = seg.to_string();

    // 1. Extract inline math `\\( ... \\)`, `\( ... \)`, and optional `$ ... $`
    if prefs.html_mathjax {
        s = extract_delimited_math(&s, "\\\\(", "\\\\)", math_store);
        s = extract_delimited_math(&s, "\\(", "\\)", math_store);
        if prefs.html_mathjax_inline_dollar {
            s = extract_inline_dollar_math(&s, math_store);
        }
    }

    // 2. Disable intra-word emphasis when `extension_intra_emphasis == false`
    if !prefs.extension_intra_emphasis {
        s = INTRA_STAR_RE.replace_all(&s, "$1\\*$2\\*$3").into_owned();
        s = INTRA_UNDER_RE.replace_all(&s, "$1\\_$2\\_$3").into_owned();
    }

    // 3. Underline (`_text_` -> sentinel underline instead of emphasis) when enabled
    if prefs.extension_underline {
        s = UNDERLINE_RE
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                format!(
                    "{}{SENTINEL_UNDERLINE_OPEN}{}{SENTINEL_UNDERLINE_CLOSE}{}",
                    &caps["pre"], &caps["body"], &caps["post"]
                )
            })
            .into_owned();
    }

    // 4. Highlight (`==text==`)
    if prefs.extension_highlight {
        s = HIGHLIGHT_RE
            .replace_all(
                &s,
                format!("{SENTINEL_HIGHLIGHT_OPEN}$1{SENTINEL_HIGHLIGHT_CLOSE}"),
            )
            .into_owned();
    }

    // 5. Superscript (`^(text)` and `^word`, avoiding `[^footnote]` syntax)
    if prefs.extension_superscript {
        s = SUP_PAREN_RE
            .replace_all(&s, format!("{SENTINEL_SUP_OPEN}$1{SENTINEL_SUP_CLOSE}"))
            .into_owned();
        s = SUP_WORD_RE
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                format!(
                    "{}{SENTINEL_SUP_OPEN}{}{SENTINEL_SUP_CLOSE}",
                    &caps["pre"], &caps["body"]
                )
            })
            .into_owned();
    }

    // 6. Quote (`"text"` -> `<q>text</q>`)
    if prefs.extension_quote {
        s = QUOTE_RE
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                format!(
                    "{}{SENTINEL_QUOTE_OPEN}{}{SENTINEL_QUOTE_CLOSE}{}",
                    &caps["pre"], &caps["body"], &caps["post"]
                )
            })
            .into_owned();
    }

    // 7. Bare URL autolink (`http://...`, `https://...`, `www....`) when enabled,
    // carefully skipping URLs already inside `[label](url)` or `<url>`.
    if prefs.extension_autolink {
        s = autolink_bare_urls(&s);
    }

    s
}

fn autolink_bare_urls(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    let mut last_end = 0usize;

    for m in AUTOLINK_RE.find_iter(input) {
        let start = m.start();
        let mut end = m.end();

        // Check preceding context: skip if inside `](url)` or `<url>` or attached to word char
        let before = &input[..start];
        let prev_char = before.chars().next_back();
        let is_inside_markdown_link = before.ends_with("](")
            || before.ends_with("]: ")
            || before.ends_with("]:\t")
            || prev_char == Some('<')
            || prev_char == Some('"')
            || prev_char == Some('\'')
            || prev_char.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '=');

        if is_inside_markdown_link {
            continue;
        }

        // Trim trailing sentence punctuation (`.`, `,`, `;`, `:`, `!`, `?`) from bare URLs
        while end > start {
            let last_ch = input[start..end].chars().next_back().unwrap();
            if matches!(last_ch, '.' | ',' | ';' | ':' | '!' | '?') {
                end -= last_ch.len_utf8();
            } else {
                break;
            }
        }
        if end <= start {
            continue;
        }

        out.push_str(&input[last_end..start]);
        let url = &input[start..end];
        let href = if url.starts_with("www.") {
            format!("https://{url}")
        } else {
            url.to_string()
        };
        out.push_str(&format!("[{url}]({href})"));
        last_end = end;
    }

    out.push_str(&input[last_end..]);
    out
}

fn extract_delimited_math(
    input: &str,
    open: &str,
    close: &str,
    math_store: &mut Vec<String>,
) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        if let Some(end) = after_open.find(close) {
            let expr = after_open[..end].trim().to_string();
            let id = math_store.len();
            math_store.push(expr);
            out.push_str(&format!("{SENTINEL_MATH_INLINE_PREFIX}{id}{SENTINEL_END}"));
            rest = &after_open[end + close.len()..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn extract_inline_dollar_math(input: &str, math_store: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (byte_idx, ch) = chars[i];
        let prev_backslash = i > 0 && chars[i - 1].1 == '\\';
        let next_dollar = i + 1 < chars.len() && chars[i + 1].1 == '$';
        if ch == '$' && !prev_backslash && !next_dollar {
            // Find matching closing `$` not preceded by `\` and without leading/trailing space
            if i + 1 < chars.len() && !chars[i + 1].1.is_whitespace() {
                let mut close_idx = None;
                let mut j = i + 1;
                while j < chars.len() {
                    if chars[j].1 == '$' && chars[j - 1].1 != '\\' && !chars[j - 1].1.is_whitespace()
                    {
                        close_idx = Some(j);
                        break;
                    }
                    j += 1;
                }
                if let Some(end_j) = close_idx {
                    let expr_start = chars[i + 1].0;
                    let expr_end = chars[end_j].0;
                    let expr = input[expr_start..expr_end].to_string();
                    let id = math_store.len();
                    math_store.push(expr);
                    out.push_str(&format!("{SENTINEL_MATH_INLINE_PREFIX}{id}{SENTINEL_END}"));
                    i = end_j + 1;
                    continue;
                }
            }
        }
        let next_byte = if i + 1 < chars.len() {
            chars[i + 1].0
        } else {
            input.len()
        };
        out.push_str(&input[byte_idx..next_byte]);
        i += 1;
    }
    out
}

fn scan_heading_source_lines(body: &str, base_offset: usize) -> Vec<usize> {
    let mut lines_out = Vec::new();
    let mut in_fence = false;
    let lines: Vec<&str> = body.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if parse_fence_marker(trimmed).is_some() {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&hashes)
                && trimmed.chars().nth(hashes).is_some_and(char::is_whitespace)
            {
                lines_out.push(base_offset + idx);
                continue;
            }
        }
        // Setext headings (`===` or `---` under non-empty line)
        if idx > 0 && !lines[idx - 1].trim().is_empty() && trimmed.len() >= 2 {
            let prev = lines[idx - 1].trim();
            if !prev.starts_with('-')
                && !prev.starts_with('*')
                && (trimmed.chars().all(|c| c == '=') || trimmed.chars().all(|c| c == '-'))
            {
                lines_out.push(base_offset + idx - 1);
            }
        }
    }
    lines_out
}

fn scan_task_checkbox_lines(body: &str, base_offset: usize) -> Vec<usize> {
    static TASK_SCAN_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*(?:[*+\-]|\d+\.)\s+\[[ xX]\]").expect("task scan regex")
    });
    let mut out = Vec::new();
    let mut in_fence = false;
    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if parse_fence_marker(trimmed).is_some() {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && TASK_SCAN_RE.is_match(line) {
            out.push(base_offset + idx);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// AST & HTML Builder
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
struct InlineStyleState {
    bold: usize,
    italic: usize,
    underline: bool,
    strikethrough: usize,
    highlight: bool,
    superscript: bool,
    quote: bool,
}

enum ContainerFrame {
    BlockQuote(Vec<PreviewBlock>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItemNode>,
    },
    ListItem {
        task: Option<TaskCheckbox>,
        blocks: Vec<PreviewBlock>,
        inline_buf: Vec<InlineSpan>,
    },
    FootnoteDef {
        label: String,
        blocks: Vec<PreviewBlock>,
    },
    Table {
        alignments: Vec<TableAlign>,
        headers: Vec<Vec<InlineSpan>>,
        rows: Vec<Vec<Vec<InlineSpan>>>,
        in_head: bool,
        current_row: Vec<Vec<InlineSpan>>,
        current_cell: Vec<InlineSpan>,
    },
}

struct AstBuilder<'a> {
    prefs: &'a Preferences,
    math_store: &'a [String],
    heading_lines: Vec<usize>,
    heading_cursor: usize,
    task_lines: Vec<usize>,
    task_cursor: usize,
    enable_syntax_highlighting: bool,

    root_blocks: Vec<PreviewBlock>,
    containers: Vec<ContainerFrame>,
    outline: Vec<OutlineEntry>,

    footnote_numbers: HashMap<String, usize>,
    footnote_order: Vec<String>,
    footnote_defs: HashMap<String, Vec<PreviewBlock>>,

    uses_math: bool,
    uses_mermaid: bool,
    uses_graphviz: bool,
}

impl<'a> AstBuilder<'a> {
    fn new(
        prefs: &'a Preferences,
        math_store: &'a [String],
        heading_lines: Vec<usize>,
        task_lines: Vec<usize>,
        enable_syntax_highlighting: bool,
    ) -> Self {
        Self {
            prefs,
            math_store,
            heading_lines,
            heading_cursor: 0,
            task_lines,
            task_cursor: 0,
            enable_syntax_highlighting,
            root_blocks: Vec::new(),
            containers: Vec::new(),
            outline: Vec::new(),
            footnote_numbers: HashMap::new(),
            footnote_order: Vec::new(),
            footnote_defs: HashMap::new(),
            uses_math: false,
            uses_mermaid: false,
            uses_graphviz: false,
        }
    }

    fn footnote_number(&mut self, label: &str) -> usize {
        if let Some(&n) = self.footnote_numbers.get(label) {
            return n;
        }
        let next = self.footnote_order.len() + 1;
        self.footnote_order.push(label.to_string());
        self.footnote_numbers.insert(label.to_string(), next);
        next
    }

    fn push_block(&mut self, block: PreviewBlock) {
        if let Some(top) = self.containers.last_mut() {
            match top {
                ContainerFrame::BlockQuote(blocks) | ContainerFrame::FootnoteDef { blocks, .. } => {
                    blocks.push(block);
                    return;
                }
                ContainerFrame::ListItem {
                    blocks, inline_buf, ..
                } => {
                    if !inline_buf.is_empty() {
                        blocks.push(PreviewBlock::Paragraph(std::mem::take(inline_buf)));
                    }
                    blocks.push(block);
                    return;
                }
                _ => {}
            }
        }
        self.root_blocks.push(block);
    }

    fn process_events(&mut self, events: Vec<Event<'_>>) {
        let mut style = InlineStyleState::default();
        let mut current_inlines: Vec<InlineSpan> = Vec::new();
        let mut in_paragraph = false;
        let mut in_heading: Option<u8> = None;
        let mut in_code_block: Option<String> = None;
        let mut code_buf = String::new();
        let mut link_stack: Vec<(String, String, Vec<InlineSpan>)> = Vec::new();
        let mut image_stack: Vec<(String, String, String)> = Vec::new();

        for ev in events {
            match ev {
                Event::Start(tag) => match tag {
                    Tag::Paragraph => {
                        in_paragraph = true;
                        current_inlines.clear();
                    }
                    Tag::Heading { level, .. } => {
                        in_heading = Some(heading_level_u8(level));
                        current_inlines.clear();
                    }
                    Tag::BlockQuote(_) => {
                        self.flush_list_item_inlines(&mut current_inlines);
                        self.containers.push(ContainerFrame::BlockQuote(Vec::new()));
                    }
                    Tag::CodeBlock(kind) => {
                        self.flush_list_item_inlines(&mut current_inlines);
                        let info = match kind {
                            CodeBlockKind::Fenced(lang) => lang.to_string(),
                            CodeBlockKind::Indented => String::new(),
                        };
                        in_code_block = Some(info);
                        code_buf.clear();
                    }
                    Tag::List(start_opt) => {
                        self.flush_list_item_inlines(&mut current_inlines);
                        self.containers.push(ContainerFrame::List {
                            ordered: start_opt.is_some(),
                            start: start_opt.unwrap_or(1),
                            items: Vec::new(),
                        });
                    }
                    Tag::Item => {
                        self.containers.push(ContainerFrame::ListItem {
                            task: None,
                            blocks: Vec::new(),
                            inline_buf: Vec::new(),
                        });
                    }
                    Tag::FootnoteDefinition(label) => {
                        self.containers.push(ContainerFrame::FootnoteDef {
                            label: label.to_string(),
                            blocks: Vec::new(),
                        });
                    }
                    Tag::Table(aligns) => {
                        let alignments = aligns
                            .into_iter()
                            .map(|a| match a {
                                Alignment::Center => TableAlign::Center,
                                Alignment::Right => TableAlign::Right,
                                Alignment::None | Alignment::Left => TableAlign::Left,
                            })
                            .collect();
                        self.containers.push(ContainerFrame::Table {
                            alignments,
                            headers: Vec::new(),
                            rows: Vec::new(),
                            in_head: false,
                            current_row: Vec::new(),
                            current_cell: Vec::new(),
                        });
                    }
                    Tag::TableHead => {
                        if let Some(ContainerFrame::Table {
                            in_head,
                            current_row,
                            ..
                        }) = self.containers.last_mut()
                        {
                            *in_head = true;
                            current_row.clear();
                        }
                    }
                    Tag::TableRow => {
                        if let Some(ContainerFrame::Table { current_row, .. }) =
                            self.containers.last_mut()
                        {
                            current_row.clear();
                        }
                    }
                    Tag::TableCell => {
                        if let Some(ContainerFrame::Table { current_cell, .. }) =
                            self.containers.last_mut()
                        {
                            current_cell.clear();
                        }
                    }
                    Tag::Emphasis => style.italic += 1,
                    Tag::Strong => style.bold += 1,
                    Tag::Strikethrough => style.strikethrough += 1,
                    Tag::Link {
                        dest_url, title, ..
                    } => {
                        link_stack.push((dest_url.to_string(), title.to_string(), Vec::new()));
                    }
                    Tag::Image {
                        dest_url, title, ..
                    } => {
                        image_stack.push((dest_url.to_string(), title.to_string(), String::new()));
                    }
                    _ => {}
                },

                Event::End(tag_end) => match tag_end {
                    TagEnd::Paragraph => {
                        in_paragraph = false;
                        let spans = std::mem::take(&mut current_inlines);
                        if let Some(block) = self.classify_paragraph(spans) {
                            self.push_block(block);
                        }
                    }
                    TagEnd::Heading(_) => {
                        if let Some(level) = in_heading.take() {
                            let spans = std::mem::take(&mut current_inlines);
                            let anchor_id = format!("toc_{}", self.outline.len());
                            let title = plain_text_from_spans(&spans);
                            let source_line = self
                                .heading_lines
                                .get(self.heading_cursor)
                                .copied()
                                .unwrap_or(0);
                            self.heading_cursor += 1;
                            self.outline.push(OutlineEntry {
                                level,
                                title,
                                anchor_id: anchor_id.clone(),
                                source_line,
                            });
                            self.push_block(PreviewBlock::Heading {
                                level,
                                anchor_id,
                                spans,
                                source_line,
                            });
                        }
                    }
                    TagEnd::BlockQuote(_) => {
                        if let Some(ContainerFrame::BlockQuote(blocks)) = self.containers.pop() {
                            self.push_block(PreviewBlock::BlockQuote(blocks));
                        }
                    }
                    TagEnd::CodeBlock => {
                        if let Some(raw_info) = in_code_block.take() {
                            let block = self.build_code_or_diagram_block(&raw_info, &code_buf);
                            code_buf.clear();
                            self.push_block(block);
                        }
                    }
                    TagEnd::Item => {
                        if let Some(ContainerFrame::ListItem {
                            task,
                            mut blocks,
                            mut inline_buf,
                        }) = self.containers.pop()
                        {
                            inline_buf.append(&mut current_inlines);
                            if !inline_buf.is_empty() {
                                blocks.insert(0, PreviewBlock::Paragraph(inline_buf));
                            }
                            if let Some(ContainerFrame::List { items, .. }) =
                                self.containers.last_mut()
                            {
                                items.push(ListItemNode { task, blocks });
                            }
                        }
                    }
                    TagEnd::List(_) => {
                        if let Some(ContainerFrame::List {
                            ordered,
                            start,
                            items,
                        }) = self.containers.pop()
                        {
                            self.push_block(PreviewBlock::List {
                                ordered,
                                start,
                                items,
                            });
                        }
                    }
                    TagEnd::FootnoteDefinition => {
                        if let Some(ContainerFrame::FootnoteDef { label, blocks }) =
                            self.containers.pop()
                        {
                            self.footnote_defs.insert(label, blocks);
                        }
                    }
                    TagEnd::TableCell => {
                        if let Some(ContainerFrame::Table {
                            current_row,
                            current_cell,
                            ..
                        }) = self.containers.last_mut()
                        {
                            current_row.push(std::mem::take(current_cell));
                        }
                    }
                    TagEnd::TableHead => {
                        if let Some(ContainerFrame::Table {
                            in_head,
                            headers,
                            current_row,
                            ..
                        }) = self.containers.last_mut()
                        {
                            *in_head = false;
                            *headers = std::mem::take(current_row);
                        }
                    }
                    TagEnd::TableRow => {
                        if let Some(ContainerFrame::Table {
                            in_head,
                            rows,
                            current_row,
                            ..
                        }) = self.containers.last_mut()
                            && !*in_head
                        {
                            rows.push(std::mem::take(current_row));
                        }
                    }
                    TagEnd::Table => {
                        if let Some(ContainerFrame::Table {
                            alignments,
                            headers,
                            rows,
                            ..
                        }) = self.containers.pop()
                        {
                            self.push_block(PreviewBlock::Table {
                                alignments,
                                headers,
                                rows,
                            });
                        }
                    }
                    TagEnd::Emphasis => style.italic = style.italic.saturating_sub(1),
                    TagEnd::Strong => style.bold = style.bold.saturating_sub(1),
                    TagEnd::Strikethrough => {
                        style.strikethrough = style.strikethrough.saturating_sub(1)
                    }
                    TagEnd::Link => {
                        if let Some((url, title, label)) = link_stack.pop() {
                            let span = InlineSpan::Link { label, url, title };
                            Self::emit_inline_span(
                                span,
                                &mut link_stack,
                                &mut self.containers,
                                &mut current_inlines,
                                in_paragraph || in_heading.is_some(),
                            );
                        }
                    }
                    TagEnd::Image => {
                        if let Some((url, title, alt)) = image_stack.pop() {
                            let span = InlineSpan::Image { alt, url, title };
                            Self::emit_inline_span(
                                span,
                                &mut link_stack,
                                &mut self.containers,
                                &mut current_inlines,
                                in_paragraph || in_heading.is_some(),
                            );
                        }
                    }
                    _ => {}
                },

                Event::Text(text) => {
                    if in_code_block.is_some() {
                        code_buf.push_str(&text);
                        continue;
                    }
                    if let Some((_, _, alt)) = image_stack.last_mut() {
                        alt.push_str(&text);
                        continue;
                    }
                    let parsed_spans = self.expand_sentinels_in_text(&text, &mut style);
                    for span in parsed_spans {
                        Self::emit_inline_span(
                            span,
                            &mut link_stack,
                            &mut self.containers,
                            &mut current_inlines,
                            in_paragraph || in_heading.is_some(),
                        );
                    }
                }

                Event::Code(code) => {
                    if let Some((_, _, alt)) = image_stack.last_mut() {
                        alt.push_str(&code);
                        continue;
                    }
                    Self::emit_inline_span(
                        InlineSpan::Code(code.to_string()),
                        &mut link_stack,
                        &mut self.containers,
                        &mut current_inlines,
                        in_paragraph || in_heading.is_some(),
                    );
                }

                Event::SoftBreak => {
                    let span = if self.prefs.html_hard_wrap {
                        InlineSpan::LineBreak
                    } else {
                        InlineSpan::Text {
                            text: " ".to_string(),
                            bold: style.bold > 0,
                            italic: style.italic > 0,
                            underline: style.underline,
                            strikethrough: style.strikethrough > 0,
                            highlight: style.highlight,
                            superscript: style.superscript,
                            quote: style.quote,
                        }
                    };
                    Self::emit_inline_span(
                        span,
                        &mut link_stack,
                        &mut self.containers,
                        &mut current_inlines,
                        in_paragraph || in_heading.is_some(),
                    );
                }

                Event::HardBreak => {
                    Self::emit_inline_span(
                        InlineSpan::LineBreak,
                        &mut link_stack,
                        &mut self.containers,
                        &mut current_inlines,
                        in_paragraph || in_heading.is_some(),
                    );
                }

                Event::Rule => {
                    self.push_block(PreviewBlock::HorizontalRule);
                }

                Event::TaskListMarker(checked) => {
                    let source_line = self.task_lines.get(self.task_cursor).copied();
                    let task_index = self.task_cursor;
                    self.task_cursor += 1;
                    if let Some(ContainerFrame::ListItem { task, .. }) = self.containers.last_mut()
                    {
                        *task = Some(TaskCheckbox {
                            checked,
                            source_line,
                            task_index,
                        });
                    }
                }

                Event::FootnoteReference(label) => {
                    let label_str = label.to_string();
                    let number = self.footnote_number(&label_str);
                    Self::emit_inline_span(
                        InlineSpan::FootnoteRef {
                            label: label_str,
                            number,
                        },
                        &mut link_stack,
                        &mut self.containers,
                        &mut current_inlines,
                        in_paragraph || in_heading.is_some(),
                    );
                }

                Event::Html(html_piece) | Event::InlineHtml(html_piece) => {
                    // Handle simple `<br>`, `<u>`, `<mark>`, `<sup>`, `<del>`, or strip/preserve text
                    let lower = html_piece.trim().to_ascii_lowercase();
                    if lower == "<br>" || lower == "<br/>" || lower == "<br />" {
                        Self::emit_inline_span(
                            InlineSpan::LineBreak,
                            &mut link_stack,
                            &mut self.containers,
                            &mut current_inlines,
                            in_paragraph || in_heading.is_some(),
                        );
                    } else if lower == "<u>" {
                        style.underline = true;
                    } else if lower == "</u>" {
                        style.underline = false;
                    } else if lower == "<mark>" {
                        style.highlight = true;
                    } else if lower == "</mark>" {
                        style.highlight = false;
                    } else if lower == "<sup>" {
                        style.superscript = true;
                    } else if lower == "</sup>" {
                        style.superscript = false;
                    }
                }

                _ => {}
            }
        }
    }

    fn flush_list_item_inlines(&mut self, current_inlines: &mut Vec<InlineSpan>) {
        if let Some(ContainerFrame::ListItem {
            blocks, inline_buf, ..
        }) = self.containers.last_mut()
        {
            inline_buf.append(current_inlines);
            if !inline_buf.is_empty() {
                blocks.push(PreviewBlock::Paragraph(std::mem::take(inline_buf)));
            }
        }
    }

    fn emit_inline_span(
        span: InlineSpan,
        link_stack: &mut [(String, String, Vec<InlineSpan>)],
        containers: &mut [ContainerFrame],
        current_inlines: &mut Vec<InlineSpan>,
        in_para_or_heading: bool,
    ) {
        if let Some((_, _, link_children)) = link_stack.last_mut() {
            link_children.push(span);
            return;
        }
        if let Some(ContainerFrame::Table { current_cell, .. }) = containers.last_mut() {
            current_cell.push(span);
            return;
        }
        if !in_para_or_heading
            && let Some(ContainerFrame::ListItem { inline_buf, .. }) = containers.last_mut()
        {
            inline_buf.push(span);
            return;
        }
        current_inlines.push(span);
    }

    fn classify_paragraph(&mut self, spans: Vec<InlineSpan>) -> Option<PreviewBlock> {
        if spans.is_empty() {
            return None;
        }
        let all_plain_text = spans.iter().all(|s| matches!(s, InlineSpan::Text { .. }));
        if all_plain_text {
            let joined = plain_text_from_spans(&spans);
            let trimmed = joined.trim();
            if self.prefs.html_renders_toc && trimmed.eq_ignore_ascii_case("[toc]") {
                return Some(PreviewBlock::Toc);
            }
            if let Some(id_str) = trimmed
                .strip_prefix(SENTINEL_MATH_BLOCK_PREFIX)
                .and_then(|s| s.strip_suffix(SENTINEL_END))
                && let Ok(id) = id_str.parse::<usize>()
                && let Some(expr) = self.math_store.get(id)
            {
                self.uses_math = true;
                return Some(PreviewBlock::MathBlock(expr.clone()));
            }
        }
        Some(PreviewBlock::Paragraph(spans))
    }

    fn build_code_or_diagram_block(&mut self, raw_info: &str, code_buf: &str) -> PreviewBlock {
        let info = raw_info.trim();
        let (lang_part, custom_part) =
            if self.prefs.html_code_block_accessory == CodeBlockAccessory::CustomInformation {
                match info.split_once(':') {
                    Some((front, back)) => (front.trim(), Some(back.trim().to_string())),
                    None => (info, None),
                }
            } else {
                let token = info.split_whitespace().next().unwrap_or("");
                (token, None)
            };

        let resolved_lang = resolve_language_alias(lang_part);
        let clean_code = code_buf.strip_suffix('\n').unwrap_or(code_buf).to_string();

        if self.prefs.html_mermaid && resolved_lang == "mermaid" {
            self.uses_mermaid = true;
            return PreviewBlock::Diagram {
                kind: DiagramKind::Mermaid,
                source: clean_code,
            };
        }
        if self.prefs.html_graphviz && (resolved_lang == "dot" || resolved_lang == "graphviz") {
            self.uses_graphviz = true;
            return PreviewBlock::Diagram {
                kind: DiagramKind::Graphviz,
                source: clean_code,
            };
        }

        let accessory_label = match self.prefs.html_code_block_accessory {
            CodeBlockAccessory::None => None,
            CodeBlockAccessory::LanguageName => {
                if resolved_lang.is_empty() {
                    None
                } else {
                    Some(resolved_lang.clone())
                }
            }
            CodeBlockAccessory::CustomInformation => custom_part.filter(|s| !s.is_empty()),
        };

        PreviewBlock::CodeBlock {
            language: resolved_lang,
            accessory_label,
            code: clean_code,
        }
    }

    fn expand_sentinels_in_text(
        &mut self,
        raw: &str,
        style: &mut InlineStyleState,
    ) -> Vec<InlineSpan> {
        if !raw.contains('\u{E001}') {
            return vec![Self::make_text_span(raw.to_string(), *style)];
        }

        let mut spans = Vec::new();
        let mut rest = raw;

        while let Some(pos) = rest.find('\u{E001}') {
            if pos > 0 {
                spans.push(Self::make_text_span(rest[..pos].to_string(), *style));
            }
            let after = &rest[pos..];
            if let Some(stripped) = after.strip_prefix(SENTINEL_UNDERLINE_OPEN) {
                style.underline = true;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_UNDERLINE_CLOSE) {
                style.underline = false;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_HIGHLIGHT_OPEN) {
                style.highlight = true;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_HIGHLIGHT_CLOSE) {
                style.highlight = false;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_SUP_OPEN) {
                style.superscript = true;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_SUP_CLOSE) {
                style.superscript = false;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_QUOTE_OPEN) {
                style.quote = true;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_QUOTE_CLOSE) {
                style.quote = false;
                rest = stripped;
            } else if let Some(stripped) = after.strip_prefix(SENTINEL_MATH_INLINE_PREFIX) {
                if let Some(end_idx) = stripped.find(SENTINEL_END) {
                    if let Ok(id) = stripped[..end_idx].parse::<usize>()
                        && let Some(expr) = self.math_store.get(id)
                    {
                        self.uses_math = true;
                        spans.push(InlineSpan::MathInline(expr.clone()));
                    }
                    rest = &stripped[end_idx + SENTINEL_END.len()..];
                } else {
                    spans.push(Self::make_text_span(after.to_string(), *style));
                    return spans;
                }
            } else if after.starts_with(SENTINEL_MATH_BLOCK_PREFIX) {
                // Keep block sentinel intact so `classify_paragraph` turns it into `MathBlock`.
                spans.push(Self::make_text_span(after.to_string(), *style));
                return spans;
            } else {
                // Advance past unknown sentinel char
                let next = '\u{E001}'.len_utf8();
                spans.push(Self::make_text_span(after[..next].to_string(), *style));
                rest = &after[next..];
            }
        }

        if !rest.is_empty() {
            spans.push(Self::make_text_span(rest.to_string(), *style));
        }
        spans
    }

    fn make_text_span(text: String, style: InlineStyleState) -> InlineSpan {
        InlineSpan::Text {
            text,
            bold: style.bold > 0,
            italic: style.italic > 0,
            underline: style.underline,
            strikethrough: style.strikethrough > 0,
            highlight: style.highlight,
            superscript: style.superscript,
            quote: style.quote,
        }
    }

    fn finalize(mut self, front_matter_title: Option<String>, total_lines: usize) -> RenderedDocument {
        // Append ordered footnotes section if footnotes are enabled and referenced
        if self.prefs.extension_footnotes && !self.footnote_order.is_empty() {
            let mut entries = Vec::new();
            for (i, label) in self.footnote_order.iter().enumerate() {
                let blocks = self.footnote_defs.remove(label).unwrap_or_default();
                entries.push(FootnoteEntry {
                    label: label.clone(),
                    number: i + 1,
                    blocks,
                });
            }
            self.root_blocks
                .push(PreviewBlock::FootnotesSection(entries));
        }

        let toc_html = build_toc_html(&self.outline);
        let prefer_dark = self.prefs.html_style_name.to_ascii_lowercase().contains("dark");
        let mut body_html = String::new();
        for block in &self.root_blocks {
            render_block_to_html(
                block,
                &toc_html,
                self.prefs,
                self.enable_syntax_highlighting,
                prefer_dark,
                &mut body_html,
            );
        }

        let mut plain_text = String::new();
        for block in &self.root_blocks {
            collect_visible_text_from_block(block, &mut plain_text);
        }
        let counts = compute_word_counts(&plain_text, total_lines);

        let title = front_matter_title.or_else(|| self.outline.first().map(|h| h.title.clone()));

        RenderedDocument {
            title,
            blocks: self.root_blocks,
            outline: self.outline,
            counts,
            body_html,
            uses_math: self.uses_math,
            uses_mermaid: self.uses_mermaid,
            uses_graphviz: self.uses_graphviz,
        }
    }
}

fn heading_level_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn plain_text_from_spans(spans: &[InlineSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        match span {
            InlineSpan::Text { text, .. } => out.push_str(text),
            InlineSpan::Code(c) | InlineSpan::MathInline(c) => out.push_str(c),
            InlineSpan::Link { label, .. } => out.push_str(&plain_text_from_spans(label)),
            InlineSpan::Image { alt, .. } => out.push_str(alt),
            InlineSpan::FootnoteRef { number, .. } => out.push_str(&format!("[{number}]")),
            InlineSpan::LineBreak => out.push(' '),
        }
    }
    out
}

fn collect_visible_text_from_block(block: &PreviewBlock, out: &mut String) {
    match block {
        PreviewBlock::FrontMatter(entries) => {
            for (k, v) in entries {
                out.push_str(k);
                out.push(' ');
                collect_front_matter_text(v, out);
                out.push('\n');
            }
        }
        PreviewBlock::Heading { spans, .. } | PreviewBlock::Paragraph(spans) => {
            out.push_str(&plain_text_from_spans(spans));
            out.push('\n');
        }
        PreviewBlock::CodeBlock { code, .. }
        | PreviewBlock::Diagram { source: code, .. }
        | PreviewBlock::MathBlock(code) => {
            out.push_str(code);
            out.push('\n');
        }
        PreviewBlock::BlockQuote(blocks) => {
            for b in blocks {
                collect_visible_text_from_block(b, out);
            }
        }
        PreviewBlock::List { items, .. } => {
            for item in items {
                for b in &item.blocks {
                    collect_visible_text_from_block(b, out);
                }
            }
        }
        PreviewBlock::Table { headers, rows, .. } => {
            for cell in headers {
                out.push_str(&plain_text_from_spans(cell));
                out.push(' ');
            }
            out.push('\n');
            for row in rows {
                for cell in row {
                    out.push_str(&plain_text_from_spans(cell));
                    out.push(' ');
                }
                out.push('\n');
            }
        }
        PreviewBlock::FootnotesSection(entries) => {
            for entry in entries {
                for b in &entry.blocks {
                    collect_visible_text_from_block(b, out);
                }
            }
        }
        PreviewBlock::Toc | PreviewBlock::HorizontalRule => {}
    }
}

fn collect_front_matter_text(v: &FrontMatterValue, out: &mut String) {
    match v {
        FrontMatterValue::Scalar(s) => out.push_str(s),
        FrontMatterValue::List(list) => {
            for item in list {
                collect_front_matter_text(item, out);
                out.push(' ');
            }
        }
        FrontMatterValue::Map(map) => {
            for (k, val) in map {
                out.push_str(k);
                out.push(' ');
                collect_front_matter_text(val, out);
                out.push(' ');
            }
        }
    }
}

fn compute_word_counts(visible_text: &str, total_lines: usize) -> WordCounts {
    let trimmed = visible_text.trim();
    let words = trimmed.split_whitespace().count();
    let characters = trimmed.chars().filter(|&c| c != '\n' && c != '\r').count();
    let characters_no_spaces = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    WordCounts {
        words,
        characters,
        characters_no_spaces,
        lines: total_lines,
    }
}

// ---------------------------------------------------------------------------
// HTML Renderer (Hoedown + MacDown patch parity)
// ---------------------------------------------------------------------------

fn build_toc_html(outline: &[OutlineEntry]) -> String {
    if outline.is_empty() {
        return String::new();
    }
    let min_level = outline.iter().map(|e| e.level).min().unwrap_or(1);
    let mut html = String::from("<ul class=\"toc\">\n");
    for entry in outline {
        let indent = (entry.level.saturating_sub(min_level) as usize) * 18;
        html.push_str(&format!(
            "  <li style=\"margin-left:{indent}px\"><a href=\"#{}\">{}</a></li>\n",
            entry.anchor_id,
            escape_html(&entry.title)
        ));
    }
    html.push_str("</ul>\n");
    html
}

fn render_block_to_html(
    block: &PreviewBlock,
    toc_html: &str,
    prefs: &Preferences,
    enable_highlighting: bool,
    prefer_dark: bool,
    out: &mut String,
) {
    match block {
        PreviewBlock::FrontMatter(entries) => {
            let fm = FrontMatterValue::Map(entries.clone());
            out.push_str(&fm.to_html_table());
            out.push('\n');
        }
        PreviewBlock::Heading {
            level,
            anchor_id,
            spans,
            ..
        } => {
            out.push_str(&format!("<h{level} id=\"{anchor_id}\">"));
            render_spans_to_html(spans, out);
            out.push_str(&format!("</h{level}>\n"));
        }
        PreviewBlock::Paragraph(spans) => {
            out.push_str("<p>");
            render_spans_to_html(spans, out);
            out.push_str("</p>\n");
        }
        PreviewBlock::CodeBlock {
            language,
            accessory_label,
            code,
        } => {
            let lang_class = if language.is_empty() {
                "none"
            } else {
                language.as_str()
            };
            out.push_str("<div><pre");
            if prefs.html_line_numbers {
                out.push_str(" class=\"line-numbers\"");
            }
            if let Some(info) = accessory_label {
                out.push_str(&format!(" data-information=\"{}\"", escape_html(info)));
            }
            out.push_str(&format!("><code class=\"language-{}\">", escape_html(lang_class)));
            if enable_highlighting {
                out.push_str(&highlight_code_to_html(
                    code,
                    language,
                    &prefs.html_highlighting_theme_name,
                    prefer_dark,
                    prefs.html_line_numbers,
                ));
            } else {
                out.push_str(&escape_html(code));
            }
            out.push_str("</code></pre></div>\n");
        }
        PreviewBlock::Diagram { kind, source } => {
            let cls = match kind {
                DiagramKind::Mermaid => "mermaid",
                DiagramKind::Graphviz => "graphviz",
            };
            let svg = crate::diagrams::render_diagram_to_svg(*kind, source, prefer_dark);
            out.push_str(&format!(
                "<div class=\"windown-diagram\" data-diagram=\"{cls}\">{svg}</div>\n"
            ));
        }
        PreviewBlock::MathBlock(expr) => {
            out.push_str(&format!(
                "<div class=\"math-block\">\\[\n{}\n\\]</div>\n",
                escape_html(expr)
            ));
        }
        PreviewBlock::BlockQuote(blocks) => {
            out.push_str("<blockquote>\n");
            for b in blocks {
                render_block_to_html(b, toc_html, prefs, enable_highlighting, prefer_dark, out);
            }
            out.push_str("</blockquote>\n");
        }
        PreviewBlock::List {
            ordered,
            start,
            items,
        } => {
            if *ordered {
                if *start != 1 {
                    out.push_str(&format!("<ol start=\"{start}\">\n"));
                } else {
                    out.push_str("<ol>\n");
                }
            } else {
                out.push_str("<ul>\n");
            }
            for item in items {
                if let Some(task) = item.task {
                    out.push_str("<li class=\"task-list-item\">");
                    if task.checked {
                        out.push_str("<input type=\"checkbox\" checked disabled> ");
                    } else {
                        out.push_str("<input type=\"checkbox\" disabled> ");
                    }
                } else {
                    out.push_str("<li>");
                }
                if item.blocks.len() == 1
                    && let PreviewBlock::Paragraph(spans) = &item.blocks[0]
                {
                    render_spans_to_html(spans, out);
                } else {
                    for b in &item.blocks {
                        render_block_to_html(
                            b,
                            toc_html,
                            prefs,
                            enable_highlighting,
                            prefer_dark,
                            out,
                        );
                    }
                }
                out.push_str("</li>\n");
            }
            if *ordered {
                out.push_str("</ol>\n");
            } else {
                out.push_str("</ul>\n");
            }
        }
        PreviewBlock::Table {
            alignments,
            headers,
            rows,
        } => {
            out.push_str("<table>\n<thead>\n<tr>\n");
            for (col_idx, cell) in headers.iter().enumerate() {
                let align_attr = align_style_attr(alignments.get(col_idx).copied());
                out.push_str(&format!("<th{align_attr}>"));
                render_spans_to_html(cell, out);
                out.push_str("</th>\n");
            }
            out.push_str("</tr>\n</thead>\n<tbody>\n");
            for row in rows {
                out.push_str("<tr>\n");
                for (col_idx, cell) in row.iter().enumerate() {
                    let align_attr = align_style_attr(alignments.get(col_idx).copied());
                    out.push_str(&format!("<td{align_attr}>"));
                    render_spans_to_html(cell, out);
                    out.push_str("</td>\n");
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</tbody>\n</table>\n");
        }
        PreviewBlock::Toc => {
            out.push_str(toc_html);
        }
        PreviewBlock::HorizontalRule => {
            out.push_str("<hr>\n");
        }
        PreviewBlock::FootnotesSection(entries) => {
            out.push_str("<div class=\"footnotes\">\n<hr>\n<ol>\n");
            for entry in entries {
                out.push_str(&format!("<li id=\"fn{}\">\n", entry.number));
                for b in &entry.blocks {
                    render_block_to_html(b, toc_html, prefs, enable_highlighting, prefer_dark, out);
                }
                out.push_str(&format!(
                    "<p><a href=\"#fnref{}\" rev=\"footnote\">&#8617;</a></p>\n</li>\n",
                    entry.number
                ));
            }
            out.push_str("</ol>\n</div>\n");
        }
    }
}

fn align_style_attr(align: Option<TableAlign>) -> &'static str {
    match align.unwrap_or(TableAlign::Left) {
        TableAlign::Left => " style=\"text-align: left\"",
        TableAlign::Center => " style=\"text-align: center\"",
        TableAlign::Right => " style=\"text-align: right\"",
    }
}

fn render_spans_to_html(spans: &[InlineSpan], out: &mut String) {
    for span in spans {
        match span {
            InlineSpan::Text {
                text,
                bold,
                italic,
                underline,
                strikethrough,
                highlight,
                superscript,
                quote,
            } => {
                if *quote {
                    out.push_str("<q>");
                }
                if *bold {
                    out.push_str("<strong>");
                }
                if *italic {
                    out.push_str("<em>");
                }
                if *underline {
                    out.push_str("<u>");
                }
                if *strikethrough {
                    out.push_str("<del>");
                }
                if *highlight {
                    out.push_str("<mark>");
                }
                if *superscript {
                    out.push_str("<sup>");
                }
                out.push_str(&escape_html(text));
                if *superscript {
                    out.push_str("</sup>");
                }
                if *highlight {
                    out.push_str("</mark>");
                }
                if *strikethrough {
                    out.push_str("</del>");
                }
                if *underline {
                    out.push_str("</u>");
                }
                if *italic {
                    out.push_str("</em>");
                }
                if *bold {
                    out.push_str("</strong>");
                }
                if *quote {
                    out.push_str("</q>");
                }
            }
            InlineSpan::Code(c) => {
                out.push_str("<code>");
                out.push_str(&escape_html(c));
                out.push_str("</code>");
            }
            InlineSpan::MathInline(expr) => {
                out.push_str("<span class=\"math-inline\">\\(");
                out.push_str(&escape_html(expr));
                out.push_str("\\)</span>");
            }
            InlineSpan::Link { label, url, title } => {
                out.push_str(&format!("<a href=\"{}\"", escape_html(url)));
                if !title.is_empty() {
                    out.push_str(&format!(" title=\"{}\"", escape_html(title)));
                }
                out.push('>');
                render_spans_to_html(label, out);
                out.push_str("</a>");
            }
            InlineSpan::Image { alt, url, title } => {
                out.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\"",
                    escape_html(url),
                    escape_html(alt)
                ));
                if !title.is_empty() {
                    out.push_str(&format!(" title=\"{}\"", escape_html(title)));
                }
                out.push('>');
            }
            InlineSpan::FootnoteRef { number, .. } => {
                out.push_str(&format!(
                    "<sup id=\"fnref{number}\"><a href=\"#fn{number}\" rel=\"footnote\">{number}</a></sup>"
                ));
            }
            InlineSpan::LineBreak => {
                out.push_str("<br>\n");
            }
        }
    }
}

/// Minimal Handlebars renderer supporting MacDown's `Default.handlebars` (`{{{ titleTag }}}`,
/// `{{{ title }}}`, `{{{ body }}}`, `{{#each styleTags}}...{{/each}}`, `{{#each scriptTags}}...{{/each}}`).
fn render_handlebars_template(
    template: &str,
    title: &str,
    title_tag: &str,
    style_tags: &[String],
    body: &str,
    script_tags: &[String],
) -> String {
    let mut s = template.to_string();
    s = expand_each_block(&s, "styleTags", style_tags);
    s = expand_each_block(&s, "scriptTags", script_tags);
    for (var, val) in [
        ("titleTag", title_tag),
        ("title", title),
        ("body", body),
    ] {
        for pat in [
            format!("{{{{{{ {var} }}}}}}"),
            format!("{{{{{{{var}}}}}}}"),
            format!("{{{{ {var} }}}}"),
            format!("{{{{{var}}}}}"),
        ] {
            s = s.replace(&pat, val);
        }
    }
    s
}

fn expand_each_block(template: &str, key: &str, items: &[String]) -> String {
    static EACH_RE_CACHE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)\{\{#each\s+([A-Za-z0-9_]+)\s*\}\}(.*?)\{\{/each\s*\}\}")
            .expect("handlebars each regex")
    });

    EACH_RE_CACHE
        .replace_all(template, |caps: &regex::Captures<'_>| {
            if &caps[1] != key {
                return caps[0].to_string();
            }
            let inner = &caps[2];
            let mut joined = String::new();
            for item in items {
                let mut rendered = inner.replace("{{{ this }}}", item);
                rendered = rendered.replace("{{{this}}}", item);
                rendered = rendered.replace("{{ this }}", item);
                rendered = rendered.replace("{{this}}", item);
                joined.push_str(&rendered);
            }
            joined
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_all_macdown_hoedown_extensions() {
        let mut prefs = Preferences::default();
        prefs.extension_underline = true;
        prefs.extension_highlight = true;
        prefs.extension_superscript = true;
        prefs.extension_quote = true;
        prefs.extension_autolink = true;
        prefs.extension_strikethrough = true;
        prefs.extension_footnotes = true;
        prefs.html_renders_toc = true;
        prefs.html_task_list = true;
        prefs.html_detect_front_matter = true;
        prefs.html_mathjax = true;
        prefs.html_mathjax_inline_dollar = true;
        prefs.html_code_block_accessory = CodeBlockAccessory::CustomInformation;

        let md = "\
---
title: \"MacDown in Rust\"
tags: [rust, markdown]
---

[TOC]

# Heading One

Here is _underlined_, ==highlighted==, hoge^(fuga), ~~struck~~, \"quoted\", and https://macdown.uranusjr.com with footnote[^note].

Inline math $E = mc^2$ and \\(a_1 + b_2\\).

$$
\\int_0^1 x^2 dx
$$

- [x] Done task
- [ ] Open task

```py:example.py
print('hello')
```

| Left | Right |
|:-----|------:|
| A    |    42 |

[^note]: Footnote explanation.
";

        let doc = parse_markdown(md, &prefs);
        assert_eq!(doc.title.as_deref(), Some("MacDown in Rust"));
        assert!(doc.uses_math);
        assert_eq!(doc.outline.len(), 1);
        assert!(doc.body_html.contains("<table class=\"front-matter\">"));
        assert!(doc.body_html.contains("<ul class=\"toc\">"));
        assert!(doc.body_html.contains("<u>underlined</u>"));
        assert!(doc.body_html.contains("<mark>highlighted</mark>"));
        assert!(doc.body_html.contains("<sup>fuga</sup>"));
        assert!(doc.body_html.contains("<del>struck</del>"));
        assert!(doc.body_html.contains("<q>quoted</q>"));
        assert!(doc.body_html.contains("href=\"https://macdown.uranusjr.com\""));

        // Regression test: explicit `[label](https://...)` must NOT be double-wrapped by autolink
        let link_doc = parse_markdown(
            "Visit [MacDown](https://macdown.uranusjr.com) or https://example.com.",
            &prefs,
        );
        assert!(link_doc.body_html.contains("<a href=\"https://macdown.uranusjr.com\">MacDown</a>"));
        assert!(!link_doc.body_html.contains("([https://"));
        assert!(link_doc.body_html.contains("<a href=\"https://example.com\">https://example.com</a>."));
        assert!(doc.body_html.contains("class=\"task-list-item\""));
        assert!(doc.body_html.contains("data-information=\"example.py\""));
        assert!(doc.body_html.contains("language-python"));
        assert!(doc.body_html.contains("id=\"fn1\""));
        assert!(doc.counts.words > 15);

        let toggled = toggle_task_checkbox_in_markdown(md, 1).expect("toggle 2nd checkbox");
        assert!(toggled.contains("- [x] Open task"));
    }

    #[test]
    fn standalone_html_export_uses_handlebars_and_respects_options() {
        let temp_dir = std::env::temp_dir().join(format!(
            "windown_html_export_{}",
            std::process::id()
        ));
        let paths = AppPaths::from_root(temp_dir.clone());
        paths.ensure_provisioned().unwrap();
        let prefs = Preferences::default();

        let html = render_standalone_html(
            "# Hello\n\n```rust\nfn main() {}\n```\n",
            Some("My Doc"),
            &prefs,
            &paths,
            HtmlExportOptions {
                include_styles: true,
                include_highlighting: true,
            },
        );
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<title>My Doc</title>"));
        assert!(html.contains("<style type=\"text/css\">"));

        let unstyled = render_standalone_html(
            "# Hello",
            None,
            &prefs,
            &paths,
            HtmlExportOptions {
                include_styles: false,
                include_highlighting: false,
            },
        );
        assert!(!unstyled.contains("<style"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
