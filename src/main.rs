pub mod assets;

fn main() {
    println!(
        "WinDown v{} — Cross-platform Rust port of MacDown ({} styles, {} themes bundled)",
        env!("CARGO_PKG_VERSION"),
        assets::BUNDLED_STYLES.len(),
        assets::BUNDLED_THEMES.len()
    );
}
