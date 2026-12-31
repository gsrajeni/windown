use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Stroke};

use crate::fonts::monospace_font;
use crate::preferences::Preferences;
use crate::theme::{EditorTheme, TokenStyle, blend_color};

/// Matching character pairs ported directly from MacDown's `kMPMatchingCharactersMap`.
pub const MATCHING_PAIRS: &[(char, char)] = &[
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('<', '>'),
    ('\'', '\''),
    ('"', '"'),
    ('\u{ff08}', '\u{ff09}'), // full-width parentheses
    ('\u{300c}', '\u{300d}'), // corner brackets
    ('\u{300e}', '\u{300f}'), // white corner brackets
    ('\u{2018}', '\u{2019}'), // curly single quotes
    ('\u{201c}', '\u{201d}'), // curly double quotes
    ('\u{2039}', '\u{203a}'), // single guillemets
    ('\u{00ab}', '\u{00bb}'), // double guillemets
    ('\u{3008}', '\u{3009}'), // East Asian angle brackets
    ('\u{300a}', '\u{300b}'), // East Asian double angle brackets
];

pub const MARKUP_WRAP_CHARS: &[char] = &['*', '_', '`', '='];

/// All formatting & transformation commands from MacDown's Format & Edit menus and Toolbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatAction {
    Heading(u8), // 1..=6, or 0 for Paragraph
    Strong,
    Emphasis,
    Underline,
    Strikethrough,
    Highlight,
    InlineCode,
    Comment,
    Link(Option<String>),
    Image(Option<String>),
    OrderedList,
    UnorderedList,
    TaskList,
    Blockquote,
    Indent,
    Unindent,
    NewParagraph,
    Uppercase,
    Lowercase,
    Capitalize,
}

/// Convert a character (`char`) index in `s` to a valid UTF-8 byte offset.
pub fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

/// Convert a UTF-8 byte offset in `s` to a character (`char`) index.
pub fn byte_to_char_idx(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    s[..clamped].chars().count()
}

/// Apply a `FormatAction` to `text` given a character-index selection `(sel_start, sel_end)`,
/// returning the new `(start_char, end_char)` selection range.
pub fn apply_format_action(
    text: &mut String,
    selection: (usize, usize),
    action: &FormatAction,
    prefs: &Preferences,
) -> (usize, usize) {
    let (c_start, c_end) = if selection.0 <= selection.1 {
        selection
    } else {
        (selection.1, selection.0)
    };

    match action {
        FormatAction::Heading(level) => make_header_for_selected_lines(text, (c_start, c_end), *level),
        FormatAction::Strong => toggle_inline_markup(text, (c_start, c_end), "**", "**"),
        FormatAction::Emphasis => toggle_inline_markup(text, (c_start, c_end), "*", "*"),
        FormatAction::Underline => toggle_inline_markup(text, (c_start, c_end), "_", "_"),
        FormatAction::Strikethrough => toggle_inline_markup(text, (c_start, c_end), "~~", "~~"),
        FormatAction::Highlight => toggle_inline_markup(text, (c_start, c_end), "==", "=="),
        FormatAction::InlineCode => toggle_inline_markup(text, (c_start, c_end), "`", "`"),
        FormatAction::Comment => toggle_inline_markup(text, (c_start, c_end), "<!--", "-->"),
        FormatAction::Link(clip_url) => toggle_link_or_image(text, (c_start, c_end), "[", clip_url.as_deref()),
        FormatAction::Image(clip_url) => toggle_link_or_image(text, (c_start, c_end), "![", clip_url.as_deref()),
        FormatAction::OrderedList => toggle_block_prefix(text, (c_start, c_end), BlockKind::OrderedList, "1. "),
        FormatAction::UnorderedList => toggle_block_prefix(
            text,
            (c_start, c_end),
            BlockKind::UnorderedList,
            prefs.editor_unordered_list_marker.prefix(),
        ),
        FormatAction::TaskList => toggle_block_prefix(text, (c_start, c_end), BlockKind::TaskList, "- [ ] "),
        FormatAction::Blockquote => toggle_block_prefix(text, (c_start, c_end), BlockKind::Blockquote, "> "),
        FormatAction::Indent => {
            let pad = if prefs.editor_convert_tabs { "    " } else { "\t" };
            indent_selected_lines(text, (c_start, c_end), pad)
        }
        FormatAction::Unindent => unindent_selected_lines(text, (c_start, c_end)),
        FormatAction::NewParagraph => insert_new_paragraph(text, (c_start, c_end)),
        FormatAction::Uppercase => transform_selection_case(text, (c_start, c_end), CaseMode::Upper),
        FormatAction::Lowercase => transform_selection_case(text, (c_start, c_end), CaseMode::Lower),
        FormatAction::Capitalize => transform_selection_case(text, (c_start, c_end), CaseMode::Title),
    }
}

/// Toggle inline markup around selection (porting `[NSTextView toggleForMarkupPrefix:suffix:]`).
pub fn toggle_inline_markup(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    prefix: &str,
    suffix: &str,
) -> (usize, usize) {
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);
    let p_chars = prefix.chars().count();

    if is_surrounded_by(text, b_start, b_end, prefix, suffix) {
        let outer_start = b_start - prefix.len();
        let outer_end = b_end + suffix.len();
        let inner = text[b_start..b_end].to_string();
        text.replace_range(outer_start..outer_end, &inner);
        let new_start = c_start - p_chars;
        (new_start, new_start + inner.chars().count())
    } else {
        let inner = text[b_start..b_end].to_string();
        let replacement = format!("{prefix}{inner}{suffix}");
        text.replace_range(b_start..b_end, &replacement);
        let new_start = c_start + p_chars;
        (new_start, new_start + inner.chars().count())
    }
}

