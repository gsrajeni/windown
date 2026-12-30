use std::io::BufWriter;
use std::path::Path;

use printpdf::{BuiltinFont, Color, IndirectFontRef, Line, Mm, PdfDocument, PdfDocumentReference, PdfLayerReference, Point, Rgb};

use crate::diagrams::format_tex_math;
use crate::markdown::{
    DiagramKind, FrontMatterValue, InlineSpan, ListItemNode, PreviewBlock, parse_markdown,
};
use crate::preferences::Preferences;

const PAGE_W_MM: f32 = 210.0; // A4 width
const PAGE_H_MM: f32 = 297.0; // A4 height
const MARGIN_X_MM: f32 = 20.0;
const MARGIN_TOP_MM: f32 = 22.0;
const MARGIN_BOTTOM_MM: f32 = 20.0;
const CONTENT_W_MM: f32 = PAGE_W_MM - 2.0 * MARGIN_X_MM;

struct PdfFonts {
    regular: IndirectFontRef,
    bold: IndirectFontRef,
    italic: IndirectFontRef,
    bold_italic: IndirectFontRef,
    mono: IndirectFontRef,
}

struct PdfCursor {
    doc: PdfDocumentReference,
    fonts: PdfFonts,
    layer: PdfLayerReference,
    y_mm: f32,
    page_num: usize,
}

impl PdfCursor {
    fn new(title: &str) -> Result<Self, String> {
        let (doc, page1, layer1) =
            PdfDocument::new(title, Mm(PAGE_W_MM), Mm(PAGE_H_MM), "Content");
        let fonts = PdfFonts {
            regular: doc
                .add_builtin_font(BuiltinFont::Helvetica)
                .map_err(|e| e.to_string())?,
            bold: doc
                .add_builtin_font(BuiltinFont::HelveticaBold)
                .map_err(|e| e.to_string())?,
            italic: doc
                .add_builtin_font(BuiltinFont::HelveticaOblique)
                .map_err(|e| e.to_string())?,
            bold_italic: doc
                .add_builtin_font(BuiltinFont::HelveticaBoldOblique)
                .map_err(|e| e.to_string())?,
            mono: doc
                .add_builtin_font(BuiltinFont::Courier)
                .map_err(|e| e.to_string())?,
        };
        let layer = doc.get_page(page1).get_layer(layer1);
        let s = Self {
            doc,
            fonts,
            layer,
            y_mm: PAGE_H_MM - MARGIN_TOP_MM,
            page_num: 1,
        };
        s.draw_page_footer();
        Ok(s)
    }

    fn ensure_space(&mut self, needed_mm: f32) {
        if self.y_mm - needed_mm < MARGIN_BOTTOM_MM {
            self.page_num += 1;
            let (page, layer_idx) =
                self.doc
                    .add_page(Mm(PAGE_W_MM), Mm(PAGE_H_MM), "Content");
            self.layer = self.doc.get_page(page).get_layer(layer_idx);
            self.y_mm = PAGE_H_MM - MARGIN_TOP_MM;
            self.draw_page_footer();
        }
    }

    fn draw_page_footer(&self) {
        self.layer
            .set_fill_color(Color::Rgb(Rgb::new(0.55, 0.55, 0.55, None)));
        self.layer.use_text(
            format!("{}", self.page_num),
            9.0,
            Mm(PAGE_W_MM * 0.5 - 2.0),
            Mm(10.0),
            &self.fonts.regular,
        );
        self.layer
            .set_fill_color(Color::Rgb(Rgb::new(0.1, 0.12, 0.15, None)));
    }

    fn draw_hline(&self, x1: f32, x2: f32, y: f32, gray: f32, thickness_pt: f32) {
        let line = Line {
            points: vec![
                (Point::new(Mm(x1), Mm(y)), false),
                (Point::new(Mm(x2), Mm(y)), false),
            ],
            is_closed: false,
        };
        self.layer
            .set_outline_color(Color::Rgb(Rgb::new(gray, gray, gray, None)));
        self.layer.set_outline_thickness(thickness_pt);
        self.layer.add_line(line);
    }

