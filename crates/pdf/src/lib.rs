//! Invoice PDFs: the template (`share/template/invoice.typ`) compiled with Typst as a
//! library, with no external programs and no network.
//!
//! - [`render`] turns a document into a PDF (drafts get a watermark).
//! - [`issued_pdf`] returns the stored PDF of an issued invoice, creating it if missing: it is
//!   generated on issue and never touched again.
//!
//! The template, its texts (`i18n/`) and the Inter font are embedded in the binary, so the PDF
//! comes out the same on any machine. On top of that, the user's own pieces:
//! - `[pdf]` in config.toml: the template knobs (logo, color, font, QR, footer);
//! - `~/.config/factum/template/invoice.typ`: their template, if they ran `template eject`;
//! - `~/.config/factum/template/i18n/<lang>.toml`: their texts, key by key, with or without eject;
//! - `~/.config/factum/fonts/`: their fonts.

#![allow(clippy::result_large_err)]

pub mod model;
pub mod qr;

use factum_core::invoices::{self, InvoiceDoc};
use factum_core::{Error, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt as _, World};

/// Version of the package template. Bump it when something changes that an ejected copy
/// should pick up; `factum check` compares it with the copy's version.
pub const TEMPLATE_VERSION: u32 = 1;
pub const TEMPLATE: &str = include_str!("../../../share/template/invoice.typ");
const I18N: &[(&str, &str)] = &[
    ("en", include_str!("../../../share/template/i18n/en.toml")),
    ("es", include_str!("../../../share/template/i18n/es.toml")),
    ("de", include_str!("../../../share/template/i18n/de.toml")),
    ("fr", include_str!("../../../share/template/i18n/fr.toml")),
    ("it", include_str!("../../../share/template/i18n/it.toml")),
    ("pt", include_str!("../../../share/template/i18n/pt.toml")),
    ("nl", include_str!("../../../share/template/i18n/nl.toml")),
    ("pl", include_str!("../../../share/template/i18n/pl.toml")),
];
const INTER: &[&[u8]] = &[
    include_bytes!("../../../share/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../share/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../share/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../share/fonts/Inter-Bold.ttf"),
    include_bytes!("../../../share/fonts/Inter-Italic.ttf"),
];

/// The package texts for a language (for `config sample`).
pub fn base_strings(lang: &str) -> Option<&'static str> {
    I18N.iter().find(|l| l.0 == lang).map(|l| l.1)
}

/// The user's template folder (whether or not it exists).
pub fn user_template_dir() -> PathBuf {
    factum_core::paths::config_dir().join("template")
}

/// The user's template, if they ran `factum template eject`.
pub fn user_template() -> Option<PathBuf> {
    Some(user_template_dir().join("invoice.typ")).filter(|p| p.is_file())
}

/// The texts for a language: the package ones, overridden key by key by the user's.
fn strings(lang: &str) -> Option<String> {
    let base = I18N.iter().find(|l| l.0 == lang).map(|l| l.1);
    let user = std::fs::read_to_string(user_template_dir().join("i18n").join(format!("{lang}.toml"))).ok();
    // A language the user adds (Catalan…) is filled in from English, key by key.
    let base = base.or_else(|| user.as_ref().and(I18N.iter().find(|l| l.0 == "en").map(|l| l.1)));
    match (base, user) {
        (Some(b), None) => Some(b.to_string()),
        (None, Some(u)) => Some(u),
        (None, None) => None,
        (Some(b), Some(u)) => {
            let mut t: toml::Table = b.parse().expect("package i18n is valid TOML");
            match u.parse::<toml::Table>() {
                Ok(u) => {
                    deep_merge(&mut t, u);
                    Some(toml::to_string(&t).unwrap_or_else(|_| b.to_string()))
                }
                // Broken: the template compiles with the package texts; `factum check` reports it.
                Err(_) => Some(b.to_string()),
            }
        }
    }
}

fn deep_merge(base: &mut toml::Table, over: toml::Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => deep_merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// Languages with template texts. Any other document language comes out in English.
pub fn template_languages() -> Vec<&'static str> {
    I18N.iter().map(|l| l.0).collect()
}

struct InvoiceWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
    data: Bytes,
    logo: Option<(String, Bytes)>,
    today: Option<Datetime>,
}

impl World for InvoiceWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            return Ok(self.main.clone());
        }
        // A custom template can be split into several .typ files inside its folder.
        let bytes = self.file(id)?;
        let text = String::from_utf8(bytes.to_vec()).map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.vpath().as_rootless_path().to_string_lossy().to_string();
        if path == "data.json" {
            return Ok(self.data.clone());
        }
        if let Some(lang) = path.strip_prefix("i18n/").and_then(|p| p.strip_suffix(".toml"))
            && let Some(src) = strings(lang)
        {
            return Ok(Bytes::new(src.into_bytes()));
        }
        if let Some((name, bytes)) = &self.logo
            && path == *name
        {
            return Ok(bytes.clone());
        }
        // Whatever the user's template keeps next to it (a signature, another .typ…).
        let rel = id.vpath().as_rootless_path();
        if rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
            && let Ok(b) = std::fs::read(user_template_dir().join(rel))
        {
            return Ok(Bytes::new(b));
        }
        Err(FileError::NotFound(path.into()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }
    fn today(&self, _: Option<i64>) -> Option<Datetime> {
        self.today
    }
}

