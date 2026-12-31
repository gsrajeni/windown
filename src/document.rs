use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::editor::{byte_to_char_idx, find_all_byte_ranges};
use crate::markdown::{RenderedDocument, parse_markdown, presumed_file_name};
use crate::preferences::Preferences;

const MAX_UNDO_HISTORY: usize = 200;

#[derive(Debug, Clone)]
struct UndoSnapshot {
    markdown: String,
    selection: (usize, usize),
}

/// Interactive Find & Replace state (porting MacDown's Edit -> Find submenu).
#[derive(Debug, Clone, Default)]
pub struct FindReplaceState {
    pub visible: bool,
    pub show_replace: bool,
    pub focus_query_next_frame: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub active_match_index: usize,
}

impl FindReplaceState {
    pub fn open_find(&mut self) {
        self.visible = true;
        self.focus_query_next_frame = true;
    }

    pub fn open_replace(&mut self) {
        self.visible = true;
        self.show_replace = true;
        self.focus_query_next_frame = true;
    }

    /// Jump to next (`forward = true`) or previous (`forward = false`) match in `text`,
    /// returning the character-index selection `(start_char, end_char)` of the match.
    pub fn find_step(&mut self, text: &str, current_cursor_char: usize, forward: bool) -> Option<(usize, usize)> {
        let ranges = find_all_byte_ranges(text, &self.query, self.case_sensitive);
        if ranges.is_empty() {
            self.active_match_index = 0;
            return None;
        }

        let char_ranges: Vec<(usize, usize)> = ranges
            .iter()
            .map(|r| (byte_to_char_idx(text, r.start), byte_to_char_idx(text, r.end)))
            .collect();

        let next_idx = if forward {
            char_ranges
                .iter()
                .position(|&(s, _)| s > current_cursor_char)
                .unwrap_or(0)
        } else {
            char_ranges
                .iter()
                .rposition(|&(_, e)| e < current_cursor_char)
                .unwrap_or(char_ranges.len() - 1)
        };

        self.active_match_index = next_idx;
        Some(char_ranges[next_idx])
    }

    pub fn match_count(&self, text: &str) -> usize {
        find_all_byte_ranges(text, &self.query, self.case_sensitive).len()
    }

    /// Replace current match (or next match) and advance to the following match.
    pub fn replace_one(&mut self, doc: &mut DocumentTab) -> bool {
        let ranges = find_all_byte_ranges(&doc.markdown, &self.query, self.case_sensitive);
        if ranges.is_empty() {
            return false;
        }
        let idx = self.active_match_index.min(ranges.len() - 1);
        let r = &ranges[idx];
        doc.push_undo_snapshot();
        let start_char = byte_to_char_idx(&doc.markdown, r.start);
        doc.markdown.replace_range(r.clone(), &self.replacement);
        let end_char = start_char + self.replacement.chars().count();
        doc.selection = (start_char, end_char);
        doc.mark_text_changed();
        true
    }

    /// Replace all occurrences in `doc` and return the count of replacements made.
    pub fn replace_all(&mut self, doc: &mut DocumentTab) -> usize {
        let ranges = find_all_byte_ranges(&doc.markdown, &self.query, self.case_sensitive);
        if ranges.is_empty() {
            return 0;
        }
        doc.push_undo_snapshot();
        let count = ranges.len();
        for r in ranges.into_iter().rev() {
            doc.markdown.replace_range(r, &self.replacement);
        }
        self.active_match_index = 0;
        doc.mark_text_changed();
        count
    }
}

/// An open Markdown document tab (porting MacDown's `MPDocument`).
#[derive(Debug, Clone)]
pub struct DocumentTab {
    pub id: u64,
    pub file_path: Option<PathBuf>,
    pub custom_title: Option<String>,
    pub markdown: String,
    pub saved_markdown: String,
    pub selection: (usize, usize),
    pub editor_scroll_fraction: f32,
    pub scroll_to_line_request: Option<usize>,
    pub scroll_to_anchor_request: Option<String>,
    pub rendered: RenderedDocument,
    pub render_dirty: bool,
    pub last_disk_modified: Option<SystemTime>,

    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
    last_typing_undo_at: Option<Instant>,
}

