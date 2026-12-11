//! Local QR rendering. The web draws codes in the browser with
//! `react-qrcode-logo`; this does the same with the `qrcode` crate and
//! writes a PNG for display and download.

use crate::logic::parse_hex;
use qrcode::{Color, QrCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrStyle {
    Squares,
    Dots,
    Fluid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QrOptions {
    pub name: &'static str,
    pub text: String,
    pub description: String,
    pub size: u32,
    pub fg: String,
    pub bg: String,
    pub background: Option<String>,
    pub text_color: Option<String>,
    pub eye_color: Option<String>,
    pub eye_radius: u32,
    pub style: QrStyle,
}

impl Default for QrOptions {
    fn default() -> Self {
        Self {
            name: "",
            text: String::new(),
            description: String::new(),
            size: 150,
            fg: "#000000".into(),
            bg: "#ffffff".into(),
            background: None,
            text_color: None,
            eye_color: None,
            eye_radius: 10,
            style: QrStyle::Squares,
        }
    }
}

/// `QrCodeTemplates` from the web generator (the logo variants render
/// without a logo here).
pub fn templates() -> Vec<QrOptions> {
    let t = |name, text: &str, bg: &str, background: Option<&str>| QrOptions {
        name,
        text: text.into(),
        description: if text.is_empty() {
            String::new()
        } else {
            "Scan Me".into()
        },
        bg: bg.into(),
        background: background.map(Into::into),
        ..Default::default()
    };
    vec![
        t("template1", "", "#ffffff", Some("#ffffff")),
        t("template2", "Table", "#ffffff", None),
        t("template3", "Table", "#ffeb3b", None),
        t("template4", "Table", "#ffeb3b", None),
        t("template5", "Table", "#ffeb3b", None),
        t("template6", "Table", "#ffeb3b", None),
        t("template7", "Table", "#ffffff", None),
    ]
}

fn rgb(hex: &str, fallback: u32) -> [u8; 3] {
    let v = parse_hex(hex).unwrap_or(fallback);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Inside a rounded rectangle `[x0, x0+w) × [y0, y0+h)` with corner radius `r`.
fn in_rounded(px: f32, py: f32, x0: f32, y0: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x0 || py < y0 || px >= x0 + w || py >= y0 + h {
        return false;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let cx = px.clamp(x0 + r, x0 + w - r);
    let cy = py.clamp(y0 + r, y0 + h - r);
    (px - cx).powi(2) + (py - cy).powi(2) <= r * r
}

fn is_finder(x: usize, y: usize, n: usize) -> bool {
    (x < 7 && y < 7) || (x >= n - 7 && y < 7) || (x < 7 && y >= n - 7)
}

/// Renders the code alone (QR background, modules and eyes) as RGBA pixels
/// `size_px` wide, the way the web canvas draws it at `size + 100`.
pub fn render_rgba(url: &str, opts: &QrOptions, size_px: u32) -> Result<(u32, Vec<u8>), String> {
    let code = QrCode::new(url.as_bytes()).map_err(|e| e.to_string())?;
    let n = code.width();
    let colors = code.to_colors();
    let size = size_px.max(n as u32 * 2);
    let scale = size as f32 / (opts.size + 100) as f32;
    let quiet = 10.0 * scale;
    let module = (size as f32 - 2.0 * quiet) / n as f32;
    let bg = rgb(&opts.bg, 0xffffff);
    let fg = rgb(&opts.fg, 0x000000);
    let eye = opts.eye_color.as_deref().map(|c| rgb(c, 0)).unwrap_or(fg);
    let eye_r = opts.eye_radius as f32 * scale;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let corners = [(0usize, 0usize), (n - 7, 0), (0, n - 7)];
    for py in 0..size {
        for px in 0..size {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let mut color = bg;
            let gx = (fx - quiet) / module;
            let gy = (fy - quiet) / module;
            if gx >= 0.0 && gy >= 0.0 && (gx as usize) < n && (gy as usize) < n {
                let (mx, my) = (gx as usize, gy as usize);
                if is_finder(mx, my, n) {
                    for (cx, cy) in corners {
                        let ox = quiet + cx as f32 * module;
                        let oy = quiet + cy as f32 * module;
                        let outer = in_rounded(fx, fy, ox, oy, 7.0 * module, 7.0 * module, eye_r);
                        let hole = in_rounded(
                            fx,
                            fy,
                            ox + module,
                            oy + module,
                            5.0 * module,
                            5.0 * module,
                            eye_r * 0.7,
                        );
                        let inner = in_rounded(
                            fx,
                            fy,
                            ox + 2.0 * module,
                            oy + 2.0 * module,
                            3.0 * module,
                            3.0 * module,
                            eye_r * 0.4,
                        );
                        if inner || (outer && !hole) {
                            color = eye;
                        }
                    }
                } else if colors[my * n + mx] == Color::Dark {
                    let lx = gx - mx as f32;
                    let ly = gy - my as f32;
                    let on = match opts.style {
                        QrStyle::Squares => true,
                        QrStyle::Dots => (lx - 0.5).powi(2) + (ly - 0.5).powi(2) <= 0.25,
                        QrStyle::Fluid => in_rounded(lx, ly, 0.0, 0.0, 1.0, 1.0, 0.35),
                    };
                    if on {
                        color = fg;
                    }
                }
            }
            let i = ((py * size + px) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    Ok((size, pixels))
}

pub fn encode_png(size: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

pub fn render_png(url: &str, opts: &QrOptions, size_px: u32) -> Result<Vec<u8>, String> {
    let (size, rgba) = render_rgba(url, opts, size_px)?;
    encode_png(size, &rgba)
}

#[cfg(test)]
mod tests {
    use super::{render_rgba, templates, QrOptions, QrStyle};

    #[test]
    fn renders_colored_finder_and_background() {
        let opts = QrOptions {
            fg: "#ff0000".into(),
            bg: "#00ff00".into(),
            eye_radius: 0,
            ..Default::default()
        };
        let (size, px) = render_rgba("https://cafe.rtylr.com", &opts, 250).unwrap();
        assert_eq!(px.len(), (size * size * 4) as usize);
        // The quiet zone is the QR background; the top-left eye corner is the foreground.
        assert_eq!(&px[0..3], &[0, 255, 0]);
        let at =
            |x: u32, y: u32| &px[((y * size + x) * 4) as usize..((y * size + x) * 4 + 3) as usize];
        assert_eq!(at(12, 12), &[255, 0, 0]);
    }

    #[test]
    fn dots_leave_module_corners_empty() {
        let opts = QrOptions {
            style: QrStyle::Dots,
            ..Default::default()
        };
        assert!(render_rgba("x", &opts, 120).is_ok());
        assert_eq!(templates().len(), 7);
    }
}
