#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use windown::app::{WinDownApp, build_app_icon_data};
use windown::cli::{self, CliAction};
use windown::preferences::{AppPaths, Preferences};

#[cfg(windows)]
fn attach_parent_console_if_present() {
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // Safety: AttachConsole is a standard Win32 kernel32 call; returns 0 cleanly when launched from Explorer.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console_if_present() {}

fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    // Only probe piped stdin when `-` is explicitly passed so GUI launches from Explorer
    // with `windows_subsystem = "windows"` never misinterpret an unbound stdin handle.
    let explicit_stdin = raw_args.iter().skip(1).any(|a| a == "-");

    let action = match cli::parse_cli_args(raw_args, explicit_stdin) {
        Ok(act) => act,
        Err(err) => {
            attach_parent_console_if_present();
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };

    match action {
        CliAction::PrintHelp => {
            attach_parent_console_if_present();
            println!("{}", cli::help_text());
        }
        CliAction::PrintVersion => {
            attach_parent_console_if_present();
            println!("{}", cli::version_text());
        }
        CliAction::ExportHtml { input, output } => {
            attach_parent_console_if_present();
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
            attach_parent_console_if_present();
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
        CliAction::LaunchApp {
            targets,
            piped_stdin,
        } => {
            let paths = AppPaths::resolve();
            // Peek window size without mutating `first_version_installed` before `WinDownApp::new` runs
            let saved_prefs = std::fs::read_to_string(&paths.preferences_file)
                .ok()
                .and_then(|j| {
                    serde_json::from_str::<Preferences>(j.trim_start_matches('\u{feff}')).ok()
                })
                .unwrap_or_default();

            let viewport = egui::ViewportBuilder::default()
                .with_title("WinDown")
                .with_inner_size([
                    saved_prefs.window_width.clamp(720.0, 3840.0),
                    saved_prefs.window_height.clamp(480.0, 2160.0),
                ])
                .with_min_inner_size([640.0, 420.0])
                .with_drag_and_drop(true)
                .with_icon(build_app_icon_data());

            let native_options = eframe::NativeOptions {
                viewport,
                ..Default::default()
            };

            // Register macOS Apple Event handlers (`odoc` / `GURL`) before the AppKit run loop
            // starts so cold-launch Finder "Open With" and double-click events are captured.
            windown::macos_open::install_handlers();

            if let Err(err) = eframe::run_native(
                "WinDown",
                native_options,
                Box::new(move |cc| Ok(Box::new(WinDownApp::new(cc, targets, piped_stdin)))),
            ) {
                attach_parent_console_if_present();
                eprintln!("WinDown failed to start GUI: {err}");
                std::process::exit(1);
            }
        }
    }
}
