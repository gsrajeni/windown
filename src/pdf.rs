use std::fs;
use std::io::{BufWriter, Cursor};
use std::path::Path;

use ab_glyph::{Font, FontRef, ScaleFont};
use printpdf::path::{PaintMode, WindingOrder};
use printpdf::{
    Actions, BorderArray, BuiltinFont, Color, IndirectFontRef, Line, LinkAnnotation, Mm,
    PdfDocument, PdfDocumentReference, PdfLayerReference, Point, Polygon, Rect, Rgb,
};

use crate::diagrams::{PdfNodeShape, format_tex_math, layout_diagram_for_pdf};
use crate::markdown::{
    DiagramKind, FrontMatterValue, InlineSpan, ListItemNode, OutlineEntry, PreviewBlock,
    TableAlign, parse_markdown,
};
use crate::preferences::Preferences;
use crate::syntax::highlight_code_lines;

const PAGE_W_MM: f32 = 210.0; // A4 width
const PAGE_H_MM: f32 = 297.0; // A4 height
const MARGIN_X_MM: f32 = 18.0;
const MARGIN_TOP_MM: f32 = 20.0;
const MARGIN_BOTTOM_MM: f32 = 18.0;
const CONTENT_W_MM: f32 = PAGE_W_MM - 2.0 * MARGIN_X_MM;
const PT_TO_MM: f32 = 0.352_777_8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontVariant {
    Regular,
    Bold,
    Italic,
    BoldItalic,
    Mono,
    MonoBold,
}

struct LoadedFontFace {
    pdf_font: IndirectFontRef,
    ttf_bytes: Option<Vec<u8>>,
    is_mono: bool,
}

impl LoadedFontFace {
    fn has_glyph(&self, ch: char) -> bool {
        if let Some(bytes) = &self.ttf_bytes
            && let Ok(font) = FontRef::try_from_slice(bytes)
        {
            return font.glyph_id(ch).0 != 0;
        }
        // Builtin WinAnsi fallback covers printable ASCII + Latin-1
        let cp = ch as u32;
        (0x20..=0x7E).contains(&cp) || (0xA0..=0xFF).contains(&cp)
    }

    fn measure_mm(&self, text: &str, font_pt: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if let Some(bytes) = &self.ttf_bytes
            && let Ok(font) = FontRef::try_from_slice(bytes)
        {
            // In ab_glyph, px_scale for 1pt so units match PDF typographic points:
            // scale = font_pt * (units_per_em_height / units_per_em)
            let height_unscaled = font.height_unscaled();
            let upem = font.units_per_em().unwrap_or(1000.0);
            let scale = font_pt * (height_unscaled / upem);
            let scaled = font.as_scaled(scale);
            let mut prev = None;
            let mut total_pt = 0.0_f32;
            for ch in text.chars() {
                let gid = scaled.glyph_id(ch);
                if let Some(p) = prev {
                    total_pt += scaled.kern(p, gid);
                }
                total_pt += scaled.h_advance(gid);
                prev = Some(gid);
            }
            return total_pt * PT_TO_MM;
        }

        // Fallback character advance estimator for BuiltinFont
        let factor: f32 = text
            .chars()
            .map(|ch| {
                if self.is_mono {
                    0.60
                } else {
                    match ch {
                        ' ' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | 'i' | 'l' | 'I' => 0.28,
                        '(' | ')' | '[' | ']' | '{' | '}' | '-' | 'f' | 'j' | 'r' | 't' => 0.35,
                        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.78,
                        c if c.is_uppercase() => 0.66,
                        _ => 0.53,
                    }
                }
            })
            .sum();
        factor * font_pt * PT_TO_MM
    }

    /// Normalize characters unsupported by the active font into readable equivalents
    /// so `.notdef` tofu boxes or `?` never appear in exported PDFs.
    fn sanitize_text(&self, raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        for ch in raw.chars() {
            if ch == '\t' {
                out.push_str("    ");
                continue;
            }
            if self.has_glyph(ch) {
                out.push(ch);
                continue;
            }
            match ch {
                '⌘' => out.push_str("Cmd+"),
                '⇧' => out.push_str("Shift+"),
                '⌥' => out.push_str("Opt+"),
                '⌃' => out.push_str("Ctrl+"),
                '⏎' | '↵' => out.push_str("Enter"),
                '“' | '”' => out.push('"'),
                '‘' | '’' => out.push('\''),
                '—' => out.push_str("--"),
                '–' => out.push('-'),
                '…' => out.push_str("..."),
                '•' => out.push_str("* "),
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
                '₀' => out.push('0'),
                '₁' => out.push('1'),
                '₂' => out.push('2'),
                '₃' => out.push('3'),
                '₄' => out.push('4'),
                '²' => out.push_str("^2"),
                '³' => out.push_str("^3"),
                _ => {}
            }
        }
        out
    }
}

struct PdfFontSuite {
    regular: LoadedFontFace,
    bold: LoadedFontFace,
    italic: LoadedFontFace,
    bold_italic: LoadedFontFace,
    mono: LoadedFontFace,
    mono_bold: LoadedFontFace,
}

impl PdfFontSuite {
    fn load(doc: &PdfDocumentReference) -> Result<Self, String> {
        let regular = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\segoeui.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ],
            BuiltinFont::Helvetica,
            false,
        )?;
        let bold = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\segoeuib.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            ],
            BuiltinFont::HelveticaBold,
            false,
        )?;
        let italic = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\segoeuii.ttf",
                "/System/Library/Fonts/Supplemental/Arial Italic.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-RI.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationSans-Italic.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
            ],
            BuiltinFont::HelveticaOblique,
            false,
        )?;
        let bold_italic = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\segoeuiz.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-BI.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationSans-BoldItalic.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
            ],
            BuiltinFont::HelveticaBoldOblique,
            false,
        )?;
        let mono = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\consola.ttf",
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                "/System/Library/Fonts/Supplemental/Courier New.ttf",
                "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
                "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationMono-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            ],
            BuiltinFont::Courier,
            true,
        )?;
        let mono_bold = load_face(
            doc,
            &[
                r"C:\Windows\Fonts\consolab.ttf",
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                "/System/Library/Fonts/Supplemental/Courier New Bold.ttf",
                "/usr/share/fonts/truetype/ubuntu/UbuntuMono-B.ttf",
                "/usr/share/fonts/truetype/liberation2/LiberationMono-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
            ],
            BuiltinFont::CourierBold,
            true,
        )?;

        Ok(Self {
            regular,
            bold,
            italic,
            bold_italic,
            mono,
            mono_bold,
        })
    }

    fn get(&self, variant: FontVariant) -> &LoadedFontFace {
        match variant {
            FontVariant::Regular => &self.regular,
            FontVariant::Bold => &self.bold,
            FontVariant::Italic => &self.italic,
            FontVariant::BoldItalic => &self.bold_italic,
            FontVariant::Mono => &self.mono,
            FontVariant::MonoBold => &self.mono_bold,
        }
    }
}

fn load_face(
    doc: &PdfDocumentReference,
    candidates: &[&str],
    fallback: BuiltinFont,
    is_mono: bool,
) -> Result<LoadedFontFace, String> {
    for path_str in candidates {
        let p = Path::new(path_str);
        if !p.is_file() {
            continue;
        }
        if let Ok(bytes) = fs::read(p)
            && bytes.len() > 12
            && (&bytes[0..4] == [0x00, 0x01, 0x00, 0x00]
                || &bytes[0..4] == b"OTTO"
                || &bytes[0..4] == b"true")
            && FontRef::try_from_slice(&bytes).is_ok()
            && let Ok(pdf_font) = doc.add_external_font(Cursor::new(bytes.clone()))
        {
            return Ok(LoadedFontFace {
                pdf_font,
                ttf_bytes: Some(bytes),
                is_mono,
            });
        }
    }
    let pdf_font = doc.add_builtin_font(fallback).map_err(|e| e.to_string())?;
    Ok(LoadedFontFace {
        pdf_font,
        ttf_bytes: None,
        is_mono,
    })
}

