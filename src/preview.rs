use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, FontFamily, FontId, Frame, Id, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};

use crate::diagrams::{format_tex_math, render_diagram_to_svg};
use crate::markdown::{
    DiagramKind, FootnoteEntry, FrontMatterValue, InlineSpan, ListItemNode, OutlineEntry,
    PreviewBlock, RenderedDocument, TableAlign,
};
use crate::preferences::Preferences;
use crate::syntax::highlight_code_lines;
use crate::theme::{PreviewTheme, blend_color};

/// User interactions emitted by the live preview pane back to the application controller.
#[derive(Debug, Clone)]
pub enum PreviewEvent {
    ToggleTaskCheckbox(usize),
    OpenLink(String),
    JumpToAnchor(String),
    JumpToSourceLine(usize),
    CopyCode(String),
}

/// Persistent preview scroll & anchor geometry state for synchronized scrolling and TOC jumps.
#[derive(Debug, Default, Clone)]
pub struct PreviewViewState {
    pub anchor_y_offsets: HashMap<String, f32>,
    pub heading_line_y_offsets: Vec<(usize, f32)>,
    pub last_synced_editor_fraction: f32,
    pub zoom_override: Option<f32>,
}

impl PreviewViewState {
    pub fn effective_zoom(&self, prefs: &Preferences) -> f32 {
        let base_scale = if prefs.preview_zoom_relative_to_base_font_size {
            (prefs.editor_base_font_size / 14.0).clamp(0.6, 2.5)
        } else {
            1.0
        };
        (base_scale * self.zoom_override.unwrap_or(1.0)).clamp(0.5, 3.0)
    }
}

/// Render the native GPU-accelerated Markdown live preview pane styled by `PreviewTheme`.
pub fn show_preview_pane(
    ui: &mut Ui,
    doc_id: u64,
    rendered: &RenderedDocument,
    base_dir: Option<&Path>,
    theme: &PreviewTheme,
    prefs: &Preferences,
    editor_scroll_fraction: f32,
    scroll_to_anchor: &mut Option<String>,
    view_state: &mut PreviewViewState,
) -> Vec<PreviewEvent> {
    let mut events = Vec::new();
    let zoom = view_state.effective_zoom(prefs);

    Frame::NONE
        .fill(theme.background)
        .inner_margin(Margin::symmetric(24, 22))
        .show(ui, |ui| {
            ui.style_mut().visuals.override_text_color = Some(theme.text_color);
            ui.style_mut().visuals.hyperlink_color = theme.link_color;

            let mut scroll_area = ScrollArea::vertical()
                .id_salt(("windown_preview_scroll", doc_id))
                .auto_shrink([false, false]);

            // Compute target vertical scroll offset if anchor jump or synchronized scrolling fired
            if let Some(anchor) = scroll_to_anchor.take() {
                if let Some(&target_y) = view_state.anchor_y_offsets.get(&anchor) {
                    scroll_area = scroll_area.vertical_scroll_offset(target_y.max(0.0));
                }
            } else if prefs.editor_sync_scrolling
                && (editor_scroll_fraction - view_state.last_synced_editor_fraction).abs() > 0.0015
            {
                view_state.last_synced_editor_fraction = editor_scroll_fraction;
                let est_target = interpolate_preview_scroll_y(
                    editor_scroll_fraction,
                    rendered.counts.lines,
                    &view_state.heading_line_y_offsets,
                    ui.available_height(),
                );
                if let Some(y) = est_target {
                    scroll_area = scroll_area.vertical_scroll_offset(y.max(0.0));
                }
            }

            scroll_area.show(ui, |ui| {
                let content_top = ui.cursor().top();
                view_state.anchor_y_offsets.clear();
                view_state.heading_line_y_offsets.clear();

                let ctx = PreviewRenderCtx {
                    base_dir,
                    theme,
                    prefs,
                    outline: &rendered.outline,
                    zoom,
                    content_top,
                };

                for block in &rendered.blocks {
                    render_preview_block(ui, block, &ctx, view_state, &mut events);
                }

                if prefs.editor_scrolls_past_end {
                    ui.add_space(120.0);
                }
            });
        });

    events
}

