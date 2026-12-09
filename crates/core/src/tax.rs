//! Taxes as data.
//!
//! - Each country is a text file: `share/countries/<cc>.toml` (embedded in the binary) plus, if
//!   present, the user's `~/.config/factum/taxes.d/<cc>.toml`, which wins key by key.
//! - Each line carries an EN 16931 category and a rate. The six tax treatments (`Treatment`)
//!   are presets: category + rate + mention.
//! - The rate is chosen by the date of the transaction and copied into the invoice on issue.
//! - Legal mentions come from the country, if it has its own, or from `share/mentions.toml`, in
//!   the document's language.

use crate::error::{Error, Result, Warning};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use toml::{Table, Value};

macro_rules! countries {
    ($($code:literal => $file:literal),* $(,)?) => {
        pub const COUNTRIES: &[(&str, &str)] = &[$(($code, include_str!(concat!("../../../share/countries/", $file, ".toml")))),*];
    };
}

countries! {
    "AT" => "at", "BE" => "be", "BG" => "bg", "CH" => "ch", "CY" => "cy", "CZ" => "cz", "DE" => "de",
    "DK" => "dk", "EE" => "ee", "ES" => "es", "FI" => "fi", "FR" => "fr", "GB" => "gb", "GR" => "gr",
    "HR" => "hr", "HU" => "hu", "IE" => "ie", "IS" => "is", "IT" => "it", "LT" => "lt", "LU" => "lu",
    "LV" => "lv", "MT" => "mt", "NL" => "nl", "NO" => "no", "PL" => "pl", "PT" => "pt", "RO" => "ro",
    "SE" => "se", "SI" => "si", "SK" => "sk",
}

pub const MENTIONS: &str = include_str!("../../../share/mentions.toml");

/// Country codes factum knows, in ISO 3166 (Greece = GR).
pub fn known_countries() -> Vec<&'static str> {
    COUNTRIES.iter().map(|c| c.0).collect()
}

/// `es`, `ES`, `EL` (the EU's code for Greece) → `ES`, `GR`.
pub fn normalize_country(code: &str) -> String {
    let c = code.trim().to_uppercase();
    match c.as_str() {
        "EL" => "GR".into(),
        "UK" => "GB".into(),
        _ if c.chars().count() > 2 => country_by_name(code).map(str::to_string).unwrap_or(c),
        _ => c,
    }
}

/// Country names people type instead of the code ("Sweden", "Suecia", "Schweden", "Sverige"):
/// English, the eight interface languages where they differ, and the country's own name.
const COUNTRY_NAMES: &[(&str, &str)] = &[
    ("AT", "austria|osterreich|autriche|oostenrijk"),
    ("BE", "belgium|belgica|belgien|belgique|belgio|belgie|belgia"),
    ("BG", "bulgaria|bulgarien|bulgarie|bulgarije|balgariya"),
    ("CY", "cyprus|chipre|zypern|chypre|cipro|cypr|kypros"),
    (
        "CZ",
        "czechia|czech republic|chequia|republica checa|tschechien|tchequie|cechia|tsjechie|czechy|cesko",
    ),
    (
        "DE",
        "germany|alemania|deutschland|allemagne|germania|alemanha|duitsland|niemcy",
    ),
    ("DK", "denmark|dinamarca|danemark|danimarca|denemarken|dania|danmark"),
    ("EE", "estonia|estland|estonie|eesti"),
    ("ES", "spain|espana|spanien|espagne|spagna|espanha|spanje|hiszpania"),
    ("FI", "finland|finlandia|finnland|finlande|suomi"),
    ("FR", "france|francia|frankreich|franca|frankrijk|francja"),
    (
        "GR",
        "greece|grecia|griechenland|grece|griekenland|grecja|ellada|hellas",
    ),
    (
        "HR",
        "croatia|croacia|kroatien|croatie|croazia|kroatie|chorwacja|hrvatska",
    ),
    (
        "HU",
        "hungary|hungria|ungarn|hongrie|ungheria|hongarije|wegry|magyarorszag",
    ),
    ("IE", "ireland|irlanda|irland|irlande|ierland|irlandia|eire"),
    ("IT", "italy|italia|italien|italie|itali|wlochy"),
    ("LT", "lithuania|lituania|litauen|lituanie|litouwen|litwa|lietuva"),
    ("LU", "luxembourg|luxemburgo|luxemburg|lussemburgo|luksemburg"),
    ("LV", "latvia|letonia|lettland|lettonie|lettonia|letland|lotwa|latvija"),
    ("MT", "malta|malte"),
    (
        "NL",
        "netherlands|the netherlands|holland|paises bajos|holanda|niederlande|pays-bas|pays bas|paesi bassi|nederland|holandia",
    ),
    ("PL", "poland|polonia|polen|pologne|polska"),
    ("PT", "portugal|portogallo|portugalia"),
    ("RO", "romania|rumania|rumanien|roumanie|roemenie|rumunia"),
    ("SE", "sweden|suecia|schweden|suede|svezia|zweden|szwecja|sverige"),
    ("SI", "slovenia|eslovenia|slowenien|slovenie|slowenia|slovenija"),
    (
        "SK",
        "slovakia|eslovaquia|slowakei|slovaquie|slovacchia|slovaquia|slowakije|slowacja|slovensko",
    ),
    (
        "GB",
        "united kingdom|uk|great britain|britain|england|scotland|wales|reino unido|vereinigtes konigreich|grossbritannien|royaume-uni|regno unito|verenigd koninkrijk|wielka brytania",
    ),
    (
        "US",
        "united states|usa|us|united states of america|estados unidos|vereinigte staaten|etats-unis|stati uniti|eua|verenigde staten|stany zjednoczone",
    ),
    (
        "CH",
        "switzerland|suiza|schweiz|suisse|svizzera|suica|zwitserland|szwajcaria",
    ),
    (
        "NO",
        "norway|noruega|norwegen|norvege|norvegia|noorwegen|norwegia|norge",
    ),
    ("IS", "iceland|islandia|island|islande|islanda|ijsland"),
    ("CA", "canada|kanada"),
    ("AU", "australia|australien|australie"),
    ("MX", "mexico|mexiko|messico|meksyk"),
    ("AD", "andorra|andorre"),
    ("MC", "monaco"),
    ("LI", "liechtenstein"),
];

