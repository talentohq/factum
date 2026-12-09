//! Your details (the issuer), clients and the service catalogue. Every change leaves a trace in
//! the history. Validation is just enough to avoid mistakes; anything doubtful is a warning.

use crate::audit::{self, Actor};
use crate::error::{Candidate, Error, Result, Warning};
use crate::money;
use crate::tax::{self, Treatment};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;

// ---------- normalization and warnings ----------

/// Letters and digits only, in capitals: how VAT numbers, IBANs and BICs are stored.
fn compact_code(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

/// `es b12 345-678` → `ESB12345678`.
pub fn normalize_vat_id(s: &str) -> String {
    compact_code(s)
}

fn check_vat_id(vat: &str, country: &str, who: &str, w: &mut Vec<Warning>) {
    let prefix = if country == "GR" { "EL" } else { country };
    let eu = tax::country(country).map(|c| c.0.eu).unwrap_or(false);
    if eu && !vat.starts_with(prefix) {
        w.push(
            Warning::new(
                "vat_id_prefix",
                format!("{who} VAT number `{vat}` does not start with `{prefix}`."),
            )
            .hint("EU VAT numbers start with the country code. Your agent can check it in VIES."),
        );
    }
}

fn country_code(s: &str) -> Result<String> {
    let c = tax::normalize_country(s);
    if c.len() == 2 && c.chars().all(|x| x.is_ascii_uppercase()) {
        Ok(c)
    } else {
        Err(Error::invalid("bad_country", format!("`{s}` is not a country code."))
            .field("country")
            .hint("Use the two-letter ISO code: ES, DE, FR, GB, US…"))
    }
}

fn currency_code(s: &str) -> Result<String> {
    let c = s.trim().to_uppercase();
    if c.len() == 3 && c.chars().all(|x| x.is_ascii_uppercase()) {
        Ok(c)
    } else {
        Err(Error::invalid("bad_currency", format!("`{s}` is not a currency code."))
            .field("currency")
            .hint("Use the ISO 4217 code: EUR, GBP, CHF, USD…"))
    }
}

fn language_code(s: &str) -> Result<String> {
    let c = s.trim().to_lowercase();
    if c.len() == 2 && c.chars().all(|x| x.is_ascii_lowercase()) {
        Ok(c)
    } else {
        Err(Error::invalid("bad_language", format!("`{s}` is not a language code."))
            .field("language")
            .hint("Use the two-letter code: en, es, de, fr, it, pt, nl, pl…"))
    }
}

fn treatment(s: &str) -> Result<Treatment> {
    Treatment::parse(s).ok_or_else(|| {
        Error::invalid("bad_treatment", format!("`{s}` is not a tax treatment."))
            .field("treatment")
            .hint(format!(
                "One of: {}. `factum help taxes` explains them.",
                Treatment::ALL.map(|t| t.as_str()).join(", ")
            ))
    })
}

/// An optional text field: `Some("")` clears it (trimmed; `None` leaves it as is).
pub(crate) fn optional_text(v: &Option<String>) -> Option<Option<String>> {
    v.as_ref().map(|s| {
        if s.trim().is_empty() {
            None
        } else {
            Some(s.trim().to_string())
        }
    })
}

/// Short name from the name: "Nordlicht GmbH" → "nordlicht".
pub fn slugify(name: &str) -> String {
    const LEGAL: &[&str] = &[
        "gmbh", "sl", "sa", "slu", "ltd", "limited", "bv", "nv", "ab", "sarl", "sas", "lda", "srl", "spa", "inc",
        "llc", "oy", "as", "ag", "kg", "co", "plc", "sro", "spzoo", "oü", "aps",
    ];
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            w.to_lowercase()
                .chars()
                .map(|c| match c {
                    'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
                    'é' | 'è' | 'ë' | 'ê' => 'e',
                    'í' | 'ì' | 'ï' | 'î' => 'i',
                    'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
                    'ú' | 'ù' | 'ü' | 'û' => 'u',
                    'ñ' => 'n',
                    'ç' => 'c',
                    'ß' => 's',
                    c => c,
                })
                .filter(|c| c.is_ascii_alphanumeric())
                .collect()
        })
        .filter(|w: &String| !w.is_empty())
        .collect();
    let meaningful: Vec<&String> = words.iter().filter(|w| !LEGAL.contains(&w.as_str())).collect();
    let pick: Vec<&String> = if meaningful.is_empty() {
        words.iter().collect()
    } else {
        meaningful
    };
    let mut slug = pick.iter().take(2).map(|s| s.as_str()).collect::<Vec<_>>().join("-");
    if slug.is_empty() {
        slug = "client".into();
    }
    slug
}

fn unique_slug(conn: &Connection, table: &str, base: &str) -> Result<String> {
    let mut slug = base.to_string();
    let mut n = 1;
    loop {
        let exists: bool = conn.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE slug = ?1)"),
            [&slug],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(slug);
        }
        n += 1;
        slug = format!("{base}-{n}");
    }
}

// ---------- issuer ----------

