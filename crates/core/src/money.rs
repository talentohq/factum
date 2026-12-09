//! Amounts in integer cents (`i64`) and exact decimal numbers, with no `f64` in any
//! calculation. In JSON, amounts are written as a decimal string (`"1060.00"`) next to the
//! currency; for people, in the language's format (`1.060,00`, `1,060.00`, `1 060,00`).

/// Parses a decimal string into a scaled integer: `parse_scaled("41.2", 3) == Some(41200)`.
/// Accepts a sign and a decimal point or comma, nothing else. More decimals than requested = `None`.
pub fn parse_scaled(s: &str, decimals: u32) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.replace(',', ".");
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    if !int.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if frac.len() > decimals as usize {
        return None;
    }
    let scale = 10i64.checked_pow(decimals)?;
    let int: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let mut frac_v: i64 = if frac.is_empty() { 0 } else { frac.parse().ok()? };
    frac_v *= 10i64.pow(decimals - frac.len() as u32);
    let v = int.checked_mul(scale)?.checked_add(frac_v)?;
    Some(if neg { -v } else { v })
}

/// `"1060.00"` → `106000`.
pub fn parse_cents(s: &str) -> Option<i64> {
    parse_scaled(s, 2)
}

/// Scaled integer to decimal text, dropping trailing zeros if `trim` (`41200, 3` → `"41.2"`).
pub fn scaled_to_string(v: i64, decimals: u32, trim: bool) -> String {
    let scale = 10i64.pow(decimals) as u64;
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    if decimals == 0 {
        return format!("{sign}{a}");
    }
    let mut frac = format!("{:0width$}", a % scale, width = decimals as usize);
    if trim {
        while frac.ends_with('0') {
            frac.pop();
        }
    }
    if frac.is_empty() {
        format!("{sign}{}", a / scale)
    } else {
        format!("{sign}{}.{frac}", a / scale)
    }
}

/// `106000` → `"1060.00"`: how amounts are written in JSON.
pub fn to_decimal(cents: i64) -> String {
    scaled_to_string(cents, 2, false)
}

/// Integer division rounding "half away from zero", the rule invoices use.
pub fn round_div(num: i128, den: i128) -> i64 {
    assert!(den > 0);
    let q = num / den;
    let r = num % den;
    let adj = if 2 * r.abs() >= den { num.signum() } else { 0 };
    (q + adj) as i64
}

/// Line amount: quantity (thousandths) × price (cents), rounded to cents.
pub fn line_net(quantity_milli: i64, unit_price_cents: i64) -> i64 {
    round_div(quantity_milli as i128 * unit_price_cents as i128, 1000)
}

/// Percentage of a base: `rate_centi` in hundredths of a point (21 % = 2100).
pub fn percent(base_cents: i64, rate_centi: i64) -> i64 {
    round_div(base_cents as i128 * rate_centi as i128, 10_000)
}

/// How numbers are written in a language: thousands separator and decimal mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberStyle {
    pub thousands: &'static str,
    pub decimal: char,
}

impl NumberStyle {
    /// Style by language code (`es`, `en`, `fr`…). Anything unknown, as in English.
    pub fn for_lang(lang: &str) -> Self {
        match lang {
            "es" | "de" | "it" | "pt" | "nl" | "da" | "id" => NumberStyle {
                thousands: ".",
                decimal: ',',
            },
            // Narrow no-break space, as in French and Polish typography.
            "fr" | "pl" | "cs" | "sk" | "sv" | "fi" | "nb" | "no" | "uk" | "ru" => NumberStyle {
                thousands: "\u{202f}",
                decimal: ',',
            },
            _ => NumberStyle {
                thousands: ",",
                decimal: '.',
            },
        }
    }
}

/// Amount for people: `format_cents(106000, es) == "1.060,00"`.
pub fn format_cents(cents: i64, style: NumberStyle) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let a = cents.unsigned_abs();
    let int = (a / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push_str(style.thousands);
        }
        grouped.push(ch);
    }
    format!("{sign}{grouped}{}{:02}", style.decimal, a % 100)
}

/// Short currency symbol for the UI; if we don't know it, the code.
pub fn currency_symbol(code: &str) -> &str {
    match code {
        "EUR" => "€",
        "GBP" => "£",
        "USD" => "$",
        "CHF" => "CHF",
        "PLN" => "zł",
        "SEK" | "NOK" | "DKK" => "kr",
        "CZK" => "Kč",
        "HUF" => "Ft",
        "RON" => "lei",
        _ => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimals() {
        assert_eq!(parse_scaled("41.2", 3), Some(41200));
        assert_eq!(parse_scaled("1060", 2), Some(106000));
        assert_eq!(parse_scaled("1060,5", 2), Some(106050));
        assert_eq!(parse_scaled("-0.01", 2), Some(-1));
        assert_eq!(parse_scaled(".5", 2), Some(50));
        assert_eq!(parse_scaled("1.234", 2), None);
        assert_eq!(parse_scaled("1e3", 2), None);
        assert_eq!(parse_scaled("", 2), None);
    }

    #[test]
    fn prints_decimals() {
        assert_eq!(to_decimal(106000), "1060.00");
        assert_eq!(to_decimal(-5), "-0.05");
        assert_eq!(scaled_to_string(41200, 3, true), "41.2");
        assert_eq!(scaled_to_string(30000, 3, true), "30");
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(round_div(5, 10), 1);
        assert_eq!(round_div(-5, 10), -1);
        assert_eq!(round_div(4, 10), 0);
        // 41.2 h × 100.00 € = 4,120.00 €
        assert_eq!(line_net(41200, 10000), 412000);
        // 0.333 × 0.10 € = 0.0333 € → 0.03 €
        assert_eq!(line_net(333, 10), 3);
        assert_eq!(percent(100000, 2100), 21000);
        assert_eq!(percent(3890, 2100), 817); // 816.9 → 817
    }

    #[test]
    fn formats_for_people() {
        assert_eq!(format_cents(106000, NumberStyle::for_lang("es")), "1.060,00");
        assert_eq!(format_cents(106000, NumberStyle::for_lang("en")), "1,060.00");
        assert_eq!(format_cents(12345678, NumberStyle::for_lang("fr")), "123\u{202f}456,78");
        assert_eq!(format_cents(-50, NumberStyle::for_lang("es")), "-0,50");
        assert_eq!(format_cents(99900, NumberStyle::for_lang("es")), "999,00");
    }
}