/// Lowercase without accents: "Österreich" → "osterreich", "España" → "espana".
fn fold(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' | 'ń' => 'n',
            'ç' | 'č' | 'ć' => 'c',
            'ł' => 'l',
            'ś' | 'š' => 's',
            'ź' | 'ż' | 'ž' => 'z',
            'ę' => 'e',
            'ą' => 'a',
            'ß' => 's',
            x => x,
        })
        .collect::<String>()
        .replace("ss", "s")
}

/// The ISO code for a country name in any of the usual languages.
pub fn country_by_name(name: &str) -> Option<&'static str> {
    let n = fold(name);
    COUNTRY_NAMES
        .iter()
        .find(|(_, names)| names.split('|').any(|x| fold(x) == n))
        .map(|(code, _)| *code)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dated {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    pub rate: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Country {
    pub code: String,
    pub name: String,
    pub eu: bool,
    pub currency: String,
    pub verified: bool,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuing_note: Option<String>,
    /// VAT rates by key (`general`, `reduced`…), newest first.
    pub vat: BTreeMap<String, Vec<Dated>>,
    /// Withholdings: `IRPF` → `pro` → rates.
    #[serde(default)]
    pub withholding: BTreeMap<String, BTreeMap<String, Vec<Dated>>>,
    /// The country's own mentions: key → language → text.
    #[serde(default)]
    pub mentions: BTreeMap<String, BTreeMap<String, String>>,
}

/// Deep merge: the user's values win; new keys are added (a custom rate, a mention).
fn deep_merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => deep_merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

fn user_file(name: &str) -> Result<Option<(String, Table)>> {
    let path = crate::paths::config_dir().join("taxes.d").join(name);
    let src = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let t: Table = src.parse().map_err(|e: toml::de::Error| {
        Error::invalid(
            "taxes_syntax",
            format!("{} is not valid TOML: {}", path.display(), e.message()),
        )
        .field(path.display().to_string())
        .hint("Fix the file; `factum help countries` explains the format.")
    })?;
    Ok(Some((path.display().to_string(), t)))
}

/// A country, with the user's changes on top. Warns if its data is unverified.
pub fn country(code: &str) -> Result<(Country, Vec<Warning>)> {
    let code = normalize_country(code);
    let Some((_, src)) = COUNTRIES.iter().find(|c| c.0 == code) else {
        return Err(Error::not_found("unknown_country", format!("factum has no tax data for country `{code}`."))
            .field("country")
            .hint(format!(
                "Use an ISO code from: {}. For another country, create ~/.config/factum/taxes.d/{}.toml (see `factum help countries`).",
                known_countries().join(" "),
                code.to_lowercase()
            )));
    };
    let mut table: Table = src.parse().expect("country files are valid TOML");
    let mut name = format!("share/countries/{}.toml", code.to_lowercase());
    if let Some((path, user)) = user_file(&format!("{}.toml", code.to_lowercase()))? {
        deep_merge(&mut table, user);
        name = path;
    }
    let c: Country = Value::Table(table).try_into().map_err(|e: toml::de::Error| {
        Error::invalid("taxes_value", format!("{name}: {}", e.message()))
            .field(name.clone())
            .hint("Rates are text, newest first: general = [{ since = \"2027-01-01\", rate = \"22\" }]. See `factum help countries`.")
    })?;
    let mut warnings = vec![];
    if !c.verified {
        warnings.push(
            Warning::new(
                "country_unverified",
                format!("The tax data for {} ({}) is not verified.", c.name, c.code),
            )
            .hint(format!(
                "Check the rates with your tax office or TEDB and fix them in ~/.config/factum/taxes.d/{}.toml.",
                c.code.to_lowercase()
            )),
        );
    }
    Ok((c, warnings))
}

fn pick(list: &[Dated], date: &str) -> Option<String> {
    list.iter()
        .find(|d| d.since.as_deref().is_none_or(|s| s <= date))
        .map(|d| d.rate.clone())
}

impl Country {
    /// VAT rate in force on `date` for the given key (`general`, `reduced`…).
    pub fn vat_rate(&self, key: &str, date: &str) -> Result<String> {
        let list = self.vat.get(key).ok_or_else(|| {
            Error::invalid("unknown_rate", format!("{} has no VAT rate called `{key}`.", self.name))
                .field("rate")
                .hint(format!(
                    "Rates for {}: {}.",
                    self.code,
                    self.vat.keys().cloned().collect::<Vec<_>>().join(", ")
                ))
        })?;
        pick(list, date).ok_or_else(|| {
            Error::invalid(
                "no_rate_on_date",
                format!("{} had no `{key}` VAT rate on {date}.", self.name),
            )
            .field("date")
        })
    }

    /// Withholding in force: `withholding_rate("IRPF:pro", date)`.
    pub fn withholding_rate(&self, spec: &str, date: &str) -> Result<String> {
        let (tax, key) = spec.split_once(':').unwrap_or((spec, ""));
        let list = self.withholding.get(tax).and_then(|w| w.get(key)).ok_or_else(|| {
            let known: Vec<String> = self
                .withholding
                .iter()
                .flat_map(|(t, ks)| ks.keys().map(move |k| format!("{t}:{k}")))
                .collect();
            Error::invalid(
                "unknown_withholding",
                format!("{} has no withholding `{spec}`.", self.name),
            )
            .field("withholding")
            .hint(if known.is_empty() {
                format!("{} has no withholdings in factum's data.", self.code)
            } else {
                format!("Known: {}.", known.join(", "))
            })
        })?;
        pick(list, date).ok_or_else(|| {
            Error::invalid("no_rate_on_date", format!("No `{spec}` withholding on {date}.")).field("date")
        })
    }
}

/// The tax treatment of an invoice or a client: a preset of category, rate and mention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Treatment {
    /// VAT of the issuer's country.
    Domestic,
    /// Services to a business in another EU country: reverse charge.
    EuB2bServices,
    /// Goods to a business in another EU country: exempt intra-community supply.
    EuB2bGoods,
    /// Goods leaving the EU.
    Export,
    /// Services to a client outside the EU: out of scope.
    OutsideScope,
    /// Exempt small business (Kleinunternehmer, franchise en base, KOR…).
    SmallBusiness,
}