fn brand_color(s: &str) -> Result<String> {
    let c = s.trim().to_lowercase();
    let hex = c.strip_prefix('#').unwrap_or(&c);
    if hex.len() == 6 && hex.chars().all(|x| x.is_ascii_hexdigit()) {
        Ok(format!("#{hex}"))
    } else {
        Err(Error::invalid("bad_color", format!("`{s}` is not a colour."))
            .field("brand_color")
            .hint("A hex colour: #2a6f97."))
    }
}

/// Copies the logo to `~/.config/factum/assets/logo.<ext>` (yours; never overwritten) and returns the path.
fn store_logo(src: &str) -> Result<String> {
    let path = std::path::Path::new(src.trim());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "svg" | "png" | "jpg" | "jpeg") {
        return Err(
            Error::invalid("bad_logo", format!("`{src}` is not an SVG, PNG or JPG file."))
                .field("logo")
                .hint("SVG is best: it stays sharp on paper."),
        );
    }
    let bytes =
        std::fs::read(path).map_err(|e| Error::invalid("bad_logo", format!("Cannot read {src}: {e}")).field("logo"))?;
    let dir = crate::paths::config_dir().join("assets");
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(format!("logo.{ext}"));
    std::fs::write(&target, bytes)?;
    Ok(target.display().to_string())
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Issuer {
    pub name: String,
    pub vat_id: Option<String>,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    pub country: String,
    pub email: Option<String>,
    pub web: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub language: Option<String>,
    pub small_business: bool,
    pub withholding: Option<String>,
    /// Logo path (SVG, PNG or JPG), already copied to `~/.config/factum/assets/`.
    pub logo: Option<String>,
    /// Brand color for the PDF: `#2a6f97`.
    pub brand_color: Option<String>,
    /// Registration details shown in the footer (company register, SIRET…).
    pub registration: Option<String>,
    pub bank: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct IssuerPatch {
    pub name: Option<String>,
    pub vat_id: Option<String>,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub email: Option<String>,
    pub web: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub language: Option<String>,
    pub small_business: Option<bool>,
    pub withholding: Option<String>,
    /// Logo file; it is copied to `~/.config/factum/assets/`. `""` removes it.
    pub logo: Option<String>,
    pub brand_color: Option<String>,
    pub registration: Option<String>,
    pub bank: Option<String>,
}

pub fn issuer(conn: &Connection) -> Result<Option<Issuer>> {
    Ok(conn
        .query_row(
            "SELECT name, vat_id, tax_id, address, postcode, city, country, email, web, iban, bic, language,
                    small_business, withholding, logo, brand_color, registration, bank FROM issuer WHERE id = 1",
            [],
            |r| {
                Ok(Issuer {
                    name: r.get(0)?,
                    vat_id: r.get(1)?,
                    tax_id: r.get(2)?,
                    address: r.get(3)?,
                    postcode: r.get(4)?,
                    city: r.get(5)?,
                    country: r.get(6)?,
                    email: r.get(7)?,
                    web: r.get(8)?,
                    iban: r.get(9)?,
                    bic: r.get(10)?,
                    language: r.get(11)?,
                    small_business: r.get(12)?,
                    withholding: r.get(13)?,
                    logo: r.get(14)?,
                    brand_color: r.get(15)?,
                    registration: r.get(16)?,
                    bank: r.get(17)?,
                })
            },
        )
        .optional()?)
}

pub fn require_issuer(conn: &Connection) -> Result<Issuer> {
    issuer(conn)?.ok_or_else(|| {
        Error::conflict("no_issuer", "Your own details (the issuer) are not set yet.").hint(
            "factum issuer set --name \"Your Company\" --country ES --vat-id ESB12345678 --address \"…\" --city …",
        )
    })
}

/// What the issuer is missing for its invoices to comply with art. 226.
pub fn issuer_gaps(i: &Issuer) -> Vec<Warning> {
    let mut w = vec![];
    if i.vat_id.is_none() && i.tax_id.is_none() {
        w.push(
            Warning::new(
                "issuer_no_tax_id",
                "Your VAT number (or tax number) is missing; invoices must show it.",
            )
            .hint("factum issuer set --vat-id …"),
        );
    }
    if i.address.is_none() || i.city.is_none() {
        w.push(
            Warning::new(
                "issuer_no_address",
                "Your address is incomplete; invoices must show it.",
            )
            .hint("factum issuer set --address \"…\" --postcode … --city …"),
        );
    }
    match &i.iban {
        None => w.push(
            Warning::new("issuer_no_iban", "No IBAN: invoices will not say where to pay.")
                .hint("factum issuer set --iban …"),
        ),
        Some(iban) if !iban_ok(iban) => w.push(
            Warning::new(
                "iban_check",
                format!("The IBAN `{iban}` does not add up (its check digits are wrong): a typo?"),
            )
            .hint("Copy it from your bank. Clients would pay to a wrong account, and the QR code would not work."),
        ),
        _ => {}
    }
    w
}

/// The IBAN check (ISO 13616): the number, with its first four characters moved to the end
/// and letters as numbers (A = 10…), leaves 1 when divided by 97.
pub fn iban_ok(iban: &str) -> bool {
    let s: String = iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if s.len() < 15 || s.len() > 34 || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    let mut rem: u32 = 0;
    for c in s[4..].chars().chain(s[..4].chars()) {
        let v = c.to_digit(36).unwrap_or(0);
        rem = if v >= 10 {
            (rem * 100 + v) % 97
        } else {
            (rem * 10 + v) % 97
        };
    }
    rem == 1
}

pub fn set_issuer(conn: &mut Connection, p: &IssuerPatch, actor: Actor) -> Result<(Issuer, Vec<Warning>)> {
    let current = issuer(conn)?;
    let mut i = current.clone().unwrap_or_default();
    if let Some(n) = &p.name {
        i.name = n.trim().to_string();
    }
    if let Some(c) = &p.country {
        let code = country_code(c)?;
        tax::country(&code).map_err(|e| {
            Error::invalid(
                "issuer_country_unknown",
                format!("factum has no tax data for `{code}`, your own country."),
            )
            .field("country")
            .hint(e.hint.unwrap_or_default())
        })?;
        i.country = code;
    }
    if i.name.is_empty() || i.country.is_empty() {
        return Err(
            Error::invalid("issuer_incomplete", "The issuer needs at least a name and a country.")
                .field(if i.name.is_empty() { "name" } else { "country" })
                .hint("factum issuer set --name \"Your Company\" --country ES"),
        );
    }
    let set = |slot: &mut Option<String>, v: &Option<String>| {
        if let Some(x) = optional_text(v) {
            *slot = x;
        }
    };
    set(&mut i.vat_id, &p.vat_id.as_ref().map(|v| normalize_vat_id(v)));
    set(&mut i.tax_id, &p.tax_id);
    set(&mut i.address, &p.address);
    set(&mut i.postcode, &p.postcode);
    set(&mut i.city, &p.city);
    set(&mut i.email, &p.email);
    set(&mut i.web, &p.web);
    set(&mut i.iban, &p.iban.as_ref().map(|v| compact_code(v)));
    set(&mut i.bic, &p.bic.as_ref().map(|v| compact_code(v)));
    if let Some(l) = optional_text(&p.language) {
        i.language = l.map(|l| language_code(&l)).transpose()?;
    }
    if let Some(b) = p.small_business {
        i.small_business = b;
    }
    set(&mut i.registration, &p.registration);
    set(&mut i.bank, &p.bank);
    if let Some(c) = optional_text(&p.brand_color) {
        i.brand_color = c.map(|c| brand_color(&c)).transpose()?;
    }
    if let Some(l) = optional_text(&p.logo) {
        i.logo = l.map(|l| store_logo(&l)).transpose()?;
    }
    let (country, mut warnings) = tax::country(&i.country)?;
    if let Some(w) = optional_text(&p.withholding) {
        i.withholding = w;
    }
    // Also when changing country: a withholding from another country is not valid.
    if let Some(spec) = &i.withholding {
        country.withholding_rate(spec, &crate::today()).map_err(|e| {
            let hint = format!(
                "{} To remove it: --withholding \"\"",
                e.hint.clone().unwrap_or_default()
            );
            e.hint(hint.trim_start().to_string())
        })?;
    }
    if let Some(note) = &country.issuing_note {
        warnings.push(Warning::new("issuing_not_supported", note.clone()));
    }
    warnings.extend(issuer_gaps(&i));
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO issuer (id, name, vat_id, tax_id, address, postcode, city, country, email, web, iban, bic, language,
                             small_business, withholding, logo, brand_color, registration, bank)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
         ON CONFLICT(id) DO UPDATE SET name=?1, vat_id=?2, tax_id=?3, address=?4, postcode=?5, city=?6, country=?7,
             email=?8, web=?9, iban=?10, bic=?11, language=?12, small_business=?13, withholding=?14, logo=?15,
             brand_color=?16, registration=?17, bank=?18",
        params![
            i.name,
            i.vat_id,
            i.tax_id,
            i.address,
            i.postcode,
            i.city,
            i.country,
            i.email,
            i.web,
            i.iban,
            i.bic,
            i.language,
            i.small_business,
            i.withholding,
            i.logo,
            i.brand_color,
            i.registration,
            i.bank
        ],
    )?;
    audit::record(
        &tx,
        actor,
        if current.is_some() {
            "issuer.edit"
        } else {
            "issuer.create"
        },
        "issuer",
        Some(1),
        &format!(
            "Issuer details {}: {}",
            if current.is_some() { "updated" } else { "set" },
            i.name
        ),
        Some(&json!({ "before": current, "after": i })),
    )?;
    tx.commit()?;
    Ok((i, warnings))
}