/// Fonts are loaded once per process: the window redraws the preview often.
/// The user's (`~/.config/factum/fonts/`) go first, so they win over ours.
fn fonts() -> Vec<Font> {
    static FONTS: std::sync::OnceLock<Vec<Font>> = std::sync::OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut user: Vec<PathBuf> = std::fs::read_dir(factum_core::paths::config_dir().join("fonts"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| ["ttf", "otf", "ttc", "otc"].contains(&e.to_lowercase().as_str()))
                })
                .collect();
            user.sort();
            user.iter()
                .filter_map(|p| std::fs::read(p).ok())
                .map(Bytes::new)
                .chain(INTER.iter().map(|b| Bytes::new(b.to_vec())))
                .chain(typst_assets::fonts().map(|b| Bytes::new(b.to_vec())))
                .flat_map(Font::iter)
                .collect()
        })
        .clone()
}

/// The `[pdf]` knobs (with defaults where they are invalid) as Typst inputs.
fn inputs() -> typst::foundations::Dict {
    use typst::foundations::{IntoValue, Str};
    let pdf = factum_core::config::Config::load()
        .map(|l| l.config.pdf)
        .unwrap_or_else(|_| {
            factum_core::config::Config::from_sources(None, "")
                .expect("defaults")
                .config
                .pdf
        })
        .sane();
    pdf.knobs()
        .into_iter()
        .map(|(k, v)| (Str::from(format!("knob.{k}")), v.into_value()))
        .collect()
}

/// The template to use: the user's if they have one (and the package one was not requested).
fn template_source(package: bool) -> Result<String> {
    match user_template().filter(|_| !package) {
        Some(p) => std::fs::read_to_string(&p).map_err(|e| {
            Error::invalid("template_unreadable", format!("{} cannot be read: {e}", p.display()))
                .hint("Fix it, or go back to the package template with `factum template reset`.")
        }),
        None => Ok(TEMPLATE.to_string()),
    }
}

/// The issuer's logo, as a virtual file for the template. If it is gone, no logo.
fn load_logo(doc: &InvoiceDoc) -> Option<(String, Bytes)> {
    let path = doc.seller.as_ref()?.logo.as_ref()?;
    let ext = Path::new(path).extension()?.to_str()?.to_lowercase();
    let bytes = std::fs::read(path).ok()?;
    Some((format!("logo.{ext}"), Bytes::new(bytes)))
}

/// The data the template receives (`factum invoice pdf --data`).
pub fn data(doc: &InvoiceDoc) -> Result<serde_json::Value> {
    let logo = load_logo(doc).map(|l| format!("/{}", l.0));
    model::render_data(doc, &factum_core::today(), logo.as_deref())
}

fn compile(doc: &InvoiceDoc) -> Result<typst::layout::PagedDocument> {
    compile_with(doc, false)
}

