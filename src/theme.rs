use std::collections::HashMap;
use std::sync::LazyLock;

use egui::Color32;
use regex::Regex;

/// Style attributes for an individual Markdown syntax token in the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenStyle {
    pub foreground: Option<Color32>,
    pub background: Option<Color32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub font_size: Option<f32>,
}

impl Default for TokenStyle {
    fn default() -> Self {
        Self {
            foreground: None,
            background: None,
            bold: false,
            italic: false,
            underline: false,
            font_size: None,
        }
    }
}

/// Complete parsed Mou / `peg-markdown-highlight` `.style` editor color theme.
#[derive(Debug, Clone)]
pub struct EditorTheme {
    pub name: String,
    pub foreground: Color32,
    pub background: Color32,
    pub caret: Color32,
    pub selection_foreground: Option<Color32>,
    pub selection_background: Color32,
    pub tokens: HashMap<String, TokenStyle>,
}

impl Default for EditorTheme {
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            foreground: Color32::from_rgb(0x1f, 0x23, 0x28),
            background: Color32::WHITE,
            caret: Color32::BLACK,
            selection_foreground: None,
            selection_background: Color32::from_rgba_unmultiplied(0x3b, 0x82, 0xf6, 0x45),
            tokens: HashMap::new(),
        }
    }
}

impl EditorTheme {
    /// Parse a MacDown / Mou `.style` definition string.
    pub fn parse(name: impl Into<String>, content: &str) -> Self {
        let mut theme = Self {
            name: name.into(),
            ..Self::default()
        };

        let mut current_section: Option<String> = None;
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }

            if let Some((key, val)) = line.split_once(':') {
                let key = key.trim().to_ascii_lowercase();
                let val = val.trim();
                let Some(section) = current_section.as_deref() else {
                    continue;
                };

                match section {
                    "editor" => match key.as_str() {
                        "foreground" => {
                            if let Some(c) = parse_hex_or_css_color(val) {
                                theme.foreground = c;
                            }
                        }
                        "background" => {
                            if let Some(c) = parse_hex_or_css_color(val) {
                                theme.background = c;
                            }
                        }
                        "caret" => {
                            if let Some(c) = parse_hex_or_css_color(val) {
                                theme.caret = c;
                            }
                        }
                        _ => {}
                    },
                    "editor-selection" => match key.as_str() {
                        "foreground" => {
                            theme.selection_foreground = parse_hex_or_css_color(val);
                        }
                        "background" => {
                            if let Some(c) = parse_hex_or_css_color(val) {
                                theme.selection_background = c;
                            }
                        }
                        _ => {}
                    },
                    other => {
                        let entry = theme
                            .tokens
                            .entry(other.to_ascii_uppercase())
                            .or_default();
                        match key.as_str() {
                            "foreground" => entry.foreground = parse_hex_or_css_color(val),
                            "background" => entry.background = parse_hex_or_css_color(val),
                            "font-style" => {
                                let lower = val.to_ascii_lowercase();
                                entry.bold = lower.contains("bold");
                                entry.italic = lower.contains("italic");
                                entry.underline = lower.contains("underline");
                            }
                            "font-size" => {
                                if let Some(px) = parse_px_number(val) {
                                    entry.font_size = Some(px);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            } else {
                current_section = Some(line.to_string());
            }
        }

        theme
    }

    pub fn token(&self, key: &str) -> TokenStyle {
        self.tokens
            .get(&key.to_ascii_uppercase())
            .copied()
            .unwrap_or_default()
    }

    pub fn heading(&self, level: usize) -> TokenStyle {
        let clamped = level.clamp(1, 6);
        self.token(&format!("H{clamped}"))
    }

    pub fn effective_foreground(&self, style: TokenStyle) -> Color32 {
        style.foreground.unwrap_or(self.foreground)
    }

    pub fn is_dark(&self) -> bool {
        color_luminance(self.background) < 0.45
    }
}

/// Visual palette extracted from a MacDown HTML `.css` preview stylesheet for native GPU preview.
#[derive(Debug, Clone)]
pub struct PreviewTheme {
    pub name: String,
    pub background: Color32,
    pub text_color: Color32,
    pub heading_color: Color32,
    pub heading_colors: [Color32; 6],
    pub strong_color: Color32,
    pub heading_sizes: [f32; 6],
    pub base_font_size: f32,
    pub link_color: Color32,
    pub code_fg: Color32,
    pub code_bg: Color32,
    pub pre_bg: Color32,
    pub pre_border: Color32,
    pub blockquote_fg: Color32,
    pub blockquote_border: Color32,
    pub table_border: Color32,
    pub table_header_bg: Color32,
    pub table_alt_row_bg: Color32,
    pub hr_color: Color32,
    pub mark_bg: Color32,
    pub mark_fg: Color32,
}

impl Default for PreviewTheme {
    fn default() -> Self {
        let h_col = Color32::from_rgb(0x11, 0x18, 0x27);
        Self {
            name: "GitHub2".to_string(),
            background: Color32::WHITE,
            text_color: Color32::from_rgb(0x24, 0x29, 0x2f),
            heading_color: h_col,
            heading_colors: [
                h_col,
                h_col,
                h_col,
                h_col,
                h_col,
                Color32::from_rgb(0x57, 0x60, 0x6a),
            ],
            strong_color: Color32::from_rgb(0x0f, 0x17, 0x2a),
            heading_sizes: [29.0, 23.0, 18.5, 16.0, 14.5, 13.5],
            base_font_size: 15.0,
            link_color: Color32::from_rgb(0x41, 0x83, 0xc4),
            code_fg: Color32::from_rgb(0x33, 0x33, 0x33),
            code_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            pre_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            pre_border: Color32::from_rgb(0xdd, 0xdd, 0xdd),
            blockquote_fg: Color32::from_rgb(0x77, 0x77, 0x77),
            blockquote_border: Color32::from_rgb(0xdd, 0xdd, 0xdd),
            table_border: Color32::from_rgb(0xdd, 0xdd, 0xdd),
            table_header_bg: Color32::from_rgb(0xf3, 0xf4, 0xf6),
            table_alt_row_bg: Color32::from_rgb(0xf8, 0xf8, 0xf8),
            hr_color: Color32::from_rgb(0xcc, 0xcc, 0xcc),
            mark_bg: Color32::from_rgb(0xff, 0xf3, 0xa3),
            mark_fg: Color32::from_rgb(0x1f, 0x23, 0x28),
        }
    }
}

static CSS_RULE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)([^{}]+)\{([^{}]*)\}").expect("valid css regex"));
static CSS_COMMENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").expect("valid css comment regex"));

impl PreviewTheme {
    /// Parse a MacDown `.css` stylesheet into a native `PreviewTheme` (handling both
    /// bundled styles and arbitrary user custom `.css` files).
    pub fn from_css(name: impl Into<String>, css: &str) -> Self {
        let name = name.into();
        let mut theme = Self {
            name: name.clone(),
            ..Self::default()
        };

        let cleaned = CSS_COMMENT_RE.replace_all(css, "");
        let mut saw_code_bg = false;
        let mut saw_pre_bg = false;
        let mut saw_heading_color = [false; 6];

        for caps in CSS_RULE_RE.captures_iter(&cleaned) {
            let selectors_raw = caps[1].trim();
            let decls_raw = caps[2].trim();
            let props = parse_css_declarations(decls_raw);
            if props.is_empty() {
                continue;
            }

            for sel in selectors_raw.split(',').map(|s| s.trim().to_ascii_lowercase()) {
                match sel.as_str() {
                    "html" | "body" | "html *" => {
                        if let Some(bg) = props
                            .get("background-color")
                            .or_else(|| props.get("background"))
                            .and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.background = bg;
                        }
                        if let Some(fg) = props.get("color").and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.text_color = fg;
                        }
                        if let Some(fs) = props.get("font-size").and_then(|v| parse_px_number(v))
                            && (10.0..=24.0).contains(&fs)
                        {
                            theme.base_font_size = fs;
                        }
                    }
                    "a" => {
                        if let Some(c) = props.get("color").and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.link_color = c;
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let idx = (sel.as_bytes()[1] - b'1') as usize;
                        if let Some(c) = props.get("color").and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.heading_colors[idx] = c;
                            saw_heading_color[idx] = true;
                        }
                        if let Some(sz) = props.get("font-size").and_then(|v| {
                            parse_px_or_em_number(v, theme.base_font_size)
                        }) {
                            theme.heading_sizes[idx] = sz;
                        }
                    }
                    "code" => {
                        if let Some(c) = props.get("color").and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.code_fg = c;
                        }
                        if let Some(bg) = props
                            .get("background-color")
                            .or_else(|| props.get("background"))
                            .and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.code_bg = bg;
                            saw_code_bg = true;
                        }
                    }
                    "pre" | "pre code" => {
                        if let Some(bg) = props
                            .get("background-color")
                            .or_else(|| props.get("background"))
                            .and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.pre_bg = bg;
                            saw_pre_bg = true;
                        }
                        if let Some(border) = props
                            .get("border")
                            .or_else(|| props.get("border-color"))
                            .and_then(|v| extract_color_from_shorthand(v))
                        {
                            theme.pre_border = border;
                        }
                    }
                    "blockquote" | "blockquote p" => {
                        if let Some(c) = props.get("color").and_then(|v| parse_hex_or_css_color(v))
                        {
                            theme.blockquote_fg = c;
                        }
                        if let Some(border) = props
                            .get("border-left")
                            .or_else(|| props.get("border-left-color"))
                            .and_then(|v| extract_color_from_shorthand(v))
                        {
                            theme.blockquote_border = border;
                        }
                    }
                    "td" | "th" | "table td" | "table th" => {
                        if let Some(border) = props
                            .get("border")
                            .or_else(|| props.get("border-color"))
                            .and_then(|v| extract_color_from_shorthand(v))
                        {
                            theme.table_border = border;
                        }
                    }
                    "hr" => {
                        if let Some(border) = props
                            .get("border-bottom")
                            .or_else(|| props.get("border-top"))
                            .or_else(|| props.get("border"))
                            .and_then(|v| extract_color_from_shorthand(v))
                        {
                            theme.hr_color = border;
                        }
                    }
                    _ => {}
                }
            }
        }

        // Derive harmonious dark/light defaults for properties omitted by minimal stylesheets
        // (such as Solarized Dark/Light where some elements inherit body color).
        let dark = color_luminance(theme.background) < 0.45;
        let default_h = if dark {
            blend_color(theme.text_color, Color32::WHITE, 0.35)
        } else {
            blend_color(theme.text_color, Color32::BLACK, 0.45)
        };
        for i in 0..6 {
            if !saw_heading_color[i] {
                theme.heading_colors[i] = if i == 5 {
                    blend_color(default_h, theme.background, 0.30)
                } else {
                    default_h
                };
            }
        }
        theme.heading_color = theme.heading_colors[0];
        theme.strong_color = default_h;
        if !saw_pre_bg {
            theme.pre_bg = blend_color(
                theme.background,
                if dark { Color32::WHITE } else { Color32::BLACK },
                if dark { 0.06 } else { 0.04 },
            );
        }
        if !saw_code_bg {
            theme.code_bg = theme.pre_bg;
        }
        if dark {
            theme.table_header_bg = blend_color(theme.background, Color32::WHITE, 0.10);
            theme.table_alt_row_bg = blend_color(theme.background, Color32::WHITE, 0.04);
            theme.pre_border = blend_color(theme.background, Color32::WHITE, 0.16);
            theme.table_border = blend_color(theme.background, Color32::WHITE, 0.18);
            theme.blockquote_fg = blend_color(theme.text_color, theme.background, 0.25);
            theme.blockquote_border = blend_color(theme.background, Color32::WHITE, 0.24);
            theme.mark_bg = Color32::from_rgb(0x66, 0x55, 0x00);
            theme.mark_fg = Color32::from_rgb(0xff, 0xf8, 0xd6);
        } else {
            theme.table_header_bg = blend_color(theme.background, Color32::BLACK, 0.06);
            theme.table_alt_row_bg = blend_color(theme.background, Color32::BLACK, 0.025);
        }

        theme
    }

    pub fn is_dark(&self) -> bool {
        color_luminance(self.background) < 0.45
    }
}