impl DocumentTab {
    pub fn new_untitled(id: u64, initial_markdown: impl Into<String>, prefs: &Preferences) -> Self {
        let md = initial_markdown.into();
        let rendered = parse_markdown(&md, prefs);
        Self {
            id,
            file_path: None,
            custom_title: None,
            saved_markdown: if md.is_empty() { String::new() } else { "\0unsaved".to_string() },
            markdown: md,
            selection: (0, 0),
            editor_scroll_fraction: 0.0,
            scroll_to_line_request: None,
            scroll_to_anchor_request: None,
            rendered,
            render_dirty: false,
            last_disk_modified: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_typing_undo_at: None,
        }
    }

    pub fn new_bundled_guide(
        id: u64,
        title: impl Into<String>,
        content: &str,
        prefs: &Preferences,
    ) -> Self {
        let md = content.to_string();
        let rendered = parse_markdown(&md, prefs);
        Self {
            id,
            file_path: None,
            custom_title: Some(title.into()),
            saved_markdown: md.clone(),
            markdown: md,
            selection: (0, 0),
            editor_scroll_fraction: 0.0,
            scroll_to_line_request: None,
            scroll_to_anchor_request: None,
            rendered,
            render_dirty: false,
            last_disk_modified: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_typing_undo_at: None,
        }
    }

    pub fn open_from_path(id: u64, path: PathBuf, prefs: &Preferences) -> Result<Self, String> {
        let (md, modified) = if path.exists() {
            let content = fs::read_to_string(&path)
                .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
            let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
            (content, mtime)
        } else {
            // Porting MacDown's `openPendingFiles`: opening a non-existent CLI path prepares a new doc bound to that path
            (String::new(), None)
        };
        let rendered = parse_markdown(&md, prefs);
        Ok(Self {
            id,
            file_path: Some(path),
            custom_title: None,
            saved_markdown: md.clone(),
            markdown: md,
            selection: (0, 0),
            editor_scroll_fraction: 0.0,
            scroll_to_line_request: None,
            scroll_to_anchor_request: None,
            rendered,
            render_dirty: false,
            last_disk_modified: modified,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_typing_undo_at: None,
        })
    }

    /// Porting `[MPDocument isDocumentEdited]`: an unnamed empty document is not considered dirty.
    pub fn is_modified(&self) -> bool {
        if self.file_path.is_none() && self.custom_title.is_none() && self.markdown.is_empty() {
            return false;
        }
        self.markdown != self.saved_markdown
    }

