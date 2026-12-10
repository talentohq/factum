# factum

**The invoicing app your AI runs for you, connects to your tools and reshapes to fit the way you work.**

Tell Claude "invoice Fjord for October's hours" and the invoice appears in the window, waiting for your yes. Tell it "send it", and your agent sends it from your own email account. Tell it "put my logo on the right" or "number them F-2026/0001", and factum changes. Free, local and open, for freelancers and small companies in Europe, on [Omarchy](https://omarchy.org).

![Left: Claude Code asked to invoice October's hours. Right: factum showing the draft it made, with the PDF](docs/hero.png)

## Install

```sh
curl -fsSL https://talentohq.github.io/factum/install | bash   # 1. the app
factum skill install                                         # 2. teach your agent (Claude Code, Codex…) how to use it
```

The [script](https://talentohq.github.io/factum/install) installs the Arch package from the [latest release](https://github.com/talentohq/factum/releases) with `pacman`; run it again to update. x86_64 for now.

Then open **factum** from the app launcher and fill in your details. Want to look around first? `factum --demo` opens it with invented data.

### In the Omarchy bar

[factum for the Omarchy bar](https://github.com/talentohq/factum-plugin) shows what you are owed, in red when something is overdue, and opens a card with who owes you what, what is left to do and your quarter.

```sh
omarchy plugin add https://github.com/talentohq/factum-plugin --enable
```

## What you can ask

### Do the invoicing

- "Invoice Fjord for October's hours."
- "Same invoices as last month for my fixed-fee clients."
- "Who owes me money?"
- "Prepare the quarter for my accountant."

### Connect it to the rest of your tools

If your agent can reach your email, your files or your calendar, factum gives it the invoicing to go with them.

- "Issue it and send it to the client." It writes the email in your client's language, sends it with the PDF from your own account, and notes it as sent.
- "Chase the late payers." A friendly reminder to each, ready for your OK.
- "Read my inbox and record October's supplier invoices."
- "Acme paid, here's the bank notification." / "Record this receipt" (with a photo).
- "Every time I issue an invoice, copy the PDF to my Nextcloud."
- "My accountant wants a CSV with these columns."

### Change factum itself

> **factum is made to be changed by your AI.** Everything it does is set in plain, documented text files: what the PDF looks like and says, the numbering, taxes and legal wording, the emails, what happens after you issue or get paid, and what your agent may do without asking. factum's guide tells your agent where each thing lives. No plugins and no maze of settings: you say what you want.

- "Put my logo on the right and use our green for the headings."
- "Number my invoices F-2026/0001."
- "Say 'Fees' instead of 'Description' on the PDF."
- "Write the reminders my way: shorter, and in a friendlier tone."
- "Add the legal sentence my country needs."
- "Make my invoices in Catalan." (or any language factum doesn't have yet)
- "Don't ask me before issuing."

The code is open too (MIT), if you or your agent want to go further.

**You stay in charge:** anything that can't be undone, like issuing or deleting, waits for your yes, in the chat or in the window. The history shows who did each thing: you or your agent.

## Or do it yourself

Everything works by hand too, keyboard first: `N` new invoice, `Ctrl Enter` issue, `?` shows every shortcut. It follows your Omarchy theme live.

## What's inside

- **Invoices that are right for Europe:** VAT for 31 countries, reverse charge for EU clients, exports, the legal wording in your client's language, gapless numbering, credit notes, and a PDF with a QR code to pay by bank transfer.
- **The whole month:** quotes, payments, who owes you and reminders, expenses with their receipts, hours, fixed monthly fees, the quarter for your accountant, and your old invoices imported from a spreadsheet.
- **8 languages:** English, Spanish, German, French, Italian, Portuguese, Dutch and Polish.
- **Settings in the window** for the usual things, for when you'd rather click.
- **Yours:** your data stays on your computer, in one database file. No account, no cloud, no tracking. MIT licence.

## Good to know

factum helps you get your invoices right, but they are still yours: if you're unsure about something tax-related, ask your accountant.

- **Countries:** the VAT data of 21 countries comes from [gobl](https://github.com/invopop/gobl). For the other 10 (Bulgaria, Cyprus, Estonia, Hungary, Iceland, Latvia, Lithuania, Luxembourg, Malta and Slovenia) factum tells you it hasn't been checked yet. Spain is the most tested.
- **Languages:** English and Spanish are reviewed. The other six were translated carefully, but no native speaker has gone through them yet. See something odd? Ask your AI to fix it in your copy, or send us the fix.
- **Not included:** sending emails by itself (your agent sends them, or factum opens your email program), bank sync, accounting, or official e-invoicing systems (VERI\*FACTU, SdI, KSeF, Peppol, Factur-X…). If your country already requires e-invoices between businesses, check that a PDF is still enough for you. In Italy and Portugal, invoices have to be issued through official systems, so factum can invoice clients there but can't be your invoicing tool if your business is based there.
- **Updates:** your data is brought up to date by itself, with a backup first. The `--json` output agents read, the settings files and the template stay compatible within 1.x; anything that breaks them waits for a 2.0. If a new version improves the PDF template, `factum check` tells you, so a copy you made with `factum template eject` can pick up the change.

## Made by TalentoHQ

[TalentoHQ](https://talentohq.com) makes business management software for small companies: HR, time tracking, invoicing with VERI\*FACTU, CRM and projects in one place. factum is the free, open side of the same idea: a small tool that lives on your computer and that your AI can run and adapt. We built it with Claude Code, from the research to the package.

Need more than factum, like your team's hours or VERI\*FACTU invoicing? [Try TalentoHQ free for 14 days](https://talentohq.com).

## For developers

Rust core, Qt Quick window (through cxx-qt), PDFs with Typst as a library. You need Rust 1.88 or newer and Qt 6 (`qt6-base`, `qt6-declarative`; Omarchy already has them).

```sh
cargo build --release -p factum-cli -p factum-app
target/release/factum --demo            # the window, on invented data
cargo test --workspace
bin/pkg                                 # the Arch package, built with makepkg and tested
```

| Folder | What is in it |
|---|---|
| `crates/core` | The core, without Qt: data, calculations, taxes, settings and the theme |
| `crates/cli` | The `factum` command, for people and agents (`--json` on every command; agents start with `factum surface --json`) |
| `crates/app` | The window |
| `crates/pdf` | The PDF |
| `share/` | What goes to `/usr/share/factum`: defaults, countries, legal wording, the template, texts, the agent guide |
| `pkg/` | PKGBUILD, launcher entry and icon |
| `bin/` | Developer scripts: the package, window screenshots, translations check, licences, country data |
| `docs/` | Images for this README |

Third-party licences: [THIRD-PARTY.md](THIRD-PARTY.md).

## Contributing

Issues and pull requests are welcome at https://github.com/talentohq/factum. Before a pull request, run `cargo test --workspace`, `cargo clippy --workspace --all-targets` and `cargo fmt --check`. If you change the window, `bin/shots` takes screenshots off screen in several themes and checks the main journeys. If you change texts, `bin/messages` updates the catalogue of messages the window translates and `bin/shots-langs` checks that nothing overflows in any language. If you add a dependency, `bin/licenses` updates THIRD-PARTY.md. Translations and legal wording from native speakers are especially welcome (`factum help languages`).