impl Treatment {
    pub const ALL: [Treatment; 6] = [
        Treatment::Domestic,
        Treatment::EuB2bServices,
        Treatment::EuB2bGoods,
        Treatment::Export,
        Treatment::OutsideScope,
        Treatment::SmallBusiness,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Treatment::Domestic => "domestic",
            Treatment::EuB2bServices => "eu-b2b-services",
            Treatment::EuB2bGoods => "eu-b2b-goods",
            Treatment::Export => "export",
            Treatment::OutsideScope => "outside-scope",
            Treatment::SmallBusiness => "small-business",
        }
    }

    pub fn parse(s: &str) -> Option<Treatment> {
        Treatment::ALL.into_iter().find(|t| t.as_str() == s)
    }

    /// EN 16931 category (UNCL5305).
    pub fn category(self) -> &'static str {
        match self {
            Treatment::Domestic => "S",
            Treatment::EuB2bServices => "AE",
            Treatment::EuB2bGoods => "K",
            Treatment::Export => "G",
            Treatment::OutsideScope => "O",
            Treatment::SmallBusiness => "E",
        }
    }

    /// Key of the legal mention the invoice carries, if any.
    pub fn mention(self) -> Option<&'static str> {
        match self {
            Treatment::Domestic => None,
            Treatment::EuB2bServices => Some("reverse-charge"),
            Treatment::EuB2bGoods => Some("intra-community-supply"),
            Treatment::Export => Some("export"),
            Treatment::OutsideScope => Some("outside-scope"),
            Treatment::SmallBusiness => Some("small-business"),
        }
    }

    /// Exemption reason code (VATEX) for the e-invoice.
    pub fn exemption_code(self) -> Option<&'static str> {
        match self {
            Treatment::Domestic => None,
            Treatment::EuB2bServices => Some("VATEX-EU-AE"),
            Treatment::EuB2bGoods => Some("VATEX-EU-IC"),
            Treatment::Export => Some("VATEX-EU-G"),
            Treatment::OutsideScope => Some("VATEX-EU-O"),
            Treatment::SmallBusiness => None,
        }
    }

    /// Is the client's VAT number required? (EN 16931, BR-AE-02 and BR-IC-02).
    pub fn needs_buyer_vat_id(self) -> bool {
        matches!(self, Treatment::EuB2bServices | Treatment::EuB2bGoods)
    }
}

