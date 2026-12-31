use std::collections::HashMap;
use std::path::Path;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, Frame, Id, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui,
    Vec2,
};

use crate::diagrams::{format_tex_math, paint_diagram_in_ui};
use crate::fonts::{monospace_font, proportional_font};
use crate::icons::{VectorIcon, toolbar_icon_button};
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
    HoverLink(String),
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
#[allow(clippy::too_many_arguments)]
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
        .inner_margin(Margin::symmetric(32, 26))
        .show(ui, |ui| {
            ui.style_mut().visuals.override_text_color = Some(theme.text_color);
            ui.style_mut().visuals.hyperlink_color = theme.link_color;

            let mut scroll_area = ScrollArea::vertical()
                .id_salt(("windown_preview_scroll", doc_id))
                .auto_shrink([false, false]);

            if let Some(anchor) = scroll_to_anchor.take() {
                if let Some(&target_y) = view_state.anchor_y_offsets.get(&anchor) {
                    scroll_area = scroll_area.vertical_scroll_offset(target_y.max(0.0));
                }
            } else if prefs.editor_sync_scrolling
                && (editor_scroll_fraction - view_state.last_synced_editor_fraction).abs() > 0.0015
            {
                view_state.last_synced_editor_fraction = editor_scroll_fraction;
                if let Some(y) = interpolate_preview_scroll_y(
                    editor_scroll_fraction,
                    rendered.counts.lines,
                    &view_state.heading_line_y_offsets,
                ) {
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

                for (idx, block) in rendered.blocks.iter().enumerate() {
                    render_preview_block(ui, block, idx == 0, &ctx, view_state, &mut events);
                }

                if prefs.editor_scrolls_past_end {
                    ui.add_space(120.0);
                }
            });
        });

    events
}