    fn draw_vline(&self, x: f32, y_top: f32, y_bottom: f32, r: f32, g: f32, b: f32, thickness_pt: f32) {
        let line = Line {
            points: vec![
                (Point::new(Mm(x), Mm(y_top)), false),
                (Point::new(Mm(x), Mm(y_bottom)), false),
            ],
            is_closed: false,
        };
        self.layer
            .set_outline_color(Color::Rgb(Rgb::new(r, g, b, None)));
        self.layer.set_outline_thickness(thickness_pt);
        self.layer.add_line(line);
    }

    fn write_wrapped_text(
        &mut self,
        text: &str,
        font_pt: f32,
        indent_mm: f32,
        bold: bool,
        italic: bool,
        mono: bool,
        rgb: (f32, f32, f32),
    ) {
        let avail_mm = (CONTENT_W_MM - indent_mm).max(30.0);
        // Approximate character width in mm for Helvetica / Courier
        let char_w_mm = if mono {
            font_pt * 0.215
        } else {
            font_pt * 0.185
        };
        let max_chars = ((avail_mm / char_w_mm).floor() as usize).max(16);
        let line_h_mm = font_pt * 0.46;

        let font = if mono {
            self.fonts.mono.clone()
        } else {
            match (bold, italic) {
                (true, true) => self.fonts.bold_italic.clone(),
                (true, false) => self.fonts.bold.clone(),
                (false, true) => self.fonts.italic.clone(),
                (false, false) => self.fonts.regular.clone(),
            }
        };

        let safe_text = sanitize_pdf_winansi(text);
        for raw_line in safe_text.split('\n') {
            let wrapped = wrap_line_by_words(raw_line, max_chars, mono);
            for wline in wrapped {
                self.ensure_space(line_h_mm);
                self.layer
                    .set_fill_color(Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)));
                self.layer.use_text(
                    wline,
                    font_pt,
                    Mm(MARGIN_X_MM + indent_mm),
                    Mm(self.y_mm),
                    &font,
                );
                self.y_mm -= line_h_mm;
            }
        }
    }
}

/// Export a Markdown document directly to a multi-page vector PDF file (porting `File -> Export -> PDF…`).
pub fn export_markdown_to_pdf(
    markdown: &str,
    explicit_title: Option<&str>,
    prefs: &Preferences,
    output_path: &Path,
) -> Result<(), String> {
    let bytes = render_markdown_to_pdf_bytes(markdown, explicit_title, prefs)?;
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(output_path, bytes)
        .map_err(|e| format!("Failed writing PDF {}: {e}", output_path.display()))
}

pub fn render_markdown_to_pdf_bytes(
    markdown: &str,
    explicit_title: Option<&str>,
    prefs: &Preferences,
) -> Result<Vec<u8>, String> {
    let rendered = parse_markdown(markdown, prefs);
    let title = explicit_title
        .map(str::to_string)
        .or_else(|| rendered.title.clone())
        .unwrap_or_else(|| "WinDown Document".to_string());

    let mut cur = PdfCursor::new(&title)?;
    for block in &rendered.blocks {
        render_pdf_block(&mut cur, block, &rendered.outline, prefs, 0.0);
    }

    let mut buf = Vec::new();
    {
        let mut writer = BufWriter::new(&mut buf);
        cur.doc
            .save(&mut writer)
            .map_err(|e| format!("PDF serialization error: {e}"))?;
    }
    Ok(buf)
}