/// Interpolate preview vertical scroll position using heading anchor correspondence
/// (porting MacDown's `[MPDocument syncScrollers]`).
fn interpolate_preview_scroll_y(
    editor_fraction: f32,
    total_lines: usize,
    heading_offsets: &[(usize, f32)],
    _viewport_h: f32,
) -> Option<f32> {
    if heading_offsets.is_empty() || total_lines <= 1 {
        return None;
    }
    let approx_editor_line = editor_fraction.clamp(0.0, 1.0) * (total_lines as f32);
    if approx_editor_line <= 0.5 {
        return Some(0.0);
    }

    let mut prev_line = 0.0_f32;
    let mut prev_y = 0.0_f32;

    for &(h_line, h_y) in heading_offsets {
        let hl = h_line as f32;
        if hl >= approx_editor_line {
            let span = (hl - prev_line).max(1.0);
            let t = ((approx_editor_line - prev_line) / span).clamp(0.0, 1.0);
            return Some(prev_y + (h_y - prev_y) * t);
        }
        prev_line = hl;
        prev_y = h_y;
    }

    // Past the last heading: extrapolate smoothly beyond last heading Y
    let remaining_lines = ((total_lines as f32) - prev_line).max(1.0);
    let t = ((approx_editor_line - prev_line) / remaining_lines).clamp(0.0, 1.0);
    Some(prev_y + t * 320.0)
}

struct PreviewRenderCtx<'a> {
    base_dir: Option<&'a Path>,
    theme: &'a PreviewTheme,
    prefs: &'a Preferences,
    outline: &'a [OutlineEntry],
    zoom: f32,
    content_top: f32,
}

fn render_preview_block(
    ui: &mut Ui,
    block: &PreviewBlock,
    ctx: &PreviewRenderCtx<'_>,
    view_state: &mut PreviewViewState,
    events: &mut Vec<PreviewEvent>,
) {
    let base_fs = ctx.theme.base_font_size * ctx.zoom;

    match block {
        PreviewBlock::FrontMatter(entries) => {
            render_front_matter_table(ui, entries, ctx);
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::Heading {
            level,
            anchor_id,
            spans,
            source_line,
        } => {
            ui.add_space(10.0 * ctx.zoom);
            let y_rel = (ui.cursor().top() - ctx.content_top).max(0.0);
            view_state
                .anchor_y_offsets
                .insert(anchor_id.clone(), y_rel);
            view_state
                .heading_line_y_offsets
                .push((*source_line, y_rel));

            let idx = (*level as usize).saturating_sub(1).min(5);
            let h_size = ctx.theme.heading_sizes[idx] * ctx.zoom;
            render_inline_spans_flow(
                ui,
                spans,
                h_size,
                ctx.theme.heading_color,
                true,
                ctx,
                events,
            );

            if *level <= 2 {
                ui.add_space(3.0 * ctx.zoom);
                let rect = ui.available_rect_before_wrap();
                let y = rect.top();
                ui.painter().hline(
                    rect.x_range(),
                    y,
                    Stroke::new(1.0_f32, blend_color(ctx.theme.hr_color, ctx.theme.background, 0.35)),
                );
                ui.add_space(6.0 * ctx.zoom);
            } else {
                ui.add_space(4.0 * ctx.zoom);
            }
        }

        PreviewBlock::Paragraph(spans) => {
            render_inline_spans_flow(ui, spans, base_fs, ctx.theme.text_color, false, ctx, events);
            ui.add_space(10.0 * ctx.zoom);
        }

        PreviewBlock::CodeBlock {
            language,
            accessory_label,
            code,
        } => {
            render_code_block(ui, language, accessory_label.as_deref(), code, ctx, events);
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::Diagram { kind, source } => {
            render_diagram_block(ui, *kind, source, ctx);
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::MathBlock(expr) => {
            Frame::NONE
                .fill(ctx.theme.pre_bg)
                .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
                .corner_radius(6.0)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let formatted = format_tex_math(expr);
                        ui.label(
                            RichText::new(formatted)
                                .size(base_fs * 1.15)
                                .italics()
                                .color(ctx.theme.heading_color),
                        );
                    });
                });
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::BlockQuote(blocks) => {
            let quote_bg = blend_color(ctx.theme.background, ctx.theme.pre_bg, 0.45);
            let resp = Frame::NONE
                .fill(quote_bg)
                .inner_margin(Margin {
                    left: 16,
                    right: 10,
                    top: 6,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.style_mut().visuals.override_text_color = Some(ctx.theme.blockquote_fg);
                    for b in blocks {
                        render_preview_block(ui, b, ctx, view_state, events);
                    }
                });
            let r = resp.response.rect;
            ui.painter().vline(
                r.left() + 1.5,
                r.y_range(),
                Stroke::new(3.5_f32, ctx.theme.blockquote_border),
            );
            ui.add_space(10.0 * ctx.zoom);
        }

        PreviewBlock::List {
            ordered,
            start,
            items,
        } => {
            for (idx, item) in items.iter().enumerate() {
                render_list_item(
                    ui,
                    item,
                    *ordered,
                    *start + idx as u64,
                    ctx,
                    view_state,
                    events,
                );
            }
            ui.add_space(6.0 * ctx.zoom);
        }

        PreviewBlock::Table {
            alignments,
            headers,
            rows,
        } => {
            render_markdown_table(ui, alignments, headers, rows, ctx, events);
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::Toc => {
            Frame::NONE
                .fill(ctx.theme.pre_bg)
                .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
                .corner_radius(6.0)
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Table of Contents")
                            .strong()
                            .size(base_fs)
                            .color(ctx.theme.heading_color),
                    );
                    ui.add_space(4.0);
                    let min_lvl = ctx.outline.iter().map(|e| e.level).min().unwrap_or(1);
                    for entry in ctx.outline {
                        let indent = (entry.level.saturating_sub(min_lvl) as f32) * 16.0 * ctx.zoom;
                        ui.horizontal(|ui| {
                            ui.add_space(indent);
                            let link = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("• {}", entry.title))
                                        .size(base_fs * 0.94)
                                        .color(ctx.theme.link_color),
                                )
                                .sense(Sense::click()),
                            );
                            if link.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if link.clicked() {
                                events.push(PreviewEvent::JumpToAnchor(entry.anchor_id.clone()));
                                events.push(PreviewEvent::JumpToSourceLine(entry.source_line));
                            }
                        });
                    }
                });
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::HorizontalRule => {
            ui.add_space(6.0 * ctx.zoom);
            let rect = ui.available_rect_before_wrap();
            ui.painter()
                .hline(rect.x_range(), rect.top(), Stroke::new(1.2_f32, ctx.theme.hr_color));
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::FootnotesSection(entries) => {
            render_footnotes_section(ui, entries, ctx, view_state, events);
        }
    }
}

