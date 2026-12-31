use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, CentralPanel, Color32, Context, CursorIcon, Event, Frame, IconData, Id, Key,
    KeyboardShortcut, Layout, Margin, Modifiers, RichText, ScrollArea, Sense, Stroke, TextEdit,
    TopBottomPanel, Ui, Vec2, Visuals, Window,
};

use crate::assets::{CONTRIBUTE_MARKDOWN, HELP_MARKDOWN};
use crate::cli::OpenTarget;
use crate::dialogs::{
    ExportHtmlModalState, PreferencesTab, PreferencesWindowState, show_about_window,
    show_export_html_modal, show_html_inspector_window, show_preferences_window,
};
use crate::document::{DocumentTab, FindReplaceState};
use crate::editor::{
    FormatAction, apply_format_action, build_markdown_layout_job, char_to_byte_idx,
    compute_smart_home_cursor, handle_matching_char_input, handle_smart_backspace,
    handle_smart_enter, handle_smart_tab, indent_selected_lines, unindent_selected_lines,
};
use crate::fonts::{install_system_fonts, proportional_font};
use crate::icons::{
    VectorIcon, paint_vector_icon, toolbar_icon_button, toolbar_typo_button,
};
use crate::markdown::{
    HtmlExportOptions, render_standalone_html, toggle_task_checkbox_in_markdown,
};
use crate::pdf::export_markdown_to_pdf;
use crate::plugins::{BuiltinPlugin, ExternalPlugin};
use crate::preferences::{AppPaths, Preferences, WordCountType};
use crate::preview::{PreviewEvent, PreviewViewState, show_preview_pane};
use crate::theme::{EditorTheme, PreviewTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingCloseAction {
    CloseTab(usize),
    QuitApp,
}

/// Primary WinDown desktop application state (`eframe::App`).
pub struct WinDownApp {
    pub paths: AppPaths,
    pub prefs: Preferences,
    pub editor_theme: EditorTheme,
    pub preview_theme: PreviewTheme,

    pub tabs: Vec<DocumentTab>,
    pub active_tab: usize,
    next_doc_id: u64,

    pub editor_visible: bool,
    pub preview_visible: bool,
    pub previous_split_ratio: f32,

    pub find_state: FindReplaceState,
    pub prefs_window: PreferencesWindowState,
    pub export_html_modal: ExportHtmlModalState,
    pub show_html_inspector: bool,
    pub show_about: bool,
    pending_close_confirm: Option<PendingCloseAction>,
    allow_viewport_close: bool,

    pub external_plugins: Vec<ExternalPlugin>,
    preview_states: std::collections::HashMap<u64, PreviewViewState>,
    pending_cursor_override: Option<(usize, usize)>,
    hovered_link_url: Option<String>,
    last_saved_window_size: (u32, u32),
    status_toast: Option<(String, Instant)>,
}

impl WinDownApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_targets: Vec<OpenTarget>,
        piped_stdin: Option<String>,
    ) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_system_fonts(&cc.egui_ctx);
        crate::macos_open::set_egui_context(cc.egui_ctx.clone());
        crate::macos_open::install_handlers();

        let paths = AppPaths::resolve();
        let _ = paths.ensure_provisioned();
        let (mut prefs, is_first_launch) = Preferences::load_or_init(&paths);

        let editor_theme = load_editor_theme(&paths, &prefs.editor_style_name);
        let preview_theme = load_preview_theme(&paths, &prefs.html_style_name);
        apply_chrome_visuals(&cc.egui_ctx, &editor_theme, &preview_theme);

        let external_plugins = ExternalPlugin::discover(&paths.plugins_dir);
        let prefs_window = PreferencesWindowState::new(&paths);

        let mut app = Self {
            paths,
            editor_theme,
            preview_theme,
            editor_visible: true,
            preview_visible: true,
            previous_split_ratio: prefs.split_ratio.clamp(0.15, 0.85),
            find_state: FindReplaceState::default(),
            prefs_window,
            export_html_modal: ExportHtmlModalState {
                open: false,
                options: HtmlExportOptions {
                    include_styles: !prefs.html_style_name.is_empty(),
                    include_highlighting: prefs.html_syntax_highlighting,
                },
            },
            show_html_inspector: false,
            show_about: false,
            pending_close_confirm: None,
            allow_viewport_close: false,
            external_plugins,
            preview_states: std::collections::HashMap::new(),
            pending_cursor_override: None,
            hovered_link_url: None,
            last_saved_window_size: (prefs.window_width as u32, prefs.window_height as u32),
            status_toast: None,
            tabs: Vec::new(),
            active_tab: 0,
            next_doc_id: 1,
            prefs: Preferences::default(),
        };

        // Open piped stdin, CLI target files, first-launch Help & Contribute guides, or Untitled
        if let Some(piped) = piped_stdin {
            let id = app.alloc_doc_id();
            app.tabs.push(DocumentTab::new_untitled(id, piped, &prefs));
        }

        let mut all_targets = initial_targets;
        all_targets.extend(crate::macos_open::drain_pending_targets());

        for target in all_targets {
            let id = app.alloc_doc_id();
            match DocumentTab::open_from_path(id, target.path.clone(), &prefs) {
                Ok(mut tab) => {
                    if let Some(line) = target.line {
                        tab.jump_to_line_col(line, target.column.unwrap_or(1));
                    }
                    prefs.add_recent_file(target.path);
                    app.tabs.push(tab);
                }
                Err(err) => {
                    app.set_toast(err);
                }
            }
        }

        if app.tabs.is_empty() {
            if is_first_launch {
                // Match MacDown's `showFirstLaunchTips`: open Help & Contributing guides on fresh install
                let help_id = app.alloc_doc_id();
                app.tabs.push(DocumentTab::new_bundled_guide(
                    help_id,
                    "WinDown Help.md",
                    HELP_MARKDOWN,
                    &prefs,
                ));
                let contrib_id = app.alloc_doc_id();
                app.tabs.push(DocumentTab::new_bundled_guide(
                    contrib_id,
                    "Contributing.md",
                    CONTRIBUTE_MARKDOWN,
                    &prefs,
                ));
            } else if !prefs.suppresses_untitled_document_on_launch {
                let id = app.alloc_doc_id();
                app.tabs
                    .push(DocumentTab::new_untitled(id, String::new(), &prefs));
            }
        }

        let _ = prefs.save(&app.paths);
        app.prefs = prefs;
        app
    }

    fn alloc_doc_id(&mut self) -> u64 {
        let id = self.next_doc_id;
        self.next_doc_id += 1;
        id
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    fn reload_themes_and_rerender(&mut self, ctx: &Context) {
        self.editor_theme = load_editor_theme(&self.paths, &self.prefs.editor_style_name);
        self.preview_theme = load_preview_theme(&self.paths, &self.prefs.html_style_name);
        apply_chrome_visuals(ctx, &self.editor_theme, &self.preview_theme);
        for tab in &mut self.tabs {
            tab.render_now(&self.prefs);
        }
    }

    fn new_tab(&mut self) {
        let id = self.alloc_doc_id();
        self.tabs
            .push(DocumentTab::new_untitled(id, String::new(), &self.prefs));
        self.active_tab = self.tabs.len() - 1;
    }

    fn open_bundled_guide(&mut self, title: &str, content: &str) {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.custom_title.as_deref() == Some(title))
        {
            self.active_tab = existing_idx;
            return;
        }
        let id = self.alloc_doc_id();
        self.tabs
            .push(DocumentTab::new_bundled_guide(id, title, content, &self.prefs));
        self.active_tab = self.tabs.len() - 1;
    }

    fn open_file_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter(
            "Markdown Documents",
            &["md", "markdown", "mdown", "mkdn", "mkd", "txt"],
        );
        if let Some(dir) = self.current_document_dir() {
            dlg = dlg.set_directory(dir);
        }
        if let Some(files) = dlg.pick_files() {
            for path in files {
                self.open_path_in_tab(path);
            }
        }
    }

    pub fn open_path_in_tab(&mut self, path: PathBuf) {
        if let Some(idx) = self
            .tabs
            .iter()
            .position(|t| t.file_path.as_deref() == Some(path.as_path()))
        {
            self.active_tab = idx;
            return;
        }
        let id = self.alloc_doc_id();
        match DocumentTab::open_from_path(id, path.clone(), &self.prefs) {
            Ok(tab) => {
                // Replace single clean untitled tab if empty
                if self.tabs.len() == 1
                    && self.tabs[0].file_path.is_none()
                    && self.tabs[0].custom_title.is_none()
                    && self.tabs[0].markdown.is_empty()
                {
                    self.tabs[0] = tab;
                    self.active_tab = 0;
                } else {
                    self.tabs.push(tab);
                    self.active_tab = self.tabs.len() - 1;
                }
                self.prefs.add_recent_file(path);
                let _ = self.prefs.save(&self.paths);
            }
            Err(err) => self.set_toast(err),
        }
    }

    fn save_active_tab(&mut self, save_as: bool) -> bool {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return false;
        };
        let target_path = if !save_as && let Some(existing) = &tab.file_path {
            Some(existing.clone())
        } else {
            let suggested = tab.suggested_save_filename(&self.prefs);
            let mut dlg = rfd::FileDialog::new()
                .set_file_name(&suggested)
                .add_filter("Markdown", &["md", "markdown", "txt"]);
            if let Some(dir) = self.current_document_dir() {
                dlg = dlg.set_directory(dir);
            }
            dlg.save_file()
        };

        let Some(path) = target_path else {
            return false;
        };

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            match tab.save_to(&path, &self.prefs) {
                Ok(()) => {
                    self.prefs.add_recent_file(path.clone());
                    let _ = self.prefs.save(&self.paths);
                    self.set_toast(format!("Saved {}", path.display()));
                    return true;
                }
                Err(err) => self.set_toast(err),
            }
        }
        false
    }

    fn request_close_tab(&mut self, idx: usize) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        if tab.is_modified() {
            self.pending_close_confirm = Some(PendingCloseAction::CloseTab(idx));
        } else {
            self.force_close_tab(idx);
        }
    }

    fn force_close_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            let removed = self.tabs.remove(idx);
            self.preview_states.remove(&removed.id);
            if self.tabs.is_empty() {
                self.new_tab();
            } else if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
        }
    }

    fn current_document_dir(&self) -> Option<PathBuf> {
        self.tabs
            .get(self.active_tab)
            .and_then(|t| t.file_path.as_ref())
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or_else(|| self.prefs.html_default_directory.clone())
    }

    fn run_format(&mut self, mut action: FormatAction) {
        // Populate clipboard URL automatically for Link / Image formatting commands (MacDown behavior)
        if matches!(action, FormatAction::Link(None) | FormatAction::Image(None)) {
            let clip_url = read_clipboard_text().filter(|s| {
                let t = s.trim();
                t.starts_with("http://") || t.starts_with("https://") || t.starts_with("mailto:")
            });
            action = match action {
                FormatAction::Link(_) => FormatAction::Link(clip_url),
                FormatAction::Image(_) => FormatAction::Image(clip_url),
                other => other,
            };
        }

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.push_undo_snapshot();
            let new_sel =
                apply_format_action(&mut tab.markdown, tab.selection, &action, &self.prefs);
            tab.selection = new_sel;
            tab.on_content_mutated(&self.prefs);
            self.pending_cursor_override = Some(new_sel);
        }
    }

    fn copy_active_html_to_clipboard(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let html = render_standalone_html(
            &tab.markdown,
            tab.rendered.title.as_deref(),
            &self.prefs,
            &self.paths,
            HtmlExportOptions {
                include_styles: false,
                include_highlighting: self.prefs.html_syntax_highlighting,
            },
        );
        if write_clipboard_text(&html) {
            self.set_toast("Copied rendered HTML to clipboard");
        }
    }

    fn export_active_html(&mut self, options: HtmlExportOptions) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let stem = Path::new(&tab.suggested_save_filename(&self.prefs))
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let mut dlg = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.html"))
            .add_filter("HTML Document", &["html", "htm"]);
        if let Some(dir) = self.current_document_dir() {
            dlg = dlg.set_directory(dir);
        }
        if let Some(dest) = dlg.save_file() {
            let html = render_standalone_html(
                &tab.markdown,
                Some(&stem),
                &self.prefs,
                &self.paths,
                options,
            );
            match std::fs::write(&dest, html) {
                Ok(()) => self.set_toast(format!("Exported HTML to {}", dest.display())),
                Err(e) => self.set_toast(format!("HTML export failed: {e}")),
            }
        }
    }

    fn export_active_pdf(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let stem = Path::new(&tab.suggested_save_filename(&self.prefs))
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let mut dlg = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.pdf"))
            .add_filter("PDF Document", &["pdf"]);
        if let Some(dir) = self.current_document_dir() {
            dlg = dlg.set_directory(dir);
        }
        if let Some(dest) = dlg.save_file() {
            match export_markdown_to_pdf(&tab.markdown, Some(&stem), &self.prefs, &dest) {
                Ok(()) => self.set_toast(format!("Exported PDF to {}", dest.display())),
                Err(e) => self.set_toast(e),
            }
        }
    }

    fn toggle_editor_pane(&mut self) {
        if self.editor_visible && self.preview_visible {
            self.previous_split_ratio = self.prefs.split_ratio;
            self.editor_visible = false;
        } else if !self.editor_visible {
            self.editor_visible = true;
            if !self.preview_visible {
                self.preview_visible = true;
            }
            self.prefs.split_ratio = self.previous_split_ratio.clamp(0.15, 0.85);
        }
    }

    fn toggle_preview_pane(&mut self) {
        if self.preview_visible && self.editor_visible {
            self.previous_split_ratio = self.prefs.split_ratio;
            self.preview_visible = false;
        } else if !self.preview_visible {
            self.preview_visible = true;
            if !self.editor_visible {
                self.editor_visible = true;
            }
            self.prefs.split_ratio = self.previous_split_ratio.clamp(0.15, 0.85);
            if let Some(tab) = self.tabs.get_mut(self.active_tab)
                && !self.prefs.markdown_manual_render
            {
                tab.render_now(&self.prefs);
            }
        }
    }

    fn set_split_ratio(&mut self, ratio: f32) {
        self.editor_visible = true;
        self.preview_visible = true;
        self.prefs.split_ratio = ratio.clamp(0.15, 0.85);
        self.previous_split_ratio = self.prefs.split_ratio;
        let _ = self.prefs.save(&self.paths);
    }

    /// Porting `[MPDocument openOrCreateFileForUrl:]`.
    fn handle_preview_open_link(&mut self, url: &str) {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            let _ = open::that(url);
            return;
        }

        let clean_rel = url.strip_prefix("file://").unwrap_or(url);
        let base = self.current_document_dir();
        let candidate = if Path::new(clean_rel).is_absolute() {
            PathBuf::from(clean_rel)
        } else if let Some(dir) = &base {
            dir.join(clean_rel)
        } else {
            PathBuf::from(clean_rel)
        };

        let resolved = if candidate.exists() {
            Some(candidate.clone())
        } else if candidate.extension().is_none() && candidate.with_extension("md").exists() {
            Some(candidate.with_extension("md"))
        } else {
            None
        };

        if let Some(existing) = resolved {
            let is_md = existing
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "md" | "markdown" | "mdown" | "mkd" | "txt"
                    )
                });
            if is_md {
                self.open_path_in_tab(existing);
            } else {
                let _ = open::that(existing);
            }
            return;
        }

        if !self.prefs.create_file_for_link_target {
            self.set_toast(format!(
                "File not found: {}. Enable 'Automatically create link targets' in General Preferences to create it.",
                candidate.display()
            ));
            return;
        }

        let target_md = if candidate.extension().is_none() {
            candidate.with_extension("md")
        } else {
            candidate
        };
        if let Err(e) = std::fs::write(&target_md, "") {
            self.set_toast(format!("Cannot create {}: {e}", target_md.display()));
        } else {
            self.open_path_in_tab(target_md);
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &Context) {
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        let cmd_alt = Modifiers::COMMAND.plus(Modifiers::ALT);

        let mut triggered_format: Option<FormatAction> = None;

        ctx.input_mut(|i| {
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Comma)) {
                self.prefs_window.open = true;
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::N)) {
                self.new_tab();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::O)) {
                self.open_file_dialog();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::S)) {
                self.save_active_tab(true);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::S)) {
                self.save_active_tab(false);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::W)) {
                let active = self.active_tab;
                self.request_close_tab(active);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd_alt, Key::C)) {
                self.copy_active_html_to_clipboard();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::R))
                && let Some(tab) = self.tabs.get_mut(self.active_tab)
            {
                tab.render_now(&self.prefs);
            }

            // Find & Replace shortcuts
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::F)) {
                self.find_state.open_find();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::H)) {
                self.find_state.open_replace();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::E)) {
                if let Some(tab) = self.tabs.get(self.active_tab) {
                    let (s, e) = tab.selection;
                    if s < e {
                        let bs = char_to_byte_idx(&tab.markdown, s);
                        let be = char_to_byte_idx(&tab.markdown, e);
                        self.find_state.query = tab.markdown[bs..be].to_string();
                        self.find_state.open_find();
                    }
                }
            }
            if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::SHIFT, Key::F3))
                || i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::G))
            {
                if let Some(tab) = self.tabs.get_mut(self.active_tab)
                    && let Some(sel) =
                        self.find_state.find_step(&tab.markdown, tab.selection.0, false)
                {
                    tab.selection = sel;
                    self.pending_cursor_override = Some(sel);
                }
            } else if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, Key::F3))
                || i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::G))
            {
                if let Some(tab) = self.tabs.get_mut(self.active_tab)
                    && let Some(sel) =
                        self.find_state.find_step(&tab.markdown, tab.selection.1, true)
                {
                    tab.selection = sel;
                    self.pending_cursor_override = Some(sel);
                }
            }

            // View shortcuts
            if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::E)) {
                self.toggle_editor_pane();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::P)) {
                self.toggle_preview_pane();
            }
            if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, Key::F1)) {
                self.open_bundled_guide("WinDown Help.md", HELP_MARKDOWN);
            }

            // Preview Zoom shortcuts (`Ctrl+=` / `Ctrl+-` / `Ctrl+Shift+0`)
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Equals))
                || i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Plus))
            {
                if let Some(tab) = self.tabs.get(self.active_tab) {
                    let st = self.preview_states.entry(tab.id).or_default();
                    st.zoom_override =
                        Some((st.zoom_override.unwrap_or(1.0) * 1.12).clamp(0.5, 3.0));
                }
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Minus)) {
                if let Some(tab) = self.tabs.get(self.active_tab) {
                    let st = self.preview_states.entry(tab.id).or_default();
                    st.zoom_override =
                        Some((st.zoom_override.unwrap_or(1.0) / 1.12).clamp(0.5, 3.0));
                }
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::Num0))
                && let Some(tab) = self.tabs.get(self.active_tab)
            {
                self.preview_states.entry(tab.id).or_default().zoom_override = None;
            }

            // Undo / Redo shortcuts
            if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::Z))
                || i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Y))
            {
                if let Some(tab) = self.tabs.get_mut(self.active_tab)
                    && tab.redo(&self.prefs)
                {
                    self.pending_cursor_override = Some(tab.selection);
                }
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Z))
                && let Some(tab) = self.tabs.get_mut(self.active_tab)
                && tab.undo(&self.prefs)
            {
                self.pending_cursor_override = Some(tab.selection);
            }

            // Formatting shortcuts (MacDown parity)
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::B)) {
                triggered_format = Some(FormatAction::Strong);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::I)) {
                triggered_format = Some(FormatAction::Image(None));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::I)) {
                triggered_format = Some(FormatAction::Emphasis);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::U)) {
                triggered_format = Some(FormatAction::UnorderedList);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::U)) {
                triggered_format = Some(FormatAction::Underline);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::K)) {
                triggered_format = Some(FormatAction::InlineCode);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::X)) {
                triggered_format = Some(FormatAction::Strikethrough);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::H)) {
                triggered_format = Some(FormatAction::Highlight);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Slash)) {
                triggered_format = Some(FormatAction::Comment);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::L)) {
                triggered_format = Some(FormatAction::Link(None));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::O)) {
                triggered_format = Some(FormatAction::OrderedList);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd_shift, Key::Q)) {
                triggered_format = Some(FormatAction::Blockquote);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::CloseBracket)) {
                triggered_format = Some(FormatAction::Indent);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::OpenBracket)) {
                triggered_format = Some(FormatAction::Unindent);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Enter)) {
                triggered_format = Some(FormatAction::NewParagraph);
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num1)) {
                triggered_format = Some(FormatAction::Heading(1));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num2)) {
                triggered_format = Some(FormatAction::Heading(2));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num3)) {
                triggered_format = Some(FormatAction::Heading(3));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num4)) {
                triggered_format = Some(FormatAction::Heading(4));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num5)) {
                triggered_format = Some(FormatAction::Heading(5));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num6)) {
                triggered_format = Some(FormatAction::Heading(6));
            } else if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::Num0)) {
                triggered_format = Some(FormatAction::Heading(0));
            }
        });

        if let Some(act) = triggered_format {
            self.run_format(act);
        }
    }

    fn show_menu_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        let mod_lbl = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };

        egui::menu::bar(ui, |ui| {
            // 1. WinDown (App) Menu
            ui.menu_button(RichText::new("WinDown").strong(), |ui| {
                if ui.button("About WinDown").clicked() {
                    self.show_about = true;
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Preferences…", &format!("{mod_lbl},")) {
                    self.prefs_window.open = true;
                    ui.close_menu();
                }
                if menu_item(ui, "HTML Source Inspector…", "") {
                    self.show_html_inspector = !self.show_html_inspector;
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Quit WinDown", &format!("{mod_lbl}Q")) {
                    ui.close_menu();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            // 2. File Menu
            ui.menu_button("File", |ui| {
                if menu_item(ui, "New", &format!("{mod_lbl}N")) {
                    self.new_tab();
                    ui.close_menu();
                }
                if menu_item(ui, "Open…", &format!("{mod_lbl}O")) {
                    self.open_file_dialog();
                    ui.close_menu();
                }
                ui.menu_button("Open Recent", |ui| {
                    let recents = self.prefs.recent_files.clone();
                    if recents.is_empty() {
                        ui.add_enabled(false, egui::Button::new("(No recent documents)"));
                    } else {
                        for path in recents {
                            let label = path.display().to_string();
                            if ui.button(label).clicked() {
                                self.open_path_in_tab(path);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Clear Menu").clicked() {
                            self.prefs.clear_recent_files();
                            let _ = self.prefs.save(&self.paths);
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                if menu_item(ui, "Close Tab", &format!("{mod_lbl}W")) {
                    let idx = self.active_tab;
                    self.request_close_tab(idx);
                    ui.close_menu();
                }
                if menu_item(ui, "Save", &format!("{mod_lbl}S")) {
                    self.save_active_tab(false);
                    ui.close_menu();
                }
                if menu_item(ui, "Save As…", &format!("{mod_lbl}Shift+S")) {
                    self.save_active_tab(true);
                    ui.close_menu();
                }
                if ui.button("Revert to Saved").clicked() {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        if let Err(e) = tab.revert_to_saved(&self.prefs) {
                            self.set_toast(e);
                        } else {
                            self.set_toast("Reverted to saved version");
                        }
                    }
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Export", |ui| {
                    if ui.button("HTML…").clicked() {
                        self.export_html_modal.options = HtmlExportOptions {
                            include_styles: !self.prefs.html_style_name.is_empty(),
                            include_highlighting: self.prefs.html_syntax_highlighting,
                        };
                        self.export_html_modal.open = true;
                        ui.close_menu();
                    }
                    if ui.button("PDF…").clicked() {
                        self.export_active_pdf();
                        ui.close_menu();
                    }
                });
                if menu_item(ui, "Copy HTML", &format!("{mod_lbl}Alt+C")) {
                    self.copy_active_html_to_clipboard();
                    ui.close_menu();
                }
            });

            // 3. Edit Menu
            ui.menu_button("Edit", |ui| {
                let (can_undo, can_redo) = self
                    .tabs
                    .get(self.active_tab)
                    .map_or((false, false), |t| (t.can_undo(), t.can_redo()));
                if ui
                    .add_enabled(
                        can_undo,
                        egui::Button::new("Undo").shortcut_text(format!("{mod_lbl}Z")),
                    )
                    .clicked()
                {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && tab.undo(&self.prefs)
                    {
                        self.pending_cursor_override = Some(tab.selection);
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        can_redo,
                        egui::Button::new("Redo").shortcut_text(format!("{mod_lbl}Shift+Z")),
                    )
                    .clicked()
                {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab)
                        && tab.redo(&self.prefs)
                    {
                        self.pending_cursor_override = Some(tab.selection);
                    }
                    ui.close_menu();
                }
                ui.separator();
                let has_sel = self
                    .tabs
                    .get(self.active_tab)
                    .is_some_and(|t| t.selection.0 < t.selection.1);
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new("Cut").shortcut_text(format!("{mod_lbl}X")),
                    )
                    .clicked()
                {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let (s, e) = tab.selection;
                        if s < e {
                            let bs = char_to_byte_idx(&tab.markdown, s);
                            let be = char_to_byte_idx(&tab.markdown, e);
                            let _ = write_clipboard_text(&tab.markdown[bs..be]);
                            tab.push_undo_snapshot();
                            tab.markdown.replace_range(bs..be, "");
                            tab.selection = (s, s);
                            tab.on_content_mutated(&self.prefs);
                            self.pending_cursor_override = Some((s, s));
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new("Copy").shortcut_text(format!("{mod_lbl}C")),
                    )
                    .clicked()
                {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let (s, e) = tab.selection;
                        if s < e {
                            let bs = char_to_byte_idx(&tab.markdown, s);
                            let be = char_to_byte_idx(&tab.markdown, e);
                            let _ = write_clipboard_text(&tab.markdown[bs..be]);
                        }
                    }
                    ui.close_menu();
                }
                if menu_item(ui, "Paste", &format!("{mod_lbl}V")) {
                    if let Some(clip) = read_clipboard_text()
                        && let Some(tab) = self.tabs.get_mut(self.active_tab)
                    {
                        let (s, e) = tab.selection;
                        let bs = char_to_byte_idx(&tab.markdown, s);
                        let be = char_to_byte_idx(&tab.markdown, e);
                        tab.push_undo_snapshot();
                        tab.markdown.replace_range(bs..be, &clip);
                        let new_pos = s + clip.chars().count();
                        tab.selection = (new_pos, new_pos);
                        tab.on_content_mutated(&self.prefs);
                        self.pending_cursor_override = Some((new_pos, new_pos));
                    }
                    ui.close_menu();
                }
                if menu_item(ui, "Select All", &format!("{mod_lbl}A")) {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let total = tab.markdown.chars().count();
                        tab.selection = (0, total);
                        self.pending_cursor_override = Some((0, total));
                    }
                    ui.close_menu();
                }
                ui.menu_button("Find", |ui| {
                    if menu_item(ui, "Find…", &format!("{mod_lbl}F")) {
                        self.find_state.open_find();
                        ui.close_menu();
                    }
                    if menu_item(ui, "Find and Replace…", &format!("{mod_lbl}H")) {
                        self.find_state.open_replace();
                        ui.close_menu();
                    }
                    if menu_item(ui, "Find Next", "F3") {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab)
                            && let Some(sel) =
                                self.find_state.find_step(&tab.markdown, tab.selection.1, true)
                        {
                            tab.selection = sel;
                            self.pending_cursor_override = Some(sel);
                        }
                        ui.close_menu();
                    }
                    if menu_item(ui, "Find Previous", "Shift+F3") {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab)
                            && let Some(sel) =
                                self.find_state.find_step(&tab.markdown, tab.selection.0, false)
                        {
                            tab.selection = sel;
                            self.pending_cursor_override = Some(sel);
                        }
                        ui.close_menu();
                    }
                    if menu_item(ui, "Use Selection for Find", &format!("{mod_lbl}E")) {
                        if let Some(tab) = self.tabs.get(self.active_tab) {
                            let (s, e) = tab.selection;
                            if s < e {
                                let bs = char_to_byte_idx(&tab.markdown, s);
                                let be = char_to_byte_idx(&tab.markdown, e);
                                self.find_state.query = tab.markdown[bs..be].to_string();
                                self.find_state.open_find();
                            }
                        }
                        ui.close_menu();
                    }
                });
                ui.menu_button("Transformations", |ui| {
                    if ui.button("Make Upper Case").clicked() {
                        self.run_format(FormatAction::Uppercase);
                        ui.close_menu();
                    }
                    if ui.button("Make Lower Case").clicked() {
                        self.run_format(FormatAction::Lowercase);
                        ui.close_menu();
                    }
                    if ui.button("Capitalize").clicked() {
                        self.run_format(FormatAction::Capitalize);
                        ui.close_menu();
                    }
                });
                ui.separator();
                if menu_item(ui, "New Paragraph", &format!("{mod_lbl}Enter")) {
                    self.run_format(FormatAction::NewParagraph);
                    ui.close_menu();
                }
            });

            // 4. View Menu
            ui.menu_button("View", |ui| {
                let tb_title = if self.prefs.show_toolbar {
                    "Hide Toolbar"
                } else {
                    "Show Toolbar"
                };
                if ui.button(tb_title).clicked() {
                    self.prefs.show_toolbar = !self.prefs.show_toolbar;
                    let _ = self.prefs.save(&self.paths);
                    ui.close_menu();
                }
                let ed_title = if self.editor_visible {
                    "Hide Editor Pane"
                } else {
                    "Restore Editor Pane"
                };
                if menu_item(ui, ed_title, &format!("{mod_lbl}Shift+E")) {
                    self.toggle_editor_pane();
                    ui.close_menu();
                }
                let pv_title = if self.preview_visible {
                    "Hide Preview Pane"
                } else {
                    "Restore Preview Pane"
                };
                if menu_item(ui, pv_title, &format!("{mod_lbl}Shift+P")) {
                    self.toggle_preview_pane();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Left 3:1 Right").clicked() {
                    self.set_split_ratio(0.75);
                    ui.close_menu();
                }
                if ui.button("Left 1:1 Right").clicked() {
                    self.set_split_ratio(0.50);
                    ui.close_menu();
                }
                if ui.button("Left 1:3 Right").clicked() {
                    self.set_split_ratio(0.25);
                    ui.close_menu();
                }
                if ui
                    .checkbox(&mut self.prefs.editor_on_right, "Put Editor on Right")
                    .changed()
                {
                    let _ = self.prefs.save(&self.paths);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Render Markdown", &format!("{mod_lbl}R")) {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.render_now(&self.prefs);
                    }
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Zoom In Preview").clicked() {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let st = self.preview_states.entry(tab.id).or_default();
                        st.zoom_override =
                            Some((st.zoom_override.unwrap_or(1.0) * 1.12).clamp(0.5, 3.0));
                    }
                    ui.close_menu();
                }
                if ui.button("Zoom Out Preview").clicked() {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let st = self.preview_states.entry(tab.id).or_default();
                        st.zoom_override =
                            Some((st.zoom_override.unwrap_or(1.0) / 1.12).clamp(0.5, 3.0));
                    }
                    ui.close_menu();
                }
                if ui.button("Actual Size Preview").clicked() {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        self.preview_states.entry(tab.id).or_default().zoom_override = None;
                    }
                    ui.close_menu();
                }
            });

            // 5. Format Menu
            ui.menu_button("Format", |ui| {
                ui.menu_button("Convert To", |ui| {
                    for lvl in 1..=6 {
                        if menu_item(ui, &format!("Header {lvl}"), &format!("{mod_lbl}{lvl}")) {
                            self.run_format(FormatAction::Heading(lvl));
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if menu_item(ui, "Paragraph", &format!("{mod_lbl}0")) {
                        self.run_format(FormatAction::Heading(0));
                        ui.close_menu();
                    }
                });
                ui.separator();
                if menu_item(ui, "Strong", &format!("{mod_lbl}B")) {
                    self.run_format(FormatAction::Strong);
                    ui.close_menu();
                }
                if menu_item(ui, "Emphasize", &format!("{mod_lbl}I")) {
                    self.run_format(FormatAction::Emphasis);
                    ui.close_menu();
                }
                if menu_item(ui, "Underline", &format!("{mod_lbl}U")) {
                    self.run_format(FormatAction::Underline);
                    ui.close_menu();
                }
                if menu_item(ui, "Inline Code", &format!("{mod_lbl}K")) {
                    self.run_format(FormatAction::InlineCode);
                    ui.close_menu();
                }
                if menu_item(ui, "Strikethrough", &format!("{mod_lbl}Shift+X")) {
                    self.run_format(FormatAction::Strikethrough);
                    ui.close_menu();
                }
                if menu_item(ui, "Highlight", &format!("{mod_lbl}Shift+H")) {
                    self.run_format(FormatAction::Highlight);
                    ui.close_menu();
                }
                if menu_item(ui, "Comment", &format!("{mod_lbl}/")) {
                    self.run_format(FormatAction::Comment);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Ordered List", &format!("{mod_lbl}Shift+O")) {
                    self.run_format(FormatAction::OrderedList);
                    ui.close_menu();
                }
                if menu_item(ui, "Unordered List", &format!("{mod_lbl}Shift+U")) {
                    self.run_format(FormatAction::UnorderedList);
                    ui.close_menu();
                }
                if ui.button("Task List").clicked() {
                    self.run_format(FormatAction::TaskList);
                    ui.close_menu();
                }
                if menu_item(ui, "Blockquote", &format!("{mod_lbl}Shift+Q")) {
                    self.run_format(FormatAction::Blockquote);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Shift Right", &format!("{mod_lbl}]")) {
                    self.run_format(FormatAction::Indent);
                    ui.close_menu();
                }
                if menu_item(ui, "Shift Left", &format!("{mod_lbl}[")) {
                    self.run_format(FormatAction::Unindent);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Link", &format!("{mod_lbl}L")) {
                    self.run_format(FormatAction::Link(None));
                    ui.close_menu();
                }
                if menu_item(ui, "Image", &format!("{mod_lbl}Shift+I")) {
                    self.run_format(FormatAction::Image(None));
                    ui.close_menu();
                }
            });

            // 6. Plug-ins Menu
            ui.menu_button("Plug-ins", |ui| {
                for &plugin in BuiltinPlugin::ALL {
                    if ui.button(plugin.title()).clicked() {
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            tab.push_undo_snapshot();
                            let new_sel = plugin.apply(&mut tab.markdown, tab.selection);
                            tab.selection = new_sel;
                            tab.on_content_mutated(&self.prefs);
                            self.pending_cursor_override = Some(new_sel);
                        }
                        ui.close_menu();
                    }
                }
                if !self.external_plugins.is_empty() {
                    ui.separator();
                    let ext_list = self.external_plugins.clone();
                    for ext in ext_list {
                        if ui.button(&ext.name).clicked() {
                            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                match ext.run(&tab.markdown, tab.file_path.as_deref()) {
                                    Ok(out) => {
                                        tab.push_undo_snapshot();
                                        tab.markdown = out;
                                        tab.on_content_mutated(&self.prefs);
                                        self.set_toast(format!("Ran plug-in '{}'", ext.name));
                                    }
                                    Err(err) => self.set_toast(err),
                                }
                            }
                            ui.close_menu();
                        }
                    }
                }
                ui.separator();
                if ui.button("Reveal Plug-ins Folder…").clicked() {
                    let _ = AppPaths::reveal_dir(&self.paths.plugins_dir);
                    ui.close_menu();
                }
                if ui.button("Reload Plug-ins").clicked() {
                    self.external_plugins = ExternalPlugin::discover(&self.paths.plugins_dir);
                    ui.close_menu();
                }
            });

            // 7. Help Menu
            ui.menu_button("Help", |ui| {
                if menu_item(ui, "WinDown Help", "F1") {
                    self.open_bundled_guide("WinDown Help.md", HELP_MARKDOWN);
                    ui.close_menu();
                }
                if ui.button("Contributing to WinDown").clicked() {
                    self.open_bundled_guide("Contributing.md", CONTRIBUTE_MARKDOWN);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("WinDown GitHub Repository").clicked() {
                    let _ = open::that("https://github.com/gsrajeni/windown");
                    ui.close_menu();
                }
                if ui.button("Original MacDown Website").clicked() {
                    let _ = open::that("https://macdown.uranusjr.com/");
                    ui.close_menu();
                }
            });
        });
    }

    fn toggle_dark_light_workspace(&mut self, ctx: &Context) {
        let currently_dark = self.editor_theme.is_dark() || self.preview_theme.is_dark();
        if currently_dark {
            self.prefs.editor_style_name = "Mou Fresh Air+".to_string();
            self.prefs.html_style_name = "GitHub2".to_string();
        } else {
            self.prefs.editor_style_name = "Tomorrow+".to_string();
            self.prefs.html_style_name = "Clearness Dark".to_string();
        }
        let _ = self.prefs.save(&self.paths);
        self.reload_themes_and_rerender(ctx);
    }

    fn show_toolbar(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            // Group 1: Shift Left / Right
            if toolbar_icon_button(ui, VectorIcon::ShiftLeft, None, "Shift Left (Ctrl+[)").clicked()
            {
                self.run_format(FormatAction::Unindent);
            }
            if toolbar_icon_button(ui, VectorIcon::ShiftRight, None, "Shift Right (Ctrl+])")
                .clicked()
            {
                self.run_format(FormatAction::Indent);
            }
            toolbar_divider(ui);

            // Group 2: Text Styles (True Bold, Italic, Underline, Strikethrough, Highlight)
            if toolbar_typo_button(ui, "B", true, false, false, false, "Strong (Ctrl+B)").clicked()
            {
                self.run_format(FormatAction::Strong);
            }
            if toolbar_typo_button(ui, "I", false, true, false, false, "Emphasize (Ctrl+I)")
                .clicked()
            {
                self.run_format(FormatAction::Emphasis);
            }
            if toolbar_typo_button(ui, "U", false, false, true, false, "Underline (Ctrl+U)")
                .clicked()
            {
                self.run_format(FormatAction::Underline);
            }
            if toolbar_typo_button(
                ui,
                "S",
                false,
                false,
                false,
                true,
                "Strikethrough (Ctrl+Shift+X)",
            )
            .clicked()
            {
                self.run_format(FormatAction::Strikethrough);
            }
            if toolbar_typo_button(
                ui,
                "==",
                true,
                false,
                false,
                false,
                "Highlight (Ctrl+Shift+H)",
            )
            .clicked()
            {
                self.run_format(FormatAction::Highlight);
            }
            toolbar_divider(ui);

            // Group 3: Headings H1 / H2 / H3
            for lvl in 1..=3 {
                if toolbar_typo_button(
                    ui,
                    &format!("H{lvl}"),
                    true,
                    false,
                    false,
                    false,
                    &format!("Heading {lvl} (Ctrl+{lvl})"),
                )
                .clicked()
                {
                    self.run_format(FormatAction::Heading(lvl));
                }
            }
            toolbar_divider(ui);

            // Group 4: Lists & Blockquote
            if toolbar_icon_button(
                ui,
                VectorIcon::BulletList,
                None,
                "Unordered List (Ctrl+Shift+U)",
            )
            .clicked()
            {
                self.run_format(FormatAction::UnorderedList);
            }
            if toolbar_icon_button(
                ui,
                VectorIcon::OrderedList,
                None,
                "Ordered List (Ctrl+Shift+O)",
            )
            .clicked()
            {
                self.run_format(FormatAction::OrderedList);
            }
            if toolbar_icon_button(ui, VectorIcon::TaskCheck, None, "Task List (- [ ])").clicked() {
                self.run_format(FormatAction::TaskList);
            }
            if toolbar_icon_button(
                ui,
                VectorIcon::Blockquote,
                None,
                "Blockquote (Ctrl+Shift+Q)",
            )
            .clicked()
            {
                self.run_format(FormatAction::Blockquote);
            }
            toolbar_divider(ui);

            // Group 5: Code, Link, Image, Comment
            if toolbar_icon_button(ui, VectorIcon::InlineCode, None, "Inline Code (Ctrl+K)")
                .clicked()
            {
                self.run_format(FormatAction::InlineCode);
            }
            if toolbar_icon_button(ui, VectorIcon::Link, None, "Insert Link (Ctrl+L)").clicked() {
                self.run_format(FormatAction::Link(None));
            }
            if toolbar_icon_button(ui, VectorIcon::Image, None, "Insert Image (Ctrl+Shift+I)")
                .clicked()
            {
                self.run_format(FormatAction::Image(None));
            }
            if toolbar_icon_button(ui, VectorIcon::Comment, None, "HTML Comment (Ctrl+/)")
                .clicked()
            {
                self.run_format(FormatAction::Comment);
            }
            toolbar_divider(ui);

            // Group 6: Copy HTML & Export PDF
            if toolbar_icon_button(
                ui,
                VectorIcon::CopyHtml,
                Some("HTML"),
                "Copy rendered HTML to clipboard (Ctrl+Alt+C)",
            )
            .clicked()
            {
                self.copy_active_html_to_clipboard();
            }
            if toolbar_icon_button(
                ui,
                VectorIcon::ExportPdf,
                Some("PDF"),
                "Export document to vector PDF",
            )
            .clicked()
            {
                self.export_active_pdf();
            }

            // Right-aligned Dark/Light toggle, Outline jump menu & Layout dropdown
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                let is_dark = self.editor_theme.is_dark() || self.preview_theme.is_dark();
                let mode_tip = if is_dark {
                    "Switch to Light Mode (Mou Fresh Air+ / GitHub2)"
                } else {
                    "Switch to Dark Mode (Tomorrow+ / Clearness Dark)"
                };
                if toolbar_icon_button(
                    ui,
                    VectorIcon::ThemeToggle,
                    Some(if is_dark { "Dark" } else { "Light" }),
                    mode_tip,
                )
                .clicked()
                {
                    self.toggle_dark_light_workspace(ctx);
                }

                ui.menu_button("Layout", |ui| {
                    let ed_lbl = if self.editor_visible {
                        "Hide Editor Pane"
                    } else {
                        "Restore Editor Pane"
                    };
                    if ui.button(ed_lbl).clicked() {
                        self.toggle_editor_pane();
                        ui.close_menu();
                    }
                    let pv_lbl = if self.preview_visible {
                        "Hide Preview Pane"
                    } else {
                        "Restore Preview Pane"
                    };
                    if ui.button(pv_lbl).clicked() {
                        self.toggle_preview_pane();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Split 1:1").clicked() {
                        self.set_split_ratio(0.5);
                        ui.close_menu();
                    }
                    if ui.button("Split 3:1 (Wide Left)").clicked() {
                        self.set_split_ratio(0.75);
                        ui.close_menu();
                    }
                    if ui.button("Split 1:3 (Wide Right)").clicked() {
                        self.set_split_ratio(0.25);
                        ui.close_menu();
                    }
                });

                let outline = self
                    .tabs
                    .get(self.active_tab)
                    .map(|t| t.rendered.outline.clone())
                    .unwrap_or_default();
                ui.menu_button(format!("Outline ({})", outline.len()), |ui| {
                    if outline.is_empty() {
                        ui.add_enabled(false, egui::Button::new("(No headings in document)"));
                    } else {
                        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            let min_lvl = outline.iter().map(|e| e.level).min().unwrap_or(1);
                            for entry in &outline {
                                let pad = "  ".repeat(entry.level.saturating_sub(min_lvl) as usize);
                                if ui
                                    .button(format!("{pad}H{}  {}", entry.level, entry.title))
                                    .clicked()
                                {
                                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                        tab.jump_to_line_col(entry.source_line + 1, 1);
                                        tab.scroll_to_anchor_request =
                                            Some(entry.anchor_id.clone());
                                        self.pending_cursor_override = Some(tab.selection);
                                    }
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                });
            });
        });
    }

    fn show_tab_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut close_idx: Option<usize> = None;
            let mut select_idx: Option<usize> = None;
            let dark = ui.visuals().dark_mode;
            let accent = Color32::from_rgb(0x25, 0x63, 0xeb);

            for (idx, tab) in self.tabs.iter().enumerate() {
                let is_active = idx == self.active_tab;
                let title = tab.display_title(&self.prefs);
                let is_dirty = tab.is_modified();

                let bg = if is_active {
                    if dark {
                        Color32::from_rgb(0x25, 0x2b, 0x36)
                    } else {
                        Color32::WHITE
                    }
                } else if dark {
                    Color32::from_rgb(0x18, 0x1c, 0x23)
                } else {
                    Color32::from_rgb(0xee, 0xf2, 0xf6)
                };

                let border_col = if is_active {
                    if dark {
                        Color32::from_rgb(0x3b, 0x44, 0x54)
                    } else {
                        Color32::from_rgb(0xcb, 0xd5, 0xe1)
                    }
                } else {
                    Color32::TRANSPARENT
                };

                let tab_frame = Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border_col))
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if is_dirty {
                                let (dot_r, _) =
                                    ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(dot_r.center(), 3.2, accent);
                            }

                            let lbl = ui.add(
                                egui::Label::new(
                                    RichText::new(&title)
                                        .font(proportional_font(12.5, is_active))
                                        .color(if is_active {
                                            ui.visuals().strong_text_color()
                                        } else {
                                            ui.visuals().text_color()
                                        }),
                                )
                                .sense(Sense::click()),
                            );
                            if lbl.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if lbl.clicked() {
                                select_idx = Some(idx);
                            }
                            if let Some(fp) = &tab.file_path {
                                lbl.on_hover_text(fp.display().to_string());
                            }

                            let (close_r, close_resp) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                            if close_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    close_r,
                                    4.0,
                                    ui.visuals().widgets.hovered.bg_fill,
                                );
                            }
                            let icon_r = egui::Rect::from_center_size(
                                close_r.center(),
                                Vec2::splat(10.0),
                            );
                            paint_vector_icon(
                                ui.painter(),
                                icon_r,
                                VectorIcon::Close,
                                ui.visuals().text_color(),
                            );
                            if close_resp.on_hover_text("Close tab (Ctrl+W)").clicked() {
                                close_idx = Some(idx);
                            }
                        });
                    });

                if is_active {
                    let r = tab_frame.response.rect;
                    ui.painter().hline(
                        (r.left() + 6.0)..=(r.right() - 6.0),
                        r.top() + 0.5,
                        Stroke::new(2.0_f32, accent),
                    );
                }
            }

            if toolbar_icon_button(ui, VectorIcon::Plus, None, "New Document (Ctrl+N)").clicked() {
                self.new_tab();
            }

            if let Some(sel) = select_idx {
                self.active_tab = sel;
            }
            if let Some(c) = close_idx {
                self.request_close_tab(c);
            }
        });
    }

    fn show_find_replace_bar(&mut self, ui: &mut Ui) {
        if !self.find_state.visible {
            return;
        }
        let mut jump_sel: Option<(usize, usize)> = None;

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Find:").strong());
            let find_resp = ui.add(
                TextEdit::singleline(&mut self.find_state.query)
                    .hint_text("Search text…")
                    .desired_width(180.0),
            );
            if self.find_state.focus_query_next_frame {
                find_resp.request_focus();
                self.find_state.focus_query_next_frame = false;
            }
            if find_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                && let Some(tab) = self.tabs.get(self.active_tab)
            {
                jump_sel = self
                    .find_state
                    .find_step(&tab.markdown, tab.selection.1, true);
                find_resp.request_focus();
            }

            if ui.button("Prev").clicked()
                && let Some(tab) = self.tabs.get(self.active_tab)
            {
                jump_sel = self
                    .find_state
                    .find_step(&tab.markdown, tab.selection.0, false);
            }
            if ui.button("Next").clicked()
                && let Some(tab) = self.tabs.get(self.active_tab)
            {
                jump_sel = self
                    .find_state
                    .find_step(&tab.markdown, tab.selection.1, true);
            }

            ui.checkbox(&mut self.find_state.case_sensitive, "Match Case");

            let count = self
                .tabs
                .get(self.active_tab)
                .map_or(0, |t| self.find_state.match_count(&t.markdown));
            ui.small(if self.find_state.query.is_empty() {
                String::new()
            } else if count == 0 {
                "No matches".to_string()
            } else {
                format!("{} of {count}", (self.find_state.active_match_index + 1).min(count))
            });

            if ui
                .selectable_label(self.find_state.show_replace, "Replace")
                .clicked()
            {
                self.find_state.show_replace = !self.find_state.show_replace;
            }

            if self.find_state.show_replace {
                ui.add(
                    TextEdit::singleline(&mut self.find_state.replacement)
                        .hint_text("Replace with…")
                        .desired_width(160.0),
                );
                if ui.button("Replace").clicked()
                    && let Some(tab) = self.tabs.get_mut(self.active_tab)
                    && self.find_state.replace_one(tab)
                {
                    tab.render_if_needed(&self.prefs);
                    jump_sel = Some(tab.selection);
                }
                if ui.button("Replace All").clicked()
                    && let Some(tab) = self.tabs.get_mut(self.active_tab)
                {
                    let n = self.find_state.replace_all(tab);
                    tab.render_if_needed(&self.prefs);
                    self.set_toast(format!("Replaced {n} occurrences"));
                }
            }

            if toolbar_icon_button(ui, VectorIcon::Close, None, "Close Find bar (Esc)").clicked()
                || ui.input(|i| i.key_pressed(Key::Escape))
            {
                self.find_state.visible = false;
            }
        });

        if let Some(sel) = jump_sel
            && let Some(tab) = self.tabs.get_mut(self.active_tab)
        {
            tab.selection = sel;
            self.pending_cursor_override = Some(sel);
        }
    }

    fn show_editor_pane(&mut self, ui: &mut Ui) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };

        let text_edit_id = Id::new(("windown_editor_text", tab.id));
        let editor_has_focus = ui.memory(|m| m.has_focus(text_edit_id));

        // Intercept MacDown smart editing keys BEFORE TextEdit processes events so there is zero double-input or flicker
        if editor_has_focus {
            let prefs = &self.prefs;
            let mut cursor_override = self.pending_cursor_override;

            ui.input_mut(|input| {
                input.events.retain(|ev| match ev {
                    Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl && !modifiers.alt && !modifiers.shift => {
                        if tab.selection.0 == tab.selection.1 {
                            let mut probe = tab.markdown.clone();
                            if let Some(new_cur) = handle_smart_enter(&mut probe, tab.selection.0, prefs) {
                                tab.push_undo_snapshot();
                                tab.markdown = probe;
                                tab.selection = (new_cur, new_cur);
                                tab.mark_text_changed();
                                cursor_override = Some((new_cur, new_cur));
                                return false;
                            }
                        }
                        true
                    }
                    Event::Key {
                        key: Key::Tab,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                        tab.push_undo_snapshot();
                        let new_sel = if modifiers.shift {
                            unindent_selected_lines(&mut tab.markdown, tab.selection)
                        } else if tab.selection.0 < tab.selection.1 {
                            let pad = if prefs.editor_convert_tabs { "    " } else { "\t" };
                            indent_selected_lines(&mut tab.markdown, tab.selection, pad)
                        } else {
                            let c = handle_smart_tab(
                                &mut tab.markdown,
                                tab.selection.0,
                                prefs.editor_convert_tabs,
                            );
                            (c, c)
                        };
                        tab.selection = new_sel;
                        tab.mark_text_changed();
                        cursor_override = Some(new_sel);
                        false
                    }
                    Event::Key {
                        key: Key::Home,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl && !modifiers.shift => {
                        let target = compute_smart_home_cursor(
                            &tab.markdown,
                            tab.selection.0,
                            prefs.editor_smart_home,
                        );
                        tab.selection = (target, target);
                        cursor_override = Some((target, target));
                        false
                    }
                    Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                        if tab.selection.0 == tab.selection.1 {
                            let mut probe = tab.markdown.clone();
                            if let Some(new_cur) =
                                handle_smart_backspace(&mut probe, tab.selection.0, prefs)
                            {
                                tab.push_undo_snapshot();
                                tab.markdown = probe;
                                tab.selection = (new_cur, new_cur);
                                tab.mark_text_changed();
                                cursor_override = Some((new_cur, new_cur));
                                return false;
                            }
                        }
                        true
                    }
                    Event::Text(inserted) if inserted.chars().count() == 1 => {
                        let ch = inserted.chars().next().unwrap();
                        let mut probe = tab.markdown.clone();
                        if let Some(new_sel) =
                            handle_matching_char_input(&mut probe, tab.selection, ch, prefs)
                        {
                            tab.push_undo_snapshot();
                            tab.markdown = probe;
                            tab.selection = new_sel;
                            tab.mark_text_changed();
                            cursor_override = Some(new_sel);
                            return false;
                        }
                        true
                    }
                    _ => true,
                });
            });

            self.pending_cursor_override = cursor_override;
        }

        // Compute dynamic insets porting `[MPDocument adjustEditorInsets]` (including 0.45 left-weighted max-width centering)
        let avail_w = ui.available_width();
        let mut h_inset = self.prefs.editor_horizontal_inset.max(4.0);
        let v_inset = self.prefs.editor_vertical_inset.max(4.0);
        if self.prefs.editor_width_limited {
            let max_w = self.prefs.editor_maximum_width.max(300.0);
            if avail_w > 2.0 * h_inset + max_w {
                h_inset = (avail_w - max_w) * 0.45;
            }
        }

        let theme = &self.editor_theme;
        let prefs = &self.prefs;
        let search_opt = if self.find_state.visible && !self.find_state.query.is_empty() {
            Some((self.find_state.query.as_str(), self.find_state.case_sensitive))
        } else {
            None
        };

        Frame::NONE
            .fill(theme.background)
            .inner_margin(Margin {
                left: h_inset.round() as i8,
                right: h_inset.round().min(120.0) as i8,
                top: (v_inset * 0.6).round().min(100.0) as i8,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.style_mut().visuals.extreme_bg_color = theme.background;
                ui.style_mut().visuals.selection.bg_fill = theme.selection_background;
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.5_f32, theme.caret);
                ui.style_mut().visuals.text_cursor.stroke = Stroke::new(2.0_f32, theme.caret);

                let mut scroll = ScrollArea::vertical()
                    .id_salt(("windown_editor_scroll", tab.id))
                    .auto_shrink([false, false]);

                if let Some(target_line) = tab.scroll_to_line_request.take() {
                    let approx_line_h = prefs.editor_base_font_size + prefs.editor_line_spacing + 4.0;
                    scroll = scroll.vertical_scroll_offset((target_line as f32) * approx_line_h);
                }

                let scroll_out = scroll.show(ui, |ui| {
                    let mut layouter = |ui: &Ui, string: &str, wrap_width: f32| {
                        let job = build_markdown_layout_job(
                            string,
                            theme,
                            prefs,
                            wrap_width,
                            search_opt,
                        );
                        ui.fonts(|f| f.layout_job(job))
                    };

                    let before_snapshot = tab.markdown.clone();
                    let mut edit_out = TextEdit::multiline(&mut tab.markdown)
                        .id(text_edit_id)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .desired_rows(28)
                        .lock_focus(true)
                        .layouter(&mut layouter)
                        .show(ui);

                    if edit_out.response.changed() && tab.markdown != before_snapshot {
                        let updated = tab.markdown.clone();
                        tab.push_typing_undo_snapshot(&before_snapshot, &updated);
                        tab.mark_text_changed();
                    }

                    if let Some(override_sel) = self.pending_cursor_override.take() {
                        let range = CCursorRange::two(
                            CCursor::new(override_sel.0),
                            CCursor::new(override_sel.1),
                        );
                        edit_out.state.cursor.set_char_range(Some(range));
                        edit_out.state.store(ui.ctx(), text_edit_id);
                        edit_out.response.request_focus();
                        tab.selection = override_sel;
                    } else if let Some(cursor_range) = edit_out.cursor_range {
                        let a = cursor_range.primary.ccursor.index;
                        let b = cursor_range.secondary.ccursor.index;
                        tab.selection = (a.min(b), a.max(b));
                    }

                    if prefs.editor_scrolls_past_end {
                        ui.add_space(160.0);
                    }
                });

                let max_scroll = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(1.0);
                tab.editor_scroll_fraction = (scroll_out.state.offset.y / max_scroll).clamp(0.0, 1.0);
            });

        tab.render_if_needed(&self.prefs);
    }

    fn show_status_bar(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.horizontal(|ui| {
            // Left: Cursor Ln/Col & file path / manual-render indicator
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let (ln, col) = char_offset_to_line_col(&tab.markdown, tab.selection.0);
                ui.small(format!("Ln {ln}, Col {col}"));
                ui.separator();

                if self.prefs.markdown_manual_render {
                    let badge = if tab.render_dirty {
                        RichText::new("Manual Render (Press Ctrl+R)").color(Color32::from_rgb(0xd9, 0x77, 0x06))
                    } else {
                        RichText::new("Manual Render")
                    };
                    if ui.small_button(badge).clicked()
                        && let Some(t) = self.tabs.get_mut(self.active_tab)
                    {
                        t.render_now(&self.prefs);
                    }
                    ui.separator();
                }
            }

            // Hovered link destination URL or Toast notification
            if let Some(url) = &self.hovered_link_url {
                ui.small(RichText::new(url).color(Color32::from_rgb(0x64, 0x74, 0x8b)));
            } else if let Some((msg, ts)) = &self.status_toast {
                if ts.elapsed() < Duration::from_secs(5) {
                    ui.small(RichText::new(msg).color(Color32::from_rgb(0x25, 0x63, 0xeb)));
                } else {
                    self.status_toast = None;
                }
            }

            // Right: Quick Style/Theme selectors + MacDown Word Count selector popup (zero tofu icons)
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                if self.prefs.editor_show_word_count
                    && let Some(tab) = self.tabs.get(self.active_tab)
                {
                    let c = tab.rendered.counts;
                    let summary = match self.prefs.editor_word_count_type {
                        WordCountType::Words => format!("{} words", c.words),
                        WordCountType::Characters => format!("{} chars", c.characters),
                        WordCountType::CharactersNoSpaces => {
                            format!("{} chars (no spaces)", c.characters_no_spaces)
                        }
                    };
                    ui.menu_button(
                        RichText::new(summary).font(proportional_font(12.0, true)),
                        |ui| {
                            for (mode, label) in [
                                (WordCountType::Words, format!("{} words", c.words)),
                                (
                                    WordCountType::Characters,
                                    format!("{} characters", c.characters),
                                ),
                                (
                                    WordCountType::CharactersNoSpaces,
                                    format!("{} characters (no spaces)", c.characters_no_spaces),
                                ),
                            ] {
                                if ui
                                    .selectable_label(
                                        self.prefs.editor_word_count_type == mode,
                                        label,
                                    )
                                    .clicked()
                                {
                                    self.prefs.editor_word_count_type = mode;
                                    let _ = self.prefs.save(&self.paths);
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                    toolbar_divider(ui);
                }

                // Quick Preview CSS Style switcher
                let cur_style = if self.prefs.html_style_name.is_empty() {
                    "None"
                } else {
                    &self.prefs.html_style_name
                };
                ui.menu_button(format!("Preview: {cur_style}"), |ui| {
                    let styles = self.prefs_window.available_styles.clone();
                    for name in styles {
                        if ui
                            .selectable_label(self.prefs.html_style_name == name, &name)
                            .clicked()
                        {
                            self.prefs.html_style_name = name;
                            let _ = self.prefs.save(&self.paths);
                            self.reload_themes_and_rerender(ctx);
                            ui.close_menu();
                        }
                    }
                });

                // Quick Editor Theme switcher
                let cur_theme = if self.prefs.editor_style_name.is_empty() {
                    "None"
                } else {
                    &self.prefs.editor_style_name
                };
                ui.menu_button(format!("Editor: {cur_theme}"), |ui| {
                    let themes = self.prefs_window.available_themes.clone();
                    for name in themes {
                        if ui
                            .selectable_label(self.prefs.editor_style_name == name, &name)
                            .clicked()
                        {
                            self.prefs.editor_style_name = name;
                            let _ = self.prefs.save(&self.paths);
                            self.reload_themes_and_rerender(ctx);
                            ui.close_menu();
                        }
                    }
                });
            });
        });
    }

    fn show_unsaved_confirm_modal(&mut self, ctx: &Context) {
        let Some(action) = self.pending_close_confirm else {
            return;
        };

        let doc_name = match action {
            PendingCloseAction::CloseTab(idx) => self
                .tabs
                .get(idx)
                .map(|t| t.display_title(&self.prefs))
                .unwrap_or_else(|| "Document".to_string()),
            PendingCloseAction::QuitApp => "modified document(s)".to_string(),
        };

        Window::new("Unsaved Changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Do you want to save the changes made to \"{doc_name}\"?"
                ));
                ui.small("Your changes will be lost if you don't save them.");
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Save").strong()).clicked() {
                        match action {
                            PendingCloseAction::CloseTab(idx) => {
                                self.active_tab = idx;
                                if self.save_active_tab(false) {
                                    self.pending_close_confirm = None;
                                    self.force_close_tab(idx);
                                }
                            }
                            PendingCloseAction::QuitApp => {
                                let mut all_saved = true;
                                for i in 0..self.tabs.len() {
                                    if self.tabs[i].is_modified() {
                                        self.active_tab = i;
                                        if !self.save_active_tab(false) {
                                            all_saved = false;
                                            break;
                                        }
                                    }
                                }
                                if all_saved {
                                    self.pending_close_confirm = None;
                                    self.allow_viewport_close = true;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                        }
                    }
                    if ui.button("Don't Save").clicked() {
                        self.pending_close_confirm = None;
                        match action {
                            PendingCloseAction::CloseTab(idx) => self.force_close_tab(idx),
                            PendingCloseAction::QuitApp => {
                                self.allow_viewport_close = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending_close_confirm = None;
                    }
                });
            });
    }
}

