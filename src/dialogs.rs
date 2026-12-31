use egui::{Color32, ComboBox, Context, Frame, Margin, RichText, ScrollArea, Stroke, Ui, Window};

use crate::cli::ShellUtilityStatus;
use crate::fonts::proportional_font;
use crate::icons::{VectorIcon, paint_vector_icon};
use crate::markdown::HtmlExportOptions;
use crate::preferences::{AppPaths, CodeBlockAccessory, Preferences, UnorderedListMarker};
use crate::syntax::available_highlighting_themes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreferencesTab {
    #[default]
    General,
    Markdown,
    Editor,
    Rendering,
    Terminal,
}

/// Interactive state for the 5-pane MacDown Preferences window.
#[derive(Debug, Clone)]
pub struct PreferencesWindowState {
    pub open: bool,
    pub active_tab: PreferencesTab,
    pub available_styles: Vec<String>,
    pub available_themes: Vec<String>,
    pub available_code_themes: Vec<String>,
    pub shell_status: ShellUtilityStatus,
    pub terminal_feedback: Option<String>,
}

impl PreferencesWindowState {
    pub fn new(paths: &AppPaths) -> Self {
        Self {
            open: false,
            active_tab: PreferencesTab::General,
            available_styles: paths.list_style_names(),
            available_themes: paths.list_theme_names(),
            available_code_themes: available_highlighting_themes(),
            shell_status: ShellUtilityStatus::detect(),
            terminal_feedback: None,
        }
    }

    pub fn reload_assets(&mut self, paths: &AppPaths) {
        self.available_styles = paths.list_style_names();
        self.available_themes = paths.list_theme_names();
        self.shell_status = ShellUtilityStatus::detect();
    }
}

/// Show the 5-tab Preferences dialog (`General`, `Markdown`, `Editor`, `Rendering`, `Terminal`),
/// returning `true` if any preference setting changed this frame.
pub fn show_preferences_window(
    ctx: &Context,
    state: &mut PreferencesWindowState,
    prefs: &mut Preferences,
    paths: &AppPaths,
) -> bool {
    if !state.open {
        return false;
    }

    let before = prefs.clone();
    let mut open = state.open;
    let mut request_reload = false;

    Window::new("Preferences")
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .default_width(620.0)
        .min_width(540.0)
        .show(ctx, |ui| {
            ui.add_space(2.0);
            // Modern segmented tab bar with crisp vector icons (zero tofu boxes)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (tab, icon, label) in [
                    (PreferencesTab::General, VectorIcon::SettingsGear, "General"),
                    (PreferencesTab::Markdown, VectorIcon::Outline, "Markdown"),
                    (PreferencesTab::Editor, VectorIcon::EditorPen, "Editor"),
                    (PreferencesTab::Rendering, VectorIcon::PreviewEye, "Rendering"),
                    (PreferencesTab::Terminal, VectorIcon::TerminalPrompt, "Terminal"),
                ] {
                    let selected = state.active_tab == tab;
                    if pref_tab_button(ui, icon, label, selected) {
                        state.active_tab = tab;
                        if tab == PreferencesTab::Terminal {
                            state.shell_status = ShellUtilityStatus::detect();
                        }
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(6.0);

            Frame::NONE
                .inner_margin(Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(460.0)
                        .show(ui, |ui| match state.active_tab {
                            PreferencesTab::General => show_general_tab(ui, prefs),
                            PreferencesTab::Markdown => show_markdown_tab(ui, prefs),
                            PreferencesTab::Editor => {
                                if show_editor_tab(ui, prefs, &state.available_themes, paths) {
                                    request_reload = true;
                                }
                            }
                            PreferencesTab::Rendering => {
                                if show_rendering_tab(
                                    ui,
                                    prefs,
                                    &state.available_styles,
                                    &state.available_code_themes,
                                    paths,
                                ) {
                                    request_reload = true;
                                }
                            }
                            PreferencesTab::Terminal => show_terminal_tab(ui, state),
                        });
                });
        });

    state.open = open;
    if request_reload {
        state.reload_assets(paths);
    }

    let changed = *prefs != before;
    if changed {
        let _ = prefs.save(paths);
    }
    changed
}

