# factum help config

Settings are plain TOML files, in layers (the later wins):

1. Package defaults: `/usr/share/factum/defaults/config.toml`. Every key is there, commented.
   Do not edit it: updates overwrite it.
2. Yours: `~/.config/factum/config.toml`. Put only the keys you change, with their section.
   Keys you leave out keep following the defaults, so new keys arrive by themselves.
3. Environment variables (paths only): `FACTUM_DB`, `FACTUM_CONFIG_DIR`, `FACTUM_DATA_DIR`.
4. Flags: `--db`, `--demo`.

The database is the first of: `--db`, `--demo`, `FACTUM_DEMO=1`, `FACTUM_DB`, the default one.

Example `~/.config/factum/config.toml`:

    [general]
    language = "en"

    [invoice]
    payment_days = 15

- An unknown key is a warning, not an error (it is ignored).
- A wrong type or broken TOML is an error that names the file.
- `factum config show` prints the result; `factum config path` where each file is.
- `factum config set invoice.payment_days 15` changes one key and keeps your comments (also
  `--file agent.toml` and `--file expense-categories.toml`; `--unset` goes back to the default).
  A bad value or an unknown key changes nothing. This is what the window's Settings use.
- `factum config put texts/reminder-1.es.md --text "Subject: …"` writes a reminder text.
- `factum config sample config.toml` copies every key, commented out, as a starting point;
  `factum config sample` lists the samples of every other file (`factum help files`).
- `[pdf]`: how the PDF looks (logo position, accent, fonts…): `factum help template`.

## Environment

None is needed; they are for tests, demos, packaging and unusual setups.

    FACTUM_CONFIG_DIR     your settings folder (default $XDG_CONFIG_HOME/factum, ~/.config/factum)
    FACTUM_DATA_DIR       the data folder (default $XDG_DATA_HOME/factum, ~/.local/share/factum)
    FACTUM_DB             the database file (default factum.db in the data folder)
    FACTUM_DEMO=1         use the sample database, like --demo
    FACTUM_SHARE_DIR      the package files (default /usr/share/factum)
    FACTUM_ACTOR          human or agent, for the history, when --as is not given
    FACTUM_TODAY          pins today's date (2026-11-12), for tests and demos
    FACTUM_HOOK_TIMEOUT   seconds a hook may run before it is stopped (default 30)