fn render_list_item(
    ui: &mut Ui,
    item: &ListItemNode,
    ordered: bool,
    number: u64,
    ctx: &PreviewRenderCtx<'_>,
    view_state: &mut PreviewViewState,
    events: &mut Vec<PreviewEvent>,
) {
    let base_fs = ctx.theme.base_font_size * ctx.zoom;
    ui.horizontal_top(|ui| {
        ui.add_space(8.0 * ctx.zoom);
        if let Some(task) = item.task {
            let mut checked = task.checked;
            let resp = ui.checkbox(&mut checked, "");
            if resp.changed() {
                events.push(PreviewEvent::ToggleTaskCheckbox(task.task_index));
            }
        } else {
            let marker = if ordered {
                format!("{number}.")
            } else {
                "•".to_string()
            };
            ui.label(
                RichText::new(marker)
                    .size(base_fs)
                    .color(ctx.theme.blockquote_fg),
            );
        }

        ui.vertical(|ui| {
            for (idx, b) in item.blocks.iter().enumerate() {
                if idx == 0
                    && let PreviewBlock::Paragraph(spans) = b
                {
                    render_inline_spans_flow(
                        ui,
                        spans,
                        base_fs,
                        ctx.theme.text_color,
                        false,
                        ctx,
                        events,
                    );
                    ui.add_space(3.0 * ctx.zoom);
                } else {
                    render_preview_block(ui, b, ctx, view_state, events);
                }
            }
        });
    });
}

