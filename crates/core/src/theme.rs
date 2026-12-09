//! UI colour tokens derived from the Omarchy theme (`colors.toml`).
//!
//! Golden values in `tests/themes/expected.json` lock the result for several Omarchy themes
//! (see `tests/themes/README.md`). In short:
//! 1. Surfaces = background + text with alpha, like omarchy-shell: works for light and dark themes.
//! 2. Text adjusted to 4.5:1 against every background that carries text; secondary and tertiary
//!    text as dimmed as 4.5:1 and 3:1 allow.
//! 3. Accent at 3:1 (UI) and its text version at 4.5:1; text on the accent at 4.5:1.
//! 4. Alert (overdue) only if the theme has a real red, distinct from the accent and the text;
//!    otherwise the UI uses shape and weight instead of colour.
//!
//! Adjustments only move OKLCH lightness: the theme's hue is preserved.

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// Where the current theme is. `FACTUM_THEME_COLORS` overrides it (screenshots and tests).
pub fn colors_path() -> Option<PathBuf> {
    std::env::var_os("FACTUM_THEME_COLORS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/state/omarchy/current/theme/colors.toml")))
}

pub fn theme_name() -> String {
    if let Some(p) = std::env::var_os("FACTUM_THEME_COLORS").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(p);
        let name = if p.file_name().is_some_and(|n| n == "colors.toml") {
            p.parent().and_then(|d| d.file_name())
        } else {
            p.file_stem()
        };
        return name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    }
    std::env::home_dir()
        .and_then(|h| std::fs::read_to_string(h.join(".local/state/omarchy/current/theme.name")).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Reads `colors.toml` (Omarchy's flat format: `key = "#rrggbb"`).
pub fn parse_colors(src: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in src.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('[') {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        let v = match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
            _ => v.split('#').next().unwrap_or("").trim(),
        };
        out.insert(k.to_string(), v.to_string());
    }
    out
}

/// The tokens the UI uses, as `#rrggbb` or `#aarrggbb` (those with alpha).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub name: String,
    pub dark: bool,
    pub bg: String,
    pub surface: String,
    pub text: String,
    pub strong: String,
    pub text2: String,
    pub text3: String,
    pub line: String,
    pub line_strong: String,
    pub fill_hover: String,
    pub fill_cursor: String,
    pub fill_selected: String,
    pub fill_pressed: String,
    pub accent: String,
    pub accent_text: String,
    pub accent_fill: String,
    pub on_accent: String,
    pub accent_is_neutral: bool,
    pub alert: String,
    pub alert_text: String,
    pub alert_has_color: bool,
    pub alert_fill: String,
    pub scrim: String,
    pub paper: String,
    pub paper_ink: String,
    pub radius: i32,
    pub radius_small: i32,
}

impl Tokens {
    /// The current Omarchy theme, or the default colours if there is none.
    pub fn load(radius: i32) -> Tokens {
        let map = colors_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| parse_colors(&s))
            .unwrap_or_default();
        let mut t = derive(&map, radius);
        t.name = theme_name();
        t
    }
}

// ---------- color ----------
type Rgb = [f64; 3];

fn hex_to_rgb(h: &str) -> Option<Rgb> {
    let mut h = h.trim().trim_start_matches('#');
    if h.len() == 8 {
        h = &h[..6];
    }
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([
        ((n >> 16) & 255) as f64 / 255.0,
        ((n >> 8) & 255) as f64 / 255.0,
        (n & 255) as f64 / 255.0,
    ])
}

/// Rounds halves up, towards +∞ (`f64::round` rounds them away from zero: -0.5 → -1).
fn round_half_up(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn rgb_to_hex(c: Rgb) -> String {
    let mut s = String::from("#");
    for v in c {
        let x = round_half_up(v.clamp(0.0, 1.0) * 255.0) as u32;
        s.push_str(&format!("{x:02x}"));
    }
    s
}

fn rgb(hex: &str) -> Rgb {
    hex_to_rgb(hex).unwrap_or([0.0; 3])
}

fn lin(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn delin(v: f64) -> f64 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}
pub fn luminance(hex: &str) -> f64 {
    let c = rgb(hex);
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}
pub fn contrast(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}
/// Blends in sRGB, the way Qt paints a colour with alpha over another.
fn mix(base: &str, over: &str, alpha: f64) -> String {
    let (a, b) = (rgb(base), rgb(over));
    rgb_to_hex([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * alpha))
}

#[derive(Clone, Copy)]
struct Oklch {
    l: f64,
    c: f64,
    h: f64,
    a: f64,
    b: f64,
}

fn to_oklch(hex: &str) -> Oklch {
    let c = rgb(hex).map(lin);
    let l = (0.4122214708 * c[0] + 0.5363325363 * c[1] + 0.0514459929 * c[2]).cbrt();
    let m = (0.2119034982 * c[0] + 0.6806995451 * c[1] + 0.1073969566 * c[2]).cbrt();
    let s = (0.0883024619 * c[0] + 0.2817188376 * c[1] + 0.6299787005 * c[2]).cbrt();
    let ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let h = b.atan2(a) * 180.0 / std::f64::consts::PI;
    Oklch {
        l: ll,
        c: (a * a + b * b).sqrt(),
        h: if h < 0.0 { h + 360.0 } else { h },
        a,
        b,
    }
}

fn oklch_to_rgb_raw(l: f64, c: f64, h: f64) -> Rgb {
    let a = c * (h * std::f64::consts::PI / 180.0).cos();
    let b = c * (h * std::f64::consts::PI / 180.0).sin();
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    ]
}