fn is_surrounded_by(text: &str, b_start: usize, b_end: usize, prefix: &str, suffix: &str) -> bool {
    if b_start < prefix.len() || b_end + suffix.len() > text.len() {
        return false;
    }
    if !text[..b_start].ends_with(prefix) || !text[b_end..].starts_with(suffix) {
        return false;
    }
    // Special case from MacDown: `*` must not match `**bold**`, unless `***bold-italic***`
    if prefix == "*" && suffix == "*" {
        if b_start >= 3
            && b_end + 3 <= text.len()
            && text[..b_start].ends_with("***")
            && text[b_end..].starts_with("***")
        {
            return true;
        }
        if b_start >= 2
            && b_end + 2 <= text.len()
            && text[..b_start].ends_with("**")
            && text[b_end..].starts_with("**")
        {
            return false;
        }
    }
    true
}

fn toggle_link_or_image(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    open_prefix: &str,
    clipboard_url: Option<&str>,
) -> (usize, usize) {
    let suffix = "](".to_string();
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);

    if b_start >= open_prefix.len()
        && text[..b_start].ends_with(open_prefix)
        && text[b_end..].starts_with("]()")
    {
        let inner = text[b_start..b_end].to_string();
        let outer_start = b_start - open_prefix.len();
        let outer_end = b_end + 3;
        text.replace_range(outer_start..outer_end, &inner);
        let new_start = c_start - open_prefix.chars().count();
        return (new_start, new_start + inner.chars().count());
    }

    let url = clipboard_url
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:"))
        .unwrap_or("");
    let inner = text[b_start..b_end].to_string();
    let replacement = format!("{open_prefix}{inner}{suffix}{url})");
    text.replace_range(b_start..b_end, &replacement);

    let url_start_char = c_start + open_prefix.chars().count() + inner.chars().count() + 2;
    let url_len_char = url.chars().count();
    (url_start_char, url_start_char + url_len_char)
}

/// Convert selected lines to Heading 1..6 or Paragraph (0) (porting `makeHeaderForSelectedLinesWithLevel:`).
pub fn make_header_for_selected_lines(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    level: u8,
) -> (usize, usize) {
    let level = level.min(6) as usize;
    let (line_b_start, line_b_end) = enclosing_line_byte_range(text, c_start, c_end);
    let slice = &text[line_b_start..line_b_end];
    let has_trailing_nl = slice.ends_with('\n');
    let body = slice.strip_suffix('\n').unwrap_or(slice);
    let lines: Vec<&str> = body.split('\n').collect();
    let multi = lines.len() > 1;

    let target_prefix = if level == 0 {
        String::new()
    } else {
        format!("{} ", "#".repeat(level))
    };

    let mut out_lines = Vec::with_capacity(lines.len());
    for line in &lines {
        if multi && line.trim().is_empty() {
            out_lines.push((*line).to_string());
            continue;
        }
        let stripped = strip_existing_atx_heading(line);
        out_lines.push(format!("{target_prefix}{stripped}"));
    }

    let mut replaced = out_lines.join("\n");
    if has_trailing_nl {
        replaced.push('\n');
    }
    let new_char_len = replaced.chars().count();
    let start_line_char = byte_to_char_idx(text, line_b_start);
    text.replace_range(line_b_start..line_b_end, &replaced);
    let end_char = start_line_char + new_char_len.saturating_sub(usize::from(has_trailing_nl));
    if c_start == c_end {
        (end_char, end_char)
    } else {
        (start_line_char, end_char)
    }
}

fn strip_existing_atx_heading(line: &str) -> &str {
    let trimmed = line.trim_start_matches('#');
    if trimmed.len() < line.len() && trimmed.starts_with(' ') {
        trimmed.trim_start_matches(' ')
    } else {
        line
    }
}

#[derive(Clone, Copy)]
enum BlockKind {
    OrderedList,
    UnorderedList,
    TaskList,
    Blockquote,
}

fn line_matches_block(line: &str, kind: BlockKind) -> Option<usize> {
    match kind {
        BlockKind::OrderedList => {
            let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && line[digits..].starts_with(". ") {
                Some(digits + 2)
            } else {
                None
            }
        }
        BlockKind::UnorderedList => {
            if line.starts_with("* ") || line.starts_with("+ ") || line.starts_with("- ") {
                Some(2)
            } else {
                None
            }
        }
        BlockKind::TaskList => {
            for p in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "+ [ ] ", "+ [x] "] {
                if line.starts_with(p) {
                    return Some(p.len());
                }
            }
            None
        }
        BlockKind::Blockquote => {
            if line.starts_with("> ") {
                Some(2)
            } else if line.starts_with('>') {
                Some(1)
            } else {
                None
            }
        }
    }
}

fn toggle_block_prefix(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    kind: BlockKind,
    prefix: &str,
) -> (usize, usize) {
    let (line_b_start, line_b_end) = enclosing_line_byte_range(text, c_start, c_end);
    let slice = &text[line_b_start..line_b_end];
    let has_trailing_nl = slice.ends_with('\n');
    let body = slice.strip_suffix('\n').unwrap_or(slice);
    let lines: Vec<&str> = body.split('\n').collect();

    let non_empty_lines: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
    let all_marked = !non_empty_lines.is_empty()
        && non_empty_lines
            .iter()
            .all(|l| line_matches_block(l, kind).is_some());

    let mut out_lines = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        if line.trim().is_empty() && lines.len() > 1 {
            out_lines.push((*line).to_string());
            continue;
        }
        if all_marked {
            if let Some(strip_len) = line_matches_block(line, kind) {
                out_lines.push(line[strip_len..].to_string());
            } else {
                out_lines.push((*line).to_string());
            }
        } else if matches!(kind, BlockKind::OrderedList) {
            out_lines.push(format!("{}. {}", idx + 1, line));
        } else {
            out_lines.push(format!("{prefix}{line}"));
        }
    }

    let mut replaced = out_lines.join("\n");
    if has_trailing_nl {
        replaced.push('\n');
    }
    let start_char = byte_to_char_idx(text, line_b_start);
    let len_chars = replaced.chars().count().saturating_sub(usize::from(has_trailing_nl));
    text.replace_range(line_b_start..line_b_end, &replaced);
    if c_start == c_end {
        (start_char + len_chars, start_char + len_chars)
    } else {
        (start_char, start_char + len_chars)
    }
}

