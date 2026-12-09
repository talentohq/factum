# factum help payments — getting paid

    factum payment add 2026-045 --ref "TRF 88231"          what is due, today
    factum payment add 2026-031 --amount 400 --date 2026-11-08   a partial payment
    factum payment list --since 2026-10-01
    factum payment remove P-12                              recorded by mistake
    factum report aging                                     who owes you
    factum report aging --overdue

Status is worked out from the payments: `paid` when what the client pays (total minus
withholding) is covered, `overdue` after the due date, `sent`/`issued` before. A partial
payment lowers what is due; the invoice stays as it was.

- Without `--amount`, factum records what is due.
- `--ref` is the bank's reference. A reference already recorded is not recorded again
  (exit 4, `duplicate_payment`): repeating the command is safe.
- Paying more than what is due is recorded, with an `overpaid` warning. If one transfer
  pays several invoices, record one payment per invoice.
- Payments are in the invoice's currency.

`report aging` groups what is owed by age (not due, 1–30, 31–60, 60+ days late), per
currency, per client and per invoice, with the reminders sent and the level that applies now
(`factum help reminders`).