fn pref_tab_button(ui: &mut Ui, icon: VectorIcon, label: &str, selected: bool) -> bool {
    let icon_sz = 14.0;
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        proportional_font(13.0, selected),
        ui.visuals().text_color(),
    );
    let desired = egui::vec2(icon_sz + galley.size().x + 25.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let accent = Color32::from_rgb(0x25, 0x63, 0xeb);
        if selected {
            let fill = if ui.visuals().dark_mode {
                Color32::from_rgba_unmultiplied(0x3b, 0x82, 0xf6, 0x35)
            } else {
                Color32::from_rgba_unmultiplied(0x25, 0x63, 0xeb, 0x18)
            };
            ui.painter().rect_filled(rect, 6.0, fill);
            ui.painter().rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0_f32, accent),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
        }

        let fg = if selected {
            if ui.visuals().dark_mode {
                Color32::from_rgb(0x93, 0xc5, 0xfd)
            } else {
                accent
            }
        } else {
            ui.visuals().text_color()
        };

        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 9.0, rect.center().y - icon_sz * 0.5),
            egui::Vec2::splat(icon_sz),
        );
        paint_vector_icon(ui.painter(), icon_rect, icon, fg);
        ui.painter().text(
            egui::pos2(icon_rect.right() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            proportional_font(13.0, selected),
            fg,
        );
    }

    resp.clicked()
}

fn show_general_tab(ui: &mut Ui, prefs: &mut Preferences) {
    ui.heading("Behavior");
    ui.add_space(6.0);

    let mut open_untitled = !prefs.suppresses_untitled_document_on_launch;
    if ui
        .checkbox(&mut open_untitled, "Ensure open document on launch")
        .changed()
    {
        prefs.suppresses_untitled_document_on_launch = !open_untitled;
    }

    let mut auto_render = !prefs.markdown_manual_render;
    if ui
        .checkbox(&mut auto_render, "Update preview automatically as you type")
        .changed()
    {
        prefs.markdown_manual_render = !auto_render;
    }

    ui.checkbox(
        &mut prefs.editor_sync_scrolling,
        "Synchronize editor and preview scrolling",
    );
    ui.checkbox(&mut prefs.editor_on_right, "Put editor on right");
    ui.checkbox(&mut prefs.show_toolbar, "Show formatting toolbar");
    ui.checkbox(&mut prefs.editor_show_word_count, "Show word count");
    ui.checkbox(
        &mut prefs.create_file_for_link_target,
        "Automatically create link targets (.md) when clicked",
    );

    ui.add_space(12.0);
    ui.heading("Updates");
    ui.add_space(4.0);
    ui.checkbox(
        &mut prefs.update_includes_prereleases,
        "Include pre-releases",
    );
}

fn show_markdown_tab(ui: &mut Ui, prefs: &mut Preferences) {
    ui.heading("Document Formatting");
    ui.add_space(4.0);
    ui.checkbox(
        &mut prefs.extension_smartypants,
        "Smartypants (typographic curly quotes, en/em-dashes, ellipses)",
    );

    ui.add_space(10.0);
    ui.heading("Block Formatting");
    ui.add_space(4.0);
    ui.columns(2, |cols| {
        cols[0].checkbox(&mut prefs.extension_tables, "Table");
        cols[1].checkbox(&mut prefs.extension_fenced_code, "Fenced code block");
    });

    ui.add_space(10.0);
    ui.heading("Inline Formatting");
    ui.add_space(4.0);
    ui.columns(2, |cols| {
        cols[0].checkbox(&mut prefs.extension_intra_emphasis, "Intra-word emphasis (A*maz*ing)");
        cols[0].checkbox(&mut prefs.extension_strikethrough, "Strikethrough (~~text~~)");
        cols[0].checkbox(&mut prefs.extension_underline, "Underline (_text_)");
        cols[0].checkbox(&mut prefs.extension_quote, "Quote (\"text\" -> <q>)");

        cols[1].checkbox(&mut prefs.extension_highlight, "Highlight (==text==)");
        cols[1].checkbox(&mut prefs.extension_superscript, "Superscript (hoge^(fuga))");
        cols[1].checkbox(&mut prefs.extension_autolink, "Autolink (https://...)");
        cols[1].checkbox(&mut prefs.extension_footnotes, "Footnotes ([^1])");
    });
    ui.add_space(6.0);
    ui.small("Note: Quote and Smartypants are syntactically incompatible; if both are enabled, Quote takes precedence (matching MacDown).");
}

