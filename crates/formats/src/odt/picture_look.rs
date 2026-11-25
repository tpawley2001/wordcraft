//! A picture's look in a frame's graphic style (ODF 1.3 `style:graphic-properties`): its
//! mirroring (`style:mirror`) and its colour corrections (`draw:luminance`, `draw:contrast`,
//! `draw:image-opacity`), read into and written from [`PicFx`] (thousandths of a percent).

use wordcraft_doc::picfx::{FX_MAX, PicFx};

/// A `style:mirror` value: mirrored left to right, top to bottom. `horizontal-on-odd` and
/// `horizontal-on-even` (mirrored on some pages only) are read as mirrored left to right.
pub(super) fn read_mirror(v: &str) -> (bool, bool) {
    let mut flips = (false, false);
    for token in v.split_whitespace() {
        match token {
            "horizontal" | "horizontal-on-odd" | "horizontal-on-even" => flips.0 = true,
            "vertical" => flips.1 = true,
            _ => {}
        }
    }
    flips
}

/// A percentage (`20%`, `-12.5%`) in thousandths of a percent; `None` when it isn't a finite one.
fn read_percent(v: &str) -> Option<i32> {
    let n: f64 = v.trim().strip_suffix('%')?.trim().parse().ok()?;
    // Clamped well past any range a correction has before it becomes an integer.
    n.is_finite().then(|| (n * 1000.0).round().clamp(-1e7, 1e7) as i32)
}

/// The corrections a graphic style states: luminance, contrast and image opacity, each as read
/// (unreadable ones are none), clamped to their ranges.
pub(super) fn read_fx(luminance: Option<&str>, contrast: Option<&str>, opacity: Option<&str>) -> PicFx {
    let opaque = opacity.and_then(read_percent).unwrap_or(FX_MAX);
    PicFx::new(luminance.and_then(read_percent).unwrap_or(0), contrast.and_then(read_percent).unwrap_or(0), FX_MAX - opaque)
}

/// Whether the corrections a graphic style states are in range, so the model holds them as
/// written (an unreadable one is none either way).
pub(super) fn fx_in_range(luminance: Option<&str>, contrast: Option<&str>, opacity: Option<&str>) -> bool {
    let within = |v: Option<&str>, lo: i32| v.and_then(read_percent).is_none_or(|n| (lo..=FX_MAX).contains(&n));
    within(luminance, -FX_MAX) && within(contrast, -FX_MAX) && within(opacity, 0)
}

/// Thousandths of a percent as a percentage: whole (`20%`) or with up to three decimals (`12.5%`).
fn percent(v: i32) -> String {
    let (sign, abs) = (if v < 0 { "-" } else { "" }, v.unsigned_abs());
    let (whole, frac) = (abs / 1000, abs % 1000);
    if frac == 0 {
        return format!("{sign}{whole}%");
    }
    let frac = format!("{frac:03}");
    format!("{sign}{whole}.{}%", frac.trim_end_matches('0'))
}

/// A picture's mirroring and corrections as graphic properties; each left out when it is none.
pub(super) fn attrs((flip_h, flip_v): (bool, bool), fx: PicFx) -> String {
    let fx = fx.clamped();
    let mut a = String::new();
    let mirror = match (flip_h, flip_v) {
        (true, true) => "horizontal vertical",
        (true, false) => "horizontal",
        (false, true) => "vertical",
        (false, false) => "",
    };
    if !mirror.is_empty() {
        a.push_str(&format!(" style:mirror=\"{mirror}\""));
    }
    if fx.bright != 0 {
        a.push_str(&format!(" draw:luminance=\"{}\"", percent(fx.bright)));
    }
    if fx.contrast != 0 {
        a.push_str(&format!(" draw:contrast=\"{}\"", percent(fx.contrast)));
    }
    if fx.transparency != 0 {
        a.push_str(&format!(" draw:image-opacity=\"{}\"", percent(FX_MAX - fx.transparency)));
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_read_and_write_alike() {
        for v in [20_000, -40_000, 12_500, -333, 99_999] {
            assert_eq!(read_percent(&percent(v)), Some(v), "{}", percent(v));
        }
        assert_eq!(percent(12_500), "12.5%");
        for bad in ["abc", "1e999%", "NaN%", "%", "20"] {
            assert_eq!(read_percent(bad), None, "{bad}");
        }
    }
}
