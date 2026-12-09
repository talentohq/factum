# factum help draft — creating invoices

An invoice starts as a draft. A draft has no number (`D-52`), can change freely and can be
deleted. The number is assigned when it is issued.

Create it with flags and add lines one by one:

    factum invoice new --client nordlicht --period 2026-10
    factum invoice add-line D-52 --item frontend-development --quantity 32
    factum invoice add-line D-52 --name "Maintenance · November" --price 480 --unit MON

Or all at once from JSON (this is the easiest for an agent):

    factum invoice new --file - <<'JSON'
    {
      "client": "nordlicht",
      "period": "2026-10",
      "reference": "PO-2026-118",
      "lines": [
        { "item": "frontend-development", "quantity": "32" },
        { "name": "Maintenance · November", "unit_price": "480", "unit": "MON" }
      ]
    }
    JSON

Draft fields (all optional except `client` when creating): `client`, `issue_date`,
`due_date`, `period` (YYYY-MM) or `period_start` + `period_end`, `currency`, `language`,
`reference`, `notes`, `treatment` (`auto` = the client's), `withholding` (`IRPF:pro`, or `""`
for none), `fx` + `fx_date` + `fx_source` (exchange rate to your currency), `lines`.

Line fields: `item` (catalogue slug: fills what you leave out), `name`, `description`,
`quantity` (default 1, up to 3 decimals), `unit` (HUR, DAY, MON…), `unit_price` (without
tax), `rate` (VAT rate key: `general`, `reduced`…), `category` (only when the line differs
from the invoice, e.g. `E` for exempt).

What factum fills in for you, and you can change:

- currency, language and tax treatment from the client;
- the VAT rate in force on the date of the service (end of the period, else the issue date);
- your withholding (`factum issuer set --withholding`) on domestic invoices to businesses;
- the legal mention in the document's language when there is no VAT.

Amounts are decimal strings and the totals are computed by factum: never send them.

"The same as last month": `factum invoice duplicate 2026-045` copies client, terms and lines
into a new draft for the next period (or `--period 2026-12`). Check the line names: if they
mention the month, change them with `factum invoice edit-line D-53 1 --name "…"`.
