fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            if let Err(err) = embed_windows_icon_and_metadata() {
                println!("cargo:warning=Windows icon resource embedding skipped: {err}");
            }
        }
    }
}

#[cfg(windows)]
fn embed_windows_icon_and_metadata() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;

    let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);
    let ico_path = out_dir.join("windown.ico");

    let size = 256u32;
    let rgba = render_icon_rgba(size as usize);
    let img = image::RgbaImage::from_raw(size, size, rgba).ok_or("failed creating icon image")?;
    img.save_with_format(&ico_path, image::ImageFormat::Ico)?;

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().ok_or("invalid icon path")?);
    res.set("ProductName", "WinDown");
    res.set(
        "FileDescription",
        "WinDown — Fast Pure-Rust Markdown Editor",
    );
    res.set("LegalCopyright", "Copyright (c) 2014 Tzu-ping Chung, 2026 WinDown Contributors (MIT)");
    res.compile()?;
    Ok(())
}

#[cfg(windows)]
fn render_icon_rgba(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let scale = size as f32 / 64.0;

    for y in 0..size {
        for x in 0..size {
            let fx = (x as f32 + 0.5) / scale;
            let fy = (y as f32 + 0.5) / scale;

            let dx = (fx - 32.0).abs() - 16.0;
            let dy = (fy - 32.0).abs() - 16.0;
            let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() - 14.0;
            if dist > 0.8 {
                continue;
            }
            let alpha = (0.8 - dist).clamp(0.0, 1.0);

            let t = fy / 64.0;
            let mut r = (38.0 * (1.0 - t) + 24.0 * t) as u8;
            let mut g = (99.0 * (1.0 - t) + 58.0 * t) as u8;
            let mut b = (235.0 * (1.0 - t) + 178.0 * t) as u8;

            let ix = fx.floor() as i32;
            let iy = fy.floor() as i32;

            let in_m_left = (11..=16).contains(&ix) && (18..=46).contains(&iy);
            let in_m_right = (31..=36).contains(&ix) && (18..=46).contains(&iy);
            let diag_l = (18..=35).contains(&iy) && ((ix - 14) - ((iy - 18) * 10 / 17)).abs() <= 2;
            let diag_r = (18..=35).contains(&iy) && ((33 - ix) - ((iy - 18) * 10 / 17)).abs() <= 2;

            let in_arrow_stem = (44..=48).contains(&ix) && (18..=41).contains(&iy);
            let arrow_tip_dy = 46 - iy;
            let in_arrow_head =
                (37..=46).contains(&iy) && ((ix - 46).abs() <= arrow_tip_dy) && arrow_tip_dy <= 9;

            if in_m_left || in_m_right || diag_l || diag_r || in_arrow_stem || in_arrow_head {
                r = 255;
                g = 255;
                b = 255;
            }

            let idx = (y * size + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    rgba
}
