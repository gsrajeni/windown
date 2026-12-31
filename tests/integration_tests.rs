use windown::app::build_app_icon_data;
use windown::assets::{BUNDLED_STYLES, BUNDLED_THEMES, HELP_MARKDOWN};
use windown::diagrams::render_diagram_to_svg;
use windown::markdown::{
    DiagramKind, HtmlExportOptions, parse_markdown, render_standalone_html,
};
use windown::pdf::render_markdown_to_pdf_bytes;
use windown::preferences::{AppPaths, Preferences};

#[test]
fn end_to_end_macdown_help_document_renders_html_and_pdf() {
    let temp_dir = std::env::temp_dir().join(format!(
        "windown_integration_{}",
        std::process::id()
    ));
    let paths = AppPaths::from_root(temp_dir.clone());
    paths.ensure_provisioned().expect("provision app paths");

    let mut prefs = Preferences::default();
    prefs.extension_underline = true;
    prefs.extension_highlight = true;
    prefs.extension_superscript = true;
    prefs.extension_autolink = true;

    // 1. Parse complete official MacDown help.md
    let doc = parse_markdown(HELP_MARKDOWN, &prefs);
    assert!(doc.outline.len() >= 10, "expected full heading outline");
    assert!(doc.counts.words > 1200, "expected full help word count");
    assert!(doc.uses_math, "help.md uses TeX math");

    // 2. Render standalone HTML across every bundled CSS style
    for style in BUNDLED_STYLES {
        prefs.html_style_name = style.name.to_string();
        let html = render_standalone_html(
            HELP_MARKDOWN,
            Some("WinDown Help"),
            &prefs,
            &paths,
            HtmlExportOptions::default(),
        );
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<title>WinDown Help</title>"));
    }

    // 3. Export multi-page vector PDF from official MacDown help.md
    let pdf_bytes =
        render_markdown_to_pdf_bytes(HELP_MARKDOWN, Some("WinDown Help"), &prefs).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert!(pdf_bytes.len() > 4_000);

    // 4. Verify all 15 editor themes and app icon data
    assert_eq!(BUNDLED_THEMES.len(), 15);
    let icon = build_app_icon_data();
    assert_eq!(icon.width, 64);
    assert_eq!(icon.height, 64);
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);

    // 5. Verify Mermaid & Graphviz SVG output inside full Markdown pipeline
    let diag_md = "```mermaid\nflowchart TD\n  A[Edit] --> B[Preview]\n```\n\n```graphviz\ndigraph X { A -> B; }\n```\n";
    let diag_doc = parse_markdown(diag_md, &prefs);
    assert!(diag_doc.uses_mermaid);
    assert!(diag_doc.uses_graphviz);
    assert!(diag_doc.body_html.contains("<svg"));
    assert!(render_diagram_to_svg(DiagramKind::Mermaid, "graph LR; A-->B;", false).contains("<svg"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}
