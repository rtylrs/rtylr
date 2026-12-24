use super::Query;

fn clean(s: &str) -> String {
    let s = s.trim();
    s.strip_prefix('#')
        .unwrap_or(s)
        .replace(' ', "_")
        .replace(['/', '\0', '\r', '\n'], "")
}
fn enabled(s: &str) -> bool {
    !matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "false" | "off" | "none" | "no"
    )
}
fn dimension(s: &str) -> Result<i64, String> {
    let raw = s.strip_suffix('p').unwrap_or(s);
    let v = raw
        .parse::<f64>()
        .map_err(|_| format!("invalid dimension: {raw}"))?;
    if v < 0.0 {
        return Err("dimension must not be negative".into());
    }
    Ok(v.round() as i64)
}
pub(super) fn ratio(raw: &str, mut w: i64, mut h: i64) -> Result<(i64, i64), String> {
    let invalid = || format!("invalid crop ratio: {raw}");
    let (a, b) = raw.split_once(':').ok_or_else(invalid)?;
    let parse = |v: &str| {
        v.parse::<f64>()
            .ok()
            .filter(|n| *n > 0.0)
            .ok_or_else(invalid)
    };
    let (a, b) = (parse(a)?, parse(b)?);
    if w == 0 && h == 0 {
        return Err("ratio crop requires width or height".into());
    }
    if w == 0 {
        w = (h as f64 * a / b).round() as i64
    }
    if h == 0 {
        h = (w as f64 * b / a).round() as i64
    }
    Ok((w, h))
}
fn list(raw: &str) -> Vec<&str> {
    raw.split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}
fn crop(raw: &str, w: i64, h: i64, pre: bool) -> Result<(String, i64, i64), String> {
    let parts = list(raw);
    let Some(first) = parts.first() else {
        return Ok((String::new(), w, h));
    };
    let (mut width, mut height) = if first.contains(':') {
        ratio(first, w, h)?
    } else {
        (
            dimension(first)?,
            parts
                .get(1)
                .and_then(|v| dimension(v).ok())
                .unwrap_or_default(),
        )
    };
    if width == 0 {
        width = w
    }
    if height == 0 {
        height = h
    }
    if width == 0 || height == 0 {
        return Err("crop requires width and height".into());
    }
    let mut mode = if pre { "crop" } else { "fill" };
    let mut extras = String::new();
    for part in &parts[1..] {
        if part.starts_with("offset-x") || part.starts_with("offset-y") {
            return Err("crop offset positioning is not supported".into());
        }
        if part.starts_with(['x', 'y']) {
            mode = "crop";
            extras.push_str(&format!(",{}_{}", &part[..1], &part[1..]));
        }
    }
    let gravity = if parts.contains(&"smart") {
        ",g_auto"
    } else {
        ""
    };
    Ok((
        format!("w_{width},h_{height},c_{mode}{gravity}{extras}"),
        width,
        height,
    ))
}

