# factum help agents — for AI agents (Claude Code, Codex…) and the people who use them

factum is built to be driven by an agent on behalf of a person. The skill (`factum skill`,
installed with `factum skill install`) has the rules and recipes; this is the short version.

## For the agent

1. Always pass `--json` and read the envelope (`factum help json`).
2. Learn the commands from `factum surface --json`: it matches this version.
3. Figures come from factum: never compute totals, taxes or dates, never predict a number.
4. Never say "done" unless `status` is `"done"`.
5. **`needs_confirmation` (exit 5)**: nothing happened. Show the person `data.preview` with
   factum's figures, wait for an explicit yes **in a new turn**, then run
   `data.run_to_confirm` (the same command plus `--confirm <code>`). If anything changed in
   between, factum refuses (exit 4, `stale_confirmation`): show the new preview.
   The person may also answer in factum's window (Activity): `factum proposal list` shows
   what still waits, and `factum proposal dismiss <code>` is their "no".
6. Exit 3 with `candidates`: ask which one. Exit 4: re-read; never force.
7. `--dry-run` shows what any command would do. `factum demo` + `--demo` to practise.
   `factum log --json` lists what was done; entries that can be undone carry `undo`, the
   command that undoes them.
8. After editing `~/.config/factum/`, run `factum check --json`.

## For the person: what asks and what does not

`~/.config/factum/agent.toml` (defaults in /usr/share/factum/defaults/agent.toml):

    [confirm]
    draft  = "tell"   # drafts: done and reported
    record = "tell"   # clients, payments, "sent", reminders noted
    issue  = "ask"    # issuing and reopening
    delete = "ask"    # deleting a draft or a payment
    config = "tell"   # your details and ~/.config/factum files
    send   = "ask"    # emails your agent sends with its own tools

    [confirm.commands]
    "invoice issue" = "tell"   # e.g. "don't ask me before issuing"

When you type a command yourself in a terminal, "ask" becomes a `[y/N]` question.

This is not security: your agent runs factum as you. Everything it does is in
`factum log --actor agent`, issued invoices are never deleted, and the database is copied
before every schema change.

## A rule your agent cannot skip (Claude Code)

Claude Code can require your click in its own window before a command runs. To be asked
before anything is issued, reopened or deleted, add this to `~/.claude/settings.json`
(merge it with what you have):

    {
      "permissions": {
        "ask": [
          "Bash(factum invoice issue *--confirm*)",
          "Bash(factum invoice reopen *--confirm*)",
          "Bash(factum invoice delete *--confirm*)",
          "Bash(factum payment remove *--confirm*)"
        ]
      }
    }

factum does not install this for you: it is your agent's configuration.