// ---------- clients ----------

#[derive(Debug, Clone, Serialize)]
pub struct Client {
    pub slug: String,
    pub name: String,
    pub vat_id: Option<String>,
    pub country: String,
    pub address: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    pub email: Option<String>,
    pub language: Option<String>,
    pub currency: String,
    pub payment_days: Option<i64>,
    /// The one set by hand, or `null` if the suggested one is used.
    pub treatment: Option<String>,
    /// The one that will apply to their new invoices.
    pub treatment_in_effect: String,
    pub archived: bool,
    #[serde(skip)]
    pub id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ClientPatch {
    pub slug: Option<String>,
    pub name: Option<String>,
    pub vat_id: Option<String>,
    pub country: Option<String>,
    pub address: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    pub email: Option<String>,
    pub language: Option<String>,
    pub currency: Option<String>,
    pub payment_days: Option<i64>,
    /// `"auto"` goes back to the suggested one.
    pub treatment: Option<String>,
}

const CLIENT_COLS: &str = "id, slug, name, vat_id, country, address, postcode, city, email, language, currency,
                           payment_days, treatment, archived";

/// A client's tax treatment: the one set, or the one the rules suggest.
pub fn client_treatment(
    conn: &Connection,
    client_country: &str,
    vat_id: bool,
    fixed: Option<&str>,
) -> Result<(Treatment, Vec<Warning>)> {
    if let Some(t) = fixed.and_then(Treatment::parse) {
        return Ok((t, vec![]));
    }
    let Some(i) = issuer(conn)? else {
        return Ok((Treatment::Domestic, vec![]));
    };
    let (ic, _) = tax::country(&i.country)?;
    let cc = foreign_or_known(client_country);
    Ok(tax::suggest(&ic, &cc, vat_id, i.small_business))
}

/// The client's country: the one in our data or, if we don't have it (USA…), one outside the EU.
pub fn foreign_or_known(code: &str) -> tax::Country {
    tax::country(code).map(|c| c.0).unwrap_or_else(|_| tax::Country {
        code: code.to_string(),
        name: code.to_string(),
        eu: false,
        currency: String::new(),
        verified: true,
        source: String::new(),
        issuing_note: None,
        vat: Default::default(),
        withholding: Default::default(),
        mentions: Default::default(),
    })
}

fn row_to_client(r: &rusqlite::Row) -> rusqlite::Result<(Client, Option<String>)> {
    let fixed: Option<String> = r.get(12)?;
    Ok((
        Client {
            id: r.get(0)?,
            slug: r.get(1)?,
            name: r.get(2)?,
            vat_id: r.get(3)?,
            country: r.get(4)?,
            address: r.get(5)?,
            postcode: r.get(6)?,
            city: r.get(7)?,
            email: r.get(8)?,
            language: r.get(9)?,
            currency: r.get(10)?,
            payment_days: r.get(11)?,
            treatment: fixed.clone(),
            treatment_in_effect: String::new(),
            archived: r.get(13)?,
        },
        fixed,
    ))
}

fn finish(conn: &Connection, (mut c, fixed): (Client, Option<String>)) -> Result<(Client, Vec<Warning>)> {
    let (t, w) = client_treatment(conn, &c.country, c.vat_id.is_some(), fixed.as_deref())?;
    c.treatment_in_effect = t.as_str().into();
    Ok((c, w))
}

pub fn list_clients(conn: &Connection, include_archived: bool) -> Result<Vec<Client>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CLIENT_COLS} FROM clients WHERE (?1 OR archived = 0) ORDER BY name COLLATE NOCASE"
    ))?;
    let raw: Vec<_> = stmt
        .query_map([include_archived], row_to_client)?
        .collect::<std::result::Result<_, _>>()?;
    raw.into_iter().map(|x| finish(conn, x).map(|(c, _)| c)).collect()
}

