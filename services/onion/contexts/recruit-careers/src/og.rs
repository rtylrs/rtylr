use image::{ImageFormat, Rgba, RgbaImage};
use sha2::{Digest, Sha256};
use std::io::Cursor;

use crate::domain::Customization;

const FONT: &[(char, &str)] = &[
    ('A', "010/101/111/101/101"),
    ('B', "110/101/110/101/110"),
    ('C', "011/100/100/100/011"),
    ('D', "110/101/101/101/110"),
    ('E', "111/100/110/100/111"),
    ('F', "111/100/110/100/100"),
    ('G', "011/100/101/101/011"),
    ('H', "101/101/111/101/101"),
    ('I', "111/010/010/010/111"),
    ('J', "001/001/001/101/010"),
    ('K', "101/101/110/101/101"),
    ('L', "100/100/100/100/111"),
    ('M', "101/111/111/101/101"),
    ('N', "101/111/111/111/101"),
    ('O', "010/101/101/101/010"),
    ('P', "110/101/110/100/100"),
    ('Q', "010/101/101/111/011"),
    ('R', "110/101/110/101/101"),
    ('S', "011/100/010/001/110"),
    ('T', "111/010/010/010/010"),
    ('U', "101/101/101/101/111"),
    ('V', "101/101/101/101/010"),
    ('W', "101/101/111/111/101"),
    ('X', "101/101/010/101/101"),
    ('Y', "101/101/010/010/010"),
    ('Z', "111/001/010/100/111"),
    ('0', "111/101/101/101/111"),
    ('1', "010/110/010/010/111"),
    ('2', "110/001/010/100/111"),
    ('3', "110/001/010/001/110"),
    ('4', "101/101/111/001/001"),
    ('5', "111/100/110/001/110"),
    ('6', "011/100/110/101/010"),
    ('7', "111/001/010/010/010"),
    ('8', "010/101/010/101/010"),
    ('9', "010/101/011/001/110"),
    ('-', "000/000/111/000/000"),
    ('.', "000/000/000/000/010"),
    ('/', "001/001/010/100/100"),
    (':', "000/010/000/010/000"),
    ('&', "010/101/010/101/011"),
    (' ', "000/000/000/000/000"),
];

fn glyph(ch: char) -> Option<Vec<Vec<u8>>> {
    let ch = ch.to_ascii_uppercase();
    let (_, rows) = FONT.iter().find(|(candidate, _)| *candidate == ch)?;
    Some(
        rows.split('/')
            .map(|row| row.bytes().map(|b| u8::from(b == b'1')).collect())
            .collect(),
    )
}

fn draw_text(img: &mut RgbaImage, mut x: i32, y: i32, text: &str, color: Rgba<u8>, scale: i32) {
    for ch in text.chars() {
        if let Some(rows) = glyph(ch) {
            for (row_index, row) in rows.iter().enumerate() {
                for (col_index, pixel) in row.iter().enumerate() {
                    if *pixel == 0 {
                        continue;
                    }
                    let px = x + col_index as i32 * scale;
                    let py = y + row_index as i32 * scale;
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let cx = px + dx;
                            let cy = py + dy;
                            if cx >= 0
                                && cy >= 0
                                && (cx as u32) < img.width()
                                && (cy as u32) < img.height()
                            {
                                img.put_pixel(cx as u32, cy as u32, color);
                            }
                        }
                    }
                }
            }
            x += 4 * scale;
        } else {
            x += 3 * scale;
        }
    }
}

fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * 4 * scale
}

fn parse_hex_or(raw: &str, fallback: [u8; 3]) -> [u8; 3] {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() != 6 {
        return fallback;
    }
    let mut out = [0u8; 3];
    for index in 0..3 {
        let Ok(value) = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16) else {
            return fallback;
        };
        out[index] = value;
    }
    out
}

fn wrap_words(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if candidate.chars().count() <= max_chars {
            current = candidate;
        } else {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

pub fn etag(custom: &Customization) -> String {
    // The legacy ogCardETag writes a NUL delimiter after every field except template.
    let mut hasher = Sha256::new();
    hasher.update(custom.brand_name.as_bytes());
    hasher.update([0]);
    hasher.update(custom.tagline.as_bytes());
    hasher.update([0]);
    hasher.update(custom.primary_color.as_bytes());
    hasher.update([0]);
    hasher.update(custom.accent_color.as_bytes());
    hasher.update([0]);
    hasher.update(custom.bg_color.as_bytes());
    hasher.update([0]);
    hasher.update(custom.text_color.as_bytes());
    hasher.update([0]);
    hasher.update(custom.muted_text_color.as_bytes());
    hasher.update([0]);
    hasher.update(custom.template.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("\"{hex}\"")
}

pub fn render(custom: &Customization) -> Result<Vec<u8>, String> {
    let (width, height) = (1200u32, 630u32);
    let bg = parse_hex_or(&custom.bg_color, [0xfa, 0xfa, 0xf9]);
    let accent = parse_hex_or(
        &custom.accent_color,
        parse_hex_or(&custom.primary_color, [0x11, 0x11, 0x11]),
    );
    let foreground = parse_hex_or(&custom.text_color, [0x18, 0x18, 0x1b]);
    let muted = parse_hex_or(&custom.muted_text_color, [0x6b, 0x72, 0x80]);

    let mut image = RgbaImage::from_pixel(width, height, Rgba([bg[0], bg[1], bg[2], 255]));
    for y in 0..height {
        for x in 0..18u32 {
            image.put_pixel(x, y, Rgba([accent[0], accent[1], accent[2], 255]));
        }
    }

    let brand_name = if custom.brand_name.is_empty() {
        "Open roles".to_string()
    } else {
        custom.brand_name.clone()
    };
    let tagline = if custom.tagline.is_empty() {
        format!("Careers at {brand_name}")
    } else {
        custom.tagline.clone()
    };

    let side_pad = 96i32;
    let max_width = width as i32 - side_pad * 2;
    let fg = Rgba([foreground[0], foreground[1], foreground[2], 255]);
    let muted_color = Rgba([muted[0], muted[1], muted[2], 255]);

    let eyebrow = "CAREERS · POWERED BY RTYLR";
    draw_text(&mut image, side_pad, 120, eyebrow, muted_color, 2);

    let mut scale = 10;
    while scale > 5 && text_width(&brand_name, scale) > max_width {
        scale -= 1;
    }
    draw_text(&mut image, side_pad, 230, &brand_name, fg, scale);

    let max_chars = (max_width / (4 * 4)).max(10) as usize;
    for (index, line) in wrap_words(&tagline, max_chars)
        .into_iter()
        .take(3)
        .enumerate()
    {
        draw_text(&mut image, side_pad, 360 + index as i32 * 44, &line, fg, 4);
    }

    draw_text(
        &mut image,
        side_pad,
        height as i32 - 96,
        &format!("recruit.rtylr.com/{}", custom.slug),
        muted_color,
        2,
    );

    let mut cursor = Cursor::new(Vec::new());
    image
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(cursor.into_inner())
}