fn parse_css_declarations(block: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in block.split(';') {
        if let Some((k, v)) = part.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_end_matches("!important").trim().to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn extract_color_from_shorthand(val: &str) -> Option<Color32> {
    for token in val.split_whitespace() {
        if let Some(c) = parse_hex_or_css_color(token) {
            return Some(c);
        }
    }
    parse_hex_or_css_color(val)
}

pub fn parse_px_number(val: &str) -> Option<f32> {
    let trimmed = val.trim().trim_end_matches("px").trim_end_matches("pt").trim();
    trimmed.parse::<f32>().ok()
}

fn parse_px_or_em_number(val: &str, base: f32) -> Option<f32> {
    let trimmed = val.trim();
    if let Some(em_str) = trimmed.strip_suffix("rem").or_else(|| trimmed.strip_suffix("em")) {
        return em_str.trim().parse::<f32>().ok().map(|m| m * base);
    }
    if let Some(pct_str) = trimmed.strip_suffix('%') {
        return pct_str.trim().parse::<f32>().ok().map(|p| (p / 100.0) * base);
    }
    parse_px_number(trimmed)
}

/// Parse 3-, 6-, or 8-digit hex colors (with or without `#`), `rgb(...)`, `rgba(...)`, or common CSS color names.
pub fn parse_hex_or_css_color(raw: &str) -> Option<Color32> {
    let s = raw.trim().trim_start_matches('#').to_ascii_lowercase();
    if s.is_empty() || s == "none" || s == "transparent" || s == "inherit" {
        return None;
    }

    if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let nums: Vec<&str> = inner.split(',').map(str::trim).collect();
        if nums.len() >= 3 {
            let r = nums[0].parse::<u8>().ok()?;
            let g = nums[1].parse::<u8>().ok()?;
            let b = nums[2].parse::<u8>().ok()?;
            let a = if nums.len() >= 4 {
                let af = nums[3].parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0);
                (af * 255.0).round() as u8
            } else {
                255
            };
            return Some(Color32::from_rgba_unmultiplied(r, g, b, a));
        }
    }

    match s.as_str() {
        "black" => return Some(Color32::BLACK),
        "white" => return Some(Color32::WHITE),
        "gray" | "grey" => return Some(Color32::from_rgb(0x80, 0x80, 0x80)),
        "red" => return Some(Color32::from_rgb(0xdc, 0x26, 0x26)),
        "blue" => return Some(Color32::from_rgb(0x25, 0x63, 0xeb)),
        "green" => return Some(Color32::from_rgb(0x16, 0xa3, 0x4a)),
        _ => {}
    }

    if s.chars().all(|c| c.is_ascii_hexdigit()) {
        return match s.len() {
            3 => {
                let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
                Some(Color32::from_rgb(r, g, b))
            }
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Color32::from_rgba_unmultiplied(r, g, b, a))
            }
            _ => None,
        };
    }

    None
}