pub(crate) fn client_by_id(conn: &Connection, id: i64) -> Result<(Client, Vec<Warning>)> {
    let raw = conn.query_row(
        &format!("SELECT {CLIENT_COLS} FROM clients WHERE id = ?1"),
        [id],
        row_to_client,
    )?;
    finish(conn, raw)
}

/// A client by short name or part of the name. If several match, an error with candidates.
pub fn resolve_client(conn: &Connection, what: &str) -> Result<i64> {
    let w = what.trim();
    if let Some(id) = conn
        .query_row("SELECT id FROM clients WHERE slug = ?1", [w], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    let mut stmt = conn.prepare(
        "SELECT id, slug, name FROM clients WHERE name LIKE ?1 OR slug LIKE ?1 OR vat_id = ?2
         ORDER BY archived, name LIMIT 6",
    )?;
    let found: Vec<(i64, String, String)> = stmt
        .query_map(params![format!("%{w}%"), normalize_vat_id(w)], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    match found.as_slice() {
        [(id, ..)] => Ok(*id),
        [] => Err(
            Error::not_found("client_not_found", format!("No client matches `{w}`."))
                .field("client")
                .hint("`factum client list` shows them; `factum client add` creates one."),
        ),
        many => Err(Error::not_found("ambiguous", format!("Several clients match `{w}`."))
            .field("client")
            .hint("Ask which one, then use its slug.")
            .candidates(
                many.iter()
                    .map(|(_, s, n)| Candidate {
                        id: s.clone(),
                        name: n.clone(),
                    })
                    .collect(),
            )),
    }
}

pub fn show_client(conn: &Connection, what: &str) -> Result<(Client, Vec<Warning>)> {
    client_by_id(conn, resolve_client(conn, what)?)
}

fn validate_client(conn: &Connection, c: &mut Client, w: &mut Vec<Warning>) -> Result<()> {
    if c.name.trim().is_empty() {
        return Err(Error::invalid("client_no_name", "A client needs a name.").field("name"));
    }
    c.country = country_code(&c.country)?;
    c.currency = currency_code(&c.currency)?;
    if let Some(l) = &c.language {
        c.language = Some(language_code(l)?);
    }
    if let Some(d) = c.payment_days
        && !(0..=365).contains(&d)
    {
        return Err(
            Error::invalid("bad_payment_days", "Payment days must be between 0 and 365.").field("payment_days"),
        );
    }
    // The country prefix matters for clients in another EU country (reverse charge, VIES); a
    // national invoice carries the number without it.
    let mine: Option<String> = conn
        .query_row("SELECT country FROM issuer WHERE id = 1", [], |r| r.get(0))
        .optional()?;
    if let Some(v) = &c.vat_id
        && mine.as_deref() != Some(c.country.as_str())
    {
        check_vat_id(v, &c.country, &format!("{}'s", c.name), w);
    }
    if c.email.as_deref().is_some_and(|e| !e.contains('@')) {
        w.push(Warning::new(
            "bad_email",
            format!("`{}` does not look like an email.", c.email.as_deref().unwrap_or("")),
        ));
    }
    if c.address.is_none() || c.city.is_none() {
        w.push(
            Warning::new(
                "client_no_address",
                format!("{}'s address is incomplete; invoices must show it.", c.name),
            )
            .hint(format!("factum client edit {} --address \"…\" --city …", c.slug)),
        );
    }
    Ok(())
}

fn apply_patch(c: &mut Client, p: &ClientPatch) -> Result<()> {
    if let Some(n) = &p.name {
        c.name = n.trim().to_string();
    }
    if let Some(x) = &p.country {
        c.country = x.clone();
    }
    if let Some(x) = &p.currency {
        c.currency = x.clone();
    }
    let set = |slot: &mut Option<String>, v: &Option<String>| {
        if let Some(x) = optional_text(v) {
            *slot = x;
        }
    };
    set(&mut c.vat_id, &p.vat_id.as_ref().map(|v| normalize_vat_id(v)));
    set(&mut c.address, &p.address);
    set(&mut c.postcode, &p.postcode);
    set(&mut c.city, &p.city);
    set(&mut c.email, &p.email);
    set(&mut c.language, &p.language);
    if p.payment_days.is_some() {
        c.payment_days = p.payment_days;
    }
    if let Some(t) = &p.treatment {
        c.treatment = if t == "auto" {
            None
        } else {
            Some(treatment(t)?.as_str().into())
        };
    }
    Ok(())
}

pub fn add_client(
    conn: &mut Connection,
    p: &ClientPatch,
    default_currency: &str,
    actor: Actor,
) -> Result<(Client, Vec<Warning>)> {
    let tx = conn.transaction()?;
    let r = add_client_in(&tx, p, default_currency, actor)?;
    tx.commit()?;
    Ok(r)
}

/// Like `add_client`, inside a transaction that is already open (import).
pub fn add_client_in(
    conn: &Connection,
    p: &ClientPatch,
    default_currency: &str,
    actor: Actor,
) -> Result<(Client, Vec<Warning>)> {
    let name = p.name.clone().unwrap_or_default();
    let country = p.country.clone().ok_or_else(|| {
        Error::invalid("client_no_country", "A client needs a country.")
            .field("country")
            .hint("--country DE")
    })?;
    let mut c = Client {
        id: 0,
        slug: String::new(),
        name: name.trim().into(),
        vat_id: None,
        country,
        address: None,
        postcode: None,
        city: None,
        email: None,
        language: None,
        currency: default_currency.into(),
        payment_days: None,
        treatment: None,
        treatment_in_effect: String::new(),
        archived: false,
    };
    apply_patch(&mut c, p)?;
    // Currency of the client's country unless told otherwise (a Swedish company pays in SEK… unless it asks for EUR).
    if p.currency.is_none()
        && let Ok((cc, _)) = tax::country(&c.country)
        && !cc.eu
    {
        c.currency = cc.currency.clone();
    }
    let mut w = vec![];
    let base = p.slug.clone().map(|s| slugify(&s)).unwrap_or_else(|| slugify(&c.name));
    c.slug = base.clone();
    validate_client(conn, &mut c, &mut w)?;
    if let Some(s) = &p.slug {
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM clients WHERE slug = ?1)", [&base], |r| {
            r.get(0)
        })?;
        if exists {
            return Err(
                Error::conflict("slug_taken", format!("There is already a client called `{s}`.")).field("slug"),
            );
        }
    }
    c.slug = unique_slug(conn, "clients", &base)?;
    conn.execute(
        "INSERT INTO clients (slug, name, vat_id, country, address, postcode, city, email, language, currency,
                              payment_days, treatment, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            c.slug,
            c.name,
            c.vat_id,
            c.country,
            c.address,
            c.postcode,
            c.city,
            c.email,
            c.language,
            c.currency,
            c.payment_days,
            c.treatment,
            crate::db::now_utc()
        ],
    )?;
    let id = conn.last_insert_rowid();
    audit::record(
        conn,
        actor,
        "client.create",
        "client",
        Some(id),
        &format!("Client added: {} ({})", c.name, c.slug),
        None,
    )?;
    let (c, tw) = client_by_id(conn, id)?;
    w.extend(tw);
    Ok((c, w))
}