impl eframe::App for WinDownApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Intercept OS window close when any tab has unsaved modifications
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_viewport_close {
            if self.tabs.iter().any(DocumentTab::is_modified) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending_close_confirm = Some(PendingCloseAction::QuitApp);
            }
        }

        // Persist resized window dimensions cleanly when changed
        if let Some(inner) = ctx.input(|i| i.viewport().inner_rect) {
            let w_u = inner.width().round() as u32;
            let h_u = inner.height().round() as u32;
            if w_u >= 640
                && h_u >= 420
                && (w_u.abs_diff(self.last_saved_window_size.0) > 4
                    || h_u.abs_diff(self.last_saved_window_size.1) > 4)
                && !ctx.input(|i| i.pointer.any_down())
            {
                self.last_saved_window_size = (w_u, h_u);
                self.prefs.window_width = w_u as f32;
                self.prefs.window_height = h_u as f32;
                let _ = self.prefs.save(&self.paths);
            }
        }
        self.hovered_link_url = None;

        // Handle macOS Apple Event file/URL open requests (Finder "Open With", double-click, Dock drop)
        let pending_os_targets = crate::macos_open::drain_pending_targets();
        if !pending_os_targets.is_empty() {
            for target in pending_os_targets {
                self.open_path_in_tab(target.path);
                if let Some(line) = target.line
                    && let Some(tab) = self.tabs.get_mut(self.active_tab)
                {
                    tab.jump_to_line_col(line, target.column.unwrap_or(1));
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        // Handle OS drag-and-drop file opening
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.open_path_in_tab(path);
        }

        self.handle_global_shortcuts(ctx);

        // Update OS window title to reflect active document & dirty indicator
        if let Some(tab) = self.tabs.get(self.active_tab) {
            let mark = if tab.is_modified() { " — Edited" } else { "" };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "{}{} — WinDown",
                tab.display_title(&self.prefs),
                mark
            )));
        }

        // Top Chrome: Sleek Menu bar, Segmented Toolbar, Multi-Tab Strip, optional Find/Replace bar
        let dark_chrome = ctx.style().visuals.dark_mode;
        let top_bg = if dark_chrome {
            Color32::from_rgb(0x16, 0x19, 0x20)
        } else {
            Color32::from_rgb(0xf8, 0xfa, 0xfc)
        };
        let border_line = if dark_chrome {
            Color32::from_rgb(0x2a, 0x30, 0x3c)
        } else {
            Color32::from_rgb(0xe2, 0xe8, 0xf0)
        };

        TopBottomPanel::top("windown_top_chrome")
            .frame(
                Frame::NONE
                    .fill(top_bg)
                    .inner_margin(Margin::symmetric(10, 5))
                    .stroke(Stroke::new(1.0_f32, border_line)),
            )
            .show(ctx, |ui| {
                self.show_menu_bar(ui, ctx);
                if self.prefs.show_toolbar {
                    hairline_hsep(ui, border_line);
                    self.show_toolbar(ui, ctx);
                }
                if self.tabs.len() > 1
                    || self
                        .tabs
                        .first()
                        .is_some_and(|t| t.file_path.is_some() || t.is_modified())
                {
                    hairline_hsep(ui, border_line);
                    self.show_tab_bar(ui);
                }
                if self.find_state.visible {
                    hairline_hsep(ui, border_line);
                    self.show_find_replace_bar(ui);
                }
            });

        // Bottom Status & Word Count Bar
        TopBottomPanel::bottom("windown_bottom_status")
            .frame(
                Frame::NONE
                    .fill(top_bg)
                    .inner_margin(Margin::symmetric(12, 5))
                    .stroke(Stroke::new(1.0_f32, border_line)),
            )
            .show(ctx, |ui| {
                self.show_status_bar(ui, ctx);
            });

        // Central Split View: Editor & Live Preview (respecting `editor_on_right`, `editor_visible`, `preview_visible`)
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                if self.tabs.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(120.0);
                            ui.heading("No Document Open");
                            ui.add_space(8.0);
                            if ui.button("New Markdown Document (Ctrl+N)").clicked() {
                                self.new_tab();
                            }
                            if ui.button("Open File… (Ctrl+O)").clicked() {
                                self.open_file_dialog();
                            }
                        });
                    });
                    return;
                }

                match (self.editor_visible, self.preview_visible) {
                    (true, false) => self.show_editor_pane(ui),
                    (false, true) => self.show_active_preview(ui),
                    (false, false) => {
                        self.editor_visible = true;
                        self.show_editor_pane(ui);
                    }
                    (true, true) => {
                        let total_rect = ui.available_rect_before_wrap();
                        let divider_w = 5.0_f32;
                        let usable_w = (total_rect.width() - divider_w).max(100.0);
                        let left_w = (usable_w * self.prefs.split_ratio).clamp(100.0, usable_w - 100.0);
                        let right_w = (usable_w - left_w).max(100.0);

                        let left_rect = egui::Rect::from_min_size(
                            total_rect.min,
                            Vec2::new(left_w, total_rect.height()),
                        );
                        let divider_rect = egui::Rect::from_min_size(
                            egui::pos2(left_rect.max.x, total_rect.min.y),
                            Vec2::new(divider_w, total_rect.height()),
                        );
                        let right_rect = egui::Rect::from_min_size(
                            egui::pos2(divider_rect.max.x, total_rect.min.y),
                            Vec2::new(right_w, total_rect.height()),
                        );

                        let mut left_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(left_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        if self.prefs.editor_on_right {
                            self.show_active_preview(&mut left_ui);
                        } else {
                            self.show_editor_pane(&mut left_ui);
                        }

                        // Draggable split divider (double-click resets to 1:1)
                        let div_resp = ui.interact(
                            divider_rect,
                            Id::new("windown_split_divider"),
                            Sense::click_and_drag(),
                        );
                        if div_resp.hovered() || div_resp.dragged() {
                            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                        }
                        if div_resp.double_clicked() {
                            self.set_split_ratio(0.5);
                        } else if div_resp.dragged()
                            && let Some(pointer) = ctx.pointer_interact_pos()
                        {
                            let new_ratio =
                                ((pointer.x - total_rect.min.x) / total_rect.width()).clamp(0.15, 0.85);
                            self.prefs.split_ratio = new_ratio;
                            self.previous_split_ratio = new_ratio;
                        }
                        if div_resp.drag_stopped() {
                            let _ = self.prefs.save(&self.paths);
                        }

                        let div_color = if div_resp.hovered() || div_resp.dragged() {
                            Color32::from_rgb(0x25, 0x63, 0xeb)
                        } else {
                            border_line
                        };
                        let thin_div = egui::Rect::from_center_size(
                            divider_rect.center(),
                            Vec2::new(
                                if div_resp.hovered() || div_resp.dragged() {
                                    3.0
                                } else {
                                    1.0
                                },
                                divider_rect.height(),
                            ),
                        );
                        ui.painter().rect_filled(divider_rect, 0.0, top_bg);
                        ui.painter().rect_filled(thin_div, 0.0, div_color);

                        let mut right_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(right_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        if self.prefs.editor_on_right {
                            self.show_editor_pane(&mut right_ui);
                        } else {
                            self.show_active_preview(&mut right_ui);
                        }
                    }
                }
            });

        // Floating dialogs & modals
        if show_preferences_window(ctx, &mut self.prefs_window, &mut self.prefs, &self.paths) {
            self.reload_themes_and_rerender(ctx);
        }

        if show_export_html_modal(ctx, &mut self.export_html_modal) {
            let opts = self.export_html_modal.options;
            self.export_active_html(opts);
        }

        if self.show_html_inspector {
            let html = self
                .tabs
                .get(self.active_tab)
                .map(|tab| {
                    render_standalone_html(
                        &tab.markdown,
                        tab.rendered.title.as_deref(),
                        &self.prefs,
                        &self.paths,
                        HtmlExportOptions::default(),
                    )
                })
                .unwrap_or_default();
            if show_html_inspector_window(ctx, &mut self.show_html_inspector, &html)
                && write_clipboard_text(&html)
            {
                self.set_toast("Copied full HTML source to clipboard");
            }
        }

        show_about_window(ctx, &mut self.show_about);
        self.show_unsaved_confirm_modal(ctx);
    }
}