pub fn color_luminance(c: Color32) -> f32 {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8 };
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{BUNDLED_STYLES, BUNDLED_THEMES};

    #[test]
    fn parses_all_15_bundled_editor_style_themes() {
        for asset in BUNDLED_THEMES {
            let theme = EditorTheme::parse(asset.name, asset.content);
            assert!(!theme.tokens.is_empty(), "theme {} had no tokens", asset.name);
            assert!(
                theme.heading(1).bold || theme.heading(1).foreground.is_some(),
                "theme {} missing H1 styling",
                asset.name
            );
            assert!(
                theme.token("CODE").foreground.is_some(),
                "theme {} missing CODE foreground",
                asset.name
            );
        }
        let night = EditorTheme::parse(
            "Mou Night+",
            crate::assets::find_bundled_theme("Mou Night+").unwrap().content,
        );
        assert!(night.is_dark());
        assert_eq!(night.heading(1).font_size, Some(24.0));
    }

    #[test]
    fn parses_all_6_bundled_css_preview_styles() {
        for asset in BUNDLED_STYLES {
            let preview = PreviewTheme::from_css(asset.name, asset.content);
            assert_eq!(preview.name, asset.name);
        }
        let dark = PreviewTheme::from_css(
            "Clearness Dark",
            crate::assets::find_bundled_style("Clearness Dark").unwrap().content,
        );
        assert!(dark.is_dark());
        let light = PreviewTheme::from_css(
            "GitHub2",
            crate::assets::find_bundled_style("GitHub2").unwrap().content,
        );
        assert!(!light.is_dark());
    }
}