pub fn edit_client(conn: &mut Connection, what: &str, p: &ClientPatch, actor: Actor) -> Result<(Client, Vec<Warning>)> {
    let id = resolve_client(conn, what)?;
    let (before, _) = client_by_id(conn, id)?;
    let mut c = before.clone();
    apply_patch(&mut c, p)?;
    let mut w = vec![];
    validate_client(conn, &mut c, &mut w)?;
    if let Some(s) = &p.slug {
        let s = slugify(s);
        if s != c.slug {
            let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM clients WHERE slug = ?1)", [&s], |r| {
                r.get(0)
            })?;
            if exists {
                return Err(
                    Error::conflict("slug_taken", format!("There is already a client called `{s}`.")).field("slug"),
                );
            }
            c.slug = s;
        }
    }
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE clients SET slug=?1, name=?2, vat_id=?3, country=?4, address=?5, postcode=?6, city=?7, email=?8,
                language=?9, currency=?10, payment_days=?11, treatment=?12 WHERE id = ?13",
        params![
            c.slug,
            c.name,
            c.vat_id,
            c.country,
            c.address,
            c.postcode,
            c.city,
            c.email,
            c.language,
            c.currency,
            c.payment_days,
            c.treatment,
            id
        ],
    )?;
    audit::record(
        &tx,
        actor,
        "client.edit",
        "client",
        Some(id),
        &format!("Client updated: {}", c.name),
        Some(&json!({ "before": before, "after": c })),
    )?;
    tx.commit()?;
    let (c, tw) = client_by_id(conn, id)?;
    w.extend(tw);
    Ok((c, w))
}