pub fn indent_selected_lines(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    padding: &str,
) -> (usize, usize) {
    let (line_b_start, line_b_end) = enclosing_line_byte_range(text, c_start, c_end);
    let slice = &text[line_b_start..line_b_end];
    let has_trailing_nl = slice.ends_with('\n');
    let body = slice.strip_suffix('\n').unwrap_or(slice);
    let lines: Vec<&str> = body.split('\n').collect();

    let out_lines: Vec<String> = lines
        .iter()
        .map(|line| {
            if line.is_empty() && lines.len() > 1 {
                String::new()
            } else {
                format!("{padding}{line}")
            }
        })
        .collect();

    let mut replaced = out_lines.join("\n");
    if has_trailing_nl {
        replaced.push('\n');
    }
    let start_char = byte_to_char_idx(text, line_b_start);
    let len_chars = replaced.chars().count().saturating_sub(usize::from(has_trailing_nl));
    text.replace_range(line_b_start..line_b_end, &replaced);
    let pad_chars = padding.chars().count();
    if c_start == c_end {
        (c_start + pad_chars, c_start + pad_chars)
    } else {
        (start_char, start_char + len_chars)
    }
}

pub fn unindent_selected_lines(
    text: &mut String,
    (c_start, c_end): (usize, usize),
) -> (usize, usize) {
    let (line_b_start, line_b_end) = enclosing_line_byte_range(text, c_start, c_end);
    let slice = &text[line_b_start..line_b_end];
    let has_trailing_nl = slice.ends_with('\n');
    let body = slice.strip_suffix('\n').unwrap_or(slice);
    let lines: Vec<&str> = body.split('\n').collect();

    let mut first_removed = 0usize;
    let out_lines: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let mut remove_bytes = 0;
            if line.starts_with('\t') {
                remove_bytes = 1;
            } else {
                for b in line.bytes().take(4) {
                    if b == b' ' {
                        remove_bytes += 1;
                    } else {
                        break;
                    }
                }
            }
            if i == 0 {
                first_removed = remove_bytes;
            }
            line[remove_bytes..].to_string()
        })
        .collect();

    let mut replaced = out_lines.join("\n");
    if has_trailing_nl {
        replaced.push('\n');
    }
    let start_char = byte_to_char_idx(text, line_b_start);
    let len_chars = replaced.chars().count().saturating_sub(usize::from(has_trailing_nl));
    text.replace_range(line_b_start..line_b_end, &replaced);
    if c_start == c_end {
        let nc = c_start.saturating_sub(first_removed).max(start_char);
        (nc, nc)
    } else {
        (start_char, start_char + len_chars)
    }
}

fn insert_new_paragraph(text: &mut String, (c_start, c_end): (usize, usize)) -> (usize, usize) {
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);
    let (line_b_start, line_b_end) = enclosing_line_byte_range(text, c_start, c_end);
    let current_line = text[line_b_start..line_b_end].trim_end_matches('\n');
    let insert = if current_line.is_empty() { "\n" } else { "\n\n" };
    text.replace_range(b_start..b_end, insert);
    let pos = c_start + insert.chars().count();
    (pos, pos)
}

#[derive(Clone, Copy)]
enum CaseMode {
    Upper,
    Lower,
    Title,
}

fn transform_selection_case(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    mode: CaseMode,
) -> (usize, usize) {
    if c_start == c_end {
        return (c_start, c_end);
    }
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);
    let slice = &text[b_start..b_end];
    let transformed = match mode {
        CaseMode::Upper => slice.to_uppercase(),
        CaseMode::Lower => slice.to_lowercase(),
        CaseMode::Title => {
            let mut out = String::with_capacity(slice.len());
            let mut cap_next = true;
            for ch in slice.chars() {
                if ch.is_whitespace() || ch == '-' || ch == '_' {
                    cap_next = true;
                    out.push(ch);
                } else if cap_next {
                    for u in ch.to_uppercase() {
                        out.push(u);
                    }
                    cap_next = false;
                } else {
                    for l in ch.to_lowercase() {
                        out.push(l);
                    }
                }
            }
            out
        }
    };
    let len = transformed.chars().count();
    text.replace_range(b_start..b_end, &transformed);
    (c_start, c_start + len)
}

fn enclosing_line_byte_range(text: &str, c_start: usize, c_end: usize) -> (usize, usize) {
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);
    let line_start = text[..b_start].rfind('\n').map_or(0, |p| p + 1);
    let search_from = if b_end > line_start && b_end > b_start && text.as_bytes().get(b_end - 1) == Some(&b'\n') {
        b_end - 1
    } else {
        b_end
    };
    let line_end = text[search_from..]
        .find('\n')
        .map_or(text.len(), |p| search_from + p + 1);
    (line_start, line_end)
}

// ---------------------------------------------------------------------------
// MacDown Smart Typing Helpers (Auto-pair, Smart Enter, Smart Tab, Smart Home)
// ---------------------------------------------------------------------------

