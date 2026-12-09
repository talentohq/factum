# factum help exporters — your adviser's format

An exporter is a small script in ~/.config/factum/exporters/<name>. factum runs it with the
period as JSON on standard input (`period`, `summary`, `invoices`, `expenses`, `payments`:
the same data as `factum export period`), the output path in `FACTUM_OUT` (`--out`, or
factum-<period>-<name>.out in the current folder) and the period's label in `FACTUM_PERIOD`
(2026-Q4). Whatever it writes there is the result.

    factum export list                      yours and the samples
    factum export sample generic-csv        copy the sample to ~/.config/factum/exporters/
    factum export run generic-csv --period 2026-Q4 --out q4.csv

The sample `generic-csv` writes one row per issued invoice and per expense, comma-separated
with a decimal point (change SEP and DECIMAL at its top for `;` and a decimal comma). To match
your adviser exactly (columns, order, separators, accounts), ask your AI to adapt a copy: it is
a short, commented Python script. If the script fails, factum shows its error.