impl WinDownApp {
    fn show_active_preview(&mut self, ui: &mut Ui) {
        let base_dir = self.current_document_dir();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let view_state = self.preview_states.entry(tab.id).or_default();
        let events = show_preview_pane(
            ui,
            tab.id,
            &tab.rendered,
            base_dir.as_deref(),
            &self.preview_theme,
            &self.prefs,
            tab.editor_scroll_fraction,
            &mut tab.scroll_to_anchor_request,
            view_state,
        );

        let mut link_to_open: Option<String> = None;
        let mut toast_to_set: Option<String> = None;

        for ev in events {
            match ev {
                PreviewEvent::ToggleTaskCheckbox(task_idx) => {
                    if let Some(updated) = toggle_task_checkbox_in_markdown(&tab.markdown, task_idx)
                    {
                        tab.push_undo_snapshot();
                        tab.markdown = updated;
                        tab.render_now(&self.prefs);
                    }
                }
                PreviewEvent::OpenLink(url) => {
                    link_to_open = Some(url);
                }
                PreviewEvent::HoverLink(url) => {
                    self.hovered_link_url = Some(url);
                }
                PreviewEvent::JumpToAnchor(anchor) => {
                    tab.scroll_to_anchor_request = Some(anchor);
                }
                PreviewEvent::JumpToSourceLine(line_0) => {
                    tab.jump_to_line_col(line_0 + 1, 1);
                    self.pending_cursor_override = Some(tab.selection);
                }
                PreviewEvent::CopyCode(code) => {
                    if write_clipboard_text(&code) {
                        toast_to_set = Some("Copied code block to clipboard".to_string());
                    }
                }
            }
        }

        if let Some(msg) = toast_to_set {
            self.set_toast(msg);
        }
        if let Some(url) = link_to_open {
            self.handle_preview_open_link(&url);
        }
    }
}

