use egui::{
    Align2, Color32, CursorIcon, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2,
    vec2,
};

use crate::fonts::proportional_font;

/// Pure-Rust vector icons drawn with `egui::Painter` so UI chrome never suffers from
/// missing emoji/symbol glyphs on Windows, Linux, or macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorIcon {
    ShiftLeft,
    ShiftRight,
    BulletList,
    OrderedList,
    TaskCheck,
    Blockquote,
    InlineCode,
    Link,
    Image,
    Comment,
    CopyHtml,
    ExportPdf,
    Copy,
    Outline,
    LayoutSplit,
    ThemeToggle,
    Plus,
    Close,
    ChevronDown,
    EditorPen,
    PreviewEye,
    SettingsGear,
    TerminalPrompt,
}

pub fn paint_vector_icon(painter: &Painter, rect: Rect, icon: VectorIcon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.105).clamp(1.3, 2.0);
    let stroke = Stroke::new(sw, color);

    match icon {
        VectorIcon::ShiftLeft => {
            // Three horizontal lines + left arrow
            let x_r = c.x + s * 0.36;
            for (i, len) in [(-0.26, 0.70), (0.0, 0.42), (0.26, 0.70)] {
                let y = c.y + s * i;
                painter.line_segment([pos2(x_r - s * len, y), pos2(x_r, y)], stroke);
            }
            let ax = c.x - s * 0.36;
            painter.line_segment([pos2(ax + s * 0.16, c.y - s * 0.16), pos2(ax, c.y)], stroke);
            painter.line_segment([pos2(ax, c.y), pos2(ax + s * 0.16, c.y + s * 0.16)], stroke);
        }
        VectorIcon::ShiftRight => {
            let x_r = c.x + s * 0.36;
            for (i, len) in [(-0.26, 0.70), (0.0, 0.42), (0.26, 0.70)] {
                let y = c.y + s * i;
                painter.line_segment([pos2(x_r - s * len, y), pos2(x_r, y)], stroke);
            }
            let ax = c.x - s * 0.20;
            painter.line_segment([pos2(ax - s * 0.16, c.y - s * 0.16), pos2(ax, c.y)], stroke);
            painter.line_segment([pos2(ax, c.y), pos2(ax - s * 0.16, c.y + s * 0.16)], stroke);
        }
        VectorIcon::BulletList => {
            for dy in [-0.24_f32, 0.0, 0.24] {
                let y = c.y + s * dy;
                painter.circle_filled(pos2(c.x - s * 0.30, y), sw * 0.85, color);
                painter.line_segment([pos2(c.x - s * 0.12, y), pos2(c.x + s * 0.34, y)], stroke);
            }
        }
        VectorIcon::OrderedList => {
            for (idx, dy) in [(-0.24_f32, "1"), (0.0, "2"), (0.24, "3")].iter().enumerate() {
                let _ = idx;
                let y = c.y + s * dy.0;
                painter.text(
                    pos2(c.x - s * 0.30, y),
                    Align2::CENTER_CENTER,
                    dy.1,
                    proportional_font(s * 0.42, true),
                    color,
                );
                painter.line_segment([pos2(c.x - s * 0.10, y), pos2(c.x + s * 0.34, y)], stroke);
            }
        }
        VectorIcon::TaskCheck => {
            let box_r = Rect::from_center_size(c, Vec2::splat(s * 0.72));
            painter.rect_stroke(box_r, 3.0, stroke, egui::StrokeKind::Inside);
            let p1 = pos2(c.x - s * 0.18, c.y + s * 0.02);
            let p2 = pos2(c.x - s * 0.04, c.y + s * 0.16);
            let p3 = pos2(c.x + s * 0.21, c.y - s * 0.14);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
        }
        VectorIcon::Blockquote => {
            // Two crisp quotation bars + quote lines
            painter.line_segment(
                [pos2(c.x - s * 0.32, c.y - s * 0.28), pos2(c.x - s * 0.32, c.y + s * 0.28)],
                Stroke::new(sw * 1.6, color),
            );
            for (dy, w) in [(-0.20_f32, 0.48_f32), (0.0, 0.48), (0.20, 0.32)] {
                let y = c.y + s * dy;
                painter.line_segment(
                    [pos2(c.x - s * 0.14, y), pos2(c.x - s * 0.14 + s * w, y)],
                    stroke,
                );
            }
        }
        VectorIcon::InlineCode => {
            // `< >` chevrons
            let d = s * 0.20;
            let lx = c.x - s * 0.14;
            painter.line_segment([pos2(lx, c.y - d), pos2(lx - d, c.y)], stroke);
            painter.line_segment([pos2(lx - d, c.y), pos2(lx, c.y + d)], stroke);
            let rx = c.x + s * 0.14;
            painter.line_segment([pos2(rx, c.y - d), pos2(rx + d, c.y)], stroke);
            painter.line_segment([pos2(rx + d, c.y), pos2(rx, c.y + d)], stroke);
        }
        VectorIcon::Link => {
            let r1 = Rect::from_center_size(pos2(c.x - s * 0.14, c.y), vec2(s * 0.42, s * 0.32));
            let r2 = Rect::from_center_size(pos2(c.x + s * 0.14, c.y), vec2(s * 0.42, s * 0.32));
            painter.rect_stroke(r1, s * 0.16, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(r2, s * 0.16, stroke, egui::StrokeKind::Inside);
        }
        VectorIcon::Image => {
            let box_r = Rect::from_center_size(c, vec2(s * 0.78, s * 0.64));
            painter.rect_stroke(box_r, 2.5, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(
                pos2(box_r.left() + s * 0.22, box_r.top() + s * 0.20),
                s * 0.07,
                color,
            );
            let p1 = pos2(box_r.left() + 2.0, box_r.bottom() - 2.0);
            let p2 = pos2(c.x - s * 0.04, c.y + s * 0.02);
            let p3 = pos2(c.x + s * 0.12, c.y + s * 0.16);
            let p4 = pos2(c.x + s * 0.24, c.y + s * 0.04);
            let p5 = pos2(box_r.right() - 2.0, box_r.bottom() - 2.0);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
            painter.line_segment([p3, p4], stroke);
            painter.line_segment([p4, p5], stroke);
        }
        VectorIcon::Comment => {
            let bubble = Rect::from_center_size(pos2(c.x, c.y - s * 0.05), vec2(s * 0.76, s * 0.56));
            painter.rect_stroke(bubble, 3.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(bubble.left() + s * 0.18, bubble.bottom()),
                    pos2(bubble.left() + s * 0.10, bubble.bottom() + s * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(bubble.left() + s * 0.10, bubble.bottom() + s * 0.16),
                    pos2(bubble.left() + s * 0.34, bubble.bottom()),
                ],
                stroke,
            );
        }
        VectorIcon::CopyHtml | VectorIcon::Copy => {
            let back = Rect::from_center_size(
                pos2(c.x - s * 0.08, c.y - s * 0.08),
                vec2(s * 0.52, s * 0.58),
            );
            let front = Rect::from_center_size(
                pos2(c.x + s * 0.10, c.y + s * 0.10),
                vec2(s * 0.52, s * 0.58),
            );
            painter.rect_stroke(back, 2.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(front, 2.0, stroke, egui::StrokeKind::Inside);
        }
        VectorIcon::ExportPdf => {
            let page = Rect::from_center_size(c, vec2(s * 0.62, s * 0.78));
            painter.rect_stroke(page, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, c.y - s * 0.18), pos2(c.x, c.y + s * 0.18)], stroke);
            painter.line_segment(
                [pos2(c.x - s * 0.14, c.y + s * 0.04), pos2(c.x, c.y + s * 0.18)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x + s * 0.14, c.y + s * 0.04), pos2(c.x, c.y + s * 0.18)],
                stroke,
            );
        }
        VectorIcon::Outline => {
            painter.line_segment(
                [pos2(c.x - s * 0.34, c.y - s * 0.24), pos2(c.x + s * 0.34, c.y - s * 0.24)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.16, c.y), pos2(c.x + s * 0.34, c.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - s * 0.16, c.y + s * 0.24), pos2(c.x + s * 0.34, c.y + s * 0.24)],
                stroke,
            );
        }
        VectorIcon::LayoutSplit => {
            let outer = Rect::from_center_size(c, vec2(s * 0.76, s * 0.64));
            painter.rect_stroke(outer, 2.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, outer.top()), pos2(c.x, outer.bottom())], stroke);
        }
        VectorIcon::ThemeToggle => {
            painter.circle_stroke(c, s * 0.32, stroke);
            // Half-filled moon/contrast disc
            painter.add(egui::Shape::Circle(egui::epaint::CircleShape::filled(
                pos2(c.x + s * 0.08, c.y),
                s * 0.16,
                color,
            )));
        }
        VectorIcon::Plus => {
            let r = s * 0.28;
            painter.line_segment([pos2(c.x - r, c.y), pos2(c.x + r, c.y)], stroke);
            painter.line_segment([pos2(c.x, c.y - r), pos2(c.x, c.y + r)], stroke);
        }
        VectorIcon::Close => {
            let r = s * 0.24;
            painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([pos2(c.x + r, c.y - r), pos2(c.x - r, c.y + r)], stroke);
        }
        VectorIcon::ChevronDown => {
            let dx = s * 0.22;
            let dy = s * 0.12;
            painter.line_segment([pos2(c.x - dx, c.y - dy * 0.5), pos2(c.x, c.y + dy)], stroke);
            painter.line_segment([pos2(c.x, c.y + dy), pos2(c.x + dx, c.y - dy * 0.5)], stroke);
        }
        VectorIcon::EditorPen => {
            let p1 = pos2(c.x - s * 0.28, c.y + s * 0.28);
            let p2 = pos2(c.x + s * 0.22, c.y - s * 0.22);
            painter.line_segment([p1, p2], Stroke::new(sw * 1.35, color));
            painter.circle_filled(p1, sw * 0.8, color);
        }
        VectorIcon::PreviewEye => {
            let rx = s * 0.36;
            let ry = s * 0.20;
            let pts_top = [
                pos2(c.x - rx, c.y),
                pos2(c.x - rx * 0.45, c.y - ry),
                pos2(c.x + rx * 0.45, c.y - ry),
                pos2(c.x + rx, c.y),
                pos2(c.x + rx * 0.45, c.y + ry),
                pos2(c.x - rx * 0.45, c.y + ry),
                pos2(c.x - rx, c.y),
            ];
            for w in pts_top.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
            painter.circle_filled(c, s * 0.10, color);
        }
        VectorIcon::SettingsGear => {
            painter.circle_stroke(c, s * 0.22, stroke);
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::TAU / 6.0;
                let p_in = pos2(c.x + ang.cos() * s * 0.24, c.y + ang.sin() * s * 0.24);
                let p_out = pos2(c.x + ang.cos() * s * 0.36, c.y + ang.sin() * s * 0.36);
                painter.line_segment([p_in, p_out], stroke);
            }
        }
        VectorIcon::TerminalPrompt => {
            let box_r = Rect::from_center_size(c, vec2(s * 0.76, s * 0.62));
            painter.rect_stroke(box_r, 2.5, stroke, egui::StrokeKind::Inside);
            let px = c.x - s * 0.22;
            painter.line_segment([pos2(px, c.y - s * 0.12), pos2(px + s * 0.14, c.y)], stroke);
            painter.line_segment([pos2(px + s * 0.14, c.y), pos2(px, c.y + s * 0.12)], stroke);
            painter.line_segment(
                [pos2(c.x + s * 0.02, c.y + s * 0.12), pos2(c.x + s * 0.22, c.y + s * 0.12)],
                stroke,
            );
        }
    }
}

