use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::assets::{
    BUNDLED_STYLES, BUNDLED_THEMES, DEFAULT_HTML_TEMPLATE, find_bundled_style, find_bundled_theme,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WordCountType {
    #[default]
    Words,
    Characters,
    CharactersNoSpaces,
}

impl WordCountType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Words => "Words",
            Self::Characters => "Characters",
            Self::CharactersNoSpaces => "Characters (no spaces)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UnorderedListMarker {
    #[default]
    Asterisk,
    Plus,
    Minus,
}

impl UnorderedListMarker {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Asterisk => "* ",
            Self::Plus => "+ ",
            Self::Minus => "- ",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Asterisk => "* (Asterisk)",
            Self::Plus => "+ (Plus sign)",
            Self::Minus => "- (Minus sign)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CodeBlockAccessory {
    #[default]
    None,
    LanguageName,
    CustomInformation,
}

impl CodeBlockAccessory {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::LanguageName => "Language name",
            Self::CustomInformation => "Custom (lang:info)",
        }
    }
}

/// Complete application preferences ported from MacDown's `MPPreferences`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    // General
    pub first_version_installed: Option<String>,
    pub latest_version_installed: String,
    pub update_includes_prereleases: bool,
    pub suppresses_untitled_document_on_launch: bool,
    pub create_file_for_link_target: bool,
    pub markdown_manual_render: bool,
    pub editor_on_right: bool,
    pub editor_show_word_count: bool,
    pub editor_word_count_type: WordCountType,
    pub editor_sync_scrolling: bool,
    pub show_toolbar: bool,
    pub split_ratio: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub recent_files: Vec<PathBuf>,

    // Markdown Extensions (Hoedown parity)
    pub extension_intra_emphasis: bool,
    pub extension_tables: bool,
    pub extension_fenced_code: bool,
    pub extension_autolink: bool,
    pub extension_strikethrough: bool,
    pub extension_underline: bool,
    pub extension_superscript: bool,
    pub extension_highlight: bool,
    pub extension_footnotes: bool,
    pub extension_quote: bool,
    pub extension_smartypants: bool,

    // Editor
    pub editor_base_font_name: String,
    pub editor_base_font_size: f32,
    pub editor_style_name: String,
    pub editor_horizontal_inset: f32,
    pub editor_vertical_inset: f32,
    pub editor_line_spacing: f32,
    pub editor_width_limited: bool,
    pub editor_maximum_width: f32,
    pub editor_scrolls_past_end: bool,
    pub editor_ensures_newline_at_eof: bool,
    pub editor_convert_tabs: bool,
    pub editor_complete_matching_characters: bool,
    pub editor_insert_prefix_in_block: bool,
    pub editor_auto_increment_numbered_lists: bool,
    pub editor_smart_home: bool,
    pub editor_unordered_list_marker: UnorderedListMarker,

    // Rendering
    pub html_template_name: String,
    pub html_style_name: String,
    pub html_detect_front_matter: bool,
    pub html_task_list: bool,
    pub html_hard_wrap: bool,
    pub html_renders_toc: bool,
    pub html_mathjax: bool,
    pub html_mathjax_inline_dollar: bool,
    pub html_syntax_highlighting: bool,
    pub html_highlighting_theme_name: String,
    pub html_line_numbers: bool,
    pub html_code_block_accessory: CodeBlockAccessory,
    pub html_mermaid: bool,
    pub html_graphviz: bool,
    pub preview_zoom_relative_to_base_font_size: bool,
    pub html_default_directory: Option<PathBuf>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            first_version_installed: None,
            latest_version_installed: env!("CARGO_PKG_VERSION").to_string(),
            update_includes_prereleases: false,
            suppresses_untitled_document_on_launch: false,
            create_file_for_link_target: false,
            markdown_manual_render: false,
            editor_on_right: false,
            editor_show_word_count: true,
            editor_word_count_type: WordCountType::Words,
            editor_sync_scrolling: true,
            show_toolbar: true,
            split_ratio: 0.5,
            window_width: 1280.0,
            window_height: 820.0,
            recent_files: Vec::new(),

            extension_intra_emphasis: true,
            extension_tables: true,
            extension_fenced_code: true,
            extension_autolink: true,
            extension_strikethrough: true,
            extension_underline: false,
            extension_superscript: false,
            extension_highlight: false,
            extension_footnotes: true,
            extension_quote: false,
            extension_smartypants: false,

            editor_base_font_name: default_monospace_font_name(),
            editor_base_font_size: 14.0,
            editor_style_name: "Mou Fresh Air+".to_string(),
            editor_horizontal_inset: 22.0,
            editor_vertical_inset: 24.0,
            editor_line_spacing: 4.0,
            editor_width_limited: false,
            editor_maximum_width: 1000.0,
            editor_scrolls_past_end: true,
            editor_ensures_newline_at_eof: false,
            editor_convert_tabs: true,
            editor_complete_matching_characters: true,
            editor_insert_prefix_in_block: true,
            editor_auto_increment_numbered_lists: true,
            editor_smart_home: true,
            editor_unordered_list_marker: UnorderedListMarker::Asterisk,

            html_template_name: "Default".to_string(),
            html_style_name: "GitHub2".to_string(),
            html_detect_front_matter: true,
            html_task_list: true,
            html_hard_wrap: false,
            html_renders_toc: true,
            html_mathjax: true,
            html_mathjax_inline_dollar: false,
            html_syntax_highlighting: true,
            html_highlighting_theme_name: String::new(),
            html_line_numbers: false,
            html_code_block_accessory: CodeBlockAccessory::LanguageName,
            html_mermaid: true,
            html_graphviz: true,
            preview_zoom_relative_to_base_font_size: true,
            html_default_directory: dirs::home_dir(),
        }
    }
}

