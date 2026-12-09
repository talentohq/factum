# factum help year — closing a year

    factum year close 2026 --dry-run
    factum year close 2026

Nothing is really "closed": with the year in the numbering pattern, 2027 starts at 1 by
itself. Closing checks what is pending (drafts, unpaid invoices, expenses without receipts),
shows the year's totals and the first number of each series next year, and makes a backup of
the database. It warns; it never blocks.