fn compile_with(doc: &InvoiceDoc, package: bool) -> Result<typst::layout::PagedDocument> {
    let logo = load_logo(doc);
    let data = model::render_data(
        doc,
        &factum_core::today(),
        logo.as_ref().map(|l| format!("/{}", l.0)).as_deref(),
    )?;
    let today = factum_core::today();
    let mut it = today.split('-').map(|x| x.parse::<i32>().unwrap_or(1));
    let (y, m, d) = (
        it.next().unwrap_or(1970),
        it.next().unwrap_or(1),
        it.next().unwrap_or(1),
    );
    let fonts = fonts();
    let world = InvoiceWorld {
        library: LazyHash::new(Library::builder().with_inputs(inputs()).build()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
        main: Source::new(
            FileId::new(None, VirtualPath::new("invoice.typ")),
            template_source(package)?,
        ),
        data: Bytes::new(serde_json::to_vec(&data).expect("JSON serializable")),
        logo,
        today: Datetime::from_ymd(y, m as u8, d as u8),
    };
    typst::compile::<typst::layout::PagedDocument>(&world)
        .output
        .map_err(|e| {
            typst_err(
                "template",
                e.iter()
                    .map(|d| {
                        // Where, if it is in a file: "invoice.typ:212: unknown variable: x".
                        let at = world
                            .source(d.span.id().unwrap_or(world.main()))
                            .ok()
                            .and_then(|src| {
                                src.range(d.span)
                                    .map(|r| src.lines().byte_to_line(r.start).map(|l| l + 1))
                            })
                            .flatten();
                        match at {
                            Some(l) => format!("line {l}: {}", d.message),
                            None => d.message.to_string(),
                        }
                    })
                    .collect(),
            )
        })
}

fn typst_err(stage: &str, msgs: Vec<String>) -> Error {
    if let Some(p) = user_template() {
        return Error::invalid(
            "template_broken",
            format!(
                "Your template {} does not compile ({stage}): {}",
                p.display(),
                msgs.join("; ")
            ),
        )
        .field("template")
        .hint("Fix it (`factum check` says where), or go back to the package template with `factum template reset`.");
    }
    Error::internal(
        "pdf_failed",
        format!("The PDF could not be made ({stage}): {}", msgs.join("; ")),
    )
    .hint("This is a bug in factum; the message above helps to report it.")
}

/// The PDF of a document.
pub fn render(doc: &InvoiceDoc) -> Result<Vec<u8>> {
    let paged = compile(doc)?;
    typst_pdf::pdf(&paged, &typst_pdf::PdfOptions::default())
        .map_err(|e| typst_err("pdf", e.iter().map(|d| d.message.to_string()).collect()))
}

/// The first page as a PNG image (`pixels_per_pt`: 2 gives about 144 dpi). For the window's
/// preview and for an agent that wants to see how it looks.
pub fn render_png(doc: &InvoiceDoc, pixels_per_pt: f32) -> Result<Vec<u8>> {
    let paged = compile(doc)?;
    let page = paged
        .pages
        .first()
        .ok_or_else(|| Error::internal("pdf_failed", "The document has no pages."))?;
    typst_render::render(page, pixels_per_pt)
        .encode_png()
        .map_err(|e| typst_err("png", vec![e.to_string()]))
}

/// The Article 226 (EU VAT Directive) details the template actually prints: the `factum-field`
/// markers each `field(…)` leaves behind. Used to check that nothing mandatory has been lost,
/// including after the user's AI changes the template.
pub fn printed_fields(doc: &InvoiceDoc) -> Result<Vec<String>> {
    fields_of(&compile(doc)?)
}

/// The same, with the package template: what a custom template should still print
/// (`factum check`).
pub fn printed_fields_package(doc: &InvoiceDoc) -> Result<Vec<String>> {
    fields_of(&compile_with(doc, true)?)
}

fn fields_of(paged: &typst::layout::PagedDocument) -> Result<Vec<String>> {
    use typst::foundations::{Label, Selector, Value};
    use typst::introspection::MetadataElem;
    let label = Label::new(typst::utils::PicoStr::intern("factum-field")).expect("valid label");
    let mut out: Vec<String> = paged
        .introspector
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|c| c.to_packed::<MetadataElem>().map(|m| m.value.clone()))
        .filter_map(|v| {
            if let Value::Str(s) = v {
                Some(s.to_string())
            } else {
                None
            }
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// Where an issued invoice's PDF is stored: `pdf/<year>/<number>.pdf` next to the database.
pub fn issued_path(db: &Path, doc: &InvoiceDoc) -> PathBuf {
    let year = doc.issue_date.as_deref().and_then(|d| d.get(..4)).unwrap_or("0000");
    let safe: String = doc
        .id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    db.parent()
        .unwrap_or(Path::new("."))
        .join("pdf")
        .join(year)
        .join(format!("{safe}.pdf"))
}

/// The stored PDF of an issued invoice; if it does not exist (or was lost), it is created from
/// its frozen copy. Returns the path and whether it was just created.
pub fn issued_pdf(conn: &Connection, db_path: &Path, id: i64) -> Result<(PathBuf, bool)> {
    let (doc, _) = invoices::build(conn, id, &factum_core::today())?;
    if doc.status == invoices::Status::Draft {
        return Err(
            Error::conflict("not_issued", format!("{} is a draft; it has no stored PDF.", doc.id))
                .hint("Drafts are rendered on demand: factum invoice pdf D-… --out file.pdf"),
        );
    }
    let stored: Option<String> = conn.query_row("SELECT pdf FROM invoices WHERE id = ?1", [id], |r| r.get(0))?;
    if let Some(p) = stored.map(PathBuf::from).filter(|p| p.exists()) {
        return Ok((p, false));
    }
    let path = issued_path(db_path, &doc);
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    // What is stored is what was issued: status and payments as at the moment of issue.
    let mut frozen = doc.clone();
    frozen.status = invoices::Status::Issued;
    frozen.totals.paid = "0.00".into();
    let bytes = render(&frozen)?;
    let tmp = path.with_extension("pdf.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)?;
    conn.execute(
        "UPDATE invoices SET pdf = ?1 WHERE id = ?2",
        rusqlite::params![path.display().to_string(), id],
    )?;
    Ok((path, true))
}