// ---------------------------------------------------------------------------
// Rich Inline Span Layout & Word-Wrapping Engine
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct RichRun {
    text: String,
    variant: FontVariant,
    font_pt: f32,
    fg: (f32, f32, f32),
    bg: Option<(f32, f32, f32)>,
    underline: bool,
    strikethrough: bool,
    superscript: bool,
    link_url: Option<String>,
    pad_x_mm: f32,
    width_mm: f32,
}

#[derive(Clone, Default)]
struct PositionedLine {
    runs: Vec<RichRun>,
    total_width_mm: f32,
}

struct PdfWriter {
    doc: PdfDocumentReference,
    fonts: PdfFontSuite,
    layer: PdfLayerReference,
    doc_title: String,
    y_mm: f32,
    page_num: usize,
}

impl PdfWriter {
    fn new(title: &str) -> Result<Self, String> {
        let (doc, page1, layer1) = PdfDocument::new(title, Mm(PAGE_W_MM), Mm(PAGE_H_MM), "Content");
        let fonts = PdfFontSuite::load(&doc)?;
        let layer = doc.get_page(page1).get_layer(layer1);
        let s = Self {
            doc,
            fonts,
            layer,
            doc_title: title.to_string(),
            y_mm: PAGE_H_MM - MARGIN_TOP_MM,
            page_num: 1,
        };
        s.draw_running_footer();
        Ok(s)
    }

    fn new_page(&mut self) {
        self.page_num += 1;
        let (page, layer_idx) = self
            .doc
            .add_page(Mm(PAGE_W_MM), Mm(PAGE_H_MM), "Content");
        self.layer = self.doc.get_page(page).get_layer(layer_idx);
        self.y_mm = PAGE_H_MM - MARGIN_TOP_MM;
        self.draw_running_footer();
    }

    fn ensure_space(&mut self, needed_mm: f32) {
        if self.y_mm - needed_mm < MARGIN_BOTTOM_MM {
            self.new_page();
        }
    }

    fn draw_running_footer(&self) {
        self.draw_hline(MARGIN_X_MM, PAGE_W_MM - MARGIN_X_MM, 13.5, (0.88, 0.90, 0.93), 0.4);
        let face = self.fonts.get(FontVariant::Regular);
        let safe_title = face.sanitize_text(&self.doc_title);
        self.set_fill((0.52, 0.56, 0.63));
        self.layer
            .use_text(safe_title, 8.2, Mm(MARGIN_X_MM), Mm(9.6), &face.pdf_font);

        let page_str = format!("Page {}", self.page_num);
        let pw = face.measure_mm(&page_str, 8.2);
        self.layer.use_text(
            page_str,
            8.2,
            Mm(PAGE_W_MM - MARGIN_X_MM - pw),
            Mm(9.6),
            &face.pdf_font,
        );
    }

    fn set_fill(&self, (r, g, b): (f32, f32, f32)) {
        self.layer
            .set_fill_color(Color::Rgb(Rgb::new(r, g, b, None)));
    }

    fn set_stroke(&self, (r, g, b): (f32, f32, f32), thickness_pt: f32) {
        self.layer
            .set_outline_color(Color::Rgb(Rgb::new(r, g, b, None)));
        self.layer.set_outline_thickness(thickness_pt);
    }

