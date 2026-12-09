# factum · recipes

Each recipe is what the person says, then the commands. Always `--json`.

## "Invoice Nordlicht the same as last month"
1. `factum invoice list --client nordlicht --json` → the latest issued one.
2. `factum invoice duplicate <number> --json` → a draft with the next period.
3. If line names mention the old month, `edit-line` them (`--name`).
4. Show the draft (`invoice show`), then `factum invoice issue <D-n> --json` → preview →
   person's yes → `run_to_confirm`.

## "Invoice Beta 32 hours of frontend in October"
`factum item list --json` to find the rate, then
`factum invoice new --client beta --period 2026-10 --file - --json` with
`{"lines":[{"item":"frontend-development","quantity":"32"}]}`.

## "Add this client" (+ email signature or PDF)
Extract name, VAT number, address, country, email. Check the VAT number in VIES yourself if
you can. `factum client add --name … --country … --vat-id … --address … --postcode … --city … --email … --json`.
Read `data.client.treatment_in_effect` and tell the person how they will be invoiced.

## "Invoice 4,000 USD to Foo Inc."
Get the ECB rate for the date (your tool), then
`factum invoice new --client foo --currency USD --fx <rate> --fx-date <date> --fx-source ECB --json`.

## "Issue it and send it"
Issue (with confirmation), then `factum reminder template <number> --level 0 --json`: the
email that goes with the invoice, already in the client's language, with `to` and the PDF in
`attachment` (the person may have changed the text in Settings). Show it, send it after the
yes if you have email tools (otherwise the person sends it: the window's "Write the email"
opens their email program), then `factum invoice mark-sent <number> --json`.

## "Who owes me money?"
`factum report aging --json` → say the totals per currency and the oldest ones, with days.

## "Chase the late payers"
`factum report aging --overdue --json`; for each invoice `factum reminder template <n> --json`;
show all drafts in one message; after the yes, send and `factum reminder log <n> --level <l> --via email --json`.

## "Acme paid" / bank notification
`factum payment add <number> --ref "<bank reference>" --json`. Without `--amount` it records
what is due. `duplicate_payment` means it was already recorded: say so, do nothing else.

## "I made a mistake in 2026-014: the VAT number was wrong"
Fix the client (`client edit`). If the invoice was not sent and has no payments:
`invoice reopen` (keeps its number), `invoice edit`, `invoice issue`. Otherwise
`invoice correct 2026-014 --reason "Wrong VAT number"`, issue the credit note, and issue a
new invoice (`invoice duplicate 2026-014`).

## "Delete that"
Drafts: `factum invoice delete D-n` (asks). Issued invoices are never deleted: correct them.
A payment recorded by mistake: `factum payment remove P-n` (asks).

## "Record this receipt" (+ photo or PDF)
Read it yourself: supplier, VAT number, date, total, VAT rate(s). Then
`factum expense add --supplier … --vat-id … --date … --total … --attach <file> --json`.
Report what factum says: base, VAT, whether it is reverse charge, and any warning
(`possible_duplicate`, `total_mismatch`).

## "Read my inbox and record October's supplier invoices"
Download the PDFs with your tool, read each, write a JSON array and run
`factum expense import --file batch.json --json` → it asks first: show the table, confirm
after the yes.

## "Prepare Q4 for my adviser"
`factum check --json` and `factum report period 2026-Q4 --json`: tell the person the result
and what is missing (receipts, drafts). Then `factum export period 2026-Q4 --out <path>.zip --json`.
If the adviser wants their own format: `factum help exporters`. Sending it is yours (ask first).

## "What goes in the EC sales list?" (Spain: form 349)
`factum report ecsl 2026-Q4 --json`: one row per EU client and kind, and whether it matches.

## "Make Fjord a quote for the Kubernetes migration"
`factum quote new --client fjord --json`, `factum quote add-line …`, show it, then
`factum quote issue <D-n> --json` (asks: preview → yes). Send the PDF (`factum quote pdf`) yourself.
When the client says yes: `factum quote accept P-…` and `factum quote convert P-… --json` → a draft invoice.

## "Import my invoices from this spreadsheet and carry on from the next one"
Read the spreadsheet with your tools and write the JSON (`factum help import`). Run
`factum import invoices --file history.json --json` → it asks: show what will be created and
the next number → after the yes, `run_to_confirm`. Fix rows factum rejects and retry.

## "Do this month's fixed fees" / "Make Casa Verde's maintenance recurring"
`factum recurring run --json` prepares the drafts that are due; show them; issue after the yes.
To set one up: `factum recurring add --from 2026-045 --every month --json`.

## "Invoice Fjord's hours for October"
If the hours are elsewhere (Toggl…), import them first (`factum time import --file …`). Then
`factum invoice new --client fjord --from-time 2026-10 --json`, show it, issue after the yes.

## "Close 2026"
`factum year close 2026 --dry-run --json`: tell the person what is pending, then
`factum year close 2026 --json` (it makes a backup).