/// Handle Enter/Return key continuation for lists, task lists, blockquotes, and indentation
/// (porting `textViewShouldInsertNewline:` in `MPDocument.m` + `NSTextView+Autocomplete.m`).
/// Returns `Some(new_cursor_char_idx)` if handled, or `None` for normal newline.
pub fn handle_smart_enter(
    text: &mut String,
    cursor_char: usize,
    prefs: &Preferences,
) -> Option<usize> {
    let b_cur = char_to_byte_idx(text, cursor_char);
    let line_start = text[..b_cur].rfind('\n').map_or(0, |p| p + 1);
    let line_before = &text[line_start..b_cur];

    let indent_len = line_before
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    let indent = line_before[..indent_len].to_string();
    let after_indent = &line_before[indent_len..];

    if prefs.editor_insert_prefix_in_block {
        // 1. Task list item (`- [ ] `, `- [x] `, `* [ ] `, etc.)
        for marker in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "+ [ ] ", "+ [x] "] {
            if let Some(rest) = after_indent.strip_prefix(marker) {
                let bullet = &marker[..2];
                if rest.trim().is_empty() {
                    // Empty task item -> clear marker and exit list
                    text.replace_range(line_start..b_cur, "");
                    return Some(byte_to_char_idx(text, line_start));
                }
                let insert = format!("\n{indent}{bullet}[ ] ");
                let added_chars = insert.chars().count();
                text.insert_str(b_cur, &insert);
                return Some(cursor_char + added_chars);
            }
        }

        // 2. Unordered list (`* `, `+ `, `- `)
        for marker in ["* ", "+ ", "- "] {
            if let Some(rest) = after_indent.strip_prefix(marker) {
                if rest.trim().is_empty() {
                    text.replace_range(line_start..b_cur, "");
                    return Some(byte_to_char_idx(text, line_start));
                }
                let insert = format!("\n{indent}{marker}");
                let added_chars = insert.chars().count();
                text.insert_str(b_cur, &insert);
                return Some(cursor_char + added_chars);
            }
        }

        // 3. Ordered list (`1. `, `42. `)
        let digits = after_indent.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && after_indent[digits..].starts_with(". ") {
            let num: usize = after_indent[..digits].parse().unwrap_or(1);
            let rest = &after_indent[digits + 2..];
            if rest.trim().is_empty() {
                text.replace_range(line_start..b_cur, "");
                return Some(byte_to_char_idx(text, line_start));
            }
            let next_num = if prefs.editor_auto_increment_numbered_lists {
                num + 1
            } else {
                num
            };
            let insert = format!("\n{indent}{next_num}. ");
            let added_chars = insert.chars().count();
            text.insert_str(b_cur, &insert);
            return Some(cursor_char + added_chars);
        }

        // 4. Blockquote (`> `, `> > `)
        if after_indent.starts_with('>') {
            let q_bytes = after_indent
                .bytes()
                .take_while(|&b| b == b'>' || b == b' ')
                .count();
            let markers = after_indent[..q_bytes].to_string();
            let rest = &after_indent[q_bytes..];
            if rest.trim().is_empty() {
                text.replace_range(line_start..b_cur, "");
                return Some(byte_to_char_idx(text, line_start));
            }
            let insert = format!("\n{indent}{markers}");
            let added_chars = insert.chars().count();
            text.insert_str(b_cur, &insert);
            return Some(cursor_char + added_chars);
        }
    }

    // 5. Preserve indentation on indented lines
    if !indent.is_empty() && !after_indent.is_empty() {
        let insert = format!("\n{indent}");
        let added_chars = insert.chars().count();
        text.insert_str(b_cur, &insert);
        return Some(cursor_char + added_chars);
    }

    None
}

/// Handle Tab insertion without selection (inserting up to 4 spaces to next tab stop when `editor_convert_tabs`).
pub fn handle_smart_tab(text: &mut String, cursor_char: usize, convert_tabs: bool) -> usize {
    let b_cur = char_to_byte_idx(text, cursor_char);
    if !convert_tabs {
        text.insert(b_cur, '\t');
        return cursor_char + 1;
    }
    let line_start = text[..b_cur].rfind('\n').map_or(0, |p| p + 1);
    let col_chars = text[line_start..b_cur].chars().count();
    let count = 4 - (col_chars % 4);
    let spaces = "    "[..count].to_string();
    text.insert_str(b_cur, &spaces);
    cursor_char + count
}

/// Handle Smart Home key (toggling between first non-whitespace character on the line and column 0).
pub fn compute_smart_home_cursor(text: &str, cursor_char: usize, smart_home: bool) -> usize {
    let b_cur = char_to_byte_idx(text, cursor_char);
    let line_start = text[..b_cur].rfind('\n').map_or(0, |p| p + 1);
    let line_end = text[b_cur..].find('\n').map_or(text.len(), |p| b_cur + p);
    let line = &text[line_start..line_end];
    let line_start_char = byte_to_char_idx(text, line_start);

    if !smart_home {
        return line_start_char;
    }
    let non_ws_chars = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
    let first_non_ws_char = line_start_char + non_ws_chars;
    if cursor_char == first_non_ws_char {
        line_start_char
    } else {
        first_non_ws_char
    }
}

/// Try wrapping a non-empty selection or auto-completing a typed character pair
/// (porting `completeMatchingCharactersForTextInRange:`).
pub fn handle_matching_char_input(
    text: &mut String,
    selection: (usize, usize),
    typed: char,
    prefs: &Preferences,
) -> Option<(usize, usize)> {
    if !prefs.editor_complete_matching_characters {
        return None;
    }
    let (c_start, c_end) = if selection.0 <= selection.1 {
        selection
    } else {
        (selection.1, selection.0)
    };

    // Selection wrap
    if c_start < c_end {
        for &(open, close) in MATCHING_PAIRS {
            if typed == open {
                return Some(wrap_selection_with_chars(text, (c_start, c_end), open, close));
            }
        }
        if MARKUP_WRAP_CHARS.contains(&typed)
            || (prefs.extension_strikethrough && typed == '~')
        {
            return Some(wrap_selection_with_chars(text, (c_start, c_end), typed, typed));
        }
        return None;
    }

    // Zero-length cursor insertion
    let b_cur = char_to_byte_idx(text, c_start);
    let next_char = text[b_cur..].chars().next().unwrap_or(' ');
    let prev_char = text[..b_cur].chars().next_back().unwrap_or(' ');

    for &(open, close) in MATCHING_PAIRS {
        // Skip over existing closing char if user types it
        if typed == close && next_char == close {
            return Some((c_start + 1, c_start + 1));
        }
        if typed == open
            && is_pair_boundary(next_char)
            && (open != close || is_pair_boundary(prev_char))
        {
            let pair = format!("{open}{close}");
            text.insert_str(b_cur, &pair);
            return Some((c_start + 1, c_start + 1));
        }
    }

    None
}

