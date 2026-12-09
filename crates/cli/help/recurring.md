# factum help recurring — fixed monthly fees

    factum recurring add --from 2026-045 --every month      (month, quarter or year)
    factum recurring due                                   what is due today
    factum recurring run                                   prepare those drafts

A recurring invoice copies an invoice (client, lines, terms) with the period of the month it
is due. It only makes drafts: issuing them follows agent.toml (by default you are asked).
Check line names that mention a month.

Nothing runs in the background. `recurring run` happens when you or your agent run it. To
have it every morning, a systemd user timer that runs `factum recurring run` is enough; factum
does not install it for you.