    fn fill_rect(&self, x: f32, y_bottom: f32, w: f32, h: f32, rgb: (f32, f32, f32)) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.set_fill(rgb);
        self.layer.add_rect(
            Rect::new(Mm(x), Mm(y_bottom), Mm(x + w), Mm(y_bottom + h)).with_mode(PaintMode::Fill),
        );
    }

    fn stroke_rect(
        &self,
        x: f32,
        y_bottom: f32,
        w: f32,
        h: f32,
        rgb: (f32, f32, f32),
        thickness_pt: f32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.set_stroke(rgb, thickness_pt);
        self.layer.add_rect(
            Rect::new(Mm(x), Mm(y_bottom), Mm(x + w), Mm(y_bottom + h))
                .with_mode(PaintMode::Stroke),
        );
    }

    fn fill_and_stroke_rect(
        &self,
        x: f32,
        y_bottom: f32,
        w: f32,
        h: f32,
        fill_rgb: (f32, f32, f32),
        stroke_rgb: (f32, f32, f32),
        thickness_pt: f32,
    ) {
        self.fill_rect(x, y_bottom, w, h, fill_rgb);
        self.stroke_rect(x, y_bottom, w, h, stroke_rgb, thickness_pt);
    }

    fn draw_hline(&self, x1: f32, x2: f32, y: f32, rgb: (f32, f32, f32), thickness_pt: f32) {
        self.draw_segment((x1, y), (x2, y), rgb, thickness_pt);
    }

    fn draw_vline(&self, x: f32, y1: f32, y2: f32, rgb: (f32, f32, f32), thickness_pt: f32) {
        self.draw_segment((x, y1), (x, y2), rgb, thickness_pt);
    }

    fn draw_segment(
        &self,
        (x1, y1): (f32, f32),
        (x2, y2): (f32, f32),
        rgb: (f32, f32, f32),
        thickness_pt: f32,
    ) {
        self.set_stroke(rgb, thickness_pt);
        self.layer.add_line(Line {
            points: vec![
                (Point::new(Mm(x1), Mm(y1)), false),
                (Point::new(Mm(x2), Mm(y2)), false),
            ],
            is_closed: false,
        });
    }

    fn draw_dashed_segment(
        &self,
        (x1, y1): (f32, f32),
        (x2, y2): (f32, f32),
        rgb: (f32, f32, f32),
        thickness_pt: f32,
    ) {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.2 {
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let dash = 1.6_f32;
        let gap = 1.2_f32;
        let mut t = 0.0;
        while t < len {
            let te = (t + dash).min(len);
            self.draw_segment(
                (x1 + ux * t, y1 + uy * t),
                (x1 + ux * te, y1 + uy * te),
                rgb,
                thickness_pt,
            );
            t += dash + gap;
        }
    }

    fn draw_polygon(
        &self,
        pts_mm: &[(f32, f32)],
        fill: Option<(f32, f32, f32)>,
        stroke: Option<((f32, f32, f32), f32)>,
    ) {
        if pts_mm.len() < 3 {
            return;
        }
        let ring: Vec<(Point, bool)> = pts_mm
            .iter()
            .map(|&(x, y)| (Point::new(Mm(x), Mm(y)), false))
            .collect();
        let mode = match (fill, stroke) {
            (Some(f), Some((s, th))) => {
                self.set_fill(f);
                self.set_stroke(s, th);
                PaintMode::FillStroke
            }
            (Some(f), None) => {
                self.set_fill(f);
                PaintMode::Fill
            }
            (None, Some((s, th))) => {
                self.set_stroke(s, th);
                PaintMode::Stroke
            }
            (None, None) => return,
        };
        self.layer.add_polygon(Polygon {
            rings: vec![ring],
            mode,
            winding_order: WindingOrder::NonZero,
        });
    }

    /// Word-wrap `InlineSpan` items into `PositionedLine` rows constrained to `max_width_mm`.
    fn layout_spans(
        &self,
        spans: &[InlineSpan],
        base_pt: f32,
        base_fg: (f32, f32, f32),
        force_bold: bool,
        max_width_mm: f32,
    ) -> Vec<PositionedLine> {
        let mut lines: Vec<PositionedLine> = vec![PositionedLine::default()];
        let atoms = self.tokenize_spans_to_atoms(spans, base_pt, base_fg, force_bold);

        for atom in atoms {
            match atom {
                SpanAtom::HardBreak => {
                    lines.push(PositionedLine::default());
                }
                SpanAtom::Run(run) => {
                    let is_pure_space = run.bg.is_none() && run.text.chars().all(char::is_whitespace);
                    let cur = lines.last_mut().unwrap();
                    if is_pure_space && cur.runs.is_empty() {
                        continue;
                    }
                    if !cur.runs.is_empty() && cur.total_width_mm + run.width_mm > max_width_mm {
                        lines.push(PositionedLine::default());
                        if is_pure_space {
                            continue;
                        }
                    }
                    let cur = lines.last_mut().unwrap();
                    cur.total_width_mm += run.width_mm;
                    cur.runs.push(run);
                }
            }
        }

        // Trim trailing whitespace width from each line for accurate Center/Right alignment
        for line in &mut lines {
            while line
                .runs
                .last()
                .is_some_and(|r| r.bg.is_none() && r.text.chars().all(char::is_whitespace))
            {
                if let Some(removed) = line.runs.pop() {
                    line.total_width_mm = (line.total_width_mm - removed.width_mm).max(0.0);
                }
            }
        }

        if lines.is_empty() {
            lines.push(PositionedLine::default());
        }
        lines
    }

    fn tokenize_spans_to_atoms(
        &self,
        spans: &[InlineSpan],
        base_pt: f32,
        base_fg: (f32, f32, f32),
        force_bold: bool,
    ) -> Vec<SpanAtom> {
        let mut out = Vec::new();
        self.collect_atoms_recursive(spans, base_pt, base_fg, force_bold, None, &mut out);
        out
    }

    fn collect_atoms_recursive(
        &self,
        spans: &[InlineSpan],
        base_pt: f32,
        base_fg: (f32, f32, f32),
        force_bold: bool,
        active_link: Option<&str>,
        out: &mut Vec<SpanAtom>,
    ) {
        for span in spans {
            match span {
                InlineSpan::LineBreak => out.push(SpanAtom::HardBreak),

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
                    let is_bold = force_bold || *bold;
                    let variant = match (is_bold, *italic) {
                        (true, true) => FontVariant::BoldItalic,
                        (true, false) => FontVariant::Bold,
                        (false, true) => FontVariant::Italic,
                        (false, false) => FontVariant::Regular,
                    };
                    let pt = if *superscript { base_pt * 0.74 } else { base_pt };
                    let fg = if active_link.is_some() {
                        (0.145, 0.388, 0.922)
                    } else if is_bold && !force_bold {
                        (0.06, 0.09, 0.16)
                    } else {
                        base_fg
                    };
                    let bg = (*highlight).then_some((1.0, 0.94, 0.54));
                    let ul = *underline || active_link.is_some();
                    let full = if *quote {
                        format!("“{text}”")
                    } else {
                        text.clone()
                    };

                    let face = self.fonts.get(variant);
                    for piece in split_preserving_whitespace(&full) {
                        let clean = face.sanitize_text(piece);
                        if clean.is_empty() {
                            continue;
                        }
                        let pad = if bg.is_some() && !clean.trim().is_empty() {
                            0.8
                        } else {
                            0.0
                        };
                        let w = face.measure_mm(&clean, pt) + pad * 2.0;
                        out.push(SpanAtom::Run(RichRun {
                            text: clean,
                            variant,
                            font_pt: pt,
                            fg,
                            bg,
                            underline: ul,
                            strikethrough: *strikethrough,
                            superscript: *superscript,
                            link_url: active_link.map(str::to_string),
                            pad_x_mm: pad,
                            width_mm: w,
                        }));
                    }
                }

                InlineSpan::Code(code) => {
                    let pt = base_pt * 0.88;
                    let face = self.fonts.get(FontVariant::Mono);
                    let clean = face.sanitize_text(code);
                    if !clean.is_empty() {
                        let pad = 1.1;
                        let w = face.measure_mm(&clean, pt) + pad * 2.0;
                        out.push(SpanAtom::Run(RichRun {
                            text: clean,
                            variant: FontVariant::Mono,
                            font_pt: pt,
                            fg: (0.14, 0.18, 0.25),
                            bg: Some((0.93, 0.95, 0.97)),
                            underline: active_link.is_some(),
                            strikethrough: false,
                            superscript: false,
                            link_url: active_link.map(str::to_string),
                            pad_x_mm: pad,
                            width_mm: w,
                        }));
                    }
                }

                InlineSpan::MathInline(expr) => {
                    let pretty = format_tex_math(expr);
                    let face = self.fonts.get(FontVariant::Regular);
                    let clean = face.sanitize_text(&pretty);
                    if !clean.is_empty() {
                        let pad = 1.1;
                        let w = face.measure_mm(&clean, base_pt * 0.96) + pad * 2.0;
                        out.push(SpanAtom::Run(RichRun {
                            text: clean,
                            variant: FontVariant::Regular,
                            font_pt: base_pt * 0.96,
                            fg: (0.09, 0.14, 0.24),
                            bg: Some((0.94, 0.96, 0.98)),
                            underline: false,
                            strikethrough: false,
                            superscript: false,
                            link_url: None,
                            pad_x_mm: pad,
                            width_mm: w,
                        }));
                    }
                }

                InlineSpan::Link { label, url, .. } => {
                    if label.is_empty() {
                        let synthetic = [InlineSpan::Text {
                            text: url.clone(),
                            bold: false,
                            italic: false,
                            underline: true,
                            strikethrough: false,
                            highlight: false,
                            superscript: false,
                            quote: false,
                        }];
                        self.collect_atoms_recursive(
                            &synthetic,
                            base_pt,
                            (0.145, 0.388, 0.922),
                            force_bold,
                            Some(url),
                            out,
                        );
                    } else {
                        self.collect_atoms_recursive(
                            label,
                            base_pt,
                            (0.145, 0.388, 0.922),
                            force_bold,
                            Some(url),
                            out,
                        );
                    }
                }

                InlineSpan::Image { alt, url, .. } => {
                    let caption = if alt.is_empty() {
                        format!("[Image: {url}]")
                    } else {
                        format!("[Image: {alt}]")
                    };
                    let face = self.fonts.get(FontVariant::Italic);
                    let clean = face.sanitize_text(&caption);
                    let pad = 1.2;
                    let w = face.measure_mm(&clean, base_pt * 0.9) + pad * 2.0;
                    out.push(SpanAtom::Run(RichRun {
                        text: clean,
                        variant: FontVariant::Italic,
                        font_pt: base_pt * 0.9,
                        fg: (0.35, 0.40, 0.48),
                        bg: Some((0.95, 0.96, 0.98)),
                        underline: false,
                        strikethrough: false,
                        superscript: false,
                        link_url: None,
                        pad_x_mm: pad,
                        width_mm: w,
                    }));
                }

                InlineSpan::FootnoteRef { number, .. } => {
                    let pt = base_pt * 0.74;
                    let txt = format!("[{number}]");
                    let face = self.fonts.get(FontVariant::Bold);
                    let w = face.measure_mm(&txt, pt);
                    out.push(SpanAtom::Run(RichRun {
                        text: txt,
                        variant: FontVariant::Bold,
                        font_pt: pt,
                        fg: (0.145, 0.388, 0.922),
                        bg: None,
                        underline: false,
                        strikethrough: false,
                        superscript: true,
                        link_url: None,
                        pad_x_mm: 0.0,
                        width_mm: w,
                    }));
                }
            }
        }
    }

    /// Paint a single `PositionedLine` at baseline `(x_mm, baseline_y_mm)` with alignment inside `box_w_mm`.
    fn draw_positioned_line(
        &self,
        line: &PositionedLine,
        x_mm: f32,
        baseline_y_mm: f32,
        box_w_mm: f32,
        align: TableAlign,
    ) {
        let mut cursor_x = match align {
            TableAlign::Left => x_mm,
            TableAlign::Center => x_mm + ((box_w_mm - line.total_width_mm) * 0.5).max(0.0),
            TableAlign::Right => x_mm + (box_w_mm - line.total_width_mm).max(0.0),
        };

        for run in &line.runs {
            let font_h_mm = run.font_pt * PT_TO_MM;
            let y_base = if run.superscript {
                baseline_y_mm + font_h_mm * 0.42
            } else {
                baseline_y_mm
            };

            if let Some(bg_rgb) = run.bg {
                let pill_h = font_h_mm * 1.34;
                let pill_y = y_base - font_h_mm * 0.28;
                self.fill_rect(cursor_x, pill_y, run.width_mm, pill_h, bg_rgb);
            }

            let face = self.fonts.get(run.variant);
            self.set_fill(run.fg);
            self.layer.use_text(
                &run.text,
                run.font_pt,
                Mm(cursor_x + run.pad_x_mm),
                Mm(y_base),
                &face.pdf_font,
            );

            if run.underline {
                let uy = y_base - font_h_mm * 0.14;
                self.draw_hline(
                    cursor_x + run.pad_x_mm,
                    cursor_x + run.width_mm - run.pad_x_mm,
                    uy,
                    run.fg,
                    0.55,
                );
            }
            if run.strikethrough {
                let sy = y_base + font_h_mm * 0.30;
                self.draw_hline(
                    cursor_x + run.pad_x_mm,
                    cursor_x + run.width_mm - run.pad_x_mm,
                    sy,
                    run.fg,
                    0.65,
                );
            }

            if let Some(url) = &run.link_url
                && (url.starts_with("http://")
                    || url.starts_with("https://")
                    || url.starts_with("mailto:"))
            {
                let annot_rect = Rect::new(
                    Mm(cursor_x),
                    Mm(y_base - font_h_mm * 0.25),
                    Mm(cursor_x + run.width_mm),
                    Mm(y_base + font_h_mm * 1.05),
                );
                let _ = self.layer.add_link_annotation(LinkAnnotation::new(
                    annot_rect,
                    Some(BorderArray::Solid([0.0, 0.0, 0.0])),
                    None,
                    Actions::uri(url.clone()),
                    None,
                ));
            }

            cursor_x += run.width_mm;
        }
    }

    fn write_rich_lines(
        &mut self,
        lines: &[PositionedLine],
        indent_mm: f32,
        avail_w_mm: f32,
        line_h_mm: f32,
        align: TableAlign,
    ) {
        for line in lines {
            self.ensure_space(line_h_mm);
            let baseline = self.y_mm - line_h_mm * 0.74;
            self.draw_positioned_line(line, MARGIN_X_MM + indent_mm, baseline, avail_w_mm, align);
            self.y_mm -= line_h_mm;
        }
    }
}

