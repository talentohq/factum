//! factum's commands. This table is the single source: the parser, `--help` and
//! `factum surface` (plus what `surface::META` adds) all come from it.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "factum",
    version,
    about = "Local, free invoicing for Omarchy that your AI agent can drive.",
    long_about = "Local, free invoicing for Omarchy that your AI agent can drive.\n\n\
                  Run `factum` alone to open the window. Add --json to any command for machine-readable output.\n\
                  Agents: start with `factum surface --json` and `factum help agents`.",
    disable_help_subcommand = true,
    after_help = "Help on a topic: factum help <topic>\n  For you:    taxes · countries · issue · payments · reminders · quotes · time · expenses · period · import · recurring · year · series · languages · pdf · template · config · files · hooks · exporters\n  For agents: agents · json · exit-codes · draft · formats"
)]
pub struct Cli {
    /// Print one JSON envelope on stdout (see `factum help json`).
    #[arg(long, global = true)]
    pub json: bool,

    /// Use this database file instead of the usual one.
    #[arg(long, global = true, value_name = "PATH")]
    pub db: Option<PathBuf>,

    /// Use the sample database created by `factum demo`.
    #[arg(long, global = true)]
    pub demo: bool,

    /// Show what a command would do, without doing it (status "preview").
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Do what a preview asked to confirm: the code from its `needs_confirmation` answer.
    #[arg(long, global = true, value_name = "CODE")]
    pub confirm: Option<String>,

    /// Who is acting, for the history. Default: human in a terminal, agent otherwise.
    #[arg(long = "as", global = true, value_enum, value_name = "WHO")]
    pub acting_as: Option<ActorArg>,

