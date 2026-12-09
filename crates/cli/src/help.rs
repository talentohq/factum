//! `factum help <topic>`: the documentation for this version, embedded in the binary. The
//! texts live in `help/*.md`.

pub const TOPICS: &[(&str, &str)] = &[
    ("json", include_str!("../help/json.md")),
    ("exit-codes", include_str!("../help/exit-codes.md")),
    ("formats", include_str!("../help/formats.md")),
    ("config", include_str!("../help/config.md")),
    ("files", include_str!("../help/files.md")),
    ("draft", include_str!("../help/draft.md")),
    ("issue", include_str!("../help/issue.md")),
    ("pdf", include_str!("../help/pdf.md")),
    ("payments", include_str!("../help/payments.md")),
    ("reminders", include_str!("../help/reminders.md")),
    ("expenses", include_str!("../help/expenses.md")),
    ("period", include_str!("../help/period.md")),
    ("exporters", include_str!("../help/exporters.md")),
    ("quotes", include_str!("../help/quotes.md")),
    ("import", include_str!("../help/import.md")),
    ("recurring", include_str!("../help/recurring.md")),
    ("time", include_str!("../help/time.md")),
    ("year", include_str!("../help/year.md")),
    ("series", include_str!("../help/series.md")),
    ("taxes", include_str!("../help/taxes.md")),
    ("countries", include_str!("../help/countries.md")),
    ("agents", include_str!("../help/agents.md")),
    ("template", include_str!("../help/template.md")),
    ("hooks", include_str!("../help/hooks.md")),
    ("languages", include_str!("../help/languages.md")),
];

pub fn topic(name: &str) -> Option<&'static str> {
    TOPICS.iter().find(|t| t.0 == name).map(|t| t.1)
}