/// Archive: stops showing in lists, but its invoices stay intact.
pub fn archive_client(conn: &mut Connection, what: &str, archived: bool, actor: Actor) -> Result<Client> {
    let id = resolve_client(conn, what)?;
    let tx = conn.transaction()?;
    tx.execute("UPDATE clients SET archived = ?1 WHERE id = ?2", params![archived, id])?;
    let name: String = tx.query_row("SELECT name FROM clients WHERE id = ?1", [id], |r| r.get(0))?;
    audit::record(
        &tx,
        actor,
        if archived { "client.archive" } else { "client.unarchive" },
        "client",
        Some(id),
        &format!("Client {}: {name}", if archived { "archived" } else { "restored" }),
        None,
    )?;
    tx.commit()?;
    Ok(client_by_id(conn, id)?.0)
}

// ---------- catalogue ----------

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    pub unit: Option<String>,
    pub unit_price: String,
    /// Key of the VAT rate in the issuer's country: `general`, `reduced`…
    pub rate: String,
    pub archived: bool,
    #[serde(skip)]
    pub id: i64,
    #[serde(skip)]
    pub price_cents: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ItemPatch {
    pub slug: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub unit: Option<String>,
    pub unit_price: Option<String>,
    pub rate: Option<String>,
}

fn row_to_item(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    let cents: i64 = r.get(5)?;
    Ok(Item {
        id: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        description: r.get(3)?,
        unit: r.get(4)?,
        unit_price: money::to_decimal(cents),
        price_cents: cents,
        rate: r.get(6)?,
        archived: r.get(7)?,
    })
}

const ITEM_COLS: &str = "id, slug, name, description, unit, unit_price, vat_rate_key, archived";

pub fn list_items(conn: &Connection, include_archived: bool) -> Result<Vec<Item>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE (?1 OR archived = 0) ORDER BY name COLLATE NOCASE"
    ))?;
    Ok(stmt
        .query_map([include_archived], row_to_item)?
        .collect::<std::result::Result<_, _>>()?)
}

pub fn resolve_item(conn: &Connection, what: &str) -> Result<Item> {
    let w = what.trim();
    if let Some(i) = conn
        .query_row(
            &format!("SELECT {ITEM_COLS} FROM items WHERE slug = ?1"),
            [w],
            row_to_item,
        )
        .optional()?
    {
        return Ok(i);
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE name LIKE ?1 ORDER BY archived, name LIMIT 6"
    ))?;
    let found: Vec<Item> = stmt
        .query_map([format!("%{w}%")], row_to_item)?
        .collect::<std::result::Result<_, _>>()?;
    match found.len() {
        1 => Ok(found.into_iter().next().unwrap()),
        0 => Err(
            Error::not_found("item_not_found", format!("No catalogue item matches `{w}`."))
                .field("item")
                .hint("`factum item list` shows them; `factum item add` creates one."),
        ),
        _ => Err(
            Error::not_found("ambiguous", format!("Several catalogue items match `{w}`."))
                .field("item")
                .hint("Ask which one, then use its slug.")
                .candidates(
                    found
                        .iter()
                        .map(|i| Candidate {
                            id: i.slug.clone(),
                            name: i.name.clone(),
                        })
                        .collect(),
                ),
        ),
    }
}

