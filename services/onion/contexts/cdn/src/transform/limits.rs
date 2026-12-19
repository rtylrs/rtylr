pub(super) fn validate(width: i64, height: i64, quality: i64, chain: &str) -> Result<(), String> {
    if !(0..=8000).contains(&width) {
        return Err("width must be between 0 and 8000".into());
    }
    if !(0..=8000).contains(&height) {
        return Err("height must be between 0 and 8000".into());
    }
    if width * height > 24_000_000 {
        return Err("requested dimensions exceed the 24000000 pixel limit".into());
    }
    if chain.len() > 2048 {
        return Err("transformation chain is too long".into());
    }
    if chain.contains(['\0', '\r', '\n']) {
        return Err("transformation chain contains invalid characters".into());
    }
    if chain.is_empty() && width == 0 && height == 0 {
        return Err("at least one of width or height must be specified".into());
    }
    if !(1..=100).contains(&quality) {
        return Err("quality must be between 1 and 100".into());
    }
    let mut canvas = [8000.0; 2];
    let check = |size: [f64; 2]| {
        if size[0] * size[1] > 24_000_000.0 {
            Err("chain dimensions exceed the 24000000 pixel limit".to_owned())
        } else {
            Ok(())
        }
    };
    for step in chain.split('/') {
        let mut resize = [0; 2];
        let mut scale = 1.0;
        let mut border = 0;
        for (key, value) in step.split(',').filter_map(|t| t.split_once('_')) {
            match key.to_ascii_lowercase().as_str() {
                axis @ ("w" | "h") => {
                    resize[usize::from(axis == "h")] = value
                        .parse::<i64>()
                        .ok()
                        .filter(|n| (0..=8000).contains(n))
                        .ok_or_else(|| format!("chain {axis} must be between 0 and 8000"))?
                }
                "z" => {
                    scale = value
                        .parse::<f64>()
                        .ok()
                        .filter(|n| *n > 0.0 && *n <= 4.0)
                        .ok_or("chain scale must be greater than 0 and at most 4x")?
                }
                "bo" => {
                    border += value
                        .split(':')
                        .next()
                        .and_then(|s| s.parse::<i64>().ok())
                        .filter(|n| (1..=2000).contains(n))
                        .ok_or("chain border must be between 1 and 2000")?
                }
                "e" => {
                    let Some((effect, arg)) = value.split_once(':') else {
                        continue;
                    };
                    let effect = effect.to_ascii_lowercase();
                    if !matches!(effect.as_str(), "blur" | "median" | "oil_paint") {
                        continue;
                    }
                    let n = arg
                        .parse::<f64>()
                        .map_err(|_| format!("invalid {effect} effect value"))?;
                    if effect == "blur" {
                        if !(0.0..=2000.0).contains(&n) {
                            return Err("blur strength must be between 0 and 2000".into());
                        }
                    } else if !(0.0..=31.0).contains(&n) {
                        return Err(format!("{effect} window must be between 0 and 31"));
                    }
                }
                _ => {}
            }
        }
        if scale != 1.0 {
            canvas = canvas.map(|v| v * scale);
            check(canvas)?;
        }
        if resize != [0, 0] {
            canvas = resize.map(|v| if v == 0 { 8000.0 } else { v as f64 });
            check(canvas)?;
        }
        if border > 0 {
            canvas = canvas.map(|v| v + 2.0 * border as f64);
            check(canvas)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;

    #[test]
    fn cumulative_growth_is_checked_before_later_resizing() {
        for chain in [
            "w_2000,h_2000/z_2/z_2/w_10,h_10",
            "w_4000,h_4000/bo_300/bo_300",
            "w_3001",
            "e_blur:NaN",
        ] {
            assert!(validate(0, 0, 85, chain).is_err(), "{chain}");
        }
        assert!(validate(0, 0, 85, "w_2000,h_2000/z_2/w_500,h_500/bo_10").is_ok());
    }
}
