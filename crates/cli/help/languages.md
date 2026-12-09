# factum help languages — the window and the documents in your language

factum comes in English, Spanish, German, French, Italian, Portuguese (Portugal), Dutch and
Polish: the window, the PDF, the legal mentions, the reminders and the expense categories. The
legal words follow the VAT Directive and each country's VAT law in that language.

    The window       follows Omarchy's language (~/.config/omarchy/language), or
                     `[general] language = "de"` in config.toml
    The documents    go in each client's language: `factum client edit nordlicht --language de`
                     (or `--language` on one invoice)
    Messages, help   English, for people and agents alike

## Another language (Catalan, Swedish…)

Everything is text files in ~/.config/factum/. Use the two-letter code (ca, sv, eu, gl…). Start
each file from the closest language and translate the values; keys stay as they are. What you
leave out comes in English.

Files with their own copy per language (`--new ca` writes template/i18n/ca.toml and so on):

    factum config sample template/i18n/es.toml --new ca    the words on the PDF
    factum config sample i18n/es.toml --new ca             the window's words
    factum config sample texts/reminder-1.es.md --new ca   reminders (also 2 and 3)

Files where you add the language inside, in ~/.config/factum/:

    formats.toml              a [ca] section: group, decimal, date, money, percent, months,
                              short_date
    taxes.d/mentions.toml     `ca = "…"` under each mention you use (reverse-charge, export…):
                              the wording of the law in that language, not a free translation
    expense-categories.toml   `ca = "…"` under each category (copy the whole file first)

`--new` writes the whole file, uncommented: translate the values, keep the keys and the
`{placeholders}`. Formats and mentions: `factum config sample formats.toml` shows the shape.
Then:

    factum client edit casa-verde --language ca
    factum check                                 broken files
    factum invoice pdf 2026-045 --png            and look at the image

For the window, set `language = "ca"` in config.toml and reopen it. Plurals: a value can be a
table with the forms of your language (`{ one = "…", other = "…" }`; Polish-like languages
add `few` and `many`).

Mentions you write yourself count as reviewed by you: factum does not warn about them.
