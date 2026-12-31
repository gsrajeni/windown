use std::fs;
use std::path::Path;
use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

pub const FAMILY_PROPORTIONAL_BOLD: &str = "ProportionalBold";
pub const FAMILY_MONOSPACE_BOLD: &str = "MonospaceBold";

pub fn proportional_font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name(FAMILY_PROPORTIONAL_BOLD.into()))
    } else {
        FontId::new(size, FontFamily::Proportional)
    }
}

pub fn monospace_font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name(FAMILY_MONOSPACE_BOLD.into()))
    } else {
        FontId::new(size, FontFamily::Monospace)
    }
}

/// Install crisp native OS system fonts (Regular, True Bold, Monospace, Monospace Bold,
/// and Unicode Math/Symbol fallback) across Windows, macOS, and Linux, falling back
/// gracefully to egui's embedded fonts when unavailable.
pub fn install_system_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();

    let prop_regular_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\segoeui.ttf",
        // macOS
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        // Linux
        "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
    ];

    let prop_bold_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\segoeuib.ttf",
        // macOS
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/System/Library/Fonts/Supplemental/Trebuchet MS Bold.ttf",
        // Linux
        "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ];

    let mono_regular_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
        // macOS
        "/System/Library/Fonts/SFNSMono.ttf",
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
        // Linux
        "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    ];

    let mono_bold_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\consolab.ttf",
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        // macOS
        "/System/Library/Fonts/Supplemental/Courier New Bold.ttf",
        // Linux
        "/usr/share/fonts/truetype/ubuntu/UbuntuMono-B.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationMono-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
    ];

    let symbol_fallback_candidates: &[&str] = &[
        // Windows
        r"C:\Windows\Fonts\seguisym.ttf",
        // macOS
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        // Linux
        "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansMath-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    let prop_reg = load_first_valid_ttf(prop_regular_candidates);
    let prop_bold = load_first_valid_ttf(prop_bold_candidates);
    let mono_reg = load_first_valid_ttf(mono_regular_candidates);
    let mono_bold = load_first_valid_ttf(mono_bold_candidates);
    let sym_fb = load_first_valid_ttf(symbol_fallback_candidates);

    let default_prop_chain = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono_chain = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    if let Some(bytes) = prop_reg {
        defs.font_data
            .insert("sys_prop_reg".to_string(), Arc::new(FontData::from_owned(bytes)));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "sys_prop_reg".to_string());
    }

    if let Some(bytes) = mono_reg {
        defs.font_data
            .insert("sys_mono_reg".to_string(), Arc::new(FontData::from_owned(bytes)));
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "sys_mono_reg".to_string());
    }

    // Build `ProportionalBold` family
    let mut prop_bold_chain = Vec::new();
    if let Some(bytes) = prop_bold {
        defs.font_data
            .insert("sys_prop_bold".to_string(), Arc::new(FontData::from_owned(bytes)));
        prop_bold_chain.push("sys_prop_bold".to_string());
    } else if defs.font_data.contains_key("sys_prop_reg") {
        prop_bold_chain.push("sys_prop_reg".to_string());
    }
    if sym_fb.is_some() {
        prop_bold_chain.push("sys_symbols".to_string());
    }
    prop_bold_chain.extend(default_prop_chain);

    // Build `MonospaceBold` family
    let mut mono_bold_chain = Vec::new();
    if let Some(bytes) = mono_bold {
        defs.font_data
            .insert("sys_mono_bold".to_string(), Arc::new(FontData::from_owned(bytes)));
        mono_bold_chain.push("sys_mono_bold".to_string());
    } else if defs.font_data.contains_key("sys_mono_reg") {
        mono_bold_chain.push("sys_mono_reg".to_string());
    }
    if sym_fb.is_some() {
        mono_bold_chain.push("sys_symbols".to_string());
    }
    mono_bold_chain.extend(default_mono_chain);

    if let Some(bytes) = sym_fb {
        defs.font_data
            .insert("sys_symbols".to_string(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = defs.families.get_mut(&FontFamily::Proportional) {
            let pos = usize::from(!list.is_empty());
            list.insert(pos, "sys_symbols".to_string());
        }
        if let Some(list) = defs.families.get_mut(&FontFamily::Monospace) {
            let pos = usize::from(!list.is_empty());
            list.insert(pos, "sys_symbols".to_string());
        }
    }

    defs.families.insert(
        FontFamily::Name(FAMILY_PROPORTIONAL_BOLD.into()),
        prop_bold_chain,
    );
    defs.families.insert(
        FontFamily::Name(FAMILY_MONOSPACE_BOLD.into()),
        mono_bold_chain,
    );

    ctx.set_fonts(defs);

    // Configure crisp, comfortable modern UI typography scale
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(17.5, FontFamily::Name(FAMILY_PROPORTIONAL_BOLD.into())),
        );
    });
}

fn load_first_valid_ttf(paths: &[&str]) -> Option<Vec<u8>> {
    for p in paths {
        let path = Path::new(p);
        if !path.is_file() {
            continue;
        }
        if let Ok(bytes) = fs::read(path)
            && is_single_sfnt_font(&bytes)
        {
            return Some(bytes);
        }
    }
    None
}

fn is_single_sfnt_font(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    let tag = &bytes[0..4];
    tag == [0x00, 0x01, 0x00, 0x00] || tag == b"OTTO" || tag == b"true"
}