fn render_pdf_block(
    cur: &mut PdfCursor,
    block: &PreviewBlock,
    outline: &[crate::markdown::OutlineEntry],
    prefs: &Preferences,
    indent_mm: f32,
) {
    match block {
        PreviewBlock::FrontMatter(entries) => {
            cur.ensure_space(12.0);
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm + 3.0, 0.75, 0.6);
            for (k, v) in entries {
                let val_str = flatten_front_matter(v);
                cur.write_wrapped_text(
                    &format!("{k}: {val_str}"),
                    9.5,
                    indent_mm + 2.0,
                    false,
                    false,
                    true,
                    (0.25, 0.28, 0.34),
                );
            }
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm + 1.5, 0.75, 0.6);
            cur.y_mm -= 4.0;
        }
        PreviewBlock::Heading { level, spans, .. } => {
            let pt = match level {
                1 => 21.0,
                2 => 17.0,
                3 => 14.0,
                4 => 12.0,
                5 => 11.0,
                _ => 10.5,
            };
            cur.y_mm -= 3.0;
            cur.ensure_space(pt * 0.7);
            let txt = flatten_spans_for_pdf(spans);
            cur.write_wrapped_text(&txt, pt, indent_mm, true, false, false, (0.07, 0.09, 0.12));
            if *level <= 2 {
                cur.draw_hline(
                    MARGIN_X_MM + indent_mm,
                    MARGIN_X_MM + CONTENT_W_MM,
                    cur.y_mm + 1.5,
                    0.80,
                    0.5,
                );
            }
            cur.y_mm -= 2.5;
        }
        PreviewBlock::Paragraph(spans) => {
            let (bold, italic) = dominant_span_style(spans);
            let txt = flatten_spans_for_pdf(spans);
            cur.write_wrapped_text(&txt, 10.5, indent_mm, bold, italic, false, (0.13, 0.15, 0.18));
            cur.y_mm -= 2.5;
        }
        PreviewBlock::CodeBlock {
            language,
            accessory_label,
            code,
        } => {
            cur.y_mm -= 1.0;
            if let Some(badge) = accessory_label.as_deref().or(if language.is_empty() {
                None
            } else {
                Some(language.as_str())
            }) {
                cur.write_wrapped_text(
                    &format!("[{badge}]"),
                    8.5,
                    indent_mm + 3.0,
                    true,
                    false,
                    true,
                    (0.42, 0.46, 0.52),
                );
            }
            let y_top = cur.y_mm + 2.5;
            for (idx, line) in code.lines().enumerate() {
                let formatted = if prefs.html_line_numbers {
                    format!("{:>3} | {line}", idx + 1)
                } else {
                    line.to_string()
                };
                cur.write_wrapped_text(
                    &formatted,
                    9.0,
                    indent_mm + 4.0,
                    false,
                    false,
                    true,
                    (0.16, 0.19, 0.24),
                );
            }
            let y_bottom = cur.y_mm + 2.0;
            if y_top > y_bottom {
                cur.draw_vline(MARGIN_X_MM + indent_mm + 1.5, y_top, y_bottom, 0.72, 0.76, 0.82, 1.4);
            }
            cur.y_mm -= 3.0;
        }
        PreviewBlock::Diagram { kind, source } => {
            let label = match kind {
                DiagramKind::Mermaid => "Mermaid Diagram",
                DiagramKind::Graphviz => "Graphviz Diagram",
            };
            cur.write_wrapped_text(
                &format!("[{label}]"),
                9.0,
                indent_mm + 2.0,
                true,
                false,
                false,
                (0.15, 0.39, 0.92),
            );
            cur.write_wrapped_text(source, 8.8, indent_mm + 4.0, false, false, true, (0.25, 0.29, 0.35));
            cur.y_mm -= 3.0;
        }
        PreviewBlock::MathBlock(expr) => {
            let pretty = format_tex_math(expr);
            cur.write_wrapped_text(&pretty, 11.0, indent_mm + 8.0, false, true, false, (0.10, 0.15, 0.25));
            cur.y_mm -= 3.0;
        }
        PreviewBlock::BlockQuote(blocks) => {
            let y_top = cur.y_mm + 2.5;
            for b in blocks {
                render_pdf_block(cur, b, outline, prefs, indent_mm + 6.0);
            }
            let y_bottom = cur.y_mm + 3.0;
            if y_top > y_bottom {
                cur.draw_vline(MARGIN_X_MM + indent_mm + 2.0, y_top, y_bottom, 0.65, 0.70, 0.78, 2.0);
            }
            cur.y_mm -= 1.5;
        }
        PreviewBlock::List {
            ordered,
            start,
            items,
        } => {
            for (idx, item) in items.iter().enumerate() {
                render_pdf_list_item(
                    cur,
                    item,
                    *ordered,
                    *start + idx as u64,
                    outline,
                    prefs,
                    indent_mm,
                );
            }
            cur.y_mm -= 1.5;
        }
        PreviewBlock::Table { headers, rows, .. } => {
            let col_count = headers.len().max(1);
            let header_cells: Vec<String> = headers.iter().map(|c| flatten_spans_for_pdf(c)).collect();
            cur.ensure_space(10.0);
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm + 3.2, 0.65, 0.6);
            cur.write_wrapped_text(
                &format_pdf_table_row(&header_cells, col_count),
                9.2,
                indent_mm + 1.0,
                true,
                false,
                true,
                (0.08, 0.10, 0.14),
            );
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm + 2.4, 0.65, 0.6);
            for row in rows {
                let cells: Vec<String> = row.iter().map(|c| flatten_spans_for_pdf(c)).collect();
                cur.write_wrapped_text(
                    &format_pdf_table_row(&cells, col_count),
                    9.0,
                    indent_mm + 1.0,
                    false,
                    false,
                    true,
                    (0.16, 0.18, 0.22),
                );
            }
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm + 2.2, 0.75, 0.5);
            cur.y_mm -= 3.5;
        }
        PreviewBlock::Toc => {
            cur.write_wrapped_text("Table of Contents", 12.0, indent_mm, true, false, false, (0.1, 0.1, 0.15));
            let min_lvl = outline.iter().map(|o| o.level).min().unwrap_or(1);
            for item in outline {
                let sub_indent = indent_mm + ((item.level.saturating_sub(min_lvl)) as f32) * 5.0;
                cur.write_wrapped_text(
                    &format!("- {}", item.title),
                    9.8,
                    sub_indent,
                    false,
                    false,
                    false,
                    (0.15, 0.38, 0.78),
                );
            }
            cur.y_mm -= 3.0;
        }
        PreviewBlock::HorizontalRule => {
            cur.ensure_space(6.0);
            cur.draw_hline(MARGIN_X_MM + indent_mm, MARGIN_X_MM + CONTENT_W_MM, cur.y_mm, 0.72, 0.8);
            cur.y_mm -= 4.5;
        }
        PreviewBlock::FootnotesSection(entries) => {
            cur.y_mm -= 3.0;
            cur.draw_hline(MARGIN_X_MM, MARGIN_X_MM + CONTENT_W_MM * 0.4, cur.y_mm + 2.0, 0.72, 0.6);
            for entry in entries {
                let mut text_parts = Vec::new();
                for b in &entry.blocks {
                    if let PreviewBlock::Paragraph(spans) = b {
                        text_parts.push(flatten_spans_for_pdf(spans));
                    }
                }
                cur.write_wrapped_text(
                    &format!("[{}] {}", entry.number, text_parts.join(" ")),
                    9.0,
                    indent_mm,
                    false,
                    false,
                    false,
                    (0.32, 0.35, 0.40),
                );
            }
        }
    }
}