fn show_editor_tab(
    ui: &mut Ui,
    prefs: &mut Preferences,
    available_themes: &[String],
    paths: &AppPaths,
) -> bool {
    let mut reload_clicked = false;

    ui.heading("Styling");
    ui.add_space(6.0);

    egui::Grid::new("editor_prefs_grid")
        .num_columns(2)
        .spacing([14.0, 8.0])
        .show(ui, |ui| {
            ui.label("Base font:");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut prefs.editor_base_font_name).desired_width(150.0));
                ui.add(
                    egui::DragValue::new(&mut prefs.editor_base_font_size)
                        .range(9.0..=36.0)
                        .speed(0.5)
                        .suffix(" pt"),
                );
            });
            ui.end_row();

            ui.label("Theme:");
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("editor_theme_combo")
                    .selected_text(if prefs.editor_style_name.is_empty() {
                        "(None)"
                    } else {
                        &prefs.editor_style_name
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut prefs.editor_style_name, String::new(), "(None)");
                        for name in available_themes {
                            ui.selectable_value(&mut prefs.editor_style_name, name.clone(), name);
                        }
                    });
                if ui.button("Reveal").on_hover_text("Open Themes folder").clicked() {
                    let _ = AppPaths::reveal_dir(&paths.themes_dir);
                }
                if ui.button("Reload").on_hover_text("Reload .style files").clicked() {
                    reload_clicked = true;
                }
            });
            ui.end_row();

            ui.label("Insets (H × V):");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut prefs.editor_horizontal_inset)
                        .range(0.0..=160.0)
                        .suffix(" px"),
                );
                ui.label("×");
                ui.add(
                    egui::DragValue::new(&mut prefs.editor_vertical_inset)
                        .range(0.0..=160.0)
                        .suffix(" px"),
                );
            });
            ui.end_row();

            ui.label("Line spacing:");
            ui.add(
                egui::DragValue::new(&mut prefs.editor_line_spacing)
                    .range(0.0..=24.0)
                    .speed(0.5)
                    .suffix(" px"),
            );
            ui.end_row();

            ui.label("Line width:");
            ui.horizontal(|ui| {
                ui.checkbox(&mut prefs.editor_width_limited, "Limit to");
                ui.add_enabled(
                    prefs.editor_width_limited,
                    egui::DragValue::new(&mut prefs.editor_maximum_width)
                        .range(360.0..=2400.0)
                        .speed(10.0)
                        .suffix(" px"),
                );
            });
            ui.end_row();

            ui.label("Unordered list marker:");
            ComboBox::from_id_salt("ul_marker_combo")
                .selected_text(prefs.editor_unordered_list_marker.label())
                .show_ui(ui, |ui| {
                    for m in [
                        UnorderedListMarker::Asterisk,
                        UnorderedListMarker::Plus,
                        UnorderedListMarker::Minus,
                    ] {
                        ui.selectable_value(&mut prefs.editor_unordered_list_marker, m, m.label());
                    }
                });
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.heading("Behavior");
    ui.add_space(4.0);
    ui.checkbox(&mut prefs.editor_scrolls_past_end, "Scroll past end");
    ui.checkbox(
        &mut prefs.editor_ensures_newline_at_eof,
        "Ensure newline at end of file on save",
    );
    ui.checkbox(
        &mut prefs.editor_convert_tabs,
        "Insert spaces instead of tabs (4-space soft tabs)",
    );
    ui.checkbox(
        &mut prefs.editor_complete_matching_characters,
        "Auto-complete matching characters & wrap selections",
    );
    ui.checkbox(
        &mut prefs.editor_insert_prefix_in_block,
        "Auto-insert line prefix for lists & blockquotes",
    );
    ui.add_enabled(
        prefs.editor_insert_prefix_in_block,
        egui::Checkbox::new(
            &mut prefs.editor_auto_increment_numbered_lists,
            "Auto-increment numbering in ordered lists",
        ),
    );
    ui.checkbox(
        &mut prefs.editor_smart_home,
        "Smart Home key (moves to first non-whitespace character)",
    );

    reload_clicked
}

