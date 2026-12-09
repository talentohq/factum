# factum help time — hours

    factum time add --client fjord --hours 2.5 --project "Payments API" --rate 110
    factum time import --file toggl.json          (a batch: it asks first)
    factum time list --unbilled
    factum invoice new --client fjord --from-time 2026-10                 one line per project
    factum invoice new --client fjord --from-time 2026-10 --group-by week

Entries: date, hours (decimal, "2.5"), client, project, note, and the hourly rate (`--rate`, or
an `--item` from the catalogue with the price). Import JSON: an array of
`{date, hours, client, project, note, rate, item, source}`.

Invoiced hours are linked to that invoice and are not billed twice. Deleting the draft puts
them back as unbilled.
