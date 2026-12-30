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
            println!(
                "Exporting HTML from {} to {}...",
                input.display(),
                output.display()
            );
        }
        CliAction::ExportPdf { input, output } => {
            println!(
                "Exporting PDF from {} to {}...",
                input.display(),
                output.display()
            );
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