fn show_rendering_tab(
    ui: &mut Ui,
    prefs: &mut Preferences,
    available_styles: &[String],
    available_code_themes: &[String],
    paths: &AppPaths,
) -> bool {
    let mut reload_clicked = false;

    ui.heading("Styling & Syntax Highlighting");
    ui.add_space(6.0);

    egui::Grid::new("rendering_prefs_grid")
        .num_columns(2)
        .spacing([14.0, 8.0])
        .show(ui, |ui| {
            ui.label("CSS:");
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("html_css_combo")
                    .selected_text(if prefs.html_style_name.is_empty() {
                        "(None)"
                    } else {
                        &prefs.html_style_name
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut prefs.html_style_name, String::new(), "(None)");
                        for name in available_styles {
                            ui.selectable_value(&mut prefs.html_style_name, name.clone(), name);
                        }
                    });
                if ui.button("Reveal").on_hover_text("Open Styles folder").clicked() {
                    let _ = AppPaths::reveal_dir(&paths.styles_dir);
                }
                if ui.button("Reload").on_hover_text("Reload .css files").clicked() {
                    reload_clicked = true;
                }
            });
            ui.end_row();

            ui.label("Code blocks:");
            ui.checkbox(
                &mut prefs.html_syntax_highlighting,
                "Enable syntax highlighting in fenced code blocks",
            );
            ui.end_row();

            ui.label("Code theme:");
            ui.add_enabled_ui(prefs.html_syntax_highlighting, |ui| {
                ComboBox::from_id_salt("code_hl_theme_combo")
                    .selected_text(if prefs.html_highlighting_theme_name.is_empty() {
                        "(Default)"
                    } else {
                        &prefs.html_highlighting_theme_name
                    })
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut prefs.html_highlighting_theme_name,
                            String::new(),
                            "(Default)",
                        );
                        for t in available_code_themes {
                            ui.selectable_value(
                                &mut prefs.html_highlighting_theme_name,
                                t.clone(),
                                t,
                            );
                        }
                    });
            });
            ui.end_row();

            ui.label("Code accessory:");
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("code_accessory_combo")
                    .selected_text(prefs.html_code_block_accessory.label())
                    .show_ui(ui, |ui| {
                        for acc in [
                            CodeBlockAccessory::None,
                            CodeBlockAccessory::LanguageName,
                            CodeBlockAccessory::CustomInformation,
                        ] {
                            ui.selectable_value(
                                &mut prefs.html_code_block_accessory,
                                acc,
                                acc.label(),
                            );
                        }
                    });
                ui.checkbox(&mut prefs.html_line_numbers, "Show line numbers");
            });
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.heading("Rendering Features");
    ui.add_space(4.0);
    ui.columns(2, |cols| {
        cols[0].checkbox(&mut prefs.html_mathjax, "TeX-like math syntax");
        cols[0].add_enabled(
            prefs.html_mathjax,
            egui::Checkbox::new(
                &mut prefs.html_mathjax_inline_dollar,
                "Use $ as inline math delimiter",
            ),
        );
        cols[0].checkbox(&mut prefs.html_task_list, "Task list syntax (- [x])");
        cols[0].checkbox(
            &mut prefs.html_detect_front_matter,
            "Detect Jekyll YAML front-matter",
        );

        cols[1].checkbox(&mut prefs.html_renders_toc, "Render [TOC] table of contents");
        cols[1].checkbox(&mut prefs.html_hard_wrap, "Render newline literally");
        cols[1].checkbox(&mut prefs.html_mermaid, "Render Mermaid diagrams");
        cols[1].checkbox(&mut prefs.html_graphviz, "Render Graphviz diagrams");
    });

    ui.add_space(6.0);
    ui.checkbox(
        &mut prefs.preview_zoom_relative_to_base_font_size,
        "Scale preview zoom relative to editor base font size",
    );

    reload_clicked
}

