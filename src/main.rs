use windown::cli::{self, CliAction};
use windown::preferences::{AppPaths, Preferences};

fn main() {
    let action = match cli::parse_cli_args(std::env::args(), true) {
        Ok(act) => act,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };

    match action {
        CliAction::PrintHelp => {
            println!("{}", cli::help_text());
        }
        CliAction::PrintVersion => {
            println!("{}", cli::version_text());
        }
        CliAction::ExportHtml { input, output } => {
            let paths = AppPaths::resolve();
            let _ = paths.ensure_provisioned();
            let (prefs, _) = Preferences::load_or_init(&paths);
            let md = std::fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("error reading {}: {e}", input.display());
                std::process::exit(1);
            });
            let stem = input.file_stem().and_then(|s| s.to_str());
            let html = windown::markdown::render_standalone_html(
                &md,
                stem,
                &prefs,
                &paths,
                windown::markdown::HtmlExportOptions::default(),
            );
            std::fs::write(&output, html).unwrap_or_else(|e| {
                eprintln!("error writing {}: {e}", output.display());
                std::process::exit(1);
            });
        }
        CliAction::ExportPdf { input, output } => {
            let paths = AppPaths::resolve();
            let _ = paths.ensure_provisioned();
            let (prefs, _) = Preferences::load_or_init(&paths);
            let md = std::fs::read_to_string(&input).unwrap_or_else(|e| {
                eprintln!("error reading {}: {e}", input.display());
                std::process::exit(1);
            });
            let stem = input.file_stem().and_then(|s| s.to_str());
            if let Err(err) = windown::pdf::export_markdown_to_pdf(&md, stem, &prefs, &output) {
                eprintln!("error exporting PDF: {err}");
                std::process::exit(1);
            }
        }
        CliAction::LaunchApp { targets, .. } => {
            let paths = AppPaths::resolve();
            let _ = paths.ensure_provisioned();
            let (prefs, _) = Preferences::load_or_init(&paths);
            println!(
                "{} ready (style: {}, theme: {}, targets: {})",
                cli::version_text(),
                prefs.html_style_name,
                prefs.editor_style_name,
                targets.len()
            );
        }
    }
}