fn render_code_block(
    ui: &mut Ui,
    language: &str,
    accessory_label: Option<&str>,
    code: &str,
    ctx: &PreviewRenderCtx<'_>,
    events: &mut Vec<PreviewEvent>,
) {
    let mono_size = (ctx.theme.base_font_size * 0.88 * ctx.zoom).clamp(10.0, 28.0);
    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Optional header row for code-block accessory badge & Copy button
            ui.horizontal(|ui| {
                if let Some(badge) = accessory_label {
                    ui.label(
                        RichText::new(badge)
                            .monospace()
                            .size(mono_size * 0.85)
                            .color(ctx.theme.blockquote_fg),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(RichText::new("Copy").size(mono_size * 0.82))
                        .on_hover_text("Copy code block to clipboard")
                        .clicked()
                    {
                        events.push(PreviewEvent::CopyCode(code.to_string()));
                    }
                });
            });

            ScrollArea::horizontal()
                .id_salt(("code_hscroll", code.len(), language))
                .show(ui, |ui| {
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = f32::INFINITY;

                    if ctx.prefs.html_syntax_highlighting {
                        let lines = highlight_code_lines(
                            code,
                            language,
                            &ctx.prefs.html_highlighting_theme_name,
                            ctx.theme.is_dark(),
                        );
                        for (idx, line_spans) in lines.iter().enumerate() {
                            if idx > 0 {
                                job.append(
                                    "\n",
                                    0.0,
                                    TextFormat::simple(
                                        FontId::new(mono_size, FontFamily::Monospace),
                                        ctx.theme.code_fg,
                                    ),
                                );
                            }
                            if ctx.prefs.html_line_numbers {
                                job.append(
                                    &format!("{:>3}  ", idx + 1),
                                    0.0,
                                    TextFormat::simple(
                                        FontId::new(mono_size, FontFamily::Monospace),
                                        ctx.theme.blockquote_fg,
                                    ),
                                );
                            }
                            for span in line_spans {
                                let mut fmt = TextFormat::simple(
                                    FontId::new(mono_size, FontFamily::Monospace),
                                    span.fg,
                                );
                                fmt.italics = span.italic;
                                job.append(&span.text, 0.0, fmt);
                            }
                        }
                    } else {
                        for (idx, line) in code.lines().enumerate() {
                            if idx > 0 {
                                job.append(
                                    "\n",
                                    0.0,
                                    TextFormat::simple(
                                        FontId::new(mono_size, FontFamily::Monospace),
                                        ctx.theme.code_fg,
                                    ),
                                );
                            }
                            if ctx.prefs.html_line_numbers {
                                job.append(
                                    &format!("{:>3}  ", idx + 1),
                                    0.0,
                                    TextFormat::simple(
                                        FontId::new(mono_size, FontFamily::Monospace),
                                        ctx.theme.blockquote_fg,
                                    ),
                                );
                            }
                            job.append(
                                line,
                                0.0,
                                TextFormat::simple(
                                    FontId::new(mono_size, FontFamily::Monospace),
                                    ctx.theme.code_fg,
                                ),
                            );
                        }
                    }

                    ui.label(job);
                });
        });
}

fn render_diagram_block(
    ui: &mut Ui,
    kind: DiagramKind,
    source: &str,
    ctx: &PreviewRenderCtx<'_>,
) {
    let svg = render_diagram_to_svg(kind, source, ctx.theme.is_dark());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (kind as u8).hash(&mut hasher);
    ctx.theme.is_dark().hash(&mut hasher);
    source.hash(&mut hasher);
    let uri = format!("bytes://windown_diag_{:016x}.svg", hasher.finish());

    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(8.0)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let max_w = ui.available_width().max(180.0);
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Image::from_bytes(uri, svg.into_bytes())
                        .max_width(max_w)
                        .fit_to_original_size(ctx.zoom),
                );
            });
        });
}