fn interpolate_preview_scroll_y(
    editor_fraction: f32,
    total_lines: usize,
    heading_offsets: &[(usize, f32)],
) -> Option<f32> {
    if heading_offsets.is_empty() || total_lines <= 1 {
        return None;
    }
    let approx_editor_line = editor_fraction.clamp(0.0, 1.0) * (total_lines as f32);
    if editor_fraction <= 0.01 || approx_editor_line <= 0.5 {
        return Some(0.0);
    }
    if editor_fraction >= 0.99 {
        return Some(100_000.0);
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
    is_first_block: bool,
    ctx: &PreviewRenderCtx<'_>,
    view_state: &mut PreviewViewState,
    events: &mut Vec<PreviewEvent>,
) {
    let base_fs = ctx.theme.base_font_size * ctx.zoom;

    match block {
        PreviewBlock::FrontMatter(entries) => {
            render_front_matter_card(ui, entries, ctx);
            ui.add_space(16.0 * ctx.zoom);
        }

        PreviewBlock::Heading {
            level,
            anchor_id,
            spans,
            source_line,
        } => {
            if !is_first_block {
                let top_gap = match level {
                    1 => 18.0,
                    2 => 15.0,
                    _ => 11.0,
                };
                ui.add_space(top_gap * ctx.zoom);
            }
            let y_rel = (ui.cursor().top() - ctx.content_top).max(0.0);
            view_state
                .anchor_y_offsets
                .insert(anchor_id.clone(), y_rel);
            view_state
                .heading_line_y_offsets
                .push((*source_line, y_rel));

            let idx = (*level as usize).saturating_sub(1).min(5);
            let h_size = ctx.theme.heading_sizes[idx] * ctx.zoom;
            let h_color = ctx.theme.heading_colors[idx];

            render_inline_spans_flow(ui, spans, h_size, h_color, true, ctx, events);

            if *level <= 2 {
                ui.add_space(5.0 * ctx.zoom);
                let rect = ui.available_rect_before_wrap();
                ui.painter().hline(
                    rect.x_range(),
                    rect.top(),
                    Stroke::new(
                        1.0_f32,
                        blend_color(ctx.theme.hr_color, ctx.theme.background, 0.45),
                    ),
                );
                ui.add_space(10.0 * ctx.zoom);
            } else {
                ui.add_space(5.0 * ctx.zoom);
            }
        }

        PreviewBlock::Paragraph(spans) => {
            render_inline_spans_flow(ui, spans, base_fs, ctx.theme.text_color, false, ctx, events);
            ui.add_space(12.0 * ctx.zoom);
        }

        PreviewBlock::CodeBlock {
            language,
            accessory_label,
            code,
        } => {
            render_code_block(ui, language, accessory_label.as_deref(), code, ctx, events);
            ui.add_space(14.0 * ctx.zoom);
        }

        PreviewBlock::Diagram { kind, source } => {
            render_diagram_block(ui, *kind, source, ctx);
            ui.add_space(14.0 * ctx.zoom);
        }

        PreviewBlock::MathBlock(expr) => {
            Frame::NONE
                .fill(ctx.theme.pre_bg)
                .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
                .corner_radius(8.0)
                .inner_margin(Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        let formatted = format_tex_math(expr);
                        ui.label(
                            RichText::new(formatted)
                                .font(proportional_font(base_fs * 1.18, false))
                                .italics()
                                .color(ctx.theme.strong_color),
                        );
                    });
                });
            ui.add_space(14.0 * ctx.zoom);
        }

        PreviewBlock::BlockQuote(blocks) => {
            let quote_bg = blend_color(ctx.theme.background, ctx.theme.pre_bg, 0.55);
            let resp = Frame::NONE
                .fill(quote_bg)
                .corner_radius(4.0)
                .inner_margin(Margin {
                    left: 18,
                    right: 14,
                    top: 10,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.style_mut().visuals.override_text_color = Some(ctx.theme.blockquote_fg);
                    for (b_i, b) in blocks.iter().enumerate() {
                        render_preview_block(ui, b, b_i == 0, ctx, view_state, events);
                    }
                });
            let r = resp.response.rect;
            let accent = if ctx.theme.is_dark() {
                Color32::from_rgb(0x60, 0xa5, 0xfa)
            } else {
                Color32::from_rgb(0x3b, 0x82, 0xf6)
            };
            ui.painter().vline(
                r.left() + 2.0,
                r.y_range(),
                Stroke::new(3.5_f32, blend_color(ctx.theme.blockquote_border, accent, 0.45)),
            );
            ui.add_space(12.0 * ctx.zoom);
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
            ui.add_space(8.0 * ctx.zoom);
        }

        PreviewBlock::Table {
            alignments,
            headers,
            rows,
        } => {
            render_markdown_table(ui, alignments, headers, rows, ctx, events);
            ui.add_space(14.0 * ctx.zoom);
        }

        PreviewBlock::Toc => {
            Frame::NONE
                .fill(ctx.theme.pre_bg)
                .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
                .corner_radius(8.0)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Table of Contents")
                            .font(proportional_font(base_fs * 0.96, true))
                            .color(ctx.theme.strong_color),
                    );
                    ui.add_space(6.0);
                    let min_lvl = ctx.outline.iter().map(|e| e.level).min().unwrap_or(1);
                    for entry in ctx.outline {
                        let indent = (entry.level.saturating_sub(min_lvl) as f32) * 16.0 * ctx.zoom;
                        ui.horizontal(|ui| {
                            ui.add_space(indent);
                            let link = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("•  {}", entry.title))
                                        .font(proportional_font(base_fs * 0.92, false))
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
            ui.add_space(14.0 * ctx.zoom);
        }

        PreviewBlock::HorizontalRule => {
            ui.add_space(10.0 * ctx.zoom);
            let rect = ui.available_rect_before_wrap();
            ui.painter().hline(
                rect.x_range(),
                rect.top(),
                Stroke::new(
                    2.2_f32,
                    blend_color(ctx.theme.hr_color, ctx.theme.background, 0.15),
                ),
            );
            ui.add_space(16.0 * ctx.zoom);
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
    let first_line_h = base_fs * 1.54;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0 * ctx.zoom;
        if let Some(task) = item.task {
            ui.add_space(4.0 * ctx.zoom);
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
            let col_w = if ordered { 24.0 * ctx.zoom } else { 18.0 * ctx.zoom };
            let (m_rect, _) = ui.allocate_exact_size(Vec2::new(col_w, first_line_h), Sense::hover());
            ui.painter().text(
                egui::pos2(m_rect.right() - 2.0, m_rect.center().y),
                egui::Align2::RIGHT_CENTER,
                marker,
                proportional_font(base_fs, ordered),
                if ordered {
                    ctx.theme.strong_color
                } else {
                    ctx.theme.blockquote_fg
                },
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
                    ui.add_space(4.0 * ctx.zoom);
                } else {
                    render_preview_block(ui, b, idx == 0, ctx, view_state, events);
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
    let mono_size = (ctx.theme.base_font_size * 0.88 * ctx.zoom).clamp(10.5, 28.0);
    let header_bg = blend_color(
        ctx.theme.pre_bg,
        if ctx.theme.is_dark() {
            Color32::WHITE
        } else {
            Color32::BLACK
        },
        0.045,
    );

    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(8.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Top code block header bar (language badge + vector Copy button)
            Frame::NONE
                .fill(header_bg)
                .corner_radius(egui::CornerRadius {
                    nw: 8,
                    ne: 8,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::symmetric(12, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let badge_text = accessory_label
                            .filter(|s| !s.is_empty())
                            .or(if language.is_empty() { None } else { Some(language) })
                            .unwrap_or("code");
                        ui.label(
                            RichText::new(badge_text.to_uppercase())
                                .font(monospace_font(mono_size * 0.78, true))
                                .color(ctx.theme.blockquote_fg),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if toolbar_icon_button(
                                ui,
                                VectorIcon::Copy,
                                Some("Copy"),
                                "Copy code block to clipboard",
                            )
                            .clicked()
                            {
                                events.push(PreviewEvent::CopyCode(code.to_string()));
                            }
                        });
                    });
                });

            let sep_rect = ui.available_rect_before_wrap();
            ui.painter().hline(
                sep_rect.x_range(),
                sep_rect.top(),
                Stroke::new(1.0_f32, ctx.theme.pre_border),
            );

            // Full unclipped multi-line syntax-highlighted body
            Frame::NONE
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = ui.available_width().max(120.0);
                    let line_h = Some(mono_size * 1.48);

                    if ctx.prefs.html_syntax_highlighting {
                        let lines = highlight_code_lines(
                            code,
                            language,
                            &ctx.prefs.html_highlighting_theme_name,
                            ctx.theme.is_dark(),
                        );
                        for (idx, line_spans) in lines.iter().enumerate() {
                            if idx > 0 {
                                let mut nl_fmt = TextFormat::simple(
                                    monospace_font(mono_size, false),
                                    ctx.theme.code_fg,
                                );
                                nl_fmt.line_height = line_h;
                                job.append("\n", 0.0, nl_fmt);
                            }
                            if ctx.prefs.html_line_numbers {
                                let mut ln_fmt = TextFormat::simple(
                                    monospace_font(mono_size, false),
                                    ctx.theme.blockquote_fg,
                                );
                                ln_fmt.line_height = line_h;
                                job.append(&format!("{:>3}  ", idx + 1), 0.0, ln_fmt);
                            }
                            for span in line_spans {
                                let mut fmt = TextFormat::simple(
                                    monospace_font(mono_size, span.bold),
                                    span.fg,
                                );
                                fmt.italics = span.italic;
                                fmt.line_height = line_h;
                                job.append(&span.text, 0.0, fmt);
                            }
                        }
                    } else {
                        for (idx, line) in code.lines().enumerate() {
                            if idx > 0 {
                                let mut nl_fmt = TextFormat::simple(
                                    monospace_font(mono_size, false),
                                    ctx.theme.code_fg,
                                );
                                nl_fmt.line_height = line_h;
                                job.append("\n", 0.0, nl_fmt);
                            }
                            if ctx.prefs.html_line_numbers {
                                let mut ln_fmt = TextFormat::simple(
                                    monospace_font(mono_size, false),
                                    ctx.theme.blockquote_fg,
                                );
                                ln_fmt.line_height = line_h;
                                job.append(&format!("{:>3}  ", idx + 1), 0.0, ln_fmt);
                            }
                            let mut fmt = TextFormat::simple(
                                monospace_font(mono_size, false),
                                ctx.theme.code_fg,
                            );
                            fmt.line_height = line_h;
                            job.append(line, 0.0, fmt);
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
    let title = match kind {
        DiagramKind::Mermaid => "MERMAID DIAGRAM",
        DiagramKind::Graphviz => "GRAPHVIZ DIAGRAM",
    };
    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .font(monospace_font(10.5 * ctx.zoom, true))
                    .color(ctx.theme.blockquote_fg),
            );
            ui.add_space(6.0);
            paint_diagram_in_ui(ui, kind, source, ctx.theme.is_dark(), ctx.zoom);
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
    let col_count = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);
    let base_fs = ctx.theme.base_font_size * 0.92 * ctx.zoom;
    let pad_x = (12.0 * ctx.zoom).round();
    let pad_y = (8.5 * ctx.zoom).round();
    let avail_w = ui.available_width().max(240.0);

    // 1. Measure natural single-line width and minimum comfortable width for every column
    let mut natural_col_w = vec![52.0 * ctx.zoom; col_count];
    let mut min_col_w = vec![52.0 * ctx.zoom; col_count];

    for (c_idx, h_cell) in headers.iter().enumerate() {
        let (nat, min_t) = measure_cell_width_bounds(ui, h_cell, base_fs, true, ctx.theme);
        natural_col_w[c_idx] = natural_col_w[c_idx].max(nat + pad_x * 2.0 + 4.0);
        // Give multi-word headers enough width (~160px) to wrap cleanly onto at most 2 lines
        let comfortable_hdr = nat.min((160.0 * ctx.zoom).max(min_t));
        min_col_w[c_idx] =
            min_col_w[c_idx].max(comfortable_hdr.min(190.0 * ctx.zoom) + pad_x * 2.0 + 4.0);
    }

    for row in rows {
        for (c_idx, b_cell) in row.iter().enumerate().take(col_count) {
            let (nat, min_t) = measure_cell_width_bounds(ui, b_cell, base_fs, false, ctx.theme);
            natural_col_w[c_idx] = natural_col_w[c_idx].max(nat + pad_x * 2.0 + 4.0);
            // Keep unbroken URL endpoints/identifiers up to ~310px on a single line whenever space permits
            min_col_w[c_idx] =
                min_col_w[c_idx].max(min_t.min(310.0 * ctx.zoom) + pad_x * 2.0 + 4.0);
        }
    }

    for c in 0..col_count {
        natural_col_w[c] = natural_col_w[c].max(min_col_w[c]);
    }

    // 2. Solve column widths (auto-layout matching CSS / GitHub table sizing)
    let sum_natural: f32 = natural_col_w.iter().sum();
    let sum_min: f32 = min_col_w.iter().sum();

    let col_widths: Vec<f32> = if sum_natural <= avail_w {
        if sum_natural >= avail_w * 0.68 {
            // Gently distribute remaining slack so wide tables fill the reading column cleanly
            let extra = avail_w - sum_natural;
            natural_col_w
                .iter()
                .map(|&w| w + extra * (w / sum_natural.max(1.0)))
                .collect()
        } else {
            // Compact 2-3 column tables keep their crisp natural content width (like GitHub2.css)
            natural_col_w
        }
    } else if sum_min <= avail_w {
        // Snug columns keep `min_col_w`; wrappable prose columns share the remaining width proportionally
        let extra = avail_w - sum_min;
        let flex_total: f32 = (0..col_count)
            .map(|c| (natural_col_w[c] - min_col_w[c]).max(0.0))
            .sum();
        if flex_total > 1.0 {
            (0..col_count)
                .map(|c| {
                    let flex = (natural_col_w[c] - min_col_w[c]).max(0.0);
                    min_col_w[c] + extra * (flex / flex_total)
                })
                .collect()
        } else {
            let scale = avail_w / sum_min.max(1.0);
            min_col_w.iter().map(|&w| w * scale).collect()
        }
    } else {
        // Ultra-wide table with many columns: preserve `min_col_w` and allow horizontal scrolling
        min_col_w
    };

    let total_table_w: f32 = col_widths.iter().sum();
    let mut col_x_offsets = Vec::with_capacity(col_count);
    let mut acc_x = 0.0_f32;
    for &cw in &col_widths {
        col_x_offsets.push(acc_x);
        acc_x += cw;
    }

    let needs_hscroll = total_table_w > avail_w + 2.0;
    if needs_hscroll {
        ScrollArea::horizontal()
            .id_salt(("md_table_hscroll", headers.len(), rows.len(), ui.next_auto_id()))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                paint_table_grid(
                    ui,
                    alignments,
                    headers,
                    rows,
                    &col_widths,
                    &col_x_offsets,
                    total_table_w,
                    base_fs,
                    pad_x,
                    pad_y,
                    ctx,
                    events,
                );
            });
    } else {
        paint_table_grid(
            ui,
            alignments,
            headers,
            rows,
            &col_widths,
            &col_x_offsets,
            total_table_w,
            base_fs,
            pad_x,
            pad_y,
            ctx,
            events,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_table_grid(
    ui: &mut Ui,
    alignments: &[TableAlign],
    headers: &[Vec<InlineSpan>],
    rows: &[Vec<Vec<InlineSpan>>],
    col_widths: &[f32],
    col_x_offsets: &[f32],
    total_table_w: f32,
    base_fs: f32,
    pad_x: f32,
    pad_y: f32,
    ctx: &PreviewRenderCtx<'_>,
    events: &mut Vec<PreviewEvent>,
) {
    let col_count = col_widths.len();
    let border_col = ctx.theme.table_border;
    let prev_item_spacing_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;

    // Measure header row height accurately across all wrapped header cells
    let header_h = measure_table_row_height(ui, headers, col_widths, base_fs, true, pad_x, pad_y, ctx.theme);
    let (header_rect, _) =
        ui.allocate_exact_size(Vec2::new(total_table_w, header_h), Sense::hover());

    ui.painter().rect_filled(
        header_rect,
        egui::CornerRadius {
            nw: 6,
            ne: 6,
            sw: if rows.is_empty() { 6 } else { 0 },
            se: if rows.is_empty() { 6 } else { 0 },
        },
        ctx.theme.table_header_bg,
    );

    // Paint vertical column dividers inside header
    for &ox in col_x_offsets.iter().skip(1) {
        let vx = header_rect.left() + ox;
        ui.painter()
            .vline(vx, header_rect.y_range(), Stroke::new(1.0_f32, border_col));
    }

    // Render header cell contents pinned to exact column rectangles (vertically centered like CSS `th`)
    for c_idx in 0..col_count {
        if let Some(cell) = headers.get(c_idx) {
            let inner_w = (col_widths[c_idx] - pad_x * 2.0).max(20.0);
            let cell_h = measure_single_cell_height(ui, cell, inner_w, base_fs, true, ctx.theme);
            let top_offset = ((header_h - cell_h) * 0.5).max(pad_y * 0.65);
            let cell_rect = egui::Rect::from_min_size(
                egui::pos2(
                    header_rect.left() + col_x_offsets[c_idx] + pad_x,
                    header_rect.top() + top_offset,
                ),
                Vec2::new(inner_w, (header_h - top_offset).max(base_fs)),
            );
            let align = to_egui_align(alignments.get(c_idx).copied());
            let mut cell_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(cell_rect)
                    .layout(Layout::top_down(align)),
            );
            render_inline_spans_flow(
                &mut cell_ui,
                cell,
                base_fs,
                ctx.theme.strong_color,
                true,
                ctx,
                events,
            );
        }
    }

    let mut table_bottom = header_rect.bottom();

    // Body rows
    for (r_idx, row) in rows.iter().enumerate() {
        let is_last = r_idx + 1 == rows.len();
        let row_h =
            measure_table_row_height(ui, row, col_widths, base_fs, false, pad_x, pad_y, ctx.theme);
        let (row_rect, _) =
            ui.allocate_exact_size(Vec2::new(total_table_w, row_h), Sense::hover());
        table_bottom = row_rect.bottom();

        let row_bg = if r_idx % 2 == 1 {
            ctx.theme.table_alt_row_bg
        } else {
            ctx.theme.background
        };
        ui.painter().rect_filled(
            row_rect,
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: if is_last { 6 } else { 0 },
                se: if is_last { 6 } else { 0 },
            },
            row_bg,
        );

        // Horizontal divider at top of body row
        ui.painter().hline(
            row_rect.x_range(),
            row_rect.top(),
            Stroke::new(
                if r_idx == 0 { 1.3_f32 } else { 1.0_f32 },
                border_col,
            ),
        );

        // Vertical column dividers across full row height
        for &ox in col_x_offsets.iter().skip(1) {
            let vx = row_rect.left() + ox;
            ui.painter()
                .vline(vx, row_rect.y_range(), Stroke::new(1.0_f32, border_col));
        }

        // Render each cell pinned to its exact column rectangle
        for c_idx in 0..col_count {
            if let Some(cell) = row.get(c_idx) {
                let inner_w = (col_widths[c_idx] - pad_x * 2.0).max(20.0);
                let cell_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        row_rect.left() + col_x_offsets[c_idx] + pad_x,
                        row_rect.top() + pad_y,
                    ),
                    Vec2::new(inner_w, (row_h - pad_y * 2.0).max(base_fs)),
                );
                let align = to_egui_align(alignments.get(c_idx).copied());
                let mut cell_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(cell_rect)
                        .layout(Layout::top_down(align)),
                );
                render_inline_spans_flow(
                    &mut cell_ui,
                    cell,
                    base_fs,
                    ctx.theme.text_color,
                    false,
                    ctx,
                    events,
                );
            }
        }
    }

    // Crisp outer rounded table border
    let full_table_rect = egui::Rect::from_min_max(
        header_rect.min,
        egui::pos2(header_rect.right(), table_bottom),
    );
    ui.painter().rect_stroke(
        full_table_rect,
        6.0,
        Stroke::new(1.0_f32, border_col),
        egui::StrokeKind::Inside,
    );

    ui.spacing_mut().item_spacing.y = prev_item_spacing_y;
}

