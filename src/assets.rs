use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Bundled asset file entry (name without extension, file name, raw UTF-8 contents).
#[derive(Debug, Clone, Copy)]
pub struct BundledAsset {
    pub name: &'static str,
    pub filename: &'static str,
    pub content: &'static str,
}

/// All 6 official MacDown HTML preview CSS stylesheets.
pub static BUNDLED_STYLES: &[BundledAsset] = &[
    BundledAsset {
        name: "Clearness",
        filename: "Clearness.css",
        content: include_str!("../assets/styles/Clearness.css"),
    },
    BundledAsset {
        name: "Clearness Dark",
        filename: "Clearness Dark.css",
        content: include_str!("../assets/styles/Clearness Dark.css"),
    },
    BundledAsset {
        name: "GitHub",
        filename: "GitHub.css",
        content: include_str!("../assets/styles/GitHub.css"),
    },
    BundledAsset {
        name: "GitHub2",
        filename: "GitHub2.css",
        content: include_str!("../assets/styles/GitHub2.css"),
    },
    BundledAsset {
        name: "Solarized (Dark)",
        filename: "Solarized (Dark).css",
        content: include_str!("../assets/styles/Solarized (Dark).css"),
    },
    BundledAsset {
        name: "Solarized (Light)",
        filename: "Solarized (Light).css",
        content: include_str!("../assets/styles/Solarized (Light).css"),
    },
];

/// All 15 official MacDown / Mou `.style` editor syntax highlighting themes.
pub static BUNDLED_THEMES: &[BundledAsset] = &[
    BundledAsset {
        name: "Mou Fresh Air",
        filename: "Mou Fresh Air.style",
        content: include_str!("../assets/themes/Mou Fresh Air.style"),
    },
    BundledAsset {
        name: "Mou Fresh Air+",
        filename: "Mou Fresh Air+.style",
        content: include_str!("../assets/themes/Mou Fresh Air+.style"),
    },
    BundledAsset {
        name: "Mou Night",
        filename: "Mou Night.style",
        content: include_str!("../assets/themes/Mou Night.style"),
    },
    BundledAsset {
        name: "Mou Night+",
        filename: "Mou Night+.style",
        content: include_str!("../assets/themes/Mou Night+.style"),
    },
    BundledAsset {
        name: "Mou Paper",
        filename: "Mou Paper.style",
        content: include_str!("../assets/themes/Mou Paper.style"),
    },
    BundledAsset {
        name: "Mou Paper+",
        filename: "Mou Paper+.style",
        content: include_str!("../assets/themes/Mou Paper+.style"),
    },
    BundledAsset {
        name: "Solarized (Dark)",
        filename: "Solarized (Dark).style",
        content: include_str!("../assets/themes/Solarized (Dark).style"),
    },
    BundledAsset {
        name: "Solarized (Dark)+",
        filename: "Solarized (Dark)+.style",
        content: include_str!("../assets/themes/Solarized (Dark)+.style"),
    },
    BundledAsset {
        name: "Solarized (Light)",
        filename: "Solarized (Light).style",
        content: include_str!("../assets/themes/Solarized (Light).style"),
    },
    BundledAsset {
        name: "Solarized (Light)+",
        filename: "Solarized (Light)+.style",
        content: include_str!("../assets/themes/Solarized (Light)+.style"),
    },
    BundledAsset {
        name: "Tomorrow",
        filename: "Tomorrow.style",
        content: include_str!("../assets/themes/Tomorrow.style"),
    },
    BundledAsset {
        name: "Tomorrow+",
        filename: "Tomorrow+.style",
        content: include_str!("../assets/themes/Tomorrow+.style"),
    },
    BundledAsset {
        name: "Tomorrow Blue",
        filename: "Tomorrow Blue.style",
        content: include_str!("../assets/themes/Tomorrow Blue.style"),
    },
    BundledAsset {
        name: "Writer",
        filename: "Writer.style",
        content: include_str!("../assets/themes/Writer.style"),
    },
    BundledAsset {
        name: "Writer+",
        filename: "Writer+.style",
        content: include_str!("../assets/themes/Writer+.style"),
    },
];

/// Default HTML Handlebars export template ported directly from MacDown.
pub static DEFAULT_HTML_TEMPLATE: &str = include_str!("../assets/templates/Default.handlebars");

/// Bundled Help guide (`help.md`) ported from MacDown.
pub static HELP_MARKDOWN: &str = include_str!("../assets/docs/help.md");

/// Bundled Contributing guide (`contribute.md`).
pub static CONTRIBUTE_MARKDOWN: &str = include_str!("../assets/docs/contribute.md");

/// Raw `syntax_highlighting.json` language alias map from MacDown.
pub static SYNTAX_HIGHLIGHTING_JSON: &str = include_str!("../assets/syntax_highlighting.json");

/// Parsed language alias map (`c++` -> `cpp`, `js` -> `javascript`, `gv` -> `dot`, etc.).
pub static LANGUAGE_ALIASES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    #[derive(serde::Deserialize)]
    struct SyntaxConfig {
        aliases: BTreeMap<String, String>,
    }

    serde_json::from_str::<SyntaxConfig>(SYNTAX_HIGHLIGHTING_JSON)
        .map(|cfg| cfg.aliases)
        .unwrap_or_default()
});

/// Look up a bundled CSS style by name (case-insensitive fallback).
pub fn find_bundled_style(name: &str) -> Option<&'static BundledAsset> {
    BUNDLED_STYLES
        .iter()
        .find(|s| s.name == name || s.name.eq_ignore_ascii_case(name))
}

/// Look up a bundled editor `.style` theme by name (case-insensitive fallback).
pub fn find_bundled_theme(name: &str) -> Option<&'static BundledAsset> {
    BUNDLED_THEMES
        .iter()
        .find(|t| t.name == name || t.name.eq_ignore_ascii_case(name))
}

/// Normalize a code block language identifier using MacDown's alias table.
pub fn resolve_language_alias(lang: &str) -> String {
    let lower = lang.trim().to_ascii_lowercase();
    LANGUAGE_ALIASES
        .get(&lower)
        .cloned()
        .unwrap_or(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_assets_are_complete() {
        assert_eq!(BUNDLED_STYLES.len(), 6);
        assert_eq!(BUNDLED_THEMES.len(), 15);
        assert!(!DEFAULT_HTML_TEMPLATE.is_empty());
        assert!(HELP_MARKDOWN.contains("Markdown"));
        assert!(CONTRIBUTE_MARKDOWN.contains("WinDown"));
        assert!(find_bundled_style("GitHub2").is_some());
        assert!(find_bundled_theme("Tomorrow+").is_some());
    }

    #[test]
    fn language_aliases_match_macdown() {
        assert_eq!(resolve_language_alias("py"), "python");
        assert_eq!(resolve_language_alias("c++"), "cpp");
        assert_eq!(resolve_language_alias("js"), "javascript");
        assert_eq!(resolve_language_alias("graphviz"), "dot");
        assert_eq!(resolve_language_alias("rust"), "rust");
    }
}