fn render_markdown_table(
    ui: &mut Ui,
    alignments: &[TableAlign],
    headers: &[Vec<InlineSpan>],
    rows: &[Vec<Vec<InlineSpan>>],
    ctx: &PreviewRenderCtx<'_>,
    events: &mut Vec<PreviewEvent>,
) {
    let col_count = headers.len().max(1);
    let base_fs = ctx.theme.base_font_size * 0.94 * ctx.zoom;

    Frame::NONE
        .stroke(Stroke::new(1.0_f32, ctx.theme.table_border))
        .corner_radius(4.0)
        .show(ui, |ui| {
            egui::Grid::new(Id::new(("md_table", headers.len(), rows.len(), ui.next_auto_id())))
                .striped(true)
                .spacing(Vec2::new(14.0 * ctx.zoom, 8.0 * ctx.zoom))
                .min_col_width(48.0)
                .show(ui, |ui| {
                    for (c_idx, cell) in headers.iter().enumerate() {
                        let align = to_egui_align(alignments.get(c_idx).copied());
                        ui.with_layout(Layout::top_down(align), |ui| {
                            render_inline_spans_flow(
                                ui,
                                cell,
                                base_fs,
                                ctx.theme.heading_color,
                                true,
                                ctx,
                                events,
                            );
                        });
                    }
                    ui.end_row();

                    for row in rows {
                        for c_idx in 0..col_count {
                            let align = to_egui_align(alignments.get(c_idx).copied());
                            ui.with_layout(Layout::top_down(align), |ui| {
                                if let Some(cell) = row.get(c_idx) {
                                    render_inline_spans_flow(
                                        ui,
                                        cell,
                                        base_fs,
                                        ctx.theme.text_color,
                                        false,
                                        ctx,
                                        events,
                                    );
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
        });
}

fn render_front_matter_table(
    ui: &mut Ui,
    entries: &[(String, FrontMatterValue)],
    ctx: &PreviewRenderCtx<'_>,
) {
    let fs = ctx.theme.base_font_size * 0.9 * ctx.zoom;
    Frame::NONE
        .fill(ctx.theme.table_alt_row_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.table_border))
        .corner_radius(5.0)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            egui::Grid::new(Id::new(("front_matter_grid", entries.len(), ui.next_auto_id())))
                .striped(true)
                .spacing(Vec2::new(16.0, 6.0))
                .show(ui, |ui| {
                    for (k, _) in entries {
                        ui.label(RichText::new(k).strong().size(fs).color(ctx.theme.heading_color));
                    }
                    ui.end_row();
                    for (_, v) in entries {
                        render_front_matter_value(ui, v, fs, ctx);
                    }
                    ui.end_row();
                });
        });
}

fn render_front_matter_value(
    ui: &mut Ui,
    val: &FrontMatterValue,
    fs: f32,
    ctx: &PreviewRenderCtx<'_>,
) {
    match val {
        FrontMatterValue::Scalar(s) => {
            ui.label(RichText::new(s).size(fs).color(ctx.theme.text_color));
        }
        FrontMatterValue::List(items) => {
            ui.horizontal_wrapped(|ui| {
                for (idx, it) in items.iter().enumerate() {
                    if idx > 0 {
                        ui.label(RichText::new("•").size(fs).color(ctx.theme.blockquote_fg));
                    }
                    render_front_matter_value(ui, it, fs, ctx);
                }
            });
        }
        FrontMatterValue::Map(sub) => {
            render_front_matter_table(ui, sub, ctx);
        }
    }
}

fn render_footnotes_section(
    ui: &mut Ui,
    entries: &[FootnoteEntry],
    ctx: &PreviewRenderCtx<'_>,
    view_state: &mut PreviewViewState,
    events: &mut Vec<PreviewEvent>,
) {
    ui.add_space(16.0 * ctx.zoom);
    let rect = ui.available_rect_before_wrap();
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, ctx.theme.hr_color));
    ui.add_space(8.0 * ctx.zoom);

    let fs = ctx.theme.base_font_size * 0.88 * ctx.zoom;
    for entry in entries {
        let y_rel = (ui.cursor().top() - ctx.content_top).max(0.0);
        view_state
            .anchor_y_offsets
            .insert(format!("fn{}", entry.number), y_rel);

        ui.horizontal_top(|ui| {
            ui.label(
                RichText::new(format!("{}.", entry.number))
                    .strong()
                    .size(fs)
                    .color(ctx.theme.blockquote_fg),
            );
            ui.vertical(|ui| {
                for b in &entry.blocks {
                    render_preview_block(ui, b, ctx, view_state, events);
                }
            });
        });
    }
}

fn to_egui_align(align: Option<TableAlign>) -> Align {
    match align.unwrap_or(TableAlign::Left) {
        TableAlign::Left => Align::Min,
        TableAlign::Center => Align::Center,
        TableAlign::Right => Align::Max,
    }
}

/// Render a paragraph/cell/heading's inline spans. When pure text/code/math spans are present
/// without clickable links or images, renders as a single fast wrapped `LayoutJob`; otherwise uses
/// `horizontal_wrapped` so clickable links, footnote refs, and inline images remain interactive.
fn render_inline_spans_flow(
    ui: &mut Ui,
    spans: &[InlineSpan],
    font_size: f32,
    base_color: Color32,
    force_bold: bool,
    ctx: &PreviewRenderCtx<'_>,
    events: &mut Vec<PreviewEvent>,
) {
    let has_interactive_or_image = spans.iter().any(|s| {
        matches!(
            s,
            InlineSpan::Link { .. } | InlineSpan::Image { .. } | InlineSpan::FootnoteRef { .. }
        )
    });

    if !has_interactive_or_image {
        let mut job = LayoutJob::default();
        job.wrap.max_width = ui.available_width().max(80.0);
        append_spans_to_layout_job(&mut job, spans, font_size, base_color, force_bold, ctx.theme);
        ui.label(job);
        return;
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            match span {
                InlineSpan::Link { label, url, title } => {
                    let lbl = spans_plain_label(label);
                    let display = if lbl.is_empty() { url.as_str() } else { lbl.as_str() };
                    let mut rt = RichText::new(display)
                        .size(font_size)
                        .color(ctx.theme.link_color)
                        .underline();
                    if force_bold {
                        rt = rt.strong();
                    }
                    let resp = ui.add(egui::Label::new(rt).sense(Sense::click()));
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let tip = if title.is_empty() {
                        url.clone()
                    } else {
                        format!("{title}\n{url}")
                    };
                    let resp = resp.on_hover_text(tip);
                    if resp.clicked() {
                        if let Some(anchor) = url.strip_prefix('#') {
                            events.push(PreviewEvent::JumpToAnchor(anchor.to_string()));
                        } else {
                            events.push(PreviewEvent::OpenLink(url.clone()));
                        }
                    }
                }
                InlineSpan::FootnoteRef { number, .. } => {
                    let resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(format!("[{number}]"))
                                    .size(font_size * 0.78)
                                    .color(ctx.theme.link_color)
                                    .raised(),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_text(format!("Jump to footnote {number}"));
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        events.push(PreviewEvent::JumpToAnchor(format!("fn{number}")));
                    }
                }
                InlineSpan::Image { alt, url, title } => {
                    render_inline_image(ui, alt, url, title, font_size, ctx);
                }
                InlineSpan::LineBreak => {
                    ui.end_row();
                }
                other => {
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = ui.available_width().max(60.0);
                    append_spans_to_layout_job(
                        &mut job,
                        std::slice::from_ref(other),
                        font_size,
                        base_color,
                        force_bold,
                        ctx.theme,
                    );
                    ui.label(job);
                }
            }
        }
    });
}

