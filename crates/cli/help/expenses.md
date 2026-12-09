# factum help expenses — what you receive

    factum expense add --supplier "Nordhost GmbH" --vat-id DE999999901 --total 38.90 --attach receipt.pdf
    factum expense add --supplier "Coworking Atalaya SL" --total 217.80 --category office
    factum expense add --supplier "Laura Ejemplo Ruiz" --base 400 --withholding 15 --category professional
    factum expense list --period 2026-Q4 --no-attachment
    factum expense attach E-70 receipt.pdf

Amounts: give the receipt `--total` (factum works out base and VAT with `--rate`, default your
general rate), or `--base` (factum adds the VAT). `--tax` checks the VAT printed on the receipt.
Several VAT rates on one receipt: use JSON with `rows: [{rate, base}, …]`.

Reverse charge (self-assessed VAT): factum suggests it when the supplier is in another EU
country with a VAT number, or outside the EU (the Irish or US SaaS). The receipt has no VAT;
you declare it as output and input at the same time, so it is neutral. `--reverse-charge false`
to override.

The receipt is copied into factum's store (named by its SHA-256): moving or deleting the
original does not lose it, and the same file twice is spotted. `--deductible 50` for half
deductible VAT. `--withholding 15` when you withhold income tax (IRPF) from a professional:
it lowers what you pay.

Categories: /usr/share/factum/expense-categories.toml (copy to ~/.config/factum/ to change).

Agents: read the receipt yourself (vision), then `factum expense add … --json`. For several at
once, `factum expense import --file batch.json` with a JSON array of the same fields
(supplier, vat_id, country, number, date, total, base, tax, rate, rows, category, deductible,
reverse_charge, withholding, attach, currency, fx, fx_date, fx_source, paid_date, notes).
A batch asks for confirmation first.