enum SpanAtom {
    Run(RichRun),
    HardBreak,
}

fn split_preserving_whitespace(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut prev_ws: Option<bool> = None;
    for (idx, ch) in s.char_indices() {
        let ws = ch.is_whitespace();
        if let Some(p_ws) = prev_ws
            && p_ws != ws
        {
            parts.push(&s[start..idx]);
            start = idx;
        }
        prev_ws = Some(ws);
    }
    if start < s.len() {
        parts.push(&s[start..]);
    }
    parts
}

/// Export a Markdown document directly to a multi-page publication-grade vector PDF file.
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
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(output_path, bytes)
        .map_err(|e| format!("Failed writing PDF {}: {e}", output_path.display()))
}

pub fn render_markdown_to_pdf_bytes(
    markdown: &str,
    explicit_title: Option<&str>,
    prefs: &Preferences,
) -> Result<Vec<u8>, String> {
    let rendered = parse_markdown(markdown, prefs);
    let title = explicit_title
        .filter(|t| !t.trim().is_empty())
        .map(str::to_string)
        .or_else(|| rendered.title.clone())
        .unwrap_or_else(|| "WinDown Document".to_string());

    let mut w = PdfWriter::new(&title)?;
    for (idx, block) in rendered.blocks.iter().enumerate() {
        render_pdf_block(&mut w, block, idx == 0, &rendered.outline, prefs, 0.0);
    }

    let mut buf = Vec::new();
    {
        let mut writer = BufWriter::new(&mut buf);
        w.doc
            .save(&mut writer)
            .map_err(|e| format!("PDF serialization error: {e}"))?;
    }
    Ok(buf)
}

// ---------------------------------------------------------------------------
// Block-Level Publication PDF Renderers
// ---------------------------------------------------------------------------

