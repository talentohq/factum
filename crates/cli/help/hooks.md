# factum help hooks — your scripts after something happens

A hook is an executable script in ~/.config/factum/hooks/<event>.d/. factum runs every script
of the event in alphabetical order, AFTER it happened, whether you, your agent or the window
did it. Hooks never block: if one fails or takes more than 30 s (it is stopped; change the
limit with `FACTUM_HOOK_TIMEOUT`, in seconds), factum warns and carries on; what you did stands. Files ending in .sample, hidden files and backups are
skipped. Hooks do not run on previews (--dry-run, or before a confirmation).

    Event              When                                       $1           Also
    invoice-issued     an invoice or credit note was issued       2026-045     FACTUM_PDF
    quote-issued       a quote was issued                         P-2026-012   FACTUM_PDF
    payment-recorded   a payment was recorded                     P-12
    expense-added      an expense was recorded (each of an import) E-7
    period-exported    `export period` or `export run`             2026-Q4      FACTUM_FILE

On standard input, JSON: the same as the command's `data` (`invoice show --json` for issued
documents). Always: FACTUM_EVENT and FACTUM_ACTOR (human or agent). The script runs in its
own folder.

    factum hook list                              events, your scripts, samples
    factum config sample hooks/invoice-issued.d/copy-pdf   a sample (as .sample)
    factum hook test invoice-issued 2026-045      run them now, as if it had just happened

To turn a sample on: set what it asks for, rename it without ".sample", `chmod +x` it, and
try it with `hook test`. `factum check` warns about hooks that are not executable.

Example: "when I issue, copy the PDF to my Nextcloud folder" is the copy-pdf sample with
DEST="$HOME/Nextcloud/Invoices". factum never talks to Nextcloud: the script is yours.