/// Sleek modern toolbar icon button with hover highlight, rounded corners, and tooltip.
pub fn toolbar_icon_button(
    ui: &mut Ui,
    icon: VectorIcon,
    label: Option<&str>,
    tooltip: &str,
) -> Response {
    let icon_sz = 15.0_f32;
    let pad_x = if label.is_some() { 9.0 } else { 7.0 };
    let text_galley = label.map(|text| {
        ui.painter().layout_no_wrap(
            text.to_string(),
            proportional_font(12.5, false),
            ui.visuals().widgets.inactive.fg_stroke.color,
        )
    });
    let text_w = text_galley.as_ref().map_or(0.0, |g| g.size().x + 5.0);
    let desired = vec2(icon_sz + text_w + pad_x * 2.0, 27.0);

    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, 6.0, visuals.bg_fill);
            ui.painter().rect_stroke(
                rect,
                6.0,
                visuals.bg_stroke,
                egui::StrokeKind::Inside,
            );
        }
        let fg = if resp.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, rect.center().y - icon_sz * 0.5),
            Vec2::splat(icon_sz),
        );
        paint_vector_icon(ui.painter(), icon_rect, icon, fg);

        if let Some(text) = label {
            ui.painter().text(
                pos2(icon_rect.right() + 5.0, rect.center().y),
                Align2::LEFT_CENTER,
                text,
                proportional_font(12.5, false),
                fg,
            );
        }
    }

    resp.on_hover_text(tooltip)
}

/// Sleek text/typographic toolbar button (`B`, `I`, `U`, `S`, `H1`, `H2`, `H3`).
pub fn toolbar_typo_button(
    ui: &mut Ui,
    text: &str,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    tooltip: &str,
) -> Response {
    let w = if text.len() >= 2 { 30.0 } else { 27.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 27.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&resp);
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 6.0, visuals.bg_fill);
            ui.painter()
                .rect_stroke(rect, 6.0, visuals.bg_stroke, egui::StrokeKind::Inside);
        }
        let fg = if resp.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        let mut job = egui::text::LayoutJob::default();
        let mut fmt = egui::text::TextFormat {
            font_id: proportional_font(13.0, bold),
            color: fg,
            italics: italic,
            ..Default::default()
        };
        if underline {
            fmt.underline = Stroke::new(1.2_f32, fg);
        }
        if strikethrough {
            fmt.strikethrough = Stroke::new(1.2_f32, fg);
        }
        job.append(text, 0.0, fmt);
        let galley = ui.fonts(|f| f.layout_job(job));
        let pos = pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(pos, galley, fg);
    }

    resp.on_hover_text(tooltip)
}