/// Handle Backspace deletion of an empty matching pair `()` / `""` or 4-space soft-tab stop
/// (porting `textViewShouldDeleteBackward:` in `MPDocument.m`).
pub fn handle_smart_backspace(
    text: &mut String,
    cursor_char: usize,
    prefs: &Preferences,
) -> Option<usize> {
    if cursor_char == 0 {
        return None;
    }
    let b_cur = char_to_byte_idx(text, cursor_char);
    let prev_char = text[..b_cur].chars().next_back()?;
    let next_char = text[b_cur..].chars().next();

    if prefs.editor_complete_matching_characters
        && let Some(nc) = next_char
    {
        for &(open, close) in MATCHING_PAIRS {
            if prev_char == open && nc == close {
                let b_prev = b_cur - prev_char.len_utf8();
                let b_next = b_cur + nc.len_utf8();
                text.replace_range(b_prev..b_next, "");
                return Some(cursor_char - 1);
            }
        }
    }

    if prefs.editor_convert_tabs {
        let line_start = text[..b_cur].rfind('\n').map_or(0, |p| p + 1);
        let before_in_line = &text[line_start..b_cur];
        let trailing_spaces = before_in_line
            .bytes()
            .rev()
            .take_while(|&b| b == b' ')
            .count();
        if trailing_spaces >= 2 {
            let col_chars = before_in_line.chars().count();
            let mut offset = col_chars % 4;
            if offset == 0 {
                offset = 4;
            }
            let remove = offset.min(trailing_spaces);
            text.replace_range((b_cur - remove)..b_cur, "");
            return Some(cursor_char - remove);
        }
    }

    None
}

fn wrap_selection_with_chars(
    text: &mut String,
    (c_start, c_end): (usize, usize),
    open: char,
    close: char,
) -> (usize, usize) {
    let b_start = char_to_byte_idx(text, c_start);
    let b_end = char_to_byte_idx(text, c_end);
    let inner = text[b_start..b_end].to_string();
    let wrapped = format!("{open}{inner}{close}");
    text.replace_range(b_start..b_end, &wrapped);
    (c_start + 1, c_end + 1)
}

fn is_pair_boundary(c: char) -> bool {
    c.is_whitespace() || c.is_ascii_punctuation()
}

// ---------------------------------------------------------------------------
// Live PEG-style Markdown Syntax Highlighter for `egui::TextEdit` LayoutJob
// ---------------------------------------------------------------------------

/// Build a syntax-highlighted `LayoutJob` for the Markdown editor using the active `EditorTheme`,
/// optionally overlaying search match background highlights.
pub fn build_markdown_layout_job(
    text: &str,
    theme: &EditorTheme,
    prefs: &Preferences,
    wrap_width: f32,
    search_query: Option<(&str, bool)>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    if text.is_empty() {
        return job;
    }

    let base_size = prefs.editor_base_font_size.clamp(9.0, 36.0);
    let search_ranges = match search_query {
        Some((q, case_sensitive)) if !q.is_empty() => find_all_byte_ranges(text, q, case_sensitive),
        _ => Vec::new(),
    };

    let mut styles: Vec<TokenStyle> = Vec::new();
    // Compute per-line / inline spans
    let spans = tokenize_markdown_for_editor(text, theme);

    for (range, tok_style) in spans {
        styles.clear();
        styles.push(tok_style);
        append_segment_with_search_highlights(
            &mut job,
            text,
            range,
            tok_style,
            theme,
            base_size,
            prefs.editor_line_spacing,
            &search_ranges,
        );
    }

    job
}

#[allow(clippy::too_many_arguments)]
fn append_segment_with_search_highlights(
    job: &mut LayoutJob,
    full_text: &str,
    range: std::ops::Range<usize>,
    tok: TokenStyle,
    theme: &EditorTheme,
    base_size: f32,
    line_spacing: f32,
    search_ranges: &[std::ops::Range<usize>],
) {
    let mut cursor = range.start;
    for sr in search_ranges {
        if sr.end <= cursor {
            continue;
        }
        if sr.start >= range.end {
            break;
        }
        let hl_start = sr.start.max(cursor);
        let hl_end = sr.end.min(range.end);
        if cursor < hl_start {
            job.append(
                &full_text[cursor..hl_start],
                0.0,
                token_to_text_format(tok, theme, base_size, line_spacing, None),
            );
        }
        if hl_start < hl_end {
            let match_bg = if theme.is_dark() {
                Color32::from_rgb(0x9a, 0x67, 0x00)
            } else {
                Color32::from_rgb(0xff, 0xe5, 0x66)
            };
            job.append(
                &full_text[hl_start..hl_end],
                0.0,
                token_to_text_format(tok, theme, base_size, line_spacing, Some(match_bg)),
            );
        }
        cursor = hl_end;
    }
    if cursor < range.end {
        job.append(
            &full_text[cursor..range.end],
            0.0,
            token_to_text_format(tok, theme, base_size, line_spacing, None),
        );
    }
}