fn text(raw: &str) -> String {
    let mut value = raw
        .replace('\0', "")
        .replace([',', '/'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_");
    while value.len() > 200 {
        value.pop();
    }
    value
}

fn overlay(steps: &mut Vec<String>, caption: &str, font: &str, options: [&str; 5]) {
    if caption.is_empty() {
        return;
    }
    let mut token = format!("txt_{}", text(caption));
    let font = text(font);
    if !font.is_empty() {
        token.push_str(&format!(",font_{font}"))
    }
    for (name, value) in ["tc", "tw", "tg", "tm", "to"].into_iter().zip(options) {
        let v = clean(value);
        if !v.is_empty() {
            token.push_str(&format!(",{name}_{v}"))
        }
    }
    steps.push(token);
}

pub(super) fn append(
    q: &Query,
    steps: &mut Vec<String>,
    w: &mut i64,
    h: &mut i64,
    fit: &str,
) -> Result<(), String> {
    let pre = q.get("precrop");
    if !pre.trim().is_empty() {
        steps.push(crop(pre, *w, *h, true)?.0)
    }
    let effect = |steps: &mut Vec<String>, name: &str, value: &str, default: &str| {
        if enabled(value) {
            let value = if matches!(value, "1" | "true" | "on") {
                default
            } else {
                value
            };
            steps.push(if default.is_empty() {
                format!("e_{name}")
            } else {
                format!("e_{name}:{}", clean(value))
            });
        }
    };
    effect(steps, "trim", q.get("trim").trim(), "10");
    let raw = q.get("crop").trim();
    if !raw.is_empty() {
        let (step, width, height) = crop(raw, *w, *h, false)?;
        (*w, *h) = (width, height);
        steps.push(step);
    } else if *w > 0 || *h > 0 {
        let x = clean(q.get("x"));
        let y = clean(q.get("y"));
        let mode = if !x.is_empty() || !y.is_empty() {
            "crop"
        } else {
            match fit {
                "cover" | "crop" | "fill" => "fill",
                "bounds" | "contain" => "fit",
                other => other,
            }
        };
        let mut fields = Vec::new();
        if *w > 0 {
            fields.push(format!("w_{w}"))
        }
        if *h > 0 {
            fields.push(format!("h_{h}"))
        }
        fields.push(format!("c_{mode}"));
        for (key, v) in [("g", clean(q.first(&["gravity", "g"]))), ("x", x), ("y", y)] {
            if !v.is_empty() {
                fields.push(format!("{key}_{v}"))
            }
        }
        steps.push(fields.join(","));
    }
    let orient = q.first(&["orient", "rotate"]);
    match orient.to_ascii_lowercase().as_str() {
        "" | "auto" => {}
        "90" | "r90" => steps.push("a_90".into()),
        "180" | "r180" => steps.push("a_180".into()),
        "270" | "r270" | "-90" => steps.push("a_270".into()),
        "v" | "flip" | "vflip" => steps.push("fx_flip".into()),
        "h" | "flop" | "hflip" => steps.push("fx_flop".into()),
        _ => steps.push(format!("a_{}", clean(orient))),
    }
    let bg = clean(q.first(&["bg-color", "background", "b"]));
    if let [a, b, ..] = list(&q.get("canvas").replace(['x', 'X'], ",")).as_slice() {
        if let (Ok(x), Ok(y)) = (dimension(a), dimension(b)) {
            if x > 0 && y > 0 {
                let mut canvas = format!("w_{x},h_{y},c_pad");
                if !bg.is_empty() {
                    canvas.push_str(&format!(",b_{bg}"))
                }
                steps.push(canvas);
            }
        }
    }
    for key in ["pad", "border"] {
        let parts = list(q.get(key));
        if let Some(n) = parts
            .first()
            .and_then(|p| dimension(p).ok())
            .filter(|v| (1..=2000).contains(v))
        {
            let mut color = if key == "pad" {
                bg.clone()
            } else {
                parts.get(1).map(|v| clean(v)).unwrap_or_else(|| {
                    q.first(&["border-color", "bg-color", "background", "b"])
                        .into()
                })
            };
            if color.is_empty() {
                color = if key == "pad" { "transparent" } else { "black" }.into()
            }
            steps.push(format!("bo_{n}:{color}"));
        }
    }
    for name in ["brightness", "contrast", "saturation"] {
        if !q.get(name).is_empty() {
            steps.push(format!("e_{name}:{}", clean(q.get(name))))
        }
    }
    for (name, value) in [
        ("grayscale", q.get("bw")),
        ("grayscale", q.first(&["grayscale", "greyscale"])),
        ("sepia", q.get("sepia")),
        ("normalize", q.first(&["normalize", "improve"])),
        ("negate", q.get("negate")),
        ("invert", q.get("invert")),
    ] {
        effect(steps, name, value, "")
    }
    let args = |s: &str| clean(&s.replace(',', ":").replace('#', ""));
    for name in ["hue", "gamma", "colorize", "tint", "duotone"] {
        let v = q.get(name);
        if !v.is_empty() {
            steps.push(format!(
                "e_{name}:{}",
                if matches!(name, "hue" | "gamma") {
                    clean(v)
                } else {
                    args(v)
                }
            ))
        }
    }
    for (key, name, default) in [
        ("pixelate", "pixelate", "8"),
        ("posterize", "posterize", "4"),
        ("threshold", "blackwhite", "128"),
        ("edge", "edge_detect", ""),
        ("emboss", "emboss", ""),
        ("oil", "oil_paint", "5"),
        ("median", "median", "5"),
        ("sharpen", "sharpen", "100"),
        ("blur", "blur", "300"),
        ("vignette", "vignette", "30"),
    ] {
        effect(steps, name, q.get(key), default)
    }
    let e = q.first(&["effect", "e"]);
    if !e.is_empty() {
        steps.push(if e.starts_with("e_") {
            clean(e)
        } else {
            format!("e_{}", args(e))
        })
    }
    for (key, v) in [
        ("r", q.first(&["radius", "round"])),
        ("o", q.first(&["opacity", "o"])),
    ] {
        if !v.is_empty() {
            steps.push(format!("{key}_{}", clean(v)))
        }
    }
    if !q.get("fl").is_empty() {
        steps.push(format!("fl_{}", clean(&q.get("fl").replace(',', "."))))
    }
    for name in ["flip", "flop"] {
        if enabled(q.get(name)) {
            steps.push(format!("fx_{name}"))
        }
    }
    if !q.get("scale").is_empty() {
        steps.push(format!("z_{}", clean(q.get("scale"))))
    }
    overlay(
        steps,
        q.first(&["text", "txt", "caption"]),
        q.first(&["font", "tf"]),
        [
            q.get("tc"),
            q.get("tw"),
            q.get("tg"),
            q.get("tm"),
            q.first(&["text-opacity", "to"]),
        ],
    );
    let wm = q.first(&["wm-text", "watermark", "wm"]);
    if ["http://", "https://", "//"]
        .iter()
        .any(|prefix| wm.to_ascii_lowercase().starts_with(prefix))
    {
        return Err("remote image watermarks are not supported".into());
    }
    overlay(
        steps,
        wm,
        q.first(&["wm-font", "font", "tf"]),
        [
            q.first(&["wm-color", "tc"]),
            q.get("wm-width"),
            q.first(&["wm-gravity", "tg"]),
            q.first(&["wm-margin", "tm"]),
            q.get("wm-opacity"),
        ],
    );
    steps.retain(|s| !s.trim().is_empty());
    Ok(())
}
