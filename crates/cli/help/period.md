# factum help period — the quarter, for your adviser

    factum report period 2026-Q4          sales, purchases, VAT result (indicative)
    factum report ecsl 2026-Q4            EC sales list (349, ZM…), per EU client
    factum export period 2026-Q4 --out ~/Documents/Q4-2026.zip

A period is a quarter (2026-Q4), a month (2026-11) or a year (2026).

- Sales count by their issue date, credit notes included (they subtract). Grouped by tax
  treatment; domestic ones also by rate. Amounts in your currency, using each invoice's frozen
  exchange rate.
- Purchases count by the date of the supplier's invoice: deductible VAT, reverse charge
  (output and input at once), and the withholding you apply to professionals.
- The VAT result is indicative (output minus input). factum never files tax returns.
- `ecsl_matches_sales` checks that the EC sales list adds up to the EU business sales.

The ZIP has `summary.json`, `invoices.csv/json`, `expenses.csv/json`, `payments.csv`, the PDF
of every invoice and the receipts. Warnings (receipts missing, drafts not issued, foreign
currency without rate) are in `summary.json` too.

Your adviser wants another format? See `factum help exporters`.
