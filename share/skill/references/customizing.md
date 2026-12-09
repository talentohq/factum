# factum · customising (for the agent)

The person customises factum by asking you to edit plain text files. Rules:
- Edit only `~/.config/factum/`. `/usr/share/factum/` is the package (overwritten on updates);
  the database changes only through `factum` commands. The folder can be moved
  (`FACTUM_CONFIG_DIR`): `factum config path --json` gives the real one (`data.user.path` is
  its `config.toml`).
- Put only the keys you change: everything else keeps following the package defaults, and
  improvements in new versions still reach the person. `factum config sample <file>` writes a
  commented starting point (it never overwrites); `factum config sample` lists them.
- Use the lightest tool that does the job: a key in `config.toml` before a text file, a text
  file before ejecting the template. For one key, prefer `factum config set <key> <value>`
  (also `--file agent.toml` / `--file expense-categories.toml`): it keeps the person's comments,
  checks the value and changes nothing if it is wrong. Reminder and invoice-email texts:
  `factum config get texts/send.es.md`, `factum config put texts/… --text "…"`.
- The person can change the same things by hand in the window (Settings): the files are the
  truth for both. Tell them where it is in the window when that is easier for them.
- Afterwards: run `factum check --json` and fix what it reports. For anything visible on the
  PDF, also run `factum invoice pdf <id> --png --json` and LOOK at the image (`data.path`).
- Tell the person what you changed (the file and the lines), and how to undo it.

| File | What | Help |
|---|---|---|
| `config.toml` | language, payment days, currency, `reopen`, `[pdf]` (logo position, accent, fonts, size, paper, QR, footer), numbering series, reminder levels | `factum help config`, `help template`, `help series` |
| `agent.toml` | what needs the person's yes ("ask") or not ("tell"), per class or command | `factum help agents` |
| `taxes.d/<cc>.toml` | VAT rates (with dates), withholdings, a country's mentions | `factum help countries` |
| `taxes.d/mentions.toml` | legal mentions per language (reverse charge, exemptions…) | `factum help taxes` |
| `template/i18n/<lang>.toml` | the words on the PDF, key by key | `factum help template` |
| `i18n/<lang>.toml` | the words in the window, key by key (key = the English text) | `factum help languages` |
| `template/invoice.typ` | the whole template, only after `factum template eject` | `factum help template` |
| `fonts/` | font files for the PDF | `factum help template` |
| `formats.toml` | how numbers, dates and money are written per language | `factum help pdf` |
| `texts/reminder-<level>.<lang>.md` | reminder texts (first line `Subject: …`) | `factum help reminders` |
| `expense-categories.toml` | expense categories (replaces the whole list) | `factum help expenses` |
| `exporters/<name>` | scripts that write the adviser's format | `factum help exporters` |
| `hooks/<event>.d/<name>` | scripts that run after an event | `factum help hooks` |
| `assets/` | the logo: set it with `factum issuer set --logo <file>` | `factum help pdf` |

## Typical requests and their path

1. **"Logo on the right"**: `config.toml` → `[pdf] logo_position = "right"`. A colour for the
   top rule: `accent = "#1f6b52"`. No template needed.
2. **"Add my country's mention" / a legal sentence**: if it is about a VAT treatment, override
   it in `taxes.d/mentions.toml` (`factum config sample taxes.d/mentions.toml` shows the
   shape) or in `taxes.d/<cc>.toml` under `[mentions.<key>]`.
   **Company registry data in the footer**: `factum issuer set --registration "…"` (the
   automatic footer prints it after your name, address and VAT number). A sentence of your
   own instead of the automatic footer: `[pdf] footer = "…"`.
3. **"Number my invoices F-2026/0001"**: `[series.invoice] pattern = "F-{year}/{n:04}"`.
   "Continue from 15": `factum series set invoice --next 15`.
4. **"Don't ask me before issuing"**: `agent.toml` → `[confirm.commands] "invoice issue" = "tell"`.
5. **"'Honorarios' instead of 'Concepto'"** (any word on the PDF): `factum config sample
   template/i18n/es.toml`, then uncomment the section header and the key:
   `[lines]` / `description = "Honorarios"`. Leave the rest commented.
6. **"Write the reminders my way"**: `factum config sample texts/reminder-1.es.md` and edit it
   (first line `Subject: …`; placeholders like `{number}` are listed in `factum help reminders`).
7. **"My adviser wants a CSV with these columns"**: `factum export sample generic-csv`, then
   adapt the copy in `exporters/` (a short Python script); try `factum export run <name>
   --period 2026-Q4 --out file.csv` and read the file.
8. **"When I issue, copy the PDF to my Nextcloud"**: `factum config sample
   hooks/invoice-issued.d/copy-pdf`, set `DEST`, rename it without `.sample`, `chmod +x`, then
   `factum hook test invoice-issued <number>` and check the folder.
9. **"VAT goes up to 22 % from 2027"**: `taxes.d/es.toml` →
   `[vat] general = [{ since = "2027-01-01", rate = "22" }, { since = "2012-09-01", rate = "21" }]`
   (the whole list for that rate key, newest first).
10. **"Use my adviser's expense categories"**: `factum config sample expense-categories.toml`
    and edit it: the key is what each expense stores, `en`/`es`… how it reads. It replaces the
    package list, so keep every category the person still uses.
11. **"Invoices in Catalan" (any language factum does not ship)**: follow `factum help
    languages`: `factum config sample template/i18n/es.toml --new ca` (then translate the
    values), a `[ca]` section in `formats.toml`, the legal mentions the client needs in
    `taxes.d/mentions.toml` (the law's own wording in that language), then `factum client edit
    <client> --language ca` and look at the PNG. The window too: `factum config sample
    i18n/es.toml --new ca` and `[general] language = "ca"`.

Anything else on the PDF (move a block, another layout): `factum template eject`, edit
`~/.config/factum/template/invoice.typ` (plain Typst; every block is a commented function),
keep the `field("…", …)` markers around what the law requires, then `factum check` and look
at the PNG. If the template does not compile, issuing stops until it does: fix it or
`factum template reset`.

What needs code, not files: a new way of computing a tax (surcharges, tax on tax).
Say so instead of trying.