fn token_to_text_format(
    tok: TokenStyle,
    theme: &EditorTheme,
    base_size: f32,
    line_spacing: f32,
    override_bg: Option<Color32>,
) -> TextFormat {
    let size = tok
        .font_size
        .map(|px| (px * (base_size / 14.0)).clamp(10.0, 44.0))
        .unwrap_or(base_size);
    let mut fg = theme.effective_foreground(tok);
    if tok.bold && tok.foreground.is_none() {
        fg = blend_color(
            fg,
            if theme.is_dark() { Color32::WHITE } else { Color32::BLACK },
            0.22,
        );
    }

    let mut fmt = TextFormat {
        font_id: monospace_font(size, tok.bold),
        color: fg,
        italics: tok.italic,
        line_height: Some((size * 1.38 + line_spacing).max(size + 2.0)),
        ..Default::default()
    };
    if let Some(bg) = override_bg.or(tok.background) {
        fmt.background = bg;
    }
    if tok.underline {
        fmt.underline = Stroke::new(1.0_f32, fg);
    }
    fmt
}

fn tokenize_markdown_for_editor(
    text: &str,
    theme: &EditorTheme,
) -> Vec<(std::ops::Range<usize>, TokenStyle)> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    let mut in_fence: Option<&str> = None;
    let mut in_front_matter = false;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();

    for (line_idx, &line) in lines.iter().enumerate() {
        let start = offset;
        let end = offset + line.len();
        offset = end;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let trimmed_start = trimmed.trim_start();

        // YAML front-matter at top of file
        if line_idx == 0 && trimmed == "---" {
            in_front_matter = true;
            out.push((start..end, theme.token("COMMENT")));
            continue;
        }
        if in_front_matter {
            out.push((start..end, theme.token("COMMENT")));
            if trimmed == "---" || trimmed == "..." {
                in_front_matter = false;
            }
            continue;
        }

        // Fenced code blocks (`VERBATIM`) — CommonMark §4.5: backtick fence info cannot contain backticks
        let fence_marker = if trimmed_start.starts_with("```") {
            let ticks = trimmed_start.bytes().take_while(|&b| b == b'`').count();
            (!trimmed_start[ticks..].contains('`')).then_some("```")
        } else if trimmed_start.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(marker) = fence_marker {
            if let Some(open) = in_fence {
                if open == marker {
                    in_fence = None;
                }
            } else {
                in_fence = Some(marker);
            }
            out.push((start..end, theme.token("VERBATIM")));
            continue;
        }
        if in_fence.is_some() {
            out.push((start..end, theme.token("VERBATIM")));
            continue;
        }

        // ATX Headings (`#` .. `######`)
        if trimmed_start.starts_with('#') {
            let hashes = trimmed_start.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes)
                && (trimmed_start.len() == hashes
                    || trimmed_start.as_bytes().get(hashes) == Some(&b' '))
            {
                out.push((start..end, theme.heading(hashes)));
                continue;
            }
        }

        // Setext Headings (`===` or `---` on the following line)
        if !trimmed.trim().is_empty()
            && let Some(&next_line) = lines.get(line_idx + 1)
        {
            let next_trim = next_line.trim();
            if next_trim.len() >= 3 && next_trim.bytes().all(|b| b == b'=') {
                out.push((start..end, theme.heading(1)));
                continue;
            }
            if next_trim.len() >= 3
                && next_trim.bytes().all(|b| b == b'-')
                && !trimmed_start.starts_with('-')
                && !trimmed_start.starts_with('*')
            {
                out.push((start..end, theme.heading(2)));
                continue;
            }
        }
        if line_idx > 0 && trimmed.trim().len() >= 3 {
            let prev_trim = lines[line_idx - 1].trim();
            if !prev_trim.is_empty() && trimmed.trim().bytes().all(|b| b == b'=') {
                out.push((start..end, theme.heading(1)));
                continue;
            }
            if !prev_trim.is_empty()
                && !prev_trim.starts_with('-')
                && !prev_trim.starts_with('*')
                && trimmed.trim().bytes().all(|b| b == b'-')
            {
                out.push((start..end, theme.heading(2)));
                continue;
            }
        }

        // Horizontal rule (`***`, `---`, `___`)
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.len() >= 3
            && (compact.bytes().all(|b| b == b'*')
                || compact.bytes().all(|b| b == b'-')
                || compact.bytes().all(|b| b == b'_'))
        {
            out.push((start..end, theme.token("HRULE")));
            continue;
        }

        // Reference link or footnote definition (`[id]: url`)
        if trimmed_start.starts_with('[') && trimmed_start.contains("]:") {
            out.push((start..end, theme.token("REFERENCE")));
            continue;
        }

        // Blockquote (`> ...`)
        if trimmed_start.starts_with('>') {
            out.push((start..end, theme.token("BLOCKQUOTE")));
            continue;
        }

        // Indented code block (4 spaces or tab, when not a list)
        if (line.starts_with("    ") || line.starts_with('\t'))
            && !trimmed_start.starts_with('*')
            && !trimmed_start.starts_with('-')
            && !trimmed_start.starts_with('+')
            && !trimmed_start
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            out.push((start..end, theme.token("VERBATIM")));
            continue;
        }

        // Check leading list bullet or enumerator before inline highlighting
        let ws_bytes = line.len() - line.trim_start_matches([' ', '\t']).len();
        let after_ws = &line[ws_bytes..];
        let mut inline_start = start;

        if after_ws.starts_with("* ") || after_ws.starts_with("+ ") || after_ws.starts_with("- ") {
            let mut marker_len = ws_bytes + 2;
            if after_ws[2..].starts_with("[ ] ")
                || after_ws[2..].starts_with("[x] ")
                || after_ws[2..].starts_with("[X] ")
            {
                marker_len += 4;
            }
            out.push((start..(start + marker_len), theme.token("LIST_BULLET")));
            inline_start = start + marker_len;
        } else {
            let digits = after_ws.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 && after_ws[digits..].starts_with(". ") {
                let marker_len = ws_bytes + digits + 2;
                out.push((start..(start + marker_len), theme.token("LIST_ENUMERATOR")));
                inline_start = start + marker_len;
            }
        }

        tokenize_inline_markdown(&text[inline_start..end], inline_start, theme, &mut out);
    }

    out
}