fn render_pdf_block(
    w: &mut PdfWriter,
    block: &PreviewBlock,
    is_first: bool,
    outline: &[OutlineEntry],
    prefs: &Preferences,
    indent_mm: f32,
) {
    let avail_w = (CONTENT_W_MM - indent_mm).max(40.0);

    match block {
        PreviewBlock::FrontMatter(entries) => {
            render_pdf_front_matter(w, entries, indent_mm, avail_w);
            w.y_mm -= 4.5;
        }

        PreviewBlock::Heading { level, spans, .. } => {
            let (pt, top_gap, bottom_gap) = match level {
                1 => (21.0, if is_first { 0.0 } else { 5.5 }, 3.0),
                2 => (16.5, if is_first { 0.0 } else { 4.8 }, 2.6),
                3 => (13.5, if is_first { 0.0 } else { 3.6 }, 1.8),
                4 => (11.8, 3.0, 1.4),
                5 => (10.8, 2.5, 1.2),
                _ => (10.2, 2.2, 1.2),
            };
            let h_color = if *level == 6 {
                (0.35, 0.39, 0.44)
            } else {
                (0.06, 0.09, 0.16)
            };
            let line_h = pt * PT_TO_MM * 1.38;
            w.y_mm -= top_gap;
            let lines = w.layout_spans(spans, pt, h_color, true, avail_w);
            let total_h = (lines.len() as f32) * line_h + 6.0;
            w.ensure_space(total_h);
            w.write_rich_lines(&lines, indent_mm, avail_w, line_h, TableAlign::Left);

            if *level <= 2 {
                w.y_mm -= 1.0;
                w.draw_hline(
                    MARGIN_X_MM + indent_mm,
                    MARGIN_X_MM + indent_mm + avail_w,
                    w.y_mm,
                    (0.84, 0.87, 0.91),
                    0.6,
                );
                w.y_mm -= bottom_gap;
            } else {
                w.y_mm -= bottom_gap;
            }
        }

        PreviewBlock::Paragraph(spans) => {
            let pt = 10.4;
            let line_h = pt * PT_TO_MM * 1.54;
            let lines = w.layout_spans(spans, pt, (0.14, 0.16, 0.20), false, avail_w);
            w.write_rich_lines(&lines, indent_mm, avail_w, line_h, TableAlign::Left);
            w.y_mm -= 2.8;
        }

        PreviewBlock::CodeBlock {
            language,
            accessory_label,
            code,
        } => {
            render_pdf_code_card(
                w,
                language,
                accessory_label.as_deref(),
                code,
                prefs,
                indent_mm,
                avail_w,
            );
            w.y_mm -= 4.0;
        }

        PreviewBlock::Diagram { kind, source } => {
            render_pdf_vector_diagram(w, *kind, source, indent_mm, avail_w);
            w.y_mm -= 4.5;
        }

        PreviewBlock::MathBlock(expr) => {
            let pretty = format_tex_math(expr);
            let clean = w.fonts.get(FontVariant::Italic).sanitize_text(&pretty);
            let math_lines: Vec<&str> = clean.lines().collect();
            let line_h = 5.8;
            let card_h = (math_lines.len().max(1) as f32) * line_h + 6.0;
            w.ensure_space(card_h + 2.0);
            let x = MARGIN_X_MM + indent_mm;
            let y_bottom = w.y_mm - card_h;
            w.fill_and_stroke_rect(
                x,
                y_bottom,
                avail_w,
                card_h,
                (0.965, 0.975, 0.988),
                (0.84, 0.87, 0.91),
                0.55,
            );
            let mut cy = w.y_mm - 4.8;
            for ml in math_lines {
                let tw = w.fonts.get(FontVariant::Italic).measure_mm(ml, 11.5);
                let tx = x + ((avail_w - tw) * 0.5).max(4.0);
                w.set_fill((0.08, 0.12, 0.20));
                let pdf_font = w.fonts.get(FontVariant::Italic).pdf_font.clone();
                w.layer.use_text(ml, 11.5, Mm(tx), Mm(cy), &pdf_font);
                cy -= line_h;
            }
            w.y_mm = y_bottom - 4.0;
        }

        PreviewBlock::BlockQuote(blocks) => {
            render_pdf_blockquote(w, blocks, outline, prefs, indent_mm, avail_w);
            w.y_mm -= 3.5;
        }

        PreviewBlock::List {
            ordered,
            start,
            items,
        } => {
            for (idx, item) in items.iter().enumerate() {
                render_pdf_list_item(
                    w,
                    item,
                    *ordered,
                    *start + idx as u64,
                    outline,
                    prefs,
                    indent_mm,
                );
            }
            w.y_mm -= 2.0;
        }

        PreviewBlock::Table {
            alignments,
            headers,
            rows,
        } => {
            render_pdf_table(w, alignments, headers, rows, indent_mm, avail_w);
            w.y_mm -= 4.5;
        }

        PreviewBlock::Toc => {
            if !outline.is_empty() {
                let row_h = 5.0;
                let card_h = 9.0 + (outline.len() as f32) * row_h + 3.0;
                w.ensure_space(card_h.min(60.0));
                let x = MARGIN_X_MM + indent_mm;
                if w.y_mm - card_h >= MARGIN_BOTTOM_MM {
                    w.fill_and_stroke_rect(
                        x,
                        w.y_mm - card_h,
                        avail_w,
                        card_h,
                        (0.97, 0.98, 0.99),
                        (0.84, 0.87, 0.91),
                        0.55,
                    );
                }
                let bold_f = w.fonts.get(FontVariant::Bold);
                w.set_fill((0.08, 0.11, 0.18));
                w.layer.use_text(
                    "Table of Contents",
                    10.8,
                    Mm(x + 4.5),
                    Mm(w.y_mm - 6.2),
                    &bold_f.pdf_font,
                );
                w.y_mm -= 9.0;

                let min_lvl = outline.iter().map(|o| o.level).min().unwrap_or(1);
                for item in outline {
                    w.ensure_space(row_h);
                    let sub_x = x + 5.0 + ((item.level.saturating_sub(min_lvl)) as f32) * 5.0;
                    let bullet = w
                        .fonts
                        .get(FontVariant::Regular)
                        .sanitize_text(&format!("•  {}", item.title));
                    let pdf_font = w.fonts.get(FontVariant::Regular).pdf_font.clone();
                    w.set_fill((0.145, 0.388, 0.922));
                    w.layer
                        .use_text(bullet, 9.6, Mm(sub_x), Mm(w.y_mm - 3.6), &pdf_font);
                    w.y_mm -= row_h;
                }
                w.y_mm -= 5.5;
            }
        }

        PreviewBlock::HorizontalRule => {
            w.ensure_space(6.0);
            w.y_mm -= 2.0;
            w.draw_hline(
                MARGIN_X_MM + indent_mm,
                MARGIN_X_MM + indent_mm + avail_w,
                w.y_mm,
                (0.80, 0.84, 0.89),
                0.75,
            );
            w.y_mm -= 4.0;
        }

        PreviewBlock::FootnotesSection(entries) => {
            w.y_mm -= 3.0;
            w.ensure_space(10.0);
            w.draw_hline(
                MARGIN_X_MM,
                MARGIN_X_MM + CONTENT_W_MM * 0.38,
                w.y_mm,
                (0.78, 0.82, 0.88),
                0.6,
            );
            w.y_mm -= 3.0;
            for entry in entries {
                let mut combined = vec![InlineSpan::Text {
                    text: format!("{}. ", entry.number),
                    bold: true,
                    italic: false,
                    underline: false,
                    strikethrough: false,
                    highlight: false,
                    superscript: false,
                    quote: false,
                }];
                for b in &entry.blocks {
                    if let PreviewBlock::Paragraph(sp) = b {
                        combined.extend(sp.clone());
                    }
                }
                let pt = 8.8;
                let lh = pt * PT_TO_MM * 1.45;
                let lines = w.layout_spans(&combined, pt, (0.34, 0.38, 0.45), false, avail_w);
                w.write_rich_lines(&lines, indent_mm, avail_w, lh, TableAlign::Left);
                w.y_mm -= 1.2;
            }
        }
    }
}

fn render_pdf_front_matter(
    w: &mut PdfWriter,
    entries: &[(String, FrontMatterValue)],
    indent_mm: f32,
    avail_w: f32,
) {
    let row_h = 6.2_f32;
    let pad_y = 3.2_f32;
    let card_h = pad_y * 2.0 + (entries.len() as f32) * row_h;
    w.ensure_space(card_h + 2.0);

    let x = MARGIN_X_MM + indent_mm;
    let y_bottom = w.y_mm - card_h;
    w.fill_and_stroke_rect(
        x,
        y_bottom,
        avail_w,
        card_h,
        (0.97, 0.98, 0.992),
        (0.84, 0.87, 0.91),
        0.55,
    );

    let key_face = w.fonts.get(FontVariant::Bold);
    let val_face = w.fonts.get(FontVariant::Regular);
    let key_col_w = 26.0_f32;

    for (idx, (k, val)) in entries.iter().enumerate() {
        let baseline = w.y_mm - pad_y - (idx as f32) * row_h - 4.3;
        let clean_k = key_face.sanitize_text(k);
        w.set_fill((0.09, 0.12, 0.18));
        w.layer
            .use_text(clean_k, 9.2, Mm(x + 4.5), Mm(baseline), &key_face.pdf_font);

        let vx = x + 4.5 + key_col_w;
        match val {
            FrontMatterValue::Scalar(s) => {
                let cs = val_face.sanitize_text(s);
                w.set_fill((0.18, 0.22, 0.28));
                w.layer
                    .use_text(cs, 9.2, Mm(vx), Mm(baseline), &val_face.pdf_font);
            }
            FrontMatterValue::List(items) => {
                let mut cx = vx;
                for it in items {
                    let tag = flatten_fm_scalar(it);
                    let clean_tag = key_face.sanitize_text(&tag);
                    let tw = key_face.measure_mm(&clean_tag, 8.2);
                    let pill_w = tw + 4.4;
                    if cx + pill_w > x + avail_w - 4.0 {
                        break;
                    }
                    w.fill_rect(cx, baseline - 1.1, pill_w, 4.6, (0.87, 0.92, 0.99));
                    w.set_fill((0.145, 0.388, 0.922));
                    w.layer.use_text(
                        clean_tag,
                        8.2,
                        Mm(cx + 2.2),
                        Mm(baseline),
                        &key_face.pdf_font,
                    );
                    cx += pill_w + 2.2;
                }
            }
            FrontMatterValue::Map(_) => {
                let cs = val_face.sanitize_text(&flatten_fm_scalar(val));
                w.set_fill((0.18, 0.22, 0.28));
                w.layer
                    .use_text(cs, 9.0, Mm(vx), Mm(baseline), &val_face.pdf_font);
            }
        }
    }

    w.y_mm = y_bottom;
}