fn measure_cell_width_bounds(
    ui: &Ui,
    spans: &[InlineSpan],
    font_size: f32,
    force_bold: bool,
    theme: &PreviewTheme,
) -> (f32, f32) {
    if spans.is_empty() {
        return (0.0, 0.0);
    }
    let mut single_line_job = LayoutJob::default();
    single_line_job.wrap.max_width = f32::INFINITY;
    append_spans_to_layout_job(
        &mut single_line_job,
        spans,
        font_size,
        theme.text_color,
        force_bold,
        theme,
    );
    let natural_w = ui.fonts(|f| f.layout_job(single_line_job)).size().x;

    // Measure widest individual whitespace-separated token for minimum comfortable column width
    let plain = spans_plain_label(spans);
    let longest_token = plain
        .split_whitespace()
        .max_by_key(|tok| tok.chars().count())
        .unwrap_or("");
    let is_code_heavy = spans.iter().any(|s| matches!(s, InlineSpan::Code(_)));
    let token_font = if is_code_heavy {
        monospace_font(font_size * 0.90, false)
    } else {
        proportional_font(font_size, force_bold)
    };
    let min_tok_w = if longest_token.is_empty() {
        0.0
    } else {
        ui.fonts(|f| {
            f.layout_no_wrap(longest_token.to_string(), token_font, theme.text_color)
                .size()
                .x
        }) + if is_code_heavy { 10.0 } else { 2.0 }
    };

    (natural_w, min_tok_w.min(natural_w))
}