    #[command(subcommand)]
    pub command: Option<Cmd>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum ActorArg {
    Human,
    Agent,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Cmd {
    /// Invoices: drafts, issuing, PDF, corrections and the list.
    Invoice {
        #[command(subcommand)]
        cmd: InvoiceCmd,
    },
    /// Your own details, as they appear on your invoices.
    Issuer {
        #[command(subcommand)]
        cmd: IssuerCmd,
    },
    /// Who you invoice.
    Client {
        #[command(subcommand)]
        cmd: ClientCmd,
    },
    /// Catalogue: services or rates you invoice often.
    Item {
        #[command(subcommand)]
        cmd: ItemCmd,
    },
    /// Quotes: same lines and PDF as invoices, their own series; accept, reject, convert into an invoice.
    Quote {
        #[command(subcommand)]
        cmd: QuoteCmd,
    },
    /// Bring invoices from your spreadsheet or another tool, and continue their numbering.
    Import {
        #[command(subcommand)]
        cmd: ImportCmd,
    },
    /// Fixed monthly fees: copy an invoice every month (quarter, year) as a draft.
    Recurring {
        #[command(subcommand)]
        cmd: RecurringCmd,
    },
    /// Hours worked: record or import them, then invoice them (once).
    Time {
        #[command(subcommand)]
        cmd: TimeCmd,
    },
    /// What your agent proposed and waits for your yes (the window shows them in Activity).
    Proposal {
        #[command(subcommand)]
        cmd: ProposalCmd,
    },
    /// Numbering: what comes next in each series, and "continue at 15".
    Series {
        #[command(subcommand)]
        cmd: SeriesCmd,
    },
    /// The end of a year: checks, a backup and how numbering continues.
    Year {
        #[command(subcommand)]
        cmd: YearCmd,
    },
    /// Expenses: the invoices and receipts you receive.
    Expense {
        #[command(subcommand)]
        cmd: ExpenseCmd,
    },
    /// The package for your adviser: a ZIP of a period, or your own exporter.
    Export {
        #[command(subcommand)]
        cmd: ExportCmd,
    },
    /// Payments received: record, list and remove them.
    Payment {
        #[command(subcommand)]
        cmd: PaymentCmd,
    },
    /// Reports. `report aging`: who owes you, by age.
    Report {
        #[command(subcommand)]
        cmd: ReportCmd,
    },
    /// Payment reminders: the text, filled in, and a note when one was sent. factum never sends.
    Reminder {
        #[command(subcommand)]
        cmd: ReminderCmd,
    },
    /// The history of changes: who (you, your agent or factum) did what and when.
    Log(LogArgs),
    /// Create (or recreate) the sample database with invented data. Never touches your real data.
    Demo,
    /// Open the window, optionally on one invoice. Returns at once.
    Open {
        /// Invoice to show: 2026-045 or D-52.
        invoice: Option<String>,
    },
    /// Where the settings live and what they resolve to.
    Config {
        #[command(subcommand)]
        cmd: ConfigCmd,
    },
    /// The guide for AI agents (Claude Code, Codex…): show it, or link it where agents look.
    Skill {
        #[command(subcommand)]
        cmd: Option<SkillCmd>,
    },
    /// Review your settings, text files and data. Warns; never blocks. Run it after changing ~/.config/factum.
    Check,
    /// The PDF template: make it yours (eject), see what changed after an update (diff), go back (reset).
    Template {
        #[command(subcommand)]
        cmd: TemplateCmd,
    },
    /// Hooks: your scripts that run after an invoice is issued, a payment recorded… List and test them.
    Hook {
        #[command(subcommand)]
        cmd: HookCmd,
    },
    /// Describe every command, flag and exit code as JSON (for agents).
    Surface,
    /// Help on a command (`factum help invoice list`) or a topic (`factum help json`).
    Help {
        /// Command or topic.
        topic: Vec<String>,
    },
    /// Versions of factum, of the database schema and of the JSON formats.
    Version,
}

#[derive(Subcommand, Debug, Clone)]
pub enum InvoiceCmd {
    /// List invoices: drafts first, then the most recent.
    List(ListArgs),
    /// Show one invoice in full: parties, lines, taxes, totals and payments.
    Show {
        /// 2026-045 for an issued invoice, D-52 for a draft.
        invoice: String,
    },
    /// Create a draft. Client, currency, language and tax treatment come from the client.
    New {
        #[command(flatten)]
        args: DraftArgs,
        /// Fill it with the client's unbilled hours of this period (2026-10).
        #[arg(long, value_name = "PERIOD")]
        from_time: Option<String>,
        /// With --from-time: one line per project (default) or per week.
        #[arg(long, value_parser = ["project", "week"], default_value = "project")]
        group_by: String,
    },
    /// Change a draft's details (not its lines). An empty value clears a field.
    Edit {
        /// The draft: D-52.
        invoice: String,
        #[command(flatten)]
        args: DraftArgs,
    },
    /// Add a line to a draft, typed in or from the catalogue (--item).
    AddLine {
        /// The draft: D-52.
        invoice: String,
        #[command(flatten)]
        args: LineArgs,
    },
    /// Change a line of a draft (only what you give; `factum invoice show` numbers them).
    EditLine {
        /// The draft: D-52.
        invoice: String,
        /// Line number, as `factum invoice show` lists them (1, 2…).
        line: i64,
        #[command(flatten)]
        args: LineArgs,
    },
    /// Remove a line from a draft by its number (`invoice show` lists them).
    RemoveLine {
        /// The draft: D-52.
        invoice: String,
        /// Line number, as `factum invoice show` lists them (1, 2…).
        line: i64,
    },
    /// "The same as last month": a new draft with the same client, terms and lines.
    Duplicate {
        /// The invoice to copy: 2026-045 or D-52.
        invoice: String,
        /// Month of service of the copy (YYYY-MM). By default, the period after the original's.
        #[arg(long, value_name = "MONTH")]
        period: Option<String>,
    },
    /// Delete a draft that never had a number. Issued invoices are never deleted.
    Delete {
        /// The draft: D-52.
        invoice: String,
    },
    /// Issue a draft: give it its number and dates, and freeze it. Safe to repeat.
    Issue {
        /// The draft: D-52.
        invoice: String,
    },
    /// Turn an issued invoice nobody has seen back into a draft (not sent, no payments). Keeps its number.
    Reopen {
        /// The issued invoice: 2026-045.
        invoice: String,
    },
    /// Prepare a credit note that cancels an issued invoice (a draft: remove lines for a partial one).
    Correct {
        /// The issued invoice to cancel: 2026-045.
        invoice: String,
        /// Why it is corrected; it appears on the credit note.
        #[arg(long)]
        reason: Option<String>,
    },
    /// The PDF of an invoice. Issued: the one stored when it was issued. Draft: made now, watermarked.
    Pdf {
        /// 2026-045 for an issued invoice, D-52 for a draft.
        invoice: String,
        /// Also copy it here (a file, or a folder to keep its name).
        #[arg(long, value_name = "PATH")]
        out: Option<String>,
        /// Print the data the template receives instead (to adapt the template).
        #[arg(long)]
        data: bool,
        /// An image (PNG) of the first page instead, to look at it.
        #[arg(long, conflicts_with = "data")]
        png: bool,
    },
    /// Record that the invoice was sent (after that it can no longer be reopened).
    MarkSent {
        /// The issued invoice: 2026-045.
        invoice: String,
        /// When it was sent (YYYY-MM-DD). Default: today.
        #[arg(long, value_name = "DATE")]
        date: Option<String>,
        /// Remove the mark.
        #[arg(long)]
        undo: bool,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct DraftArgs {
    /// Client slug, or part of its name.
    #[arg(long)]
    pub client: Option<String>,
    /// Numbering series (default `invoice`; others in config.toml, see `factum help series`).
    #[arg(long)]
    pub series: Option<String>,
    /// Read the draft as JSON from a file, or `-` for stdin (`factum help draft`). Flags win.
    #[arg(long, value_name = "PATH")]
    pub file: Option<String>,
    /// Issue date (YYYY-MM-DD). Default: the day it is issued.
    #[arg(long, value_name = "DATE")]
    pub issue_date: Option<String>,
    /// Due date (YYYY-MM-DD); for a quote, valid until. Default: issue date plus the payment days.
    #[arg(long, value_name = "DATE")]
    pub due_date: Option<String>,
    /// Month of service (YYYY-MM); sets the whole month as the period.
    #[arg(long, value_name = "MONTH")]
    pub period: Option<String>,
    /// First day of the service period (YYYY-MM-DD), when it is not a whole month.
    #[arg(long, value_name = "DATE")]
    pub period_start: Option<String>,
    /// Last day of the service period (YYYY-MM-DD); it decides the VAT rate in force.
    #[arg(long, value_name = "DATE")]
    pub period_end: Option<String>,
    /// Currency of the document (EUR, GBP, USD…). Default: the client's.
    #[arg(long, value_name = "CUR")]
    pub currency: Option<String>,
    /// Language of the document (es, en, de…).
    #[arg(long, value_name = "LANG")]
    pub language: Option<String>,
    /// The client's reference: purchase order, project…
    #[arg(long)]
    pub reference: Option<String>,
    /// Free text printed on the document.
    #[arg(long)]
    pub notes: Option<String>,
    /// Tax treatment; `auto` follows the client.
    #[arg(long, value_parser = ["auto", "domestic", "eu-b2b-services", "eu-b2b-goods", "export", "outside-scope", "small-business"])]
    pub treatment: Option<String>,
    /// Withholding like IRPF:pro; empty to remove it.
    #[arg(long, value_name = "SPEC")]
    pub withholding: Option<String>,
    /// Exchange rate to your currency (units of yours per unit of the invoice's): 0.8562.
    #[arg(long, value_name = "RATE")]
    pub fx: Option<String>,
    /// Date of the exchange rate (YYYY-MM-DD).
    #[arg(long, value_name = "DATE")]
    pub fx_date: Option<String>,
    /// Where the rate comes from: ECB…
    #[arg(long, value_name = "SOURCE")]
    pub fx_source: Option<String>,
}

#[derive(Args, Debug, Clone, Default)]
pub struct LineArgs {
    /// Catalogue item; whatever you don't pass comes from it.
    #[arg(long)]
    pub item: Option<String>,
    /// What you charge for, as it appears on the line.
    #[arg(long)]
    pub name: Option<String>,
    /// Longer text under the name.
    #[arg(long)]
    pub description: Option<String>,
    /// Up to 3 decimals. Default 1.
    #[arg(long, value_name = "QTY")]
    pub quantity: Option<String>,
    /// UN/ECE unit: HUR, DAY, MON, C62…
    #[arg(long)]
    pub unit: Option<String>,
    /// Price per unit without tax: 85, 1200.50.
    #[arg(long, value_name = "AMOUNT")]
    pub price: Option<String>,
    /// VAT rate key of your country: general, reduced…
    #[arg(long, value_name = "KEY")]
    pub rate: Option<String>,
    /// EN 16931 category when this line differs from the invoice (E = exempt…); in edit-line, `auto` goes back to the invoice's.
    #[arg(long, value_name = "CAT")]
    pub category: Option<String>,
}

#[derive(Args, Debug, Clone)]
pub struct ListArgs {
    /// Only this status.
    #[arg(long, value_enum)]
    pub status: Option<StatusArg>,
    /// Only this client (its short name, like `nordlicht`).
    #[arg(long, value_name = "SLUG")]
    pub client: Option<String>,
    /// Text to look for in the client, number, reference or lines.
    #[arg(long, value_name = "TEXT")]
    pub search: Option<String>,
    /// How many to return at most.
    #[arg(long, default_value_t = 100)]
    pub limit: usize,
    /// How many to skip (for the next page).
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum StatusArg {
    Draft,
    Issued,
    Sent,
    Paid,
    Overdue,
    Void,
}

#[derive(Args, Debug, Clone)]
pub struct LogArgs {
    /// Only changes made by this actor.
    #[arg(long, value_enum)]
    pub actor: Option<LogActor>,
    /// Only changes to this kind of thing (invoice, client, database…).
    #[arg(long, value_name = "KIND")]
    pub entity: Option<String>,
    /// Only the history of this invoice or quote (2026-047, D-52, P-2026-010).
    #[arg(long, value_name = "ID")]
    pub invoice: Option<String>,
    /// Only the history of this client (its record, not its invoices).
    #[arg(long, value_name = "CLIENT", conflicts_with = "invoice")]
    pub client: Option<String>,
    /// How many to return at most, newest first.
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum LogActor {
    Human,
    Agent,
    System,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ConfigCmd {
    /// Where each file is: package defaults, your settings, the data.
    Path,
    /// The settings in effect after merging the defaults with yours.
    Show,
    /// Copy a commented sample of a file to ~/.config/factum (never overwrites). No name: the list.
    Sample {
        /// config.toml, agent.toml, taxes.d/es.toml, template/i18n/es.toml, hooks/invoice-issued.d/copy-pdf…
        name: Option<String>,
        /// A new language from this one: `template/i18n/es.toml --new ca` writes template/i18n/ca.toml,
        /// uncommented, ready to translate (also i18n/… and texts/reminder-…). `factum help languages`
        #[arg(long = "new", value_name = "LANG")]
        as_lang: Option<String>,
    },
    /// Change one setting in your file, keeping your comments: `factum config set invoice.payment_days 15`.
    /// Checked before it is saved; a bad value changes nothing. `factum help config`
    Set {
        /// Dotted key: invoice.payment_days, pdf.logo_position, series.invoice.pattern, confirm.issue…
        key: String,
        /// The value: 15, true, "right", [1, 15, 45]. Leave it out with --unset.
        value: Option<String>,
        /// Remove your value: the package default applies again.
        #[arg(long)]
        unset: bool,
        /// config.toml (default), agent.toml or expense-categories.toml
        #[arg(long, default_value = "config.toml")]
        file: String,
    },
    /// Write one of your text files (texts/reminder-1.es.md…) with this content.
    Put {
        /// texts/reminder-1.es.md, texts/reminder-2.de.md…
        name: String,
        /// The new content of the file.
        #[arg(long, required_unless_present = "reset")]
        text: Option<String>,
        /// Remove yours: the package text applies again.
        #[arg(long)]
        reset: bool,
    },
    /// The text in effect for one of the text files: yours if you have one, else the package's.
    Get {
        /// texts/reminder-1.es.md…
        name: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum TemplateCmd {
    /// Where the template is, which one is in use, and where your texts and fonts go.
    Path,
    /// Copy the package template to ~/.config/factum/template/invoice.typ; factum uses yours from then on.
    Eject {
        /// You already have one: keep it as a .bak and start again from the package template.
        #[arg(long)]
        force: bool,
    },
    /// What changed in the package template since you ejected yours (--mine: what you changed).
    Diff {
        /// Show your own changes instead.
        #[arg(long)]
        mine: bool,
    },
    /// Go back to the package template (yours is kept as a .bak).
    Reset,
}

#[derive(Subcommand, Debug, Clone)]
pub enum HookCmd {
    /// The events, your scripts for each one, and the samples.
    List,
    /// Run the hooks of an event now, as if it had just happened to that invoice, payment, expense or period.
    Test {
        /// invoice-issued, quote-issued, payment-recorded, expense-added or period-exported.
        event: String,
        /// 2026-045, P-12, E-7 or 2026-Q4.
        what: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum IssuerCmd {
    /// Show your details and what is missing for a valid invoice.
    Show,
    /// An example invoice with your details, as an image (PNG): how your clients will see it.
    Preview,
    /// Set or change your details. Only the flags you pass change; an empty value clears a field.
    Set(IssuerArgs),
}

#[derive(Subcommand, Debug, Clone)]
pub enum ProposalCmd {
    /// The pending ones, newest first. To confirm one, run its command with --confirm <code>.
    List,
    /// Say no to one: it is no longer pending.
    Dismiss {
        /// The proposal's code, from `factum proposal list`.
        code: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum SeriesCmd {
    /// Each series with its pattern and the number that comes next.
    List,
    /// Continue a series at a number ("my last invoice this year was 2026-014": --next 15).
    Set {
        /// The series: invoice, credit_note, quote, or yours from config.toml.
        series: String,
        /// The number the next document of the series will get.
        #[arg(long, value_name = "N")]
        next: u32,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct IssuerArgs {
    /// Legal name, as it must appear on invoices.
    #[arg(long)]
    pub name: Option<String>,
    /// EU VAT number, with its country prefix (ESB12345678).
    #[arg(long, value_name = "VAT")]
    pub vat_id: Option<String>,
    /// National tax number when you have no VAT number (Steuernummer…).
    #[arg(long, value_name = "ID")]
    pub tax_id: Option<String>,
    /// Street and number.
    #[arg(long)]
    pub address: Option<String>,
    /// Postcode.
    #[arg(long)]
    pub postcode: Option<String>,
    /// City.
    #[arg(long)]
    pub city: Option<String>,
    /// Two-letter ISO code (ES, DE, FR…). Decides your VAT rates.
    #[arg(long, value_name = "CC")]
    pub country: Option<String>,
    /// Contact email shown on your documents.
    #[arg(long)]
    pub email: Option<String>,
    /// Website shown on your documents.
    #[arg(long)]
    pub web: Option<String>,
    /// Where clients pay you.
    #[arg(long)]
    pub iban: Option<String>,
    /// Your bank's BIC (SWIFT code).
    #[arg(long)]
    pub bic: Option<String>,
    /// Default language of your documents (es, en, de…).
    #[arg(long, value_name = "LANG")]
    pub language: Option<String>,
    /// You are a VAT-exempt small business (Kleinunternehmer, franchise en base, KOR…).
    #[arg(long, value_name = "BOOL")]
    pub small_business: Option<bool>,
    /// Withholding applied to domestic business clients, like IRPF:pro (Spain). Empty to remove.
    #[arg(long, value_name = "SPEC")]
    pub withholding: Option<String>,
    /// Logo for your PDFs (SVG, PNG or JPG); it is copied to ~/.config/factum/assets/. Empty to remove.
    #[arg(long, value_name = "FILE")]
    pub logo: Option<String>,
    /// Brand colour for the thin rule at the top of your PDFs: #2a6f97.
    #[arg(long, value_name = "HEX")]
    pub brand_color: Option<String>,
    /// Registry details for the footer (Registro Mercantil, SIRET, Handelsregister…).
    #[arg(long, value_name = "TEXT")]
    pub registration: Option<String>,
    /// Name of your bank, shown with the IBAN.
    #[arg(long)]
    pub bank: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ClientCmd {
    /// List clients, by name.
    List {
        /// Include archived clients.
        #[arg(long)]
        all: bool,
    },
    /// Show one client, with the tax treatment its invoices will get.
    Show {
        /// Slug (nordlicht), part of the name or VAT number.
        client: String,
    },
    /// Add a client. factum suggests its tax treatment from its country and VAT number.
    Add(ClientArgs),
    /// Change a client. Only the flags you pass change; an empty value clears a field.
    Edit {
        /// Slug (nordlicht), part of the name or VAT number.
        client: String,
        #[command(flatten)]
        args: ClientArgs,
    },
    /// Hide a client from lists. Its invoices stay as they are.
    Archive {
        /// Slug (nordlicht), part of the name or VAT number.
        client: String,
    },
    /// Bring an archived client back.
    Restore {
        /// Slug (nordlicht), part of the name or VAT number.
        client: String,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct ClientArgs {
    /// Legal name, as it appears on your invoices.
    #[arg(long)]
    pub name: Option<String>,
    /// Short name used in commands; made from the name if not given.
    #[arg(long)]
    pub slug: Option<String>,
    /// VAT number with its country prefix (DE123456789); needed for EU reverse charge.
    #[arg(long, value_name = "VAT")]
    pub vat_id: Option<String>,
    /// Two-letter ISO code (DE, FR, US…).
    #[arg(long, value_name = "CC")]
    pub country: Option<String>,
    /// Street and number.
    #[arg(long)]
    pub address: Option<String>,
    /// Postcode.
    #[arg(long)]
    pub postcode: Option<String>,
    /// City.
    #[arg(long)]
    pub city: Option<String>,
    /// Where you send its invoices.
    #[arg(long)]
    pub email: Option<String>,
    /// Language of the documents you send this client.
    #[arg(long, value_name = "LANG")]
    pub language: Option<String>,
    /// Currency of its invoices (EUR, GBP, USD…).
    #[arg(long, value_name = "CUR")]
    pub currency: Option<String>,
    /// Days to pay, if not the default.
    #[arg(long, value_name = "DAYS")]
    pub payment_days: Option<i64>,
    /// Fix the tax treatment instead of the suggested one; `auto` goes back to the suggestion.
    #[arg(long, value_parser = ["auto", "domestic", "eu-b2b-services", "eu-b2b-goods", "export", "outside-scope", "small-business"])]
    pub treatment: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ItemCmd {
    /// List catalogue items.
    List {
        /// Include archived items.
        #[arg(long)]
        all: bool,
    },
    /// Add a service or rate.
    Add(ItemArgs),
    /// Change an item. Only the flags you pass change.
    Edit {
        /// The item's slug.
        item: String,
        #[command(flatten)]
        args: ItemArgs,
    },
    /// Hide an item from lists.
    Archive {
        /// The item's slug.
        item: String,
    },
    /// Bring an archived item back.
    Restore {
        /// The item's slug.
        item: String,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct ItemArgs {
    /// Name of the line it creates on an invoice.
    #[arg(long)]
    pub name: Option<String>,
    /// Short name used in commands (--item); made from the name if not given.
    #[arg(long)]
    pub slug: Option<String>,
    /// Longer text under the name on the invoice line.
    #[arg(long)]
    pub description: Option<String>,
    /// UN/ECE unit: HUR (hour), DAY, MON (month), C62 (piece)…
    #[arg(long)]
    pub unit: Option<String>,
    /// Price per unit, without tax or currency: 85, 1200.50.
    #[arg(long, value_name = "AMOUNT")]
    pub price: Option<String>,
    /// VAT rate key of your country: general, reduced… (`factum help taxes`).
    #[arg(long, value_name = "KEY")]
    pub rate: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum PaymentCmd {
    /// Record a payment. Without --amount, what is due. A repeated --ref is not recorded twice.
    Add {
        /// The issued invoice: 2026-045.
        invoice: String,
        /// In the invoice currency: 1060, 250.50.
        #[arg(long, value_name = "AMOUNT")]
        amount: Option<String>,
        /// When it arrived (YYYY-MM-DD). Default: today.
        #[arg(long, value_name = "DATE")]
        date: Option<String>,
        /// The bank's reference for the transfer.
        #[arg(long = "ref", value_name = "REF")]
        reference: Option<String>,
        /// A note for yourself.
        #[arg(long)]
        note: Option<String>,
    },
    /// List payments, newest first.
    List {
        /// Only the payments of this invoice.
        #[arg(long)]
        invoice: Option<String>,
        /// Only the payments of this client.
        #[arg(long)]
        client: Option<String>,
        /// From this date on (YYYY-MM-DD).
        #[arg(long, value_name = "DATE")]
        since: Option<String>,
    },
    /// Remove a payment recorded by mistake (P-12). It stays in the history.
    Remove {
        /// The payment: P-12 (`factum payment list`).
        payment: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum ReportCmd {
    /// A period for your adviser: sales, purchases, reverse charge, withholdings and an indicative VAT result.
    Period {
        /// 2026-Q4, 2026-11 or 2026.
        period: String,
    },
    /// EC sales list (recapitulative statement: 349, ZM…): EU business sales per client.
    Ecsl {
        /// 2026-Q4, 2026-11 or 2026.
        period: String,
    },
    /// Who owes you: outstanding and overdue by age (not due, 1–30, 31–60, 60+ days), per client and invoice.
    Aging {
        /// Only overdue invoices.
        #[arg(long)]
        overdue: bool,
        /// Only this client.
        #[arg(long)]
        client: Option<String>,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum ReminderCmd {
    /// The reminder for an invoice, filled in, in the client's language, with the level that applies.
    Template {
        /// The issued invoice: 2026-045.
        invoice: String,
        /// 1 friendly, 2 firm, 3 final notice; 0 = the email to send the invoice. Default: by days overdue.
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=3))]
        level: Option<u8>,
    },
    /// Note that a reminder was sent (after your agent sends it).
    Log {
        /// The issued invoice: 2026-045.
        invoice: String,
        /// Which reminder was sent: 1 friendly, 2 firm, 3 final notice.
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        level: u8,
        /// How: email, phone…
        #[arg(long)]
        via: Option<String>,
        /// When it was sent (YYYY-MM-DD). Default: today.
        #[arg(long, value_name = "DATE")]
        date: Option<String>,
        /// A note for yourself.
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum SkillCmd {
    /// Print the skill (SKILL.md). The default.
    Show,
    /// Link it into ~/.claude/skills/factum and ~/.agents/skills/factum (never over something else).
    Install,
    /// Where it is linked.
    Status,
    /// Remove factum's links.
    Uninstall,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ExpenseCmd {
    /// Record an expense. Give the receipt total (or the base) and factum works out base and VAT.
    Add(ExpenseArgs),
    /// The expense categories (share/expense-categories.toml, or yours in ~/.config/factum).
    Categories,
    /// Several expenses at once from a JSON array (a batch: it asks first by default).
    Import {
        /// JSON file with an array of expenses, or `-` for stdin (`factum help expenses`).
        #[arg(long, value_name = "PATH")]
        file: String,
    },
    /// Change an expense. Only the flags you pass change.
    Edit {
        /// The expense: E-70.
        expense: String,
        #[command(flatten)]
        args: ExpenseArgs,
    },
    /// Show one expense in full: supplier, amounts, VAT, category and receipt.
    Show {
        /// The expense: E-70.
        expense: String,
    },
    /// List expenses, newest first.
    List {
        /// Only this period (2026-Q4, 2026-11, 2026).
        #[arg(long)]
        period: Option<String>,
        /// Only this supplier (part of its name).
        #[arg(long)]
        supplier: Option<String>,
        /// Only this category (`factum expense categories`).
        #[arg(long)]
        category: Option<String>,
        /// Only those without a receipt.
        #[arg(long)]
        no_attachment: bool,
    },
    /// Attach the receipt (PDF or image) to an expense.
    Attach {
        /// The expense: E-70.
        expense: String,
        /// The receipt: a PDF or an image.
        file: String,
    },
    /// Delete an expense recorded by mistake.
    Delete {
        /// The expense: E-70.
        expense: String,
    },
}

#[derive(Args, Debug, Clone, Default)]
pub struct ExpenseArgs {
    /// Who you paid, as on their invoice.
    #[arg(long)]
    pub supplier: Option<String>,
    /// The supplier's VAT number, with its country prefix.
    #[arg(long, value_name = "VAT")]
    pub vat_id: Option<String>,
    /// Supplier's country (ISO). Default: from the VAT number, or yours.
    #[arg(long, value_name = "CC")]
    pub country: Option<String>,
    /// The supplier's invoice number.
    #[arg(long)]
    pub number: Option<String>,
    /// Date of the supplier's invoice (YYYY-MM-DD). Default: today.
    #[arg(long, value_name = "DATE")]
    pub date: Option<String>,
    /// Receipt total with VAT.
    #[arg(long, value_name = "AMOUNT")]
    pub total: Option<String>,
    /// Base without VAT (instead of --total).
    #[arg(long, value_name = "AMOUNT")]
    pub base: Option<String>,
    /// VAT amount printed on the receipt, to check it.
    #[arg(long, value_name = "AMOUNT")]
    pub tax: Option<String>,
    /// VAT rate: 21, or a key of your country (general, reduced…). Default: general.
    #[arg(long, value_name = "RATE")]
    pub rate: Option<String>,
    /// Expense category (`factum expense categories`).
    #[arg(long)]
    pub category: Option<String>,
    /// Percentage of the VAT you can deduct (100, 50, 0).
    #[arg(long, value_name = "PCT")]
    pub deductible: Option<i64>,
    /// Reverse charge (self-assessed VAT). Default: factum suggests it.
    #[arg(long, value_name = "BOOL")]
    pub reverse_charge: Option<bool>,
    /// Withholding you apply (e.g. 15 for IRPF to a Spanish professional). Empty to remove.
    #[arg(long, value_name = "PCT")]
    pub withholding: Option<String>,
    /// The receipt file; it is copied into factum's store.
    #[arg(long, value_name = "FILE")]
    pub attach: Option<String>,
    /// Currency of the receipt (EUR, USD…). Default: yours.
    #[arg(long, value_name = "CUR")]
    pub currency: Option<String>,
    /// Exchange rate to your currency (units of yours per unit of the receipt's): 0.8562.
    #[arg(long, value_name = "RATE")]
    pub fx: Option<String>,
    /// Date of the exchange rate (YYYY-MM-DD).
    #[arg(long, value_name = "DATE")]
    pub fx_date: Option<String>,
    /// Where the rate comes from: ECB…
    #[arg(long, value_name = "SOURCE")]
    pub fx_source: Option<String>,
    /// When you paid it (YYYY-MM-DD).
    #[arg(long, value_name = "DATE")]
    pub paid_date: Option<String>,
    /// A note for yourself.
    #[arg(long)]
    pub notes: Option<String>,
    /// Read the expense as JSON from a file, or `-` for stdin. Flags win.
    #[arg(long, value_name = "PATH")]
    pub file: Option<String>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ExportCmd {
    /// A ZIP of the period for your adviser: summary, invoices, expenses, payments, PDFs and receipts.
    Period {
        /// 2026-Q4, 2026-11 or 2026.
        period: String,
        /// Where to write the ZIP. Default: in factum's data folder, under exports/.
        #[arg(long, value_name = "PATH")]
        out: Option<String>,
    },
    /// Run your exporter (~/.config/factum/exporters/<name>) on a period.
    Run {
        /// The exporter's file name (`factum export list`).
        name: String,
        /// 2026-Q4, 2026-11 or 2026.
        #[arg(long)]
        period: String,
        /// Where the exporter writes (FACTUM_OUT). Default: factum-<period>-<name>.out here.
        #[arg(long, value_name = "PATH")]
        out: Option<String>,
    },
    /// Copy a sample exporter into ~/.config/factum/exporters/ to use or adapt it.
    Sample {
        /// The sample's name (`factum export list`).
        name: String,
    },
    /// Your exporters and the samples available.
    List,
}

#[derive(Subcommand, Debug, Clone)]
pub enum QuoteCmd {
    /// List quotes (sent, accepted, expired, converted, rejected).
    List {
        /// Only this client.
        #[arg(long)]
        client: Option<String>,
    },
    /// Show one quote in full: parties, lines, taxes, totals and validity.
    Show {
        /// P-2026-012 for an issued quote, D-53 for a draft.
        quote: String,
    },
    /// A draft quote. Then add-line, and issue it to give it its P- number.
    New(DraftArgs),
    /// Change a draft quote's details (not its lines). An empty value clears a field.
    Edit {
        /// The draft quote: D-53.
        quote: String,
        #[command(flatten)]
        args: DraftArgs,
    },
    /// Add a line to a draft quote, typed in or from the catalogue (--item).
    AddLine {
        /// The draft quote: D-53.
        quote: String,
        #[command(flatten)]
        args: LineArgs,
    },
    /// Change a line of a draft quote.
    EditLine {
        /// The draft quote: D-53.
        quote: String,
        /// Line number, as `factum quote show` lists them (1, 2…).
        line: i64,
        #[command(flatten)]
        args: LineArgs,
    },
    /// Remove a line from a draft quote by its number (`quote show` lists them).
    RemoveLine {
        /// The draft quote: D-53.
        quote: String,
        /// Line number, as `factum quote show` lists them (1, 2…).
        line: i64,
    },
    /// Give it its number (P-2026-012) and validity, and freeze it.
    Issue {
        /// The draft quote: D-53.
        quote: String,
    },
    /// Its PDF ("This is a quote, not an invoice", with room to sign).
    Pdf {
        /// P-2026-012 for an issued quote, D-53 for a draft.
        quote: String,
        /// Also copy it here (a file, or a folder to keep its name).
        #[arg(long, value_name = "PATH")]
        out: Option<String>,
        /// An image (PNG) of the first page instead, to look at it.
        #[arg(long)]
        png: bool,
    },
    /// The client accepted it.
    Accept {
        /// The issued quote: P-2026-012.
        quote: String,
    },
    /// The client said no.
    Reject {
        /// The issued quote: P-2026-012.
        quote: String,
    },
    /// Turn it into a draft invoice with the same lines and terms.
    Convert {
        /// The quote: P-2026-012.
        quote: String,
    },
    /// Delete a draft quote.
    Delete {
        /// The draft quote: D-53.
        quote: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum ImportCmd {
    /// Issued invoices from JSON (your agent converts the spreadsheet; `factum help import`).
    Invoices {
        /// JSON array, or `-` for stdin.
        #[arg(long, value_name = "PATH")]
        file: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum RecurringCmd {
    /// Copy this invoice every month (quarter, year), from a date.
    Add {
        /// The invoice to copy (2026-045).
        #[arg(long)]
        from: String,
        /// How often a new draft is made.
        #[arg(long, value_parser = ["month", "quarter", "year"], default_value = "month")]
        every: String,
        /// First date it is due (default: the 1st of next month).
        #[arg(long, value_name = "DATE")]
        start: Option<String>,
    },
    /// Your recurring invoices: what each copies, how often and when the next is due.
    List,
    /// What is due today.
    Due,
    /// Prepare the drafts that are due (only drafts: issuing follows agent.toml).
    Run,
    /// Stop a recurring invoice. Drafts and invoices already made stay.
    Remove {
        /// The recurring invoice: R-3 (`factum recurring list`).
        recurring: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum TimeCmd {
    /// Record hours.
    Add {
        /// Client slug, or part of its name.
        #[arg(long)]
        client: String,
        /// Hours worked, up to 3 decimals: 2.5.
        #[arg(long)]
        hours: String,
        /// When (YYYY-MM-DD). Default: today.
        #[arg(long, value_name = "DATE")]
        date: Option<String>,
        /// Project name; invoices group hours by it.
        #[arg(long)]
        project: Option<String>,
        /// What was done.
        #[arg(long)]
        note: Option<String>,
        /// Hourly rate, if not the item's.
        #[arg(long, value_name = "AMOUNT")]
        rate: Option<String>,
        /// Catalogue item with the hourly price.
        #[arg(long)]
        item: Option<String>,
    },
    /// Several entries from JSON (Toggl, Harvest… converted by your agent). A batch: asks first.
    Import {
        /// JSON file with an array of entries, or `-` for stdin (`factum help time`).
        #[arg(long, value_name = "PATH")]
        file: String,
    },
    /// List hours worked, newest first, with the invoice each is on.
    List {
        /// Only this client.
        #[arg(long)]
        client: Option<String>,
        /// 2026-10, 2026-Q4, 2026.
        #[arg(long)]
        period: Option<String>,
        /// Only those not on any invoice yet.
        #[arg(long)]
        unbilled: bool,
    },
    /// Delete an entry that is not on any invoice.
    Delete {
        /// The entry: T-8 (`factum time list`).
        entry: String,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum YearCmd {
    /// Check the year, back up the database and show how numbering continues.
    Close {
        /// The year to close: 2026.
        year: i32,
    },
}
