# factum help pdf — the invoice PDF

    factum invoice pdf 2026-015                  → path of its PDF
    factum invoice pdf 2026-015 --out ~/Downloads   also copy it there
    factum invoice pdf D-52                      a draft: made now, watermarked, not stored

**Issued invoices** get their PDF when they are issued, stored next to your data:
~/.local/share/factum/pdf/<year>/<number>.pdf. It is never rewritten: it is what your client
received. Changing your logo or the template later does not touch it. (If an invoice is
reopened, its PDF is removed and a new one is made when it is issued again.)

**In the PDF** (the default template): your logo and brand colour, both parties, the
dates, the lines, VAT per rate, the withholding, the legal mention in the document's
language, the amounts in your currency when the invoice is in another one, and the payment
block with a SEPA QR code (only for EUR invoices with an IBAN and something to pay).

Set what it shows about you:

    factum issuer set --logo logo.svg --brand-color "#2a6f97" \
      --registration "Reg. Merc. Madrid, T. 41.203, F. 112, H. M-730215" --bank CaixaBank --bic CAIXESBBXXX

The document's language is the client's (`factum client edit … --language de`). The template
has texts in en, es, de, fr, it, pt, nl, pl (reviewed against the VAT Directive in each language;
another language: `factum help languages`). Number and date formats per language are in
/usr/share/factum/formats.toml; to change one, put the section with only what changes in
~/.config/factum/formats.toml.

Logo position, colour, fonts, size, paper, QR and footer: `[pdf]` in config.toml. The words,
and your own template: `factum help template`.

Agents: `factum invoice pdf 2026-015 --json` gives `data.path` to attach; `--png` an image of
the first page to look at. `--data` prints what the template receives (schema `factum.render/1`).