fn check_rate_key(conn: &Connection, key: &str) -> Result<()> {
    if let Some(i) = issuer(conn)? {
        tax::country(&i.country)?.0.vat_rate(key, &crate::today())?;
    }
    Ok(())
}

pub fn price(s: &str) -> Result<i64> {
    money::parse_cents(s).ok_or_else(|| {
        Error::invalid("bad_price", format!("`{s}` is not a valid price."))
            .field("unit_price")
            .hint("A decimal with up to 2 decimals, without currency: 85, 1200.50.")
    })
}

pub fn add_item(conn: &mut Connection, p: &ItemPatch, actor: Actor) -> Result<Item> {
    let name = p
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| Error::invalid("item_no_name", "A catalogue item needs a name.").field("name"))?;
    let cents = price(p.unit_price.as_deref().ok_or_else(|| {
        Error::invalid("item_no_price", "A catalogue item needs a price.")
            .field("unit_price")
            .hint("--price 85")
    })?)?;
    let rate = p.rate.clone().unwrap_or_else(|| "general".into());
    check_rate_key(conn, &rate)?;
    let slug = unique_slug(conn, "items", &slugify(p.slug.as_deref().unwrap_or(&name)))?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO items (slug, name, description, unit, unit_price, vat_rate_key, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![slug, name.trim(), optional_text(&p.description).flatten(), optional_text(&p.unit).flatten(), cents, rate, crate::db::now_utc()],
    )?;
    let id = tx.last_insert_rowid();
    audit::record(
        &tx,
        actor,
        "item.create",
        "item",
        Some(id),
        &format!("Catalogue item added: {name}"),
        None,
    )?;
    tx.commit()?;
    resolve_item(conn, &slug)
}

pub fn edit_item(conn: &mut Connection, what: &str, p: &ItemPatch, actor: Actor) -> Result<Item> {
    let before = resolve_item(conn, what)?;
    let mut i = before.clone();
    if let Some(n) = p.name.as_ref().filter(|n| !n.trim().is_empty()) {
        i.name = n.trim().into();
    }
    if let Some(d) = optional_text(&p.description) {
        i.description = d;
    }
    if let Some(u) = optional_text(&p.unit) {
        i.unit = u;
    }
    if let Some(pr) = &p.unit_price {
        i.price_cents = price(pr)?;
    }
    if let Some(r) = &p.rate {
        check_rate_key(conn, r)?;
        i.rate = r.clone();
    }
    if let Some(s) = &p.slug {
        i.slug = unique_slug(conn, "items", &slugify(s))?;
    }
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE items SET slug=?1, name=?2, description=?3, unit=?4, unit_price=?5, vat_rate_key=?6 WHERE id=?7",
        params![i.slug, i.name, i.description, i.unit, i.price_cents, i.rate, i.id],
    )?;
    audit::record(
        &tx,
        actor,
        "item.edit",
        "item",
        Some(i.id),
        &format!("Catalogue item updated: {}", i.name),
        Some(
            &json!({ "before": before, "after": { "name": i.name, "unit_price": money::to_decimal(i.price_cents), "rate": i.rate } }),
        ),
    )?;
    tx.commit()?;
    resolve_item(conn, &i.slug)
}