    pub fn display_title(&self, prefs: &Preferences) -> String {
        if let Some(path) = &self.file_path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return name.to_string();
        }
        if let Some(custom) = &self.custom_title {
            return custom.clone();
        }
        let stem = presumed_file_name(&self.markdown, prefs);
        if stem == "Untitled" {
            "Untitled.md".to_string()
        } else {
            format!("{stem}.md")
        }
    }

    pub fn suggested_save_filename(&self, prefs: &Preferences) -> String {
        if let Some(path) = &self.file_path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return name.to_string();
        }
        format!("{}.md", presumed_file_name(&self.markdown, prefs))
    }

    pub fn push_undo_snapshot(&mut self) {
        self.last_typing_undo_at = None;
        if self
            .undo_stack
            .last()
            .is_some_and(|last| last.markdown == self.markdown)
        {
            return;
        }
        self.undo_stack.push(UndoSnapshot {
            markdown: self.markdown.clone(),
            selection: self.selection,
        });
        if self.undo_stack.len() > MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Coalesce rapid single-word typing keystrokes (< 650 ms apart, non-whitespace/newline)
    /// so `Ctrl+Z` undoes natural word/phrase chunks rather than 1 character at a time.
    pub fn push_typing_undo_snapshot(&mut self, previous_markdown: &str, new_markdown: &str) {
        let now = Instant::now();
        let diff_bytes = new_markdown.len().abs_diff(previous_markdown.len());
        let broke_word = new_markdown.ends_with(' ')
            || new_markdown.ends_with('\n')
            || diff_bytes > 4
            || new_markdown.len() < previous_markdown.len();

        let should_coalesce = !broke_word
            && self
                .last_typing_undo_at
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(650))
            && !self.undo_stack.is_empty();

        self.redo_stack.clear();
        if !should_coalesce {
            self.undo_stack.push(UndoSnapshot {
                markdown: previous_markdown.to_string(),
                selection: self.selection,
            });
            if self.undo_stack.len() > MAX_UNDO_HISTORY {
                self.undo_stack.remove(0);
            }
        }
        self.last_typing_undo_at = Some(now);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, prefs: &Preferences) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(UndoSnapshot {
            markdown: self.markdown.clone(),
            selection: self.selection,
        });
        self.markdown = prev.markdown;
        self.selection = prev.selection;
        self.on_content_mutated(prefs);
        true
    }

    pub fn redo(&mut self, prefs: &Preferences) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(UndoSnapshot {
            markdown: self.markdown.clone(),
            selection: self.selection,
        });
        self.markdown = next.markdown;
        self.selection = next.selection;
        self.on_content_mutated(prefs);
        true
    }

    pub fn mark_text_changed(&mut self) {
        self.render_dirty = true;
    }

    pub fn on_content_mutated(&mut self, prefs: &Preferences) {
        if prefs.markdown_manual_render {
            self.render_dirty = true;
        } else {
            self.render_now(prefs);
        }
    }

    pub fn render_if_needed(&mut self, prefs: &Preferences) {
        if self.render_dirty && !prefs.markdown_manual_render {
            self.render_now(prefs);
        }
    }

    pub fn render_now(&mut self, prefs: &Preferences) {
        self.rendered = parse_markdown(&self.markdown, prefs);
        self.render_dirty = false;
    }

    /// Save to `path`, enforcing `editor_ensures_newline_at_eof` when enabled (porting `MPDocument writeToURL:`).
    pub fn save_to(&mut self, path: &Path, prefs: &Preferences) -> Result<(), String> {
        if prefs.editor_ensures_newline_at_eof
            && !self.markdown.is_empty()
            && !self.markdown.ends_with('\n')
        {
            self.markdown.push('\n');
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, &self.markdown)
            .map_err(|e| format!("Failed saving {}: {e}", path.display()))?;
        self.file_path = Some(path.to_path_buf());
        self.custom_title = None;
        self.saved_markdown = self.markdown.clone();
        self.last_disk_modified = fs::metadata(path).and_then(|m| m.modified()).ok();
        Ok(())
    }

    /// Revert document contents back to the saved file on disk (`File -> Revert to Saved`).
    pub fn revert_to_saved(&mut self, prefs: &Preferences) -> Result<(), String> {
        if let Some(path) = self.file_path.clone() {
            let disk = fs::read_to_string(&path)
                .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
            self.push_undo_snapshot();
            self.markdown = disk.clone();
            self.saved_markdown = disk;
            self.last_disk_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            self.render_now(prefs);
            Ok(())
        } else {
            self.push_undo_snapshot();
            self.markdown = self.saved_markdown.clone();
            self.render_now(prefs);
            Ok(())
        }
    }

    /// Jump editor cursor to 1-based `(line, column)` (used by Outline jump & `x-windown://` URLs).
    pub fn jump_to_line_col(&mut self, line_1based: usize, col_1based: usize) {
        let target_line = line_1based.saturating_sub(1);
        let mut current_line = 0usize;
        let mut char_pos = 0usize;
        for line in self.markdown.split_inclusive('\n') {
            if current_line == target_line {
                let line_chars = line.trim_end_matches(['\r', '\n']).chars().count();
                let col_offset = col_1based.saturating_sub(1).min(line_chars);
                let pos = char_pos + col_offset;
                self.selection = (pos, pos);
                self.scroll_to_line_request = Some(target_line);
                return;
            }
            char_pos += line.chars().count();
            current_line += 1;
        }
        let end = self.markdown.chars().count();
        self.selection = (end, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_find_replace_and_eof_newline_save() {
        let mut prefs = Preferences::default();
        prefs.editor_ensures_newline_at_eof = true;

        let mut doc = DocumentTab::new_untitled(1, "Alpha beta alpha", &prefs);
        assert!(doc.is_modified());

        let mut find = FindReplaceState {
            query: "alpha".to_string(),
            replacement: "omega".to_string(),
            case_sensitive: false,
            ..Default::default()
        };
        assert_eq!(find.match_count(&doc.markdown), 2);
        assert_eq!(find.replace_all(&mut doc), 2);
        assert_eq!(doc.markdown, "omega beta omega");

        assert!(doc.undo(&prefs));
        assert_eq!(doc.markdown, "Alpha beta alpha");
        assert!(doc.redo(&prefs));
        assert_eq!(doc.markdown, "omega beta omega");

        let tmp = std::env::temp_dir().join(format!("windown_doc_save_{}.md", std::process::id()));
        doc.save_to(&tmp, &prefs).unwrap();
        assert!(doc.markdown.ends_with('\n'));
        assert!(!doc.is_modified());
        let _ = fs::remove_file(tmp);
    }
}