fn default_monospace_font_name() -> String {
    if cfg!(target_os = "macos") {
        "Menlo".to_string()
    } else if cfg!(target_os = "windows") {
        "Consolas".to_string()
    } else {
        "DejaVu Sans Mono".to_string()
    }
}

impl Preferences {
    /// Load preferences from disk (or return defaults if first launch), also returning
    /// `is_first_launch` when `first_version_installed` was previously unset.
    pub fn load_or_init(paths: &AppPaths) -> (Self, bool) {
        let mut prefs = fs::read_to_string(&paths.preferences_file)
            .ok()
            .and_then(|json| {
                serde_json::from_str::<Self>(json.trim_start_matches('\u{feff}')).ok()
            })
            .unwrap_or_default();

        let is_first_launch = prefs.first_version_installed.is_none();
        let current_version = env!("CARGO_PKG_VERSION").to_string();
        if is_first_launch {
            prefs.first_version_installed = Some(current_version.clone());
        }
        prefs.latest_version_installed = current_version;
        let _ = prefs.save(paths);
        (prefs, is_first_launch)
    }

    pub fn save(&self, paths: &AppPaths) -> std::io::Result<()> {
        if let Some(parent) = paths.preferences_file.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(std::io::Error::other)?;
        fs::write(&paths.preferences_file, json)
    }

    pub fn add_recent_file(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        if self.recent_files.len() > 15 {
            self.recent_files.truncate(15);
        }
    }

    pub fn clear_recent_files(&mut self) {
        self.recent_files.clear();
    }
}