/// The five rules for picking a treatment. It suggests; it never forces.
pub fn suggest(
    issuer: &Country,
    client: &Country,
    client_vat_id: bool,
    small_business: bool,
) -> (Treatment, Vec<Warning>) {
    let mut w = vec![];
    let t = if small_business {
        Treatment::SmallBusiness
    } else if issuer.code == client.code {
        Treatment::Domestic
    } else if issuer.eu && client.eu && client_vat_id {
        Treatment::EuB2bServices
    } else if issuer.eu && client.eu {
        w.push(
            Warning::new(
                "eu_b2c",
                format!("{} is in the EU but has no VAT number: this is a sale to a consumer, with your VAT.", client.name),
            )
            .hint("If the client is a business, add its VAT number. Digital services to EU consumers above 10,000 € a year go through OSS."),
        );
        Treatment::Domestic
    } else {
        Treatment::OutsideScope
    };
    (t, w)
}

/// The general mentions and the user's (`taxes.d/mentions.toml`).
pub struct Mentions {
    texts: BTreeMap<String, BTreeMap<String, String>>,
    reviewed: Vec<String>,
}

impl Mentions {
    pub fn load() -> Result<Mentions> {
        let mut table: Table = MENTIONS.parse().expect("mentions.toml is valid TOML");
        let user = user_file("mentions.toml")?;
        let user_langs: Vec<String> = user
            .as_ref()
            .map(|(_, t)| {
                t.values()
                    .filter_map(|v| v.as_table())
                    .flat_map(|m| m.keys().cloned())
                    .collect()
            })
            .unwrap_or_default();
        if let Some((_, u)) = user {
            deep_merge(&mut table, u);
        }
        let mut reviewed: Vec<String> = table
            .remove("reviewed")
            .and_then(|v| v.try_into::<Vec<String>>().ok())
            .unwrap_or_default();
        // What the user writes in their mentions counts as reviewed by them.
        reviewed.extend(user_langs);
        let texts = Value::Table(table)
            .try_into()
            .map_err(|e: toml::de::Error| Error::invalid("mentions_value", format!("mentions: {}", e.message())))?;
        Ok(Mentions { texts, reviewed })
    }

