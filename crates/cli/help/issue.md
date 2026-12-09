# factum help issue — issuing, reopening and correcting

    factum invoice issue D-52            → 2026-015

Issuing gives the draft its number, its issue date (today, unless you set another with
`factum invoice edit D-52 --issue-date 2026-11-30` before issuing) and its due date
(issue date + the client's payment days, or `invoice.payment_days`), and freezes a full copy:
your details, the client's, the VAT rates and legal mentions, the exchange rate. Changing your
address or a VAT rate later does not rewrite what was issued. Issuing twice does nothing.

What stops issuing (it would make the invoice invalid anywhere in the EU, art. 226): no lines,
your VAT/tax number or address missing, the client's address missing, or the client's VAT
number missing on a reverse charge. Everything else is a warning.

Numbers have no gaps: they are given only at issue time, drafts never use one, and issued
invoices are never deleted.

Made a mistake?

- **Nobody has seen it** (not marked as sent, no payments): `factum invoice reopen 2026-015`
  turns it back into a draft. It keeps its number. Turn this off with `invoice.reopen = false`.
- **It was sent**: `factum invoice correct 2026-015 --reason "Wrong hours"` prepares a credit
  note (a draft in the `credit_note` series, R2026-001) with every line in negative. For a
  partial correction remove or change lines, then `factum invoice issue` it. A fully credited
  invoice shows as `void`.

`factum invoice mark-sent 2026-015` records that it was sent (an agent does it after emailing).