fn menu_item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    if shortcut.is_empty() {
        ui.button(label).clicked()
    } else {
        ui.add(egui::Button::new(label).shortcut_text(shortcut))
            .clicked()
    }
}

fn load_editor_theme(paths: &AppPaths, name: &str) -> EditorTheme {
    paths
        .read_theme_style(name)
        .map(|s| EditorTheme::parse(name, &s))
        .unwrap_or_default()
}

fn load_preview_theme(paths: &AppPaths, name: &str) -> PreviewTheme {
    paths
        .read_style_css(name)
        .map(|css| PreviewTheme::from_css(name, &css))
        .unwrap_or_default()
}

fn toolbar_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
    let col = if ui.visuals().dark_mode {
        Color32::from_rgb(0x30, 0x37, 0x45)
    } else {
        Color32::from_rgb(0xd8, 0xe0, 0xea)
    };
    ui.painter().vline(
        rect.center().x,
        (rect.top() + 3.0)..=(rect.bottom() - 3.0),
        Stroke::new(1.0_f32, col),
    );
}

fn hairline_hsep(ui: &mut Ui, color: Color32) {
    ui.add_space(3.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, color));
    ui.add_space(4.0);
}

fn apply_chrome_visuals(ctx: &Context, editor_theme: &EditorTheme, preview_theme: &PreviewTheme) {
    let use_dark = editor_theme.is_dark() && preview_theme.is_dark();
    let mut visuals = if use_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    let accent = if use_dark {
        Color32::from_rgb(0x3b, 0x82, 0xf6)
    } else {
        Color32::from_rgb(0x25, 0x63, 0xeb)
    };

    if use_dark {
        visuals.panel_fill = Color32::from_rgb(0x16, 0x19, 0x20);
        visuals.window_fill = Color32::from_rgb(0x1c, 0x20, 0x29);
        visuals.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x30, 0x37, 0x46));
        visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0xd1, 0xd9, 0xe6);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x23, 0x28, 0x34);
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(0xd8, 0xe0, 0xed);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x2c, 0x33, 0x42);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x42, 0x4c, 0x60));
        visuals.widgets.active.bg_fill = Color32::from_rgb(0x33, 0x3c, 0x4e);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x3b, 0x82, 0xf6, 0x48);
        visuals.selection.stroke = Stroke::new(1.0_f32, accent);
    } else {
        visuals.panel_fill = Color32::from_rgb(0xf8, 0xfa, 0xfc);
        visuals.window_fill = Color32::WHITE;
        visuals.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xd8, 0xe0, 0xea));
        visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0x33, 0x41, 0x55);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(0xf1, 0xf5, 0xf9);
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xe2, 0xe8, 0xf0));
        visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(0x1e, 0x29, 0x3b);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xe2, 0xe8, 0xf0);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xcb, 0xd5, 0xe1));
        visuals.widgets.hovered.fg_stroke.color = Color32::from_rgb(0x0f, 0x17, 0x2a);
        visuals.widgets.active.bg_fill = Color32::from_rgb(0xd8, 0xe2, 0xee);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x25, 0x63, 0xeb, 0x22);
        visuals.selection.stroke = Stroke::new(1.0_f32, accent);
    }

    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(4);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(4);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(4);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(4);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(4);

    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = Vec2::new(8.5, 4.5);
        style.spacing.item_spacing = Vec2::new(6.0, 5.0);
        style.spacing.menu_margin = Margin::same(6);
    });
}

