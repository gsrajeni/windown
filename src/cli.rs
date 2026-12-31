use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};

/// A file open request resolved from CLI positional args or `x-windown://` / `x-macdown://` URLs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTarget {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// Parsed command-line invocation mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    PrintHelp,
    PrintVersion,
    ExportHtml {
        input: PathBuf,
        output: PathBuf,
    },
    ExportPdf {
        input: PathBuf,
        output: PathBuf,
    },
    LaunchApp {
        targets: Vec<OpenTarget>,
        piped_stdin: Option<String>,
    },
}

/// Parse command-line arguments (porting MacDown's `macdown-cmd` `MPArgumentProcessor`
/// plus `x-macdown://` / `x-windown://` URL support and headless export flags).
pub fn parse_cli_args<I, S>(args: I, read_stdin_if_piped: bool) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let raw_args: Vec<String> = args.into_iter().map(Into::into).collect();
    let mut targets = Vec::new();
    let mut force_stdin = false;

    let mut i = 1;
    while i < raw_args.len() {
        let arg = &raw_args[i];
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::PrintHelp),
            "-v" | "--version" => return Ok(CliAction::PrintVersion),
            "-" => {
                force_stdin = true;
            }
            "--export-html" => {
                if i + 2 >= raw_args.len() {
                    return Err("usage: windown --export-html <INPUT.md> <OUTPUT.html>".to_string());
                }
                return Ok(CliAction::ExportHtml {
                    input: PathBuf::from(&raw_args[i + 1]),
                    output: PathBuf::from(&raw_args[i + 2]),
                });
            }
            "--export-pdf" => {
                if i + 2 >= raw_args.len() {
                    return Err("usage: windown --export-pdf <INPUT.md> <OUTPUT.pdf>".to_string());
                }
                return Ok(CliAction::ExportPdf {
                    input: PathBuf::from(&raw_args[i + 1]),
                    output: PathBuf::from(&raw_args[i + 2]),
                });
            }
            other if other.starts_with("x-macdown://") || other.starts_with("x-windown://") => {
                if let Some(target) = parse_url_scheme(other) {
                    targets.push(target);
                }
            }
            // macOS LaunchServices sometimes passes `-psn_0_...` to GUI bundles.
            other if other.starts_with("-psn_") => {}
            other if other.starts_with('-') => {
                return Err(format!(
                    "Unknown option '{other}'. Run 'windown --help' for usage."
                ));
            }
            path_str => {
                targets.push(OpenTarget {
                    path: PathBuf::from(path_str),
                    line: None,
                    column: None,
                });
            }
        }
        i += 1;
    }

    let mut piped_stdin = None;
    if force_stdin || (read_stdin_if_piped && targets.is_empty() && !io::stdin().is_terminal()) {
        let mut buf = String::new();
        if io::stdin().read_to_string(&mut buf).is_ok() && !buf.is_empty() {
            piped_stdin = Some(buf);
        }
    }

    Ok(CliAction::LaunchApp {
        targets,
        piped_stdin,
    })
}

