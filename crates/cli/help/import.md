# factum help import — bring your invoices from a spreadsheet

Your agent turns your spreadsheet (Excel, CSV, another app's export) into JSON, then:

    factum import invoices --file history.json        (a batch: it asks first)

Each element (a JSON array of these):

    {
      "number": "2026-014", "issue_date": "2026-10-31", "due_date": "2026-11-30",
      "client": "nordlicht",
      "currency": "EUR", "treatment": "domestic", "withholding": "IRPF:pro", "reference": "PO-7",
      "lines": [{"name": "Consulting", "quantity": "10", "unit": "HUR", "unit_price": "100",
                 "vat_rate": "21"}],
      "paid": "1060.00", "paid_date": "2026-11-15", "sent": true,
      "pdf": "/path/to/the/original.pdf", "series": "invoice"
    }

Only `number`, `issue_date`, `client` and `lines` (each with `name` and `unit_price`) are
required. `client` is an existing client's slug, as above, or the client's details:

    "client": {"name": "Acme Labs SL", "vat_id": "ESB…", "country": "ES", "address": "…",
               "postcode": "…", "city": "…", "email": "…", "language": "es"}

- Invoices come in as issued, with their original number, marked `imported`. They are not
  renumbered and factum makes no PDF for them (the client received another one); `pdf`
  stores the original as it is.
- New clients are created once (matched by VAT number or name). The treatment defaults to the
  client's.
- It is all or nothing: a bad row stops everything and says which ("Row 17: …").
- Afterwards, each series continues after the highest number imported: the answer says what
  the next one is. Numbers that do not follow your pattern are kept but do not move the
  counter (set `[series.invoice] start` instead).