/// Application support directory hierarchy (`Styles`, `Themes`, `Templates`, `PlugIns`).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root_dir: PathBuf,
    pub styles_dir: PathBuf,
    pub themes_dir: PathBuf,
    pub templates_dir: PathBuf,
    pub plugins_dir: PathBuf,
    pub preferences_file: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let base = dirs::config_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::from_root(base.join("WinDown"))
    }

    pub fn from_root(root_dir: PathBuf) -> Self {
        Self {
            styles_dir: root_dir.join("Styles"),
            themes_dir: root_dir.join("Themes"),
            templates_dir: root_dir.join("Templates"),
            plugins_dir: root_dir.join("PlugIns"),
            preferences_file: root_dir.join("preferences.json"),
            root_dir,
        }
    }

    /// Provision directories and copy any missing bundled styles, themes, and templates
    /// into the user's application support folder (porting `[MPMainController copyFiles]`).
    pub fn ensure_provisioned(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.styles_dir)?;
        fs::create_dir_all(&self.themes_dir)?;
        fs::create_dir_all(&self.templates_dir)?;
        fs::create_dir_all(&self.plugins_dir)?;

        for asset in BUNDLED_STYLES {
            let dest = self.styles_dir.join(asset.filename);
            if !dest.exists() {
                fs::write(dest, asset.content)?;
            }
        }
        for asset in BUNDLED_THEMES {
            let dest = self.themes_dir.join(asset.filename);
            if !dest.exists() {
                fs::write(dest, asset.content)?;
            }
        }
        let default_template = self.templates_dir.join("Default.handlebars");
        if !default_template.exists() {
            fs::write(default_template, DEFAULT_HTML_TEMPLATE)?;
        }
        Ok(())
    }

    /// List all available CSS preview styles (merging bundled + user `Styles/*.css`).
    pub fn list_style_names(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = BUNDLED_STYLES
            .iter()
            .map(|s| s.name.to_string())
            .collect();
        collect_stem_names(&self.styles_dir, "css", &mut names);
        names.into_iter().collect()
    }

    /// List all available editor `.style` themes (merging bundled + user `Themes/*.style`).
    pub fn list_theme_names(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = BUNDLED_THEMES
            .iter()
            .map(|t| t.name.to_string())
            .collect();
        collect_stem_names(&self.themes_dir, "style", &mut names);
        collect_stem_names(&self.themes_dir, "styles", &mut names);
        names.into_iter().collect()
    }

    /// Read CSS content by style name (preferring user customized file in `Styles/` over bundled).
    pub fn read_style_css(&self, name: &str) -> Option<String> {
        if name.trim().is_empty() {
            return None;
        }
        let user_path = self.styles_dir.join(format!("{name}.css"));
        if let Ok(content) = fs::read_to_string(&user_path) {
            return Some(content);
        }
        find_bundled_style(name).map(|s| s.content.to_string())
    }

    /// Read `.style` editor theme content by name (preferring user customized file in `Themes/`).
    pub fn read_theme_style(&self, name: &str) -> Option<String> {
        if name.trim().is_empty() {
            return None;
        }
        for ext in ["style", "styles"] {
            let user_path = self.themes_dir.join(format!("{name}.{ext}"));
            if let Ok(content) = fs::read_to_string(&user_path) {
                return Some(content);
            }
        }
        find_bundled_theme(name).map(|t| t.content.to_string())
    }

    /// Read Handlebars HTML template by name (preferring user customized file in `Templates/`).
    pub fn read_html_template(&self, name: &str) -> String {
        let template_name = if name.trim().is_empty() {
            "Default"
        } else {
            name.trim()
        };
        let user_path = self.templates_dir.join(format!("{template_name}.handlebars"));
        fs::read_to_string(user_path).unwrap_or_else(|_| DEFAULT_HTML_TEMPLATE.to_string())
    }

    /// Reveal a subfolder (`Styles`, `Themes`, `PlugIns`) in the OS file manager.
    pub fn reveal_dir(dir: &Path) -> Result<(), String> {
        let _ = fs::create_dir_all(dir);
        open::that(dir).map_err(|e| format!("Failed to open {}: {e}", dir.display()))
    }
}

fn collect_stem_names(dir: &Path, expected_ext: &str, out: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let matches_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext));
        if matches_ext && let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            out.insert(stem.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_roundtrip_and_provisioning() {
        let temp_dir = std::env::temp_dir().join(format!(
            "windown_prefs_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        let paths = AppPaths::from_root(temp_dir.clone());
        paths.ensure_provisioned().expect("provision app dirs");

        assert!(paths.styles_dir.join("GitHub2.css").exists());
        assert!(paths.themes_dir.join("Tomorrow+.style").exists());
        assert!(paths.templates_dir.join("Default.handlebars").exists());
        assert_eq!(paths.list_style_names().len(), 6);
        assert_eq!(paths.list_theme_names().len(), 15);

        let (mut prefs, first_launch) = Preferences::load_or_init(&paths);
        assert!(first_launch);
        prefs.editor_style_name = "Mou Night+".to_string();
        prefs.add_recent_file("README.md");
        prefs.save(&paths).expect("save prefs");

        let (reloaded, second_launch) = Preferences::load_or_init(&paths);
        assert!(!second_launch);
        assert_eq!(reloaded.editor_style_name, "Mou Night+");
        assert_eq!(reloaded.recent_files.len(), 1);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