fn render_pdf_list_item(
    cur: &mut PdfCursor,
    item: &ListItemNode,
    ordered: bool,
    number: u64,
    outline: &[crate::markdown::OutlineEntry],
    prefs: &Preferences,
    indent_mm: f32,
) {
    let bullet = if let Some(task) = item.task {
        if task.checked { "[x] " } else { "[ ] " }.to_string()
    } else if ordered {
        format!("{number}. ")
    } else {
        "- ".to_string()
    };

    for (b_idx, block) in item.blocks.iter().enumerate() {
        if b_idx == 0
            && let PreviewBlock::Paragraph(spans) = block
        {
            let txt = format!("{bullet}{}", flatten_spans_for_pdf(spans));
            cur.write_wrapped_text(
                &txt,
                10.5,
                indent_mm + 3.0,
                false,
                false,
                false,
                (0.13, 0.15, 0.18),
            );
        } else {
            render_pdf_block(cur, block, outline, prefs, indent_mm + 6.0);
        }
    }
}

fn format_pdf_table_row(cells: &[String], col_count: usize) -> String {
    let col_w = (76usize / col_count.max(1)).max(10);
    let mut out = String::new();
    for i in 0..col_count {
        if i > 0 {
            out.push_str(" | ");
        }
        let val = cells.get(i).map_or("", String::as_str);
        if val.chars().count() > col_w {
            let t: String = val.chars().take(col_w - 1).collect();
            out.push_str(&t);
            out.push('.');
        } else {
            out.push_str(&format!("{val:<col_w$}"));
        }
    }
    out
}