/// Out of gamut, chroma is reduced (clipping channel by channel would shift the hue).
fn from_oklch(l: f64, c: f64, h: f64) -> String {
    let in_gamut = |c: &Rgb| c.iter().all(|v| *v >= -1e-4 && *v <= 1.0 + 1e-4);
    let (mut lo, mut hi) = (0.0, c);
    let mut out = oklch_to_rgb_raw(l, c, h);
    if !in_gamut(&out) {
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if in_gamut(&oklch_to_rgb_raw(l, mid, h)) {
                lo = mid
            } else {
                hi = mid
            }
        }
        out = oklch_to_rgb_raw(l, lo, h);
    }
    rgb_to_hex(out.map(delin))
}

fn delta_e(a: &str, b: &str) -> f64 {
    let (x, y) = (to_oklch(a), to_oklch(b));
    ((x.l - y.l).powi(2) + (x.a - y.a).powi(2) + (x.b - y.b).powi(2)).sqrt()
}

fn hue_dist(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 { 360.0 - d } else { d }
}

/// Moves only the lightness until it reaches `target` contrast against every background.
fn ensure_contrast(hex: &str, against: &[String], target: f64, toward_light: bool) -> String {
    let ok = |c: &str| against.iter().all(|bg| contrast(c, bg) >= target);
    if ok(hex) {
        return hex.to_string();
    }
    let o = to_oklch(hex);
    let (mut lo, mut hi) = (o.l, if toward_light { 1.0 } else { 0.0 });
    let extreme = from_oklch(hi, o.c, o.h);
    if !ok(&extreme) {
        return extreme;
    }
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if ok(&from_oklch(mid, o.c, o.h)) {
            hi = mid
        } else {
            lo = mid
        }
    }
    from_oklch(hi, o.c, o.h)
}

/// Dimmed text: as close to the background as possible (t ≤ cap) while still meeting `target`.
fn dimmed(fg: &str, bg: &str, against: &[String], target: f64, cap: f64) -> String {
    let ok = |t: f64| {
        let c = mix(fg, bg, t);
        against.iter().all(|b| contrast(&c, b) >= target)
    };
    if ok(cap) {
        return mix(fg, bg, cap);
    }
    let (mut lo, mut hi) = (0.0, cap);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if ok(mid) { lo = mid } else { hi = mid }
    }
    mix(fg, bg, lo)
}

/// `#AARRGGBB`, which is how QML understands a colour with alpha.
fn with_alpha(hex: &str, a: f64) -> String {
    format!(
        "#{:02x}{}",
        round_half_up(a * 255.0) as u32,
        hex.trim_start_matches('#')
    )
}

const HOVER: f64 = 0.04;
const CURSOR: f64 = 0.08;
const SELECTED: f64 = 0.18;
const PRESSED: f64 = 0.22;
const LINE: f64 = 0.14;
const LINE_STRONG: f64 = 0.30;