fn measure_single_cell_height(
    ui: &Ui,
    spans: &[InlineSpan],
    inner_w: f32,
    font_size: f32,
    force_bold: bool,
    theme: &PreviewTheme,
) -> f32 {
    if spans.is_empty() {
        return font_size * 1.38;
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = inner_w;
    job.wrap.break_anywhere = false;
    append_spans_to_layout_job(
        &mut job,
        spans,
        font_size,
        theme.text_color,
        force_bold,
        theme,
    );
    ui.fonts(|f| f.layout_job(job)).size().y
}

#[allow(clippy::too_many_arguments)]
fn measure_table_row_height(
    ui: &Ui,
    cells: &[Vec<InlineSpan>],
    col_widths: &[f32],
    font_size: f32,
    force_bold: bool,
    pad_x: f32,
    pad_y: f32,
    theme: &PreviewTheme,
) -> f32 {
    let mut max_content_h = font_size * if force_bold { 1.38 } else { 1.48 };
    for (c_idx, &cw) in col_widths.iter().enumerate() {
        let Some(spans) = cells.get(c_idx) else {
            continue;
        };
        if spans.is_empty() {
            continue;
        }
        let inner_w = (cw - pad_x * 2.0).max(20.0);
        let h = measure_single_cell_height(ui, spans, inner_w, font_size, force_bold, theme);
        max_content_h = max_content_h.max(h + 2.0);
    }
    (max_content_h + pad_y * 2.0).ceil()
}

fn render_front_matter_card(
    ui: &mut Ui,
    entries: &[(String, FrontMatterValue)],
    ctx: &PreviewRenderCtx<'_>,
) {
    let fs = ctx.theme.base_font_size * 0.90 * ctx.zoom;
    let pill_bg = blend_color(
        ctx.theme.background,
        ctx.theme.link_color,
        if ctx.theme.is_dark() { 0.22 } else { 0.12 },
    );

    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.table_border))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::Grid::new(Id::new(("front_matter_kv_grid", entries.len(), ui.next_auto_id())))
                .num_columns(2)
                .spacing(Vec2::new(18.0, 7.0))
                .show(ui, |ui| {
                    for (k, v) in entries {
                        ui.label(
                            RichText::new(k)
                                .font(proportional_font(fs, true))
                                .color(ctx.theme.strong_color),
                        );
                        render_front_matter_value(ui, v, fs, pill_bg, ctx);
                        ui.end_row();
                    }
                });
        });
}