fn flatten_front_matter(v: &FrontMatterValue) -> String {
    match v {
        FrontMatterValue::Scalar(s) => s.clone(),
        FrontMatterValue::List(items) => {
            let parts: Vec<String> = items.iter().map(flatten_front_matter).collect();
            format!("[{}]", parts.join(", "))
        }
        FrontMatterValue::Map(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, val)| format!("{k}: {}", flatten_front_matter(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn dominant_span_style(spans: &[InlineSpan]) -> (bool, bool) {
    let non_empty: Vec<&InlineSpan> = spans
        .iter()
        .filter(|s| !matches!(s, InlineSpan::Text { text, .. } if text.trim().is_empty()))
        .collect();
    if non_empty.is_empty() {
        return (false, false);
    }
    let all_bold = non_empty
        .iter()
        .all(|s| matches!(s, InlineSpan::Text { bold: true, .. }));
    let all_italic = non_empty
        .iter()
        .all(|s| matches!(s, InlineSpan::Text { italic: true, .. }));
    (all_bold, all_italic)
}

fn flatten_spans_for_pdf(spans: &[InlineSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        match span {
            InlineSpan::Text { text, quote, .. } => {
                if *quote {
                    out.push('"');
                    out.push_str(text);
                    out.push('"');
                } else {
                    out.push_str(text);
                }
            }
            InlineSpan::Code(c) => {
                out.push('`');
                out.push_str(c);
                out.push('`');
            }
            InlineSpan::MathInline(m) => out.push_str(&format_tex_math(m)),
            InlineSpan::Link { label, url, .. } => {
                let lbl = flatten_spans_for_pdf(label);
                if lbl == *url || url.is_empty() {
                    out.push_str(&lbl);
                } else {
                    out.push_str(&format!("{lbl} ({url})"));
                }
            }
            InlineSpan::Image { alt, url, .. } => {
                out.push_str(&format!("[Image: {alt} ({url})]"));
            }
            InlineSpan::FootnoteRef { number, .. } => {
                out.push_str(&format!("[{number}]"));
            }
            InlineSpan::LineBreak => out.push('\n'),
        }
    }
    out
}

/// Map common Unicode typographic/math symbols outside WinAnsi (CP1252) to clean readable
/// equivalents so standard built-in PDF fonts never display missing glyph boxes.
fn sanitize_pdf_winansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '“' | '”' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '—' => out.push_str("--"),
            '–' => out.push('-'),
            '…' => out.push_str("..."),
            '•' => out.push('*'),
            '→' => out.push_str("->"),
            '←' => out.push_str("<-"),
            '⇒' => out.push_str("=>"),
            '⇔' => out.push_str("<=>"),
            '≤' => out.push_str("<="),
            '≥' => out.push_str(">="),
            '≠' => out.push_str("!="),
            '≈' => out.push_str("~="),
            '∞' => out.push_str("inf"),
            '√' => out.push_str("sqrt"),
            '∑' => out.push_str("sum"),
            '∏' => out.push_str("prod"),
            '∫' => out.push_str("int"),
            'π' => out.push_str("pi"),
            'α' => out.push_str("alpha"),
            'β' => out.push_str("beta"),
            'γ' => out.push_str("gamma"),
            'δ' => out.push_str("delta"),
            'λ' => out.push_str("lambda"),
            'μ' => out.push_str("mu"),
            'σ' => out.push_str("sigma"),
            'θ' => out.push_str("theta"),
            'ω' => out.push_str("omega"),
            '²' => out.push_str("^2"),
            '³' => out.push_str("^3"),
            c if (c as u32) <= 0xFF => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_line_by_words(line: &str, max_chars: usize, preserve_leading_ws: bool) -> Vec<String> {
    if line.chars().count() <= max_chars {
        return vec![line.to_string()];
    }
    let leading: String = if preserve_leading_ws {
        line.chars().take_while(|c| *c == ' ').collect()
    } else {
        String::new()
    };

    let mut lines = Vec::new();
    let mut current = leading.clone();
    for word in line.split_whitespace() {
        let sep = if current.trim().is_empty() { "" } else { " " };
        if current.chars().count() + sep.len() + word.chars().count() > max_chars
            && !current.trim().is_empty()
        {
            lines.push(current);
            current = format!("{leading}{word}");
        } else {
            current.push_str(sep);
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_multipage_pdf_bytes() {
        let prefs = Preferences::default();
        let bytes = render_markdown_to_pdf_bytes(
            "---\ntitle: Test PDF\n---\n# Title\n\nParagraph with **bold** and $E = mc^2$.\n\n- [x] Task 1\n- [ ] Task 2\n\n```rust\nfn main() {}\n```\n",
            Some("Test PDF"),
            &prefs,
        )
        .expect("render pdf");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 500);
    }
}