fn tokenize_inline_markdown(
    slice: &str,
    base_offset: usize,
    theme: &EditorTheme,
    out: &mut Vec<(std::ops::Range<usize>, TokenStyle)>,
) {
    let bytes = slice.as_bytes();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |from: usize,
                       to: usize,
                       out: &mut Vec<(std::ops::Range<usize>, TokenStyle)>| {
        if from < to {
            out.push(((base_offset + from)..(base_offset + to), TokenStyle::default()));
        }
    };

    while i < bytes.len() {
        // HTML comment `<!-- ... -->`
        if slice[i..].starts_with("<!--")
            && let Some(rel_end) = slice[i + 4..].find("-->")
        {
            flush_plain(plain_start, i, out);
            let end_i = i + 4 + rel_end + 3;
            out.push(((base_offset + i)..(base_offset + end_i), theme.token("COMMENT")));
            i = end_i;
            plain_start = i;
            continue;
        }

        // Inline code `` `...` ``
        if bytes[i] == b'`' {
            let tick_start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            let ticks = &slice[tick_start..i];
            if let Some(rel_close) = slice[i..].find(ticks) {
                flush_plain(plain_start, tick_start, out);
                let end_i = i + rel_close + ticks.len();
                out.push((
                    (base_offset + tick_start)..(base_offset + end_i),
                    theme.token("CODE"),
                ));
                i = end_i;
                plain_start = i;
                continue;
            }
            continue;
        }

        // Image `![alt](url)` or `![alt][ref]`
        if slice[i..].starts_with("![")
            && let Some(span_len) = match_bracket_link_or_ref(&slice[i + 1..])
        {
            flush_plain(plain_start, i, out);
            let end_i = i + 1 + span_len;
            out.push(((base_offset + i)..(base_offset + end_i), theme.token("IMAGE")));
            i = end_i;
            plain_start = i;
            continue;
        }

        // Link `[label](url)`, `[label][ref]`, or footnote `[^id]`
        if bytes[i] == b'[' {
            if slice[i..].starts_with("[^")
                && let Some(close_br) = slice[i + 2..].find(']')
            {
                flush_plain(plain_start, i, out);
                let end_i = i + 2 + close_br + 1;
                out.push((
                    (base_offset + i)..(base_offset + end_i),
                    theme.token("REFERENCE"),
                ));
                i = end_i;
                plain_start = i;
                continue;
            }
            if let Some(span_len) = match_bracket_link_or_ref(&slice[i..]) {
                flush_plain(plain_start, i, out);
                let end_i = i + span_len;
                out.push(((base_offset + i)..(base_offset + end_i), theme.token("LINK")));
                i = end_i;
                plain_start = i;
                continue;
            }
        }

        // Angle autolink `<https://...>` or `<email@domain>`
        if bytes[i] == b'<'
            && let Some(rel_gt) = slice[i + 1..].find('>')
        {
            let inner = &slice[i + 1..i + 1 + rel_gt];
            if inner.starts_with("http://") || inner.starts_with("https://") {
                flush_plain(plain_start, i, out);
                let end_i = i + 1 + rel_gt + 1;
                out.push((
                    (base_offset + i)..(base_offset + end_i),
                    theme.token("AUTO_LINK_URL"),
                ));
                i = end_i;
                plain_start = i;
                continue;
            } else if inner.contains('@') && !inner.contains(' ') {
                flush_plain(plain_start, i, out);
                let end_i = i + 1 + rel_gt + 1;
                out.push((
                    (base_offset + i)..(base_offset + end_i),
                    theme.token("AUTO_LINK_EMAIL"),
                ));
                i = end_i;
                plain_start = i;
                continue;
            }
        }

        // Strong `**...**` or `__...__`
        if (slice[i..].starts_with("**") || slice[i..].starts_with("__")) && i + 2 < bytes.len() {
            let delim = &slice[i..i + 2];
            if !slice[i + 2..].starts_with(char::is_whitespace)
                && let Some(rel_end) = slice[i + 2..].find(delim)
                && rel_end > 0
            {
                flush_plain(plain_start, i, out);
                let end_i = i + 2 + rel_end + 2;
                out.push(((base_offset + i)..(base_offset + end_i), theme.token("STRONG")));
                i = end_i;
                plain_start = i;
                continue;
            }
        }

        // Emphasis `*...*` or `_..._`
        if (bytes[i] == b'*' || bytes[i] == b'_') && i + 1 < bytes.len() {
            let ch = bytes[i] as char;
            if !slice[i + 1..].starts_with(char::is_whitespace)
                && let Some(rel_end) = slice[i + 1..].find(ch)
                && rel_end > 0
            {
                flush_plain(plain_start, i, out);
                let end_i = i + 1 + rel_end + 1;
                out.push(((base_offset + i)..(base_offset + end_i), theme.token("EMPH")));
                i = end_i;
                plain_start = i;
                continue;
            }
        }

        // HTML entity `&amp;`
        if bytes[i] == b'&'
            && let Some(rel_semi) = slice[i + 1..].find(';')
            && rel_semi > 0
            && rel_semi <= 10
            && slice[i + 1..i + 1 + rel_semi]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '#')
        {
            flush_plain(plain_start, i, out);
            let end_i = i + 1 + rel_semi + 1;
            out.push((
                (base_offset + i)..(base_offset + end_i),
                theme.token("HTML_ENTITY"),
            ));
            i = end_i;
            plain_start = i;
            continue;
        }

        // Advance by full UTF-8 character width so `slice[i..]` never lands inside a multi-byte char!
        let step = slice[i..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        i += step;
    }

    flush_plain(plain_start, slice.len(), out);
}