fn flatten_fm_scalar(v: &FrontMatterValue) -> String {
    match v {
        FrontMatterValue::Scalar(s) => s.clone(),
        FrontMatterValue::List(list) => list
            .iter()
            .map(flatten_fm_scalar)
            .collect::<Vec<_>>()
            .join(", "),
        FrontMatterValue::Map(entries) => entries
            .iter()
            .map(|(k, val)| format!("{k}: {}", flatten_fm_scalar(val)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn render_pdf_blockquote(
    w: &mut PdfWriter,
    blocks: &[PreviewBlock],
    outline: &[OutlineEntry],
    prefs: &Preferences,
    indent_mm: f32,
    avail_w: f32,
) {
    // Fast path for single/multi paragraph quotes: pre-measure height so we can paint a soft shaded card + blue accent bar
    let all_paragraphs = blocks
        .iter()
        .all(|b| matches!(b, PreviewBlock::Paragraph(_)));
    if all_paragraphs {
        let pt = 10.2;
        let lh = pt * PT_TO_MM * 1.50;
        let inner_w = (avail_w - 11.0).max(30.0);
        let mut para_lines = Vec::new();
        let mut total_lines = 0usize;
        for b in blocks {
            if let PreviewBlock::Paragraph(spans) = b {
                let lines = w.layout_spans(spans, pt, (0.26, 0.31, 0.39), false, inner_w);
                total_lines += lines.len();
                para_lines.push(lines);
            }
        }
        let gaps = (para_lines.len().saturating_sub(1) as f32) * 2.0;
        let card_h = (total_lines as f32) * lh + gaps + 5.0;
        w.ensure_space(card_h);

        let x = MARGIN_X_MM + indent_mm;
        let y_bottom = w.y_mm - card_h;
        w.fill_rect(x, y_bottom, avail_w, card_h, (0.968, 0.976, 0.988));
        w.fill_rect(x, y_bottom, 1.2, card_h, (0.23, 0.51, 0.96));

        w.y_mm -= 2.4;
        for (p_i, lines) in para_lines.iter().enumerate() {
            if p_i > 0 {
                w.y_mm -= 2.0;
            }
            w.write_rich_lines(lines, indent_mm + 6.0, inner_w, lh, TableAlign::Left);
        }
        w.y_mm = y_bottom;
    } else {
        let y_top = w.y_mm;
        let start_page = w.page_num;
        for (i, b) in blocks.iter().enumerate() {
            render_pdf_block(w, b, i == 0, outline, prefs, indent_mm + 6.5);
        }
        if w.page_num == start_page && y_top > w.y_mm {
            w.fill_rect(
                MARGIN_X_MM + indent_mm,
                w.y_mm + 1.5,
                1.2,
                y_top - w.y_mm - 1.5,
                (0.23, 0.51, 0.96),
            );
        }
    }
}

fn render_pdf_list_item(
    w: &mut PdfWriter,
    item: &ListItemNode,
    ordered: bool,
    number: u64,
    outline: &[OutlineEntry],
    prefs: &Preferences,
    indent_mm: f32,
) {
    let pt = 10.4;
    let lh = pt * PT_TO_MM * 1.52;
    let item_indent = indent_mm + 6.5;
    let avail_w = (CONTENT_W_MM - item_indent).max(30.0);
    let marker_x = MARGIN_X_MM + indent_mm + 1.0;

    for (b_idx, block) in item.blocks.iter().enumerate() {
        if b_idx == 0
            && let PreviewBlock::Paragraph(spans) = block
        {
            let lines = w.layout_spans(spans, pt, (0.14, 0.16, 0.20), false, avail_w);
            w.ensure_space(lh);

            // Draw vector checkbox, numbered marker, or crisp filled bullet disc on line 1
            let first_base = w.y_mm - lh * 0.74;
            if let Some(task) = item.task {
                let box_sz = 3.5_f32;
                let bx = marker_x;
                let by = first_base - 0.35;
                if task.checked {
                    w.fill_rect(bx, by, box_sz, box_sz, (0.145, 0.388, 0.922));
                    // Crisp white vector checkmark
                    w.draw_segment(
                        (bx + 0.75, by + 1.75),
                        (bx + 1.50, by + 0.90),
                        (1.0, 1.0, 1.0),
                        1.0,
                    );
                    w.draw_segment(
                        (bx + 1.50, by + 0.90),
                        (bx + 2.80, by + 2.65),
                        (1.0, 1.0, 1.0),
                        1.0,
                    );
                } else {
                    w.fill_and_stroke_rect(
                        bx,
                        by,
                        box_sz,
                        box_sz,
                        (1.0, 1.0, 1.0),
                        (0.60, 0.65, 0.72),
                        0.65,
                    );
                }
            } else if ordered {
                let face = w.fonts.get(FontVariant::Bold);
                w.set_fill((0.32, 0.37, 0.45));
                w.layer.use_text(
                    format!("{number}."),
                    9.8,
                    Mm(marker_x),
                    Mm(first_base),
                    &face.pdf_font,
                );
            } else {
                // Vector bullet dot
                let cx = marker_x + 1.6;
                let cy = first_base + 1.25;
                w.fill_rect(cx - 0.65, cy - 0.65, 1.3, 1.3, (0.35, 0.41, 0.50));
            }

            w.write_rich_lines(&lines, item_indent, avail_w, lh, TableAlign::Left);
            w.y_mm -= 0.9;
        } else {
            render_pdf_block(w, block, b_idx == 0, outline, prefs, item_indent);
        }
    }
}

fn render_pdf_code_card(
    w: &mut PdfWriter,
    language: &str,
    accessory_label: Option<&str>,
    code: &str,
    prefs: &Preferences,
    indent_mm: f32,
    avail_w: f32,
) {
    let mono_pt = 8.9_f32;
    let line_h = 4.5_f32;
    let pad_x = 4.0_f32;
    let pad_y = 3.0_f32;
    let max_code_w = (avail_w - pad_x * 2.0).max(30.0);

    let badge = accessory_label
        .filter(|s| !s.is_empty())
        .or(if language.is_empty() { None } else { Some(language) });
    let header_h = if badge.is_some() { 6.2_f32 } else { 0.0 };

    // Highlight and wrap long code lines to fit inside the card cleanly
    let raw_highlighted = if prefs.html_syntax_highlighting {
        highlight_code_lines(code, language, &prefs.html_highlighting_theme_name, false)
    } else {
        code.lines()
            .map(|l| {
                vec![crate::syntax::HighlightedSpan {
                    text: l.to_string(),
                    fg: egui::Color32::from_rgb(0x1f, 0x23, 0x28),
                    bold: false,
                    italic: false,
                }]
            })
            .collect()
    };

    struct PdfCodeSeg {
        text: String,
        fg: (f32, f32, f32),
        bold: bool,
        width_mm: f32,
    }

    let mono_reg = w.fonts.get(FontVariant::Mono);
    let mono_bold = w.fonts.get(FontVariant::MonoBold);
    let mut wrapped_lines: Vec<Vec<PdfCodeSeg>> = Vec::new();

    for (line_idx, spans) in raw_highlighted.iter().enumerate() {
        let mut current_row: Vec<PdfCodeSeg> = Vec::new();
        let mut row_w = 0.0_f32;

        if prefs.html_line_numbers {
            let ln_str = format!("{:>3}  ", line_idx + 1);
            let lw = mono_reg.measure_mm(&ln_str, mono_pt);
            row_w += lw;
            current_row.push(PdfCodeSeg {
                text: ln_str,
                fg: (0.52, 0.57, 0.64),
                bold: false,
                width_mm: lw,
            });
        }

        for sp in spans {
            let face = if sp.bold { mono_bold } else { mono_reg };
            let clean = face.sanitize_text(&sp.text);
            let fg = (
                sp.fg.r() as f32 / 255.0,
                sp.fg.g() as f32 / 255.0,
                sp.fg.b() as f32 / 255.0,
            );
            // Break overlong tokens if a line exceeds `max_code_w`
            let mut chunk = String::new();
            let mut chunk_w = 0.0_f32;
            for ch in clean.chars() {
                let mut tmp = [0u8; 4];
                let ch_s = ch.encode_utf8(&mut tmp);
                let cw = face.measure_mm(ch_s, mono_pt);
                if row_w + chunk_w + cw > max_code_w && (!current_row.is_empty() || !chunk.is_empty())
                {
                    if !chunk.is_empty() {
                        current_row.push(PdfCodeSeg {
                            text: std::mem::take(&mut chunk),
                            fg,
                            bold: sp.bold,
                            width_mm: chunk_w,
                        });
                        chunk_w = 0.0;
                    }
                    wrapped_lines.push(std::mem::take(&mut current_row));
                    row_w = 0.0;
                }
                chunk.push(ch);
                chunk_w += cw;
            }
            if !chunk.is_empty() {
                row_w += chunk_w;
                current_row.push(PdfCodeSeg {
                    text: chunk,
                    fg,
                    bold: sp.bold,
                    width_mm: chunk_w,
                });
            }
        }
        wrapped_lines.push(current_row);
    }
    if wrapped_lines.is_empty() {
        wrapped_lines.push(Vec::new());
    }

    // Paginate code card cleanly into chunks that fit on the current/next page
    let x = MARGIN_X_MM + indent_mm;
    let mut idx = 0usize;
    let mut first_chunk = true;

    while idx < wrapped_lines.len() {
        let ch_header_h = if first_chunk { header_h } else { 0.0 };
        let min_needed = ch_header_h + pad_y * 2.0 + line_h;
        if w.y_mm - min_needed < MARGIN_BOTTOM_MM {
            w.new_page();
        }
        let avail_h = (w.y_mm - MARGIN_BOTTOM_MM - ch_header_h - pad_y * 2.0).max(line_h);
        let max_rows = ((avail_h / line_h).floor() as usize).max(1);
        let end_idx = (idx + max_rows).min(wrapped_lines.len());
        let chunk = &wrapped_lines[idx..end_idx];

        let body_h = (chunk.len() as f32) * line_h + pad_y * 2.0;
        let total_card_h = ch_header_h + body_h;
        let y_bottom = w.y_mm - total_card_h;

        // Card background
        w.fill_rect(x, y_bottom, avail_w, total_card_h, (0.965, 0.973, 0.982));

        // Optional top language header bar
        if first_chunk && let Some(b_txt) = badge {
            let hy = w.y_mm - header_h;
            w.fill_rect(x, hy, avail_w, header_h, (0.918, 0.933, 0.950));
            w.draw_hline(x, x + avail_w, hy, (0.82, 0.85, 0.89), 0.5);
            let bf = w.fonts.get(FontVariant::MonoBold);
            let clean_b = bf.sanitize_text(&b_txt.to_uppercase());
            w.set_fill((0.34, 0.39, 0.46));
            w.layer
                .use_text(clean_b, 7.6, Mm(x + pad_x), Mm(hy + 2.0), &bf.pdf_font);
        }

        w.stroke_rect(x, y_bottom, avail_w, total_card_h, (0.82, 0.85, 0.89), 0.6);

        // Draw syntax-highlighted lines
        let mut line_y = w.y_mm - ch_header_h - pad_y - 3.3;
        for row in chunk {
            let mut cx = x + pad_x;
            for seg in row {
                let face = if seg.bold {
                    w.fonts.get(FontVariant::MonoBold)
                } else {
                    w.fonts.get(FontVariant::Mono)
                };
                w.set_fill(seg.fg);
                w.layer
                    .use_text(&seg.text, mono_pt, Mm(cx), Mm(line_y), &face.pdf_font);
                cx += seg.width_mm;
            }
            line_y -= line_h;
        }

        w.y_mm = y_bottom;
        idx = end_idx;
        first_chunk = false;
    }
}

fn render_pdf_table(
    w: &mut PdfWriter,
    alignments: &[TableAlign],
    headers: &[Vec<InlineSpan>],
    rows: &[Vec<Vec<InlineSpan>>],
    indent_mm: f32,
    avail_w: f32,
) {
    let col_count = headers.len().max(1);
    let cell_pad_x = 3.2_f32;
    let cell_pad_y = 2.2_f32;
    let font_pt = 9.2_f32;
    let line_h = font_pt * PT_TO_MM * 1.42;

    // Compute content-aware proportional column widths
    let mut weights = vec![8.0_f32; col_count];
    let reg = w.fonts.get(FontVariant::Regular);
    for (c_i, h) in headers.iter().enumerate() {
        let plain = spans_plain_text(h);
        weights[c_i] = weights[c_i].max(reg.measure_mm(&plain, font_pt) + 8.0);
    }
    for row in rows {
        for (c_i, cell) in row.iter().enumerate().take(col_count) {
            let plain = spans_plain_text(cell);
            // Cap max influence so one long description column doesn't crush short columns
            let est = (reg.measure_mm(&plain, font_pt) + 8.0).min(avail_w * 0.58);
            weights[c_i] = weights[c_i].max(est);
        }
    }
    let min_col_w = (avail_w / (col_count as f32) * 0.45).clamp(16.0, 32.0);
    for wt in &mut weights {
        *wt = wt.max(min_col_w);
    }
    let sum_w: f32 = weights.iter().sum();
    let col_widths: Vec<f32> = weights.iter().map(|wt| (wt / sum_w) * avail_w).collect();

    let x_left = MARGIN_X_MM + indent_mm;

    let layout_table_row = |w: &PdfWriter,
                            cells: &[Vec<InlineSpan>],
                            is_header: bool|
     -> (Vec<Vec<PositionedLine>>, f32) {
        let mut cell_layouts = Vec::with_capacity(col_count);
        let mut max_lines = 1usize;
        let fg = if is_header {
            (0.07, 0.10, 0.16)
        } else {
            (0.16, 0.19, 0.24)
        };
        for c_i in 0..col_count {
            let inner_w = (col_widths[c_i] - cell_pad_x * 2.0).max(10.0);
            let lines = if let Some(sp) = cells.get(c_i) {
                w.layout_spans(sp, font_pt, fg, is_header, inner_w)
            } else {
                vec![PositionedLine::default()]
            };
            max_lines = max_lines.max(lines.len().max(1));
            cell_layouts.push(lines);
        }
        let row_h = (max_lines as f32) * line_h + cell_pad_y * 2.0;
        (cell_layouts, row_h)
    };

    let draw_single_row = |w: &mut PdfWriter,
                           layouts: &[Vec<PositionedLine>],
                           row_h: f32,
                           bg_rgb: (f32, f32, f32)| {
        let y_top = w.y_mm;
        let y_bottom = y_top - row_h;
        w.fill_and_stroke_rect(
            x_left,
            y_bottom,
            avail_w,
            row_h,
            bg_rgb,
            (0.80, 0.84, 0.89),
            0.55,
        );

        let mut cx = x_left;
        for c_i in 0..col_count {
            let cw = col_widths[c_i];
            if c_i > 0 {
                w.draw_vline(cx, y_bottom, y_top, (0.84, 0.87, 0.91), 0.45);
            }
            let align = alignments.get(c_i).copied().unwrap_or(TableAlign::Left);
            let inner_w = (cw - cell_pad_x * 2.0).max(10.0);
            for (l_i, line) in layouts[c_i].iter().enumerate() {
                let baseline = y_top - cell_pad_y - (l_i as f32) * line_h - line_h * 0.74;
                w.draw_positioned_line(line, cx + cell_pad_x, baseline, inner_w, align);
            }
            cx += cw;
        }
        w.y_mm = y_bottom;
    };

    let (header_layouts, header_h) = layout_table_row(w, headers, true);
    let first_body_h = rows
        .first()
        .map(|r| layout_table_row(w, r, false).1)
        .unwrap_or(0.0);
    w.ensure_space(header_h + first_body_h);
    draw_single_row(w, &header_layouts, header_h, (0.933, 0.949, 0.968));

    for (r_idx, row) in rows.iter().enumerate() {
        let (row_layouts, row_h) = layout_table_row(w, row, false);
        if w.y_mm - row_h < MARGIN_BOTTOM_MM {
            w.new_page();
            // Repeat header row cleanly at top of new page!
            draw_single_row(w, &header_layouts, header_h, (0.933, 0.949, 0.968));
        }
        let bg = if r_idx % 2 == 1 {
            (0.973, 0.980, 0.988)
        } else {
            (1.0, 1.0, 1.0)
        };
        draw_single_row(w, &row_layouts, row_h, bg);
    }
}

fn render_pdf_vector_diagram(
    w: &mut PdfWriter,
    kind: DiagramKind,
    source: &str,
    indent_mm: f32,
    avail_w: f32,
) {
    let layout = layout_diagram_for_pdf(kind, source, (avail_w - 10.0).max(50.0));
    let header_h = 6.2_f32;
    let pad_y = 4.0_f32;
    let card_h = header_h + layout.height_mm + pad_y * 2.0;
    w.ensure_space(card_h + 2.0);

    let x_card = MARGIN_X_MM + indent_mm;
    let y_bottom = w.y_mm - card_h;

    w.fill_and_stroke_rect(
        x_card,
        y_bottom,
        avail_w,
        card_h,
        (0.973, 0.980, 0.990),
        (0.82, 0.86, 0.91),
        0.55,
    );

    let caption = match kind {
        DiagramKind::Mermaid => "MERMAID DIAGRAM",
        DiagramKind::Graphviz => "GRAPHVIZ DIAGRAM",
    };
    let mono_b = w.fonts.get(FontVariant::MonoBold);
    w.set_fill((0.36, 0.42, 0.50));
    w.layer.use_text(
        caption,
        7.5,
        Mm(x_card + 4.5),
        Mm(w.y_mm - 4.4),
        &mono_b.pdf_font,
    );

    // Coordinate conversion: diagram layout has (0, 0) at top-left, PDF has (0, 0) at bottom-left
    let origin_x = x_card + ((avail_w - layout.width_mm) * 0.5).max(4.0);
    let origin_top_y = w.y_mm - header_h - pad_y;
    let to_pdf = |(dx, dy): (f32, f32)| -> (f32, f32) { (origin_x + dx, origin_top_y - dy) };

    // 1. Sequence diagram lifelines
    for &(lx, y1, y2) in &layout.lifelines_mm {
        w.draw_dashed_segment(
            to_pdf((lx, y1)),
            to_pdf((lx, y2)),
            (0.58, 0.64, 0.72),
            0.7,
        );
    }

    // 2. Edges & vector arrowheads
    let edge_rgb = (0.34, 0.41, 0.51);
    let label_face = w.fonts.get(FontVariant::Regular);
    for edge in &layout.edges {
        let p1 = to_pdf(edge.start_mm);
        let p2 = to_pdf(edge.end_mm);
        if edge.dashed {
            w.draw_dashed_segment(p1, p2, edge_rgb, 0.95);
        } else {
            w.draw_segment(p1, p2, edge_rgb, 0.95);
        }

        if edge.directed {
            let dx = p2.0 - p1.0;
            let dy = p2.1 - p1.1;
            let len = (dx * dx + dy * dy).sqrt();
            if len > 0.5 {
                let ux = dx / len;
                let uy = dy / len;
                let px = -uy;
                let py = ux;
                let al = 2.4_f32;
                let aw = 1.15_f32;
                let left = (p2.0 - ux * al + px * aw, p2.1 - uy * al + py * aw);
                let right = (p2.0 - ux * al - px * aw, p2.1 - uy * al - py * aw);
                w.draw_polygon(&[p2, left, right], Some(edge_rgb), None);
            }
        }

        if !edge.label.is_empty() {
            let clean = label_face.sanitize_text(&edge.label);
            let tw = label_face.measure_mm(&clean, 7.6);
            let mx = (p1.0 + p2.0) * 0.5;
            let my = (p1.1 + p2.1) * 0.5 + 1.4;
            w.fill_rect(mx - tw * 0.5 - 1.2, my - 0.8, tw + 2.4, 3.6, (0.90, 0.93, 0.97));
            w.set_fill((0.12, 0.16, 0.24));
            w.layer.use_text(
                clean,
                7.6,
                Mm(mx - tw * 0.5),
                Mm(my),
                &label_face.pdf_font,
            );
        }
    }

    // 3. Nodes (rectangles, rounded cards, diamonds, circles)
    let bold_face = w.fonts.get(FontVariant::Bold);
    let node_fill = (1.0, 1.0, 1.0);
    let node_stroke = ((0.145, 0.388, 0.922), 1.05);

    for node in &layout.nodes {
        let (cx, cy) = to_pdf(node.rect_center_mm);
        let (nw, nh) = node.size_mm;
        match node.shape {
            PdfNodeShape::Rect | PdfNodeShape::Rounded => {
                w.fill_and_stroke_rect(
                    cx - nw * 0.5,
                    cy - nh * 0.5,
                    nw,
                    nh,
                    node_fill,
                    node_stroke.0,
                    node_stroke.1,
                );
            }
            PdfNodeShape::Diamond => {
                let hw = nw * 0.55;
                let hh = nh * 0.62;
                let pts = [(cx, cy + hh), (cx + hw, cy), (cx, cy - hh), (cx - hw, cy)];
                w.draw_polygon(&pts, Some(node_fill), Some(node_stroke));
            }
            PdfNodeShape::Circle => {
                let r = nh * 0.55;
                let mut pts = Vec::with_capacity(20);
                for i in 0..20 {
                    let ang = (i as f32) * std::f32::consts::TAU / 20.0;
                    pts.push((cx + ang.cos() * r, cy + ang.sin() * r));
                }
                w.draw_polygon(&pts, Some(node_fill), Some(node_stroke));
            }
        }

        let clean_lbl = bold_face.sanitize_text(&node.label);
        let font_pt = 8.6_f32;
        let tw = bold_face.measure_mm(&clean_lbl, font_pt);
        w.set_fill((0.07, 0.10, 0.16));
        w.layer.use_text(
            clean_lbl,
            font_pt,
            Mm(cx - tw * 0.5),
            Mm(cy - font_pt * PT_TO_MM * 0.32),
            &bold_face.pdf_font,
        );
    }

    w.y_mm = y_bottom;
}

fn spans_plain_text(spans: &[InlineSpan]) -> String {
    let mut s = String::new();
    for sp in spans {
        match sp {
            InlineSpan::Text { text, .. } => s.push_str(text),
            InlineSpan::Code(c) | InlineSpan::MathInline(c) => s.push_str(c),
            InlineSpan::Link { label, .. } => s.push_str(&spans_plain_text(label)),
            InlineSpan::Image { alt, .. } => s.push_str(alt),
            InlineSpan::FootnoteRef { number, .. } => s.push_str(&format!("[{number}]")),
            InlineSpan::LineBreak => s.push(' '),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_multipage_pdf_bytes() {
        let prefs = Preferences::default();
        let bytes = render_markdown_to_pdf_bytes(
            "---\ntitle: Test PDF\ntags: [rust, pdf]\n---\n# Title\n\nParagraph with **bold**, *italic*, ~~strike~~, `code()`, [MacDown](https://macdown.uranusjr.com), and \\( \\alpha^2 + \\beta_1 \\leq \\pi \\).\n\n- [x] Task 1\n- [ ] Task 2\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n| Feature | Value |\n|:---|---:|\n| Speed | 100% |\n\n```mermaid\nflowchart LR\n  A[Edit] --> B{AST}\n  B --> C(PDF)\n```\n",
            Some("Test PDF"),
            &prefs,
        )
        .expect("render pdf");
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.len() > 1_500);
    }
}