fn render_front_matter_value(
    ui: &mut Ui,
    val: &FrontMatterValue,
    fs: f32,
    pill_bg: Color32,
    ctx: &PreviewRenderCtx<'_>,
) {
    match val {
        FrontMatterValue::Scalar(s) => {
            ui.label(
                RichText::new(s)
                    .font(proportional_font(fs, false))
                    .color(ctx.theme.text_color),
            );
        }
        FrontMatterValue::List(items) => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for it in items {
                    if let FrontMatterValue::Scalar(tag) = it {
                        Frame::NONE
                            .fill(pill_bg)
                            .corner_radius(10.0)
                            .inner_margin(Margin::symmetric(9, 2))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tag)
                                            .font(proportional_font(fs * 0.90, true))
                                            .color(ctx.theme.link_color),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            });
                    } else {
                        render_front_matter_value(ui, it, fs, pill_bg, ctx);
                    }
                }
            });
        }
        FrontMatterValue::Map(sub) => {
            render_front_matter_card(ui, sub, ctx);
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
                    .font(proportional_font(fs, true))
                    .color(ctx.theme.blockquote_fg),
            );
            ui.vertical(|ui| {
                for (b_i, b) in entry.blocks.iter().enumerate() {
                    render_preview_block(ui, b, b_i == 0, ctx, view_state, events);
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
        append_spans_to_layout_job(
            &mut job,
            spans,
            font_size,
            base_color,
            force_bold,
            ctx.theme,
        );
        ui.label(job);
        return;
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().item_spacing.y = 4.0;
        for span in spans {
            match span {
                InlineSpan::Link { label, url, title } => {
                    let lbl = spans_plain_label(label);
                    let display = if lbl.is_empty() {
                        url.as_str()
                    } else {
                        lbl.as_str()
                    };
                    let rt = RichText::new(display)
                        .font(proportional_font(font_size, force_bold))
                        .color(ctx.theme.link_color)
                        .underline();
                    let resp = ui.add(egui::Label::new(rt).sense(Sense::click()));
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        events.push(PreviewEvent::HoverLink(url.clone()));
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
                                    .font(proportional_font(font_size * 0.78, true))
                                    .color(ctx.theme.link_color)
                                    .raised(),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_text(format!("Jump to footnote {number}"));
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        events.push(PreviewEvent::HoverLink(format!("#fn{number}")));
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

    if let Some(local_path) = resolved_local
        && let Ok(bytes) = std::fs::read(&local_path)
    {
        let uri = format!("bytes://{}", local_path.to_string_lossy().replace('\\', "/"));
        let max_w = ui.available_width().max(120.0);
        let img = egui::Image::from_bytes(uri, bytes)
            .max_width(max_w)
            .corner_radius(6.0);
        let resp = ui.add(img);
        if !title.is_empty() {
            resp.on_hover_text(title);
        }
        return;
    }

    Frame::NONE
        .fill(ctx.theme.pre_bg)
        .stroke(Stroke::new(1.0_f32, ctx.theme.pre_border))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            let label = if alt.is_empty() { url } else { alt };
            ui.label(
                RichText::new(format!("[Image: {label}]"))
                    .font(proportional_font(font_size * 0.88, false))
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
    let line_h = Some(if force_bold {
        font_size * 1.38
    } else {
        font_size * 1.54
    });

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
                let fg = if *highlight {
                    theme.mark_fg
                } else if force_bold {
                    base_color
                } else if *bold {
                    theme.strong_color
                } else {
                    base_color
                };
                let mut fmt = TextFormat {
                    font_id: proportional_font(sz, is_bold),
                    color: fg,
                    italics: *italic,
                    line_height: if *superscript { None } else { line_h },
                    valign: if *superscript { Align::TOP } else { Align::BOTTOM },
                    ..Default::default()
                };
                if *highlight {
                    fmt.background = theme.mark_bg;
                }
                if *underline {
                    fmt.underline = Stroke::new(1.1_f32, fg);
                }
                if *strikethrough {
                    fmt.strikethrough = Stroke::new(1.2_f32, fg);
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
                // Keep monospace family consistent (`CascadiaMono` at 0.90x) across paragraphs,
                // headings, and table headers; calibrate `line_height` for `force_bold` rows so
                // `epaint` aligns the monospace baseline flush with proportional Regular & Bold text,
                // and use non-breaking spaces (`\u{00A0}`) in the exact same FontId so left/right
                // pill padding merges into one full-height background rectangle and never wraps early.
                let code_lh = if force_bold {
                    Some(font_size * 0.90)
                } else {
                    None
                };
                let code_fg = if force_bold {
                    base_color
                } else {
                    theme.code_fg
                };
                let code_fmt = TextFormat {
                    font_id: monospace_font(font_size * 0.90, false),
                    color: code_fg,
                    background: theme.code_bg,
                    line_height: code_lh,
                    valign: Align::Center,
                    ..Default::default()
                };
                job.append("\u{00A0}", 0.0, code_fmt.clone());
                job.append(code, 0.0, code_fmt.clone());
                job.append("\u{00A0}", 0.0, code_fmt);
            }
            InlineSpan::MathInline(expr) => {
                let math_lh = if force_bold {
                    Some(font_size * 0.96)
                } else {
                    None
                };
                let fmt = TextFormat {
                    font_id: proportional_font(font_size * 0.96, false),
                    color: theme.strong_color,
                    background: blend_color(theme.background, theme.pre_bg, 0.72),
                    line_height: math_lh,
                    valign: Align::Center,
                    ..Default::default()
                };
                job.append("\u{00A0}", 0.0, fmt.clone());
                job.append(&format_tex_math(expr), 0.0, fmt.clone());
                job.append("\u{00A0}", 0.0, fmt);
            }
            InlineSpan::LineBreak => {
                let mut fmt =
                    TextFormat::simple(proportional_font(font_size, force_bold), base_color);
                fmt.line_height = line_h;
                job.append("\n", 0.0, fmt);
            }
            InlineSpan::Link { label, .. } => {
                append_spans_to_layout_job(
                    job,
                    label,
                    font_size,
                    theme.link_color,
                    force_bold,
                    theme,
                );
            }
            InlineSpan::Image { alt, .. } => {
                let mut fmt = TextFormat::simple(
                    proportional_font(font_size, false),
                    theme.blockquote_fg,
                );
                fmt.line_height = line_h;
                job.append(&format!("[Image: {alt}]"), 0.0, fmt);
            }
            InlineSpan::FootnoteRef { number, .. } => {
                let mut fmt = TextFormat::simple(
                    proportional_font(font_size * 0.75, true),
                    theme.link_color,
                );
                fmt.valign = Align::TOP;
                fmt.line_height = line_h;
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