fn char_offset_to_line_col(text: &str, char_idx: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in text.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn read_clipboard_text() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
}

fn write_clipboard_text(text: &str) -> bool {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.set_text(text.to_string()).ok())
        .is_some()
}

/// Generate a crisp 64×64 RGBA window icon featuring a rounded indigo badge with a bold white `M↓` mark.
pub fn build_app_icon_data() -> IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            // Rounded square mask (radius 14)
            let dx = (fx - 32.0).abs() - 16.0;
            let dy = (fy - 32.0).abs() - 16.0;
            let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() - 14.0;
            if dist > 0.8 {
                continue;
            }
            let alpha = (0.8 - dist).clamp(0.0, 1.0);

            // Indigo-blue gradient background
            let t = fy / 64.0;
            let mut r = (38.0 * (1.0 - t) + 24.0 * t) as u8;
            let mut g = (99.0 * (1.0 - t) + 58.0 * t) as u8;
            let mut b = (235.0 * (1.0 - t) + 178.0 * t) as u8;

            // Crisp white `M` on left (x: 11..35, y: 18..46) + `↓` arrow on right (x: 40..53, y: 18..46)
            let in_m_left = (11..=16).contains(&x) && (18..=46).contains(&y);
            let in_m_right = (31..=36).contains(&x) && (18..=46).contains(&y);
            let diag_l = (y >= 18 && y <= 35) && ((x as i32 - 14) - ((y as i32 - 18) * 10 / 17)).abs() <= 2;
            let diag_r = (y >= 18 && y <= 35) && ((33 - x as i32) - ((y as i32 - 18) * 10 / 17)).abs() <= 2;

            let in_arrow_stem = (44..=48).contains(&x) && (18..=41).contains(&y);
            let arrow_tip_dy = 46_i32 - y as i32;
            let in_arrow_head = (37..=46).contains(&y)
                && ((x as i32 - 46).abs() <= arrow_tip_dy)
                && arrow_tip_dy <= 9;

            if in_m_left || in_m_right || diag_l || diag_r || in_arrow_stem || in_arrow_head {
                r = 255;
                g = 255;
                b = 255;
            }

            let idx = (y * size + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

#[allow(dead_code)]
fn _touch_tab_enum() -> PreferencesTab {
    PreferencesTab::General
}