pub fn archive_item(conn: &mut Connection, what: &str, archived: bool, actor: Actor) -> Result<Item> {
    let i = resolve_item(conn, what)?;
    let tx = conn.transaction()?;
    tx.execute("UPDATE items SET archived = ?1 WHERE id = ?2", params![archived, i.id])?;
    audit::record(
        &tx,
        actor,
        if archived { "item.archive" } else { "item.unarchive" },
        "item",
        Some(i.id),
        &format!(
            "Catalogue item {}: {}",
            if archived { "archived" } else { "restored" },
            i.name
        ),
        None,
    )?;
    tx.commit()?;
    resolve_item(conn, &i.slug)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;

    fn db() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let db = Db::open(&d.path().join("f.db"), Actor::Human).unwrap();
        (d, db)
    }

    fn me(db: &mut Db) {
        set_issuer(
            &mut db.conn,
            &IssuerPatch {
                name: Some("Mi Estudio SL".into()),
                country: Some("es".into()),
                vat_id: Some("ESB 12345678".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
    }

    #[test]
    fn iban_check_digits() {
        assert!(iban_ok("ES91 2100 0418 4502 0005 1332"));
        assert!(iban_ok("DE89370400440532013000"));
        assert!(!iban_ok("ES1234567890123456789012"));
        assert!(!iban_ok("ES91"));
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("Nordlicht GmbH"), "nordlicht");
        assert_eq!(slugify("Atelier Brume SARL"), "atelier-brume");
        assert_eq!(slugify("Casa Verde, S.L."), "casa-verde");
        assert_eq!(slugify("Müller & Söhne AG"), "muller-sohne");
        assert_eq!(slugify("SL"), "sl");
    }

    #[test]
    fn issuer_needs_name_and_known_country() {
        let (_d, mut db) = db();
        let e = set_issuer(
            &mut db.conn,
            &IssuerPatch {
                name: Some("X".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap_err();
        assert_eq!(e.code, "issuer_incomplete");
        let e = set_issuer(
            &mut db.conn,
            &IssuerPatch {
                name: Some("X".into()),
                country: Some("US".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap_err();
        assert_eq!(e.code, "issuer_country_unknown");
        let (i, w) = set_issuer(
            &mut db.conn,
            &IssuerPatch {
                name: Some("X".into()),
                country: Some("IT".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
        assert_eq!(i.country, "IT");
        assert!(w.iter().any(|w| w.code == "issuing_not_supported"));
        assert!(w.iter().any(|w| w.code == "issuer_no_tax_id"));
    }

    #[test]
    fn client_gets_a_suggested_treatment() {
        let (_d, mut db) = db();
        me(&mut db);
        let add = |db: &mut Db, name: &str, country: &str, vat: Option<&str>| {
            add_client(
                &mut db.conn,
                &ClientPatch {
                    name: Some(name.into()),
                    country: Some(country.into()),
                    vat_id: vat.map(Into::into),
                    ..Default::default()
                },
                "EUR",
                Actor::Agent,
            )
            .unwrap()
        };
        let (c, w) = add(&mut db, "Nordlicht GmbH", "de", Some("DE 298 451 773"));
        assert_eq!(
            (c.slug.as_str(), c.vat_id.as_deref()),
            ("nordlicht", Some("DE298451773"))
        );
        assert_eq!(c.treatment_in_effect, "eu-b2b-services");
        assert!(w.iter().any(|w| w.code == "client_no_address"));
        let (c, _) = add(&mut db, "Casa Verde SL", "ES", Some("ESB46213587"));
        assert_eq!(c.treatment_in_effect, "domestic");
        let (c, _) = add(&mut db, "Halden & Co Ltd", "GB", None);
        assert_eq!(
            (c.treatment_in_effect.as_str(), c.currency.as_str()),
            ("outside-scope", "GBP")
        );
        let (c, _) = add(&mut db, "Acme Inc", "US", None);
        assert_eq!(c.treatment_in_effect, "outside-scope");
        let (c, w) = add(&mut db, "Hans Privat", "DE", None);
        assert_eq!(c.treatment_in_effect, "domestic");
        assert!(w.iter().any(|w| w.code == "eu_b2c"));
        let (c, _) = add(&mut db, "Nordlicht GmbH", "DE", Some("DE1"));
        assert_eq!(c.slug, "nordlicht-2");
        // Set it by hand and go back to the suggested one.
        let (c, _) = edit_client(
            &mut db.conn,
            "nordlicht",
            &ClientPatch {
                treatment: Some("eu-b2b-goods".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
        assert_eq!(c.treatment_in_effect, "eu-b2b-goods");
        let (c, _) = edit_client(
            &mut db.conn,
            "nordlicht",
            &ClientPatch {
                treatment: Some("auto".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
        assert_eq!(c.treatment_in_effect, "eu-b2b-services");
        assert_eq!(resolve_client(&db.conn, "nord").unwrap_err().code, "ambiguous");
        assert!(resolve_client(&db.conn, "casa").is_ok());
        assert_eq!(resolve_client(&db.conn, "zzz").unwrap_err().code, "client_not_found");
        archive_client(&mut db.conn, "acme", true, Actor::Human).unwrap();
        assert_eq!(list_clients(&db.conn, false).unwrap().len(), 5);
    }

    #[test]
    fn catalogue() {
        let (_d, mut db) = db();
        me(&mut db);
        let i = add_item(
            &mut db.conn,
            &ItemPatch {
                name: Some("Mantenimiento web".into()),
                unit_price: Some("1000".into()),
                unit: Some("MON".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
        assert_eq!(
            (i.slug.as_str(), i.unit_price.as_str(), i.rate.as_str()),
            ("mantenimiento-web", "1000.00", "general")
        );
        let e = add_item(
            &mut db.conn,
            &ItemPatch {
                name: Some("X".into()),
                unit_price: Some("1".into()),
                rate: Some("luxury".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap_err();
        assert_eq!(e.code, "unknown_rate");
        let i = edit_item(
            &mut db.conn,
            "mantenimiento",
            &ItemPatch {
                unit_price: Some("1100".into()),
                ..Default::default()
            },
            Actor::Human,
        )
        .unwrap();
        assert_eq!(i.unit_price, "1100.00");
    }
}
