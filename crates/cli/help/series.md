# factum help series — numbering

Series live in config.toml. The defaults:

    [series.invoice]
    pattern = "{year}-{n:03}"   # 2026-015
    reset = "yearly"            # back to 1 every year ("never" to keep counting)
    start = 1

    [series.credit_note]
    pattern = "R{year}-{n:03}"  # R2026-001
    reset = "yearly"
    start = 1

Tokens: `{year}` (2026), `{yy}` (26), `{n}` (15), `{n:03}` (015, zero-padded to 3 digits).
Everything else is literal text. `{n}` is required.

To continue from your spreadsheet (your last invoice this year was 2026-014):

    factum series set invoice --next 15
    factum series list                  what comes next in each series

Numbers never go back: it refuses a number already used. (Or, in config.toml,
`[series.invoice] start = 15`, which only counts while nothing was issued that year.)

Another series (another brand or activity): add `[series.studio-b]` with its `pattern`, and
create its drafts with `factum invoice new --series studio-b`. A new series takes what it does
not say from `invoice`.

A yearly reset without the year in the number repeats numbers across years: factum warns.
France and Italy require the year in that case.
