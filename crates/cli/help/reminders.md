# factum help reminders — chasing late payments

factum never sends anything. It gives your agent (or you) the text, filled in, and notes it
when it was sent.

    factum reminder template 2026-031            → subject, body, To and the PDF to attach
    factum reminder template 2026-031 --level 2
    factum reminder log 2026-031 --level 3 --via email

Levels: 1 friendly, 2 firm, 3 final notice. factum suggests one by days late, using
`reminders.levels` in config.toml (default `[1, 15, 45]`: level 1 from 1 day late, 2 from 15,
3 from 45). Ask for another with `--level`.

The texts are in the invoice's language: /usr/share/factum/texts/reminder-<level>.<lang>.md.
They ship in English, Spanish, German, French, Italian, Portuguese, Dutch and Polish; another
language uses English (with a warning) until you add yours.
To use your own words, write ~/.config/factum/texts/reminder-<level>.<lang>.md: first line
`Subject: …`, a blank line, then the body. Lines starting with `#` are comments.
Placeholders: {client} {number} {issue_date} {due_date} {days} {amount} {iban} {seller}
{reference}.

For an agent: `factum report aging --overdue --json`, then for each invoice
`factum reminder template <n> --json`, show the drafts to the person, send them after their
"yes", then `factum reminder log <n> --level <l> --via email`.

## The email that goes with the invoice (level 0)

`factum reminder template 2026-045 --level 0` fills in the email to send an invoice (not a
reminder): texts/send.<lang>.md, in the client's language. The window's "Write the email"
opens it in your email program. Your own words: Settings → Emails, or
`factum config put texts/send.es.md --text "Subject: …"`.