fn render_inline_image(
    ui: &mut Ui,
    alt: &str,
    url: &str,
    title: &str,
    font_size: f32,
    ctx: &PreviewRenderCtx<'_>,
) {
    // Resolve local file paths relative to the saved document's directory
    let resolved_local = if !url.starts_with("http://")
        && !url.starts_with("https://")
        && !url.starts_with("file://")
    {
        let p = Path::new(url);
        if p.is_absolute() && p.is_file() {
            Some(p.to_path_buf())
        } else if let Some(dir) = ctx.base_dir {
            let joined = dir.join(p);
            joined.is_file().then_some(joined)
        } else {
            p.is_file().then(|| p.to_path_buf())
        }
    } else {
        None
    };

    if let Some(local_path) = resolved_local {
        if let Ok(bytes) = std::fs::read(&local_path) {
            let uri = format!("bytes://{}", local_path.to_string_lossy().replace('\\', "/"));
            let max_w = ui.available_width().max(120.0);
            let mut img = egui::Image::from_bytes(uri, bytes).max_width(max_w);
            img = img.corner_radius(4.0);
            let resp = ui.add(img);
            if !title.is_empty() {
                resp.on_hover_text(title);
            }
            return;
        }
    }

    // Clean badge representation for remote URLs or missing local files
    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(4.0)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            let label = if alt.is_empty() { url } else { alt };
            ui.label(
                RichText::new(format!("🖼 {label}"))
                    .size(font_size * 0.9)
                    .color(ctx.theme.blockquote_fg),
            )
            .on_hover_text(url);
        });
}