    /// Text of a mention for a country and language. Looks for the country's, then the general
    /// one; if there is none in that language, English. Returns (text, language used, reviewed?).
    pub fn text(&self, country: &Country, key: &str, lang: &str) -> Option<(String, String, bool)> {
        for l in [lang, "en"] {
            if let Some(t) = country.mentions.get(key).and_then(|m| m.get(l)) {
                // Country mentions come from the law or from the user: reviewed if the language is.
                return Some((t.clone(), l.to_string(), self.reviewed.iter().any(|r| r == l)));
            }
            if let Some(t) = self.texts.get(key).and_then(|m| m.get(l)) {
                return Some((t.clone(), l.to_string(), self.reviewed.iter().any(|r| r == l)));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn country_names_in_several_languages() {
        for (name, code) in [
            ("Sweden", "SE"),
            ("Suecia", "SE"),
            ("Schweden", "SE"),
            ("Sverige", "SE"),
            ("Österreich", "AT"),
            ("España", "ES"),
            ("Países Bajos", "NL"),
            ("Großbritannien", "GB"),
            ("se", "SE"),
            ("uk", "GB"),
        ] {
            assert_eq!(normalize_country(name), code, "{name}");
        }
        assert_eq!(normalize_country("Atlantis"), "ATLANTIS");
    }

    #[test]
    fn every_country_file_loads() {
        for code in known_countries() {
            let (c, _) = country(code).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert_eq!(c.code, code);
            assert!(
                c.vat_rate("general", "2026-11-24").is_ok(),
                "{code} has no general rate"
            );
        }
    }

    #[test]
    fn rates_follow_the_date() {
        let (es, w) = country("es").unwrap();
        assert!(w.is_empty());
        assert_eq!(es.vat_rate("general", "2026-11-24").unwrap(), "21");
        assert_eq!(es.vat_rate("general", "2011-01-01").unwrap(), "18");
        assert_eq!(es.vat_rate("reduced", "2026-11-24").unwrap(), "10");
        assert_eq!(es.withholding_rate("IRPF:pro", "2026-11-24").unwrap(), "15");
        assert_eq!(es.withholding_rate("IRPF:pro_start", "2026-11-24").unwrap(), "7");
        let e = es.vat_rate("luxury", "2026-11-24").unwrap_err();
        assert_eq!(e.code, "unknown_rate");
        assert!(e.hint.unwrap().contains("general"));
        let (fi, _) = country("FI").unwrap();
        assert_eq!(fi.vat_rate("general", "2026-11-24").unwrap(), "25.5");
        let (pt, _) = country("PT").unwrap();
        assert_eq!(
            pt.vat_rate("general", "2026-11-24").unwrap(),
            "23",
            "mainland Portugal, not the Azores"
        );
        assert!(pt.issuing_note.is_some());
        let (gr, _) = country("EL").unwrap();
        assert_eq!(gr.code, "GR");
    }

    #[test]
    fn unverified_countries_warn() {
        let (hu, w) = country("HU").unwrap();
        assert!(!hu.verified);
        assert_eq!(w[0].code, "country_unverified");
        assert_eq!(country("XX").unwrap_err().code, "unknown_country");
    }

    #[test]
    fn suggestions() {
        let es = country("ES").unwrap().0;
        let de = country("DE").unwrap().0;
        let us_like = country("GB").unwrap().0;
        assert_eq!(suggest(&es, &es, true, false).0, Treatment::Domestic);
        assert_eq!(suggest(&es, &de, true, false).0, Treatment::EuB2bServices);
        let (t, w) = suggest(&es, &de, false, false);
        assert_eq!((t, w[0].code.as_str()), (Treatment::Domestic, "eu_b2c"));
        assert_eq!(suggest(&es, &us_like, true, false).0, Treatment::OutsideScope);
        assert_eq!(suggest(&us_like, &de, true, false).0, Treatment::OutsideScope);
        assert_eq!(suggest(&de, &es, true, true).0, Treatment::SmallBusiness);
    }

    #[test]
    fn mentions_by_language() {
        let m = Mentions::load().unwrap();
        let de = country("DE").unwrap().0;
        let es = country("ES").unwrap().0;
        let (t, lang, reviewed) = m.text(&es, "reverse-charge", "de").unwrap();
        assert_eq!(
            (t.as_str(), lang.as_str(), reviewed),
            ("Steuerschuldnerschaft des Leistungsempfängers", "de", true)
        );
        // A language with text but not in `reviewed` is flagged (the warning on issue).
        let partial = Mentions {
            texts: m.texts.clone(),
            reviewed: vec!["en".into()],
        };
        assert!(!partial.text(&es, "reverse-charge", "de").unwrap().2);
        let (_, _, reviewed) = m.text(&es, "reverse-charge", "es").unwrap();
        assert!(reviewed);
        // Language without text → English.
        let (t, lang, _) = m.text(&es, "reverse-charge", "sv").unwrap();
        assert_eq!((t.as_str(), lang.as_str()), ("Reverse charge", "en"));
        // The country's text beats the general one.
        let (t, _, _) = m.text(&de, "small-business", "de").unwrap();
        assert!(t.contains("§ 19 Abs. 1 UStG"));
    }
}