pub fn help_text() -> String {
    format!(
        "WinDown {} — Fast, lightweight, pure-Rust Markdown editor (MacDown port)\n\n\
         USAGE:\n\
         \x20   windown [OPTIONS] [FILE ...]\n\
         \x20   cat README.md | windown -\n\n\
         OPTIONS:\n\
         \x20   -h, --help                         Print this help message and exit.\n\
         \x20   -v, --version                      Print the version and exit.\n\
         \x20   --export-html <IN.md> <OUT.html>   Render Markdown to standalone HTML and exit.\n\
         \x20   --export-pdf  <IN.md> <OUT.pdf>    Render Markdown to vector PDF and exit.\n\n\
         URL SCHEME:\n\
         \x20   x-windown://open?url=file:///path/to/file.md&line=10&column=1\n\
         \x20   x-macdown://open?url=file:///path/to/file.md&line=10&column=1",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn version_text() -> String {
    format!(
        "WinDown {} ({}/{})",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    )
}

/// Parse `x-macdown://open?url=file:///path/to/file.md&line=123&column=45`
/// or `x-windown://open?url=...` (porting `[MPMainController openUrlSchemeAppleEvent]`).
pub fn parse_url_scheme(raw: &str) -> Option<OpenTarget> {
    let rest = raw
        .strip_prefix("x-windown://")
        .or_else(|| raw.strip_prefix("x-macdown://"))?;
    let (host, query) = rest.split_once('?')?;
    if !host.trim_end_matches('/').eq_ignore_ascii_case("open") {
        return None;
    }

    let mut file_url: Option<String> = None;
    let mut line: Option<usize> = None;
    let mut column: Option<usize> = None;

    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let decoded = percent_decode(v);
        match k {
            "url" => file_url = Some(decoded),
            "line" => line = decoded.parse().ok(),
            "column" => column = decoded.parse().ok(),
            _ => {}
        }
    }

    let url_val = file_url?;
    let cleaned = if let Some(stripped) = url_val.strip_prefix("file:///") {
        if cfg!(windows) && stripped.as_bytes().get(1) == Some(&b':') {
            PathBuf::from(stripped.replace('/', "\\"))
        } else {
            PathBuf::from(format!("/{stripped}"))
        }
    } else if let Some(stripped) = url_val.strip_prefix("file://") {
        PathBuf::from(stripped)
    } else {
        PathBuf::from(url_val)
    };

    Some(OpenTarget {
        path: cleaned,
        line,
        column,
    })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(val) = u8::from_str_radix(hex_str, 16)
            {
                out.push(val);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Cross-platform shell CLI launcher installer/detector (porting `MPTerminalPreferencesViewController`).
#[derive(Debug, Clone)]
pub struct ShellUtilityStatus {
    pub installed_path: Option<PathBuf>,
    pub target_install_path: PathBuf,
}

impl ShellUtilityStatus {
    pub fn detect() -> Self {
        let target = preferred_shell_install_path();
        let installed = find_installed_shell_utility(&target);
        Self {
            installed_path: installed,
            target_install_path: target,
        }
    }

    pub fn install() -> Result<PathBuf, String> {
        let exe = env::current_exe().map_err(|e| format!("Cannot locate executable: {e}"))?;
        let target = preferred_shell_install_path();
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }

        #[cfg(windows)]
        {
            let script = format!("@echo off\r\n\"{}\" %*\r\n", exe.display());
            fs::write(&target, script)
                .map_err(|e| format!("Failed writing {}: {e}", target.display()))?;
        }

        #[cfg(unix)]
        {
            if target.exists() {
                let _ = fs::remove_file(&target);
            }
            std::os::unix::fs::symlink(&exe, &target).or_else(|_| {
                let script = format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", exe.display());
                fs::write(&target, script).and_then(|_| {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o755))
                })
            }).map_err(|e| format!("Failed installing {}: {e}", target.display()))?;
        }

        Ok(target)
    }

    pub fn uninstall(path: &Path) -> Result<(), String> {
        if path.exists() {
            fs::remove_file(path)
                .map_err(|e| format!("Failed removing {}: {e}", path.display()))?;
        }
        Ok(())
    }
}

fn preferred_shell_install_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
            let win_apps = PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("WindowsApps");
            if win_apps.is_dir() {
                return win_apps.join("windown.cmd");
            }
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".cargo")
            .join("bin")
            .join("windown.cmd")
    }

    #[cfg(not(windows))]
    {
        let usr_local = PathBuf::from("/usr/local/bin");
        if usr_local.is_dir()
            && fs::metadata(&usr_local)
                .map(|m| !m.permissions().readonly())
                .unwrap_or(false)
        {
            return usr_local.join("windown");
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local")
            .join("bin")
            .join("windown")
    }
}

fn find_installed_shell_utility(preferred: &Path) -> Option<PathBuf> {
    if preferred.exists() {
        return Some(preferred.to_path_buf());
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for candidate in if cfg!(windows) {
            &["windown.cmd", "windown.exe", "windown.bat"][..]
        } else {
            &["windown"][..]
        } {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_argument_parsing_covers_flags_files_and_urls() {
        assert_eq!(
            parse_cli_args(["windown", "--version"], false).unwrap(),
            CliAction::PrintVersion
        );
        assert_eq!(
            parse_cli_args(["windown", "-h"], false).unwrap(),
            CliAction::PrintHelp
        );
        assert_eq!(
            parse_cli_args(["windown", "--export-html", "a.md", "a.html"], false).unwrap(),
            CliAction::ExportHtml {
                input: PathBuf::from("a.md"),
                output: PathBuf::from("a.html"),
            }
        );

        assert_eq!(
            parse_cli_args(["windown", "-psn_0_123456"], false).unwrap(),
            CliAction::LaunchApp {
                targets: vec![],
                piped_stdin: None,
            }
        );

        let url_action = parse_cli_args(
            [
                "windown",
                "x-macdown://open?url=file:///tmp/notes%201.md&line=42&column=7",
                "README.md",
            ],
            false,
        )
        .unwrap();

        match url_action {
            CliAction::LaunchApp { targets, .. } => {
                assert_eq!(targets.len(), 2);
                assert_eq!(targets[0].line, Some(42));
                assert_eq!(targets[0].column, Some(7));
                assert!(targets[0].path.to_string_lossy().contains("notes 1.md"));
                assert_eq!(targets[1].path, PathBuf::from("README.md"));
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }
}