fn append_spans_to_layout_job(
    job: &mut LayoutJob,
    spans: &[InlineSpan],
    font_size: f32,
    base_color: Color32,
    force_bold: bool,
    theme: &PreviewTheme,
) {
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
                let sz = if *superscript {
                    font_size * 0.76
                } else {
                    font_size
                };
                let is_bold = force_bold || *bold;
                let mut fg = if *highlight {
                    theme.mark_fg
                } else if is_bold {
                    theme.heading_color
                } else {
                    base_color
                };
                if is_bold && !*highlight {
                    fg = blend_color(
                        fg,
                        if theme.is_dark() {
                            Color32::WHITE
                        } else {
                            Color32::BLACK
                        },
                        0.12,
                    );
                }
                let mut fmt = TextFormat {
                    font_id: FontId::new(sz, FontFamily::Proportional),
                    color: fg,
                    italics: *italic,
                    valign: if *superscript { Align::TOP } else { Align::BOTTOM },
                    ..Default::default()
                };
                if *highlight {
                    fmt.background = theme.mark_bg;
                }
                if *underline {
                    fmt.underline = Stroke::new(1.0_f32, fg);
                }
                if *strikethrough {
                    fmt.strikethrough = Stroke::new(1.0_f32, fg);
                }
                if *quote {
                    job.append("“", 0.0, fmt.clone());
                    job.append(text, 0.0, fmt.clone());
                    job.append("”", 0.0, fmt);
                } else {
                    job.append(text, 0.0, fmt);
                }
            }
            InlineSpan::Code(code) => {
                let mut fmt = TextFormat::simple(
                    FontId::new(font_size * 0.9, FontFamily::Monospace),
                    theme.code_fg,
                );
                fmt.background = theme.code_bg;
                job.append(&format!(" {code} "), 0.0, fmt);
            }
            InlineSpan::MathInline(expr) => {
                let mut fmt = TextFormat::simple(
                    FontId::new(font_size * 0.98, FontFamily::Proportional),
                    theme.heading_color,
                );
                fmt.italics = true;
                fmt.background = blend_color(theme.background, theme.pre_bg, 0.65);
                job.append(&format!(" {} ", format_tex_math(expr)), 0.0, fmt);
            }
            InlineSpan::LineBreak => {
                job.append(
                    "\n",
                    0.0,
                    TextFormat::simple(FontId::new(font_size, FontFamily::Proportional), base_color),
                );
            }
            InlineSpan::Link { label, .. } => {
                append_spans_to_layout_job(job, label, font_size, theme.link_color, force_bold, theme);
            }
            InlineSpan::Image { alt, .. } => {
                job.append(
                    &format!("[{alt}]"),
                    0.0,
                    TextFormat::simple(
                        FontId::new(font_size, FontFamily::Proportional),
                        theme.blockquote_fg,
                    ),
                );
            }
            InlineSpan::FootnoteRef { number, .. } => {
                let mut fmt = TextFormat::simple(
                    FontId::new(font_size * 0.75, FontFamily::Proportional),
                    theme.link_color,
                );
                fmt.valign = Align::TOP;
                job.append(&format!("[{number}]"), 0.0, fmt);
            }
        }
    }
}

fn spans_plain_label(spans: &[InlineSpan]) -> String {
    let mut s = String::new();
    for sp in spans {
        match sp {
            InlineSpan::Text { text, .. } => s.push_str(text),
            InlineSpan::Code(c) | InlineSpan::MathInline(c) => s.push_str(c),
            InlineSpan::Link { label, .. } => s.push_str(&spans_plain_label(label)),
            InlineSpan::Image { alt, .. } => s.push_str(alt),
            InlineSpan::FootnoteRef { number, .. } => s.push_str(&format!("[{number}]")),
            InlineSpan::LineBreak => s.push(' '),
        }
    }
    s
}
