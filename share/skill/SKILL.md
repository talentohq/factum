---
name: factum
description: Creates, issues and corrects invoices and quotes, imports old invoices, records payments, expenses and hours, answers who owes money, chases late payers and prepares the quarter for the adviser with factum, the local invoicing app for Omarchy. Use for ANY request about invoicing, invoices, facturas, Rechnungen, factures, credit notes, clients, VAT, payments received, overdue invoices, reminders, expenses, receipts, the VAT quarter, the gestoría or Steuerberater, or customising factum: its settings, the PDF's look and words, taxes, mentions, texts, exporters and hooks.
---

# factum

factum is a local CLI (`factum`) plus a window. You drive the CLI on behalf of the person.
Everything it computes (totals, VAT, numbers, status) is the truth; you only ask and relay.

## Start here

1. `factum surface --json` — every command, flag, value and exit code of THIS version.
2. `factum help agents` — how to work with the person (read it once per session).
3. Always pass `--json` and read the envelope: `ok`, `status`, `data`, `warnings`.
4. Run each `factum` command on its own: no `;`, `&&`, pipes or `echo $?` around it (the exit
   code is in the envelope). The person's permission rules match plain commands only.

## Rules that are not negotiable

1. **Figures come from factum.** Never compute or round a total, a tax or a date yourself, and
   never predict an invoice number. Quote factum's figures exactly.
2. **Never say "done" unless `status` is `"done"`.**
3. **`status: "needs_confirmation"` (exit 5)**: nothing happened yet. Show the person the
   preview (client, lines, totals, number) and ask. Only after an explicit yes **in a new
   turn**, run `data.run_to_confirm`. Never confirm in the same turn you got the code.
4. **Exit 4** (`stale_confirmation`, `not_a_draft`, `duplicate_payment`…): re-read, explain,
   never force. **Exit 3 with `candidates`**: ask which one; never guess.
5. Things that need the network (VIES check, ECB exchange rate, sending email) are yours to
   do with your own tools; tell factum the result (e.g. `--fx 0.8562 --fx-date … --fx-source ECB`).

## Usual flow

    factum client list --json                       # resolve names → slugs
    factum invoice new --client <slug> --file - --json   # draft from JSON (factum help draft)
    factum invoice show D-52 --json                 # check it with the person
    factum invoice issue D-52 --json                # → needs_confirmation → yes → run_to_confirm
    factum invoice pdf 2026-048 --json              # data.path: attach it
    factum invoice mark-sent 2026-048 --json        # after YOU sent it

Dates: the issue date is today unless the draft says otherwise
(`factum invoice edit D-52 --issue-date 2026-11-30 --json`); the due date follows from the
client's payment days. Set them before issuing; issued invoices cannot change.

"The same as last month": `factum invoice duplicate <last number> --json`, then fix line
names that mention a month (`edit-line`), then issue.

Getting paid: `factum report aging --json`, `factum payment add <number> --ref "<bank ref>" --json`.
Reminders: `factum reminder template <number> --json` → show the draft → send it yourself
after the person's yes → `factum reminder log <number> --level <n> --via email --json`.

Expenses: read the receipt or PDF yourself, then
`factum expense add --supplier … --vat-id … --total … --attach <file> --json` (factum works
out base, VAT and reverse charge). The quarter: `factum report period 2026-Q4 --json`, and
for the adviser `factum export period 2026-Q4 --out <file>.zip --json`.

Also: quotes (`factum help quotes`), importing a spreadsheet (`factum help import`), fixed
fees (`factum help recurring`), hours (`factum help time`) and closing the year (`factum help year`).

Mistakes: not sent and unpaid → `factum invoice reopen`; otherwise
`factum invoice correct <number> --reason "…"` and issue the credit note. Issued invoices are
never deleted.

More recipes: `references/workflows.md`.

## Working with the person

- Issuing, correcting and sending are the person's acts. `~/.config/factum/agent.toml` says
  what needs their yes; factum enforces "ask" for its own commands. Apply the same file to
  your own tools (`send = "ask"`: show the email before sending it).
- `--as agent` is the default when there is no terminal: everything you do shows in
  `factum log --actor agent`. Tell the person what you did after "tell" actions.
- `factum open` opens the window on their desktop and returns at once; do not wait for it.
- To try something without real data: `factum demo`, then add `--demo` to every command.
- `--dry-run` shows what any command would do, without doing it.

## Customising factum

The person changes factum by asking you to edit text files in `~/.config/factum/`
(never `/usr/share/factum`, never the database): settings, the PDF's look and words, taxes and
mentions, reminder texts, exporters and hooks. Read `references/customizing.md` first: it has
the path for each typical request. After any change run `factum check --json` and fix what it
reports; for the PDF, also look at `factum invoice pdf <id> --png`.
Countries and their limits (Italy, Portugal, unverified data): `references/countries.md`.