/// Computes the tokens. `radius` is Hyprland's corner rounding (0 by default in Omarchy).
pub fn derive(map: &HashMap<String, String>, radius: i32) -> Tokens {
    let pick = |k: &str| map.get(k).and_then(|c| hex_to_rgb(c)).map(rgb_to_hex);
    let bg = pick("background").unwrap_or_else(|| "#121212".into());
    let fg = pick("foreground").unwrap_or_else(|| "#bebebe".into());
    let accent0 = pick("accent").unwrap_or_else(|| rgb_to_hex(rgb("#FFD60A")));
    let dark = luminance(&bg) < luminance(&fg);

    // 1. Surfaces.
    let surface = mix(&bg, &fg, 0.035);
    let worst = mix(&bg, &fg, CURSOR);
    let selected_ground = mix(&bg, &fg, SELECTED);
    let grounds = vec![bg.clone(), surface.clone(), worst.clone()];
    let mut with_selected = grounds.clone();
    with_selected.push(selected_ground.clone());

    // 2. Text.
    let bright = pick("bright_foreground");
    let mut strong = match bright {
        Some(b) if contrast(&b, &bg) > contrast(&fg, &bg) => b,
        _ => fg.clone(),
    };
    let text = ensure_contrast(&fg, &with_selected, 4.5, dark);
    let text2 = dimmed(&text, &bg, &grounds, 4.5, 0.40);
    let text3 = dimmed(&text, &bg, &[bg.clone(), surface.clone()], 3.0, 0.58);

    // 3. Accent.
    let accent = ensure_contrast(&accent0, &[bg.clone(), surface.clone()], 3.0, dark);
    let accent_text = ensure_contrast(&accent0, &grounds, 4.5, dark);
    let mut on_accent = bg.clone();
    for c in [bg.clone(), strong.clone(), "#000000".into(), "#ffffff".into()] {
        if contrast(&on_accent, &accent) >= 4.5 {
            break;
        }
        if contrast(&c, &accent) > contrast(&on_accent, &accent) {
            on_accent = c;
        }
    }
    let mut accent_fill = accent.clone();
    if contrast(&on_accent, &accent_fill) < 4.5 {
        accent_fill = ensure_contrast(
            &accent,
            std::slice::from_ref(&on_accent),
            4.5,
            luminance(&on_accent) < 0.18,
        );
    }
    let acc = to_oklch(&accent);
    let accent_is_neutral = acc.c < 0.04;

    // 4. Alert.
    let mut alert: Option<(String, String)> = None;
    for c in ["red", "bright_red"].iter().filter_map(|k| pick(k)) {
        let o = to_oklch(&c);
        let red_hue = o.h >= 345.0 || o.h <= 45.0;
        let usable = red_hue
            && o.c >= 0.07
            && delta_e(&c, &accent) >= 0.08
            && !(acc.c >= 0.07 && hue_dist(o.h, acc.h) < 18.0)
            && delta_e(&c, &text) >= 0.12;
        if usable {
            alert = Some((
                ensure_contrast(&c, &grounds, 3.0, dark),
                ensure_contrast(&c, &grounds, 4.5, dark),
            ));
            break;
        }
    }
    strong = ensure_contrast(&strong, &with_selected, 4.5, dark);
    let alert_has_color = alert.is_some();
    let (alert, alert_text) = alert.unwrap_or_else(|| (strong.clone(), strong.clone()));
    let radius = radius.max(0);

    Tokens {
        name: String::new(),
        dark,
        line: with_alpha(&fg, LINE),
        line_strong: with_alpha(&fg, LINE_STRONG),
        fill_hover: with_alpha(&fg, HOVER),
        fill_cursor: with_alpha(&fg, CURSOR),
        fill_selected: with_alpha(&fg, SELECTED),
        fill_pressed: with_alpha(&fg, PRESSED),
        alert_fill: if alert_has_color {
            with_alpha(&alert, 0.12)
        } else {
            with_alpha(&strong, 0.08)
        },
        scrim: with_alpha(if dark { "#000000" } else { &bg }, if dark { 0.55 } else { 0.6 }),
        bg,
        surface,
        text,
        strong,
        text2,
        text3,
        accent,
        accent_text,
        accent_fill,
        on_accent,
        accent_is_neutral,
        alert,
        alert_text,
        alert_has_color,
        paper: "#fbfaf7".into(),
        paper_ink: "#1d1d24".into(),
        radius,
        radius_small: radius.min(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden values: `derive()` must keep giving the same tokens for several Omarchy themes.
    /// After an intended change, refresh them with
    /// `FACTUM_UPDATE_GOLDEN=1 cargo test -p factum-core theme::` and review the diff.
    #[test]
    fn matches_the_golden_values() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/themes");
        let golden = dir.join("expected.json");
        if std::env::var_os("FACTUM_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
            let mut themes: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                .collect();
            themes.sort();
            let mut out = serde_json::Map::new();
            for path in themes {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let src = std::fs::read_to_string(&path).unwrap();
                let mut tokens = serde_json::to_value(derive(&parse_colors(&src), 0)).unwrap();
                tokens.as_object_mut().unwrap().shift_remove("name");
                out.insert(name, tokens);
            }
            let mut buf = Vec::new();
            let mut ser =
                serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(b" "));
            serde::Serialize::serialize(&out, &mut ser).unwrap();
            buf.push(b'\n');
            std::fs::write(&golden, buf).unwrap();
        }
        let expected: HashMap<String, serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(&golden).unwrap()).unwrap();
        assert!(expected.len() >= 6);
        for (name, want) in expected {
            let src = std::fs::read_to_string(dir.join(format!("{name}.toml"))).unwrap();
            let got = serde_json::to_value(derive(&parse_colors(&src), 0)).unwrap();
            for (k, v) in want.as_object().unwrap() {
                assert_eq!(got.get(k), Some(v), "theme {name}, token {k}");
            }
        }
    }

    #[test]
    fn works_without_a_theme() {
        let t = derive(&HashMap::new(), 8);
        assert!(t.dark);
        assert_eq!(t.radius_small, 4);
        assert!(contrast(&t.text, &t.bg) >= 4.5);
    }
}