fn show_terminal_tab(ui: &mut Ui, state: &mut PreferencesWindowState) {
    ui.heading("Command-Line Shell Utility");
    ui.add_space(8.0);

    let installed = state.shell_status.installed_path.is_some();
    ui.horizontal(|ui| {
        let dot_color = if installed {
            Color32::from_rgb(0x22, 0xc5, 0x5e)
        } else {
            Color32::from_rgb(0xef, 0x44, 0x44)
        };
        let (dot_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(14.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 5.0, dot_color);
        ui.label(
            RichText::new(if installed {
                "Shell utility installed"
            } else {
                "Shell utility not installed"
            })
            .font(proportional_font(14.5, true)),
        );
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Location:");
        if let Some(path) = &state.shell_status.installed_path {
            ui.monospace(path.display().to_string());
        } else {
            ui.label(
                RichText::new(format!(
                    "<Not installed> (target: {})",
                    state.shell_status.target_install_path.display()
                ))
                .italics(),
            );
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if let Some(installed_path) = state.shell_status.installed_path.clone() {
            if ui.button("Uninstall `windown` command").clicked() {
                match ShellUtilityStatus::uninstall(&installed_path) {
                    Ok(()) => {
                        state.terminal_feedback =
                            Some(format!("Removed {}", installed_path.display()));
                        state.shell_status = ShellUtilityStatus::detect();
                    }
                    Err(err) => state.terminal_feedback = Some(err),
                }
            }
        } else if ui.button("Install `windown` command").clicked() {
            match ShellUtilityStatus::install() {
                Ok(dest) => {
                    state.terminal_feedback = Some(format!("Installed to {}", dest.display()));
                    state.shell_status = ShellUtilityStatus::detect();
                }
                Err(err) => state.terminal_feedback = Some(err),
            }
        }
    });

    if let Some(msg) = &state.terminal_feedback {
        ui.add_space(6.0);
        ui.small(msg);
    }

    ui.add_space(12.0);
    ui.separator();
    ui.label("Launch WinDown or export Markdown directly from any terminal:");
    ui.add_space(4.0);
    ui.monospace("  windown README.md notes.md");
    ui.monospace("  cat CHANGELOG.md | windown -");
    ui.monospace("  windown --export-html README.md README.html");
    ui.monospace("  windown --export-pdf  README.md README.pdf");
}

/// Export HTML modal porting MacDown's `MPExportPanelAccessoryViewController`.
#[derive(Debug, Clone, Default)]
pub struct ExportHtmlModalState {
    pub open: bool,
    pub options: HtmlExportOptions,
}

pub fn show_export_html_modal(
    ctx: &Context,
    modal: &mut ExportHtmlModalState,
) -> bool {
    if !modal.open {
        return false;
    }
    let mut confirmed = false;
    let mut keep_open = modal.open;

    Window::new("Export HTML")
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("Configure standalone HTML export options:");
            ui.add_space(6.0);
            ui.checkbox(&mut modal.options.include_styles, "Include CSS stylesheet");
            ui.checkbox(
                &mut modal.options.include_highlighting,
                "Include code syntax highlighting",
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Choose File & Export…").clicked() {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    modal.open = false;
                }
            });
        });

    if confirmed {
        modal.open = false;
    } else {
        modal.open = keep_open;
    }
    confirmed
}

/// Show the live HTML Source Inspector window (porting MacDown's WebKit HTML inspector).
pub fn show_html_inspector_window(
    ctx: &Context,
    open: &mut bool,
    html_source: &str,
) -> bool {
    if !*open {
        return false;
    }
    let mut copy_clicked = false;
    Window::new("HTML Source Inspector")
        .open(open)
        .resizable(true)
        .default_width(680.0)
        .default_height(480.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Generated HTML Output").strong());
                if ui.button("Copy All HTML").clicked() {
                    copy_clicked = true;
                }
            });
            ui.separator();
            ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let mut preview_copy = html_source.to_string();
                ui.add(
                    egui::TextEdit::multiline(&mut preview_copy)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .interactive(true),
                );
            });
        });
    copy_clicked
}

/// Show About WinDown window.
pub fn show_about_window(ctx: &Context, open: &mut bool) {
    if !*open {
        return;
    }
    Window::new("About WinDown")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(400.0)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                ui.heading(format!("WinDown v{}", env!("CARGO_PKG_VERSION")));
                ui.label("Fast, Featherlight, 100% Pure-Rust Markdown Editor");
                ui.small(format!(
                    "Cross-Platform Native Build ({}/{})",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ));
                ui.add_space(10.0);
                ui.label(
                    "Faithfully ported from MacDown (by Tzu-ping Chung) to run natively across Windows, Linux, and macOS.",
                );
                ui.add_space(8.0);
                ui.hyperlink_to("WinDown GitHub Repository", "https://github.com/gsrajeni/windown");
                ui.hyperlink_to("Original MacDown Website", "https://macdown.uranusjr.com/");
                ui.add_space(8.0);
                ui.small("Licensed under the MIT License.");
            });
        });
}