fn match_bracket_link_or_ref(s: &str) -> Option<usize> {
    if !s.starts_with('[') {
        return None;
    }
    let close_br = s[1..].find(']')? + 1;
    let after = &s[close_br + 1..];
    if after.starts_with('(') {
        let close_paren = after[1..].find(')')? + 1;
        return Some(close_br + 1 + close_paren + 1);
    }
    if after.starts_with('[') {
        let close_ref = after[1..].find(']')? + 1;
        return Some(close_br + 1 + close_ref + 1);
    }
    None
}

/// Find all non-overlapping byte ranges of `needle` in `haystack`.
pub fn find_all_byte_ranges(
    haystack: &str,
    needle: &str,
    case_sensitive: bool,
) -> Vec<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    if case_sensitive {
        let mut start = 0;
        while let Some(pos) = haystack[start..].find(needle) {
            let b_start = start + pos;
            let b_end = b_start + needle.len();
            ranges.push(b_start..b_end);
            start = b_end;
        }
    } else {
        let needle_lower = needle.to_lowercase();
        if needle_lower.is_empty() {
            return ranges;
        }
        // Character-by-character case-insensitive scan preserving exact UTF-8 byte offsets in `haystack`
        let hay_chars: Vec<(usize, char)> = haystack.char_indices().collect();
        let needle_chars: Vec<char> = needle_lower.chars().collect();
        let mut idx = 0;
        while idx < hay_chars.len() {
            let mut h_i = idx;
            let mut n_i = 0;
            while h_i < hay_chars.len() && n_i < needle_chars.len() {
                let mut matched = true;
                for lc in hay_chars[h_i].1.to_lowercase() {
                    if n_i >= needle_chars.len() || lc != needle_chars[n_i] {
                        matched = false;
                        break;
                    }
                    n_i += 1;
                }
                if !matched {
                    break;
                }
                h_i += 1;
            }
            if n_i == needle_chars.len() {
                let b_start = hay_chars[idx].0;
                let b_end = if h_i < hay_chars.len() {
                    hay_chars[h_i].0
                } else {
                    haystack.len()
                };
                ranges.push(b_start..b_end);
                idx = h_i.max(idx + 1);
            } else {
                idx += 1;
            }
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_commands_match_macdown_behavior() {
        let prefs = Preferences::default();

        let mut s = "Hello world".to_string();
        let sel = apply_format_action(&mut s, (6, 11), &FormatAction::Strong, &prefs);
        assert_eq!(s, "Hello **world**");
        assert_eq!(sel, (8, 13));
        // Toggle off restores original text
        let sel2 = apply_format_action(&mut s, sel, &FormatAction::Strong, &prefs);
        assert_eq!(s, "Hello world");
        assert_eq!(sel2, (6, 11));

        // Heading conversion
        let mut h = "Title\n\nSubtitle".to_string();
        apply_format_action(&mut h, (0, 15), &FormatAction::Heading(2), &prefs);
        assert_eq!(h, "## Title\n\n## Subtitle");
        let h_len = h.chars().count();
        apply_format_action(&mut h, (0, h_len), &FormatAction::Heading(0), &prefs);
        assert_eq!(h, "Title\n\nSubtitle");

        // Link insertion with clipboard URL
        let mut link_doc = "MacDown".to_string();
        let url_sel = apply_format_action(
            &mut link_doc,
            (0, 7),
            &FormatAction::Link(Some("https://macdown.uranusjr.com".to_string())),
            &prefs,
        );
        assert_eq!(link_doc, "[MacDown](https://macdown.uranusjr.com)");
        assert_eq!(url_sel, (10, 38));
    }

    #[test]
    fn smart_enter_auto_pair_and_backspace_work_with_unicode() {
        let prefs = Preferences::default();

        // Ordered list auto-increment
        let mut list = "1. First item".to_string();
        let list_len = list.chars().count();
        let cur = handle_smart_enter(&mut list, list_len, &prefs).unwrap();
        assert_eq!(list, "1. First item\n2. ");
        // Pressing Enter again on empty `2. ` exits the list
        let cur2 = handle_smart_enter(&mut list, cur, &prefs).unwrap();
        assert_eq!(list, "1. First item\n");
        assert_eq!(cur2, list.chars().count());

        // Auto-pair & backspace pair deletion
        let mut code = "emoji 🚀 ".to_string();
        let end = code.chars().count();
        let paired = handle_matching_char_input(&mut code, (end, end), '(', &prefs).unwrap();
        assert_eq!(code, "emoji 🚀 ()");
        assert_eq!(paired, (end + 1, end + 1));
        let after_bs = handle_smart_backspace(&mut code, paired.0, &prefs).unwrap();
        assert_eq!(code, "emoji 🚀 ");
        assert_eq!(after_bs, end);
    }

    #[test]
    fn syntax_highlighter_handles_multibyte_utf8_and_all_constructs() {
        let prefs = Preferences::default();
        let theme = EditorTheme::parse(
            "Tomorrow+",
            crate::assets::find_bundled_theme("Tomorrow+").unwrap().content,
        );
        let sample = "---\ntitle: Café 🚀\n---\n# Header “One”\n* [x] Task `code` **bold** *em* [link](https://a.bc)\n```rs\nfn x() {}\n```\n";
        let job = build_markdown_layout_job(sample, &theme, &prefs, 600.0, Some(("café", false)));
        assert_eq!(job.text, sample);
        assert!(!job.sections.is_empty());
    }
}
