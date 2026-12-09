# factum help formats

- **Amounts** are decimal strings, never floats: `"1210.00"`. The currency is always next to
  them (`"currency": "EUR"`). Inside factum everything is integer cents.
- **Quantities and tax rates** are exact decimal strings too: `"41.2"`, `"21"`.
- **Dates** are ISO 8601: `2026-11-30`. Instants are UTC: `2026-11-24T10:31:05Z`.
- **Invoice ids**: the number for issued invoices (`2026-045`), `D-<n>` for drafts (`D-52`).
  Every command accepts either. The number only exists once the invoice is issued, and
  factum assigns it: never predict it.
- **Clients** are named by a short slug (`nordlicht`).
- **Status** is worked out by factum: `draft`, `issued` (not sent yet), `sent`, `paid`,
  `overdue`, `void`.
- **Invoice document** (`factum invoice show --json`): schema `factum.invoice/1`. Same field
  names as the PDF template.
