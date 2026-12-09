# factum help template — how the PDF looks

Three levels, from the lightest. Use the lightest one that does the job: the lighter it is,
the more improvements of new versions still reach you.

**1. `[pdf]` in ~/.config/factum/config.toml** (no template work):

    [pdf]
    logo_position = "right"         # "left" or "right"
    accent = "#1f6b52"              # "auto" (your brand colour), "none" or a hex colour
    font = ["Inter"]                # then fallbacks; your fonts go in ~/.config/factum/fonts/
    display_font = ["Inter"]        # title and amount due; ["Libertinus Serif"] by default
    size = "10pt"                   # 5pt to 20pt
    paper = "us-letter"             # or "a4"
    show_qr = false                 # SEPA payment QR
    footer = "Registered in …"      # or "auto": your name, address and IDs

**2. The words**, key by key, in ~/.config/factum/template/i18n/<lang>.toml (with or without
your own template). Only the keys you change; the rest keep coming from the package:

    factum config sample template/i18n/es.toml   # all keys, commented out
    # then, for "Honorarios" (Fees) instead of "Concepto" (Description):
    [lines]
    description = "Honorarios"

**3. Your own template**, for anything else (move blocks, another layout):

    factum template eject         copy it to ~/.config/factum/template/invoice.typ; used from now on
    factum template diff          after an update: what changed in the package template since then
    factum template diff --mine   what you changed
    factum template reset         back to the package template (yours is kept as a .bak)
    factum template path          where everything is and which one is in use

It is plain Typst (https://typst.app/docs). Every block is a small function with a comment.
Files next to it (an image, another .typ) can be used from it. To see what the template
receives: `factum invoice pdf <id> --data`.

**After any change:** `factum check`, then `factum invoice pdf <id> --png` and look at the image.
`check` compiles your template with sample invoices (reverse charge, credit note, quote, other
currency) and warns if something the law requires (VAT Directive art. 226) is no longer
printed: the package template marks each one with `field("<name>", …)`; keep those.

**If your template does not compile, issuing stops before giving a number**, with the error and
the line. It is the one place factum blocks: an issued PDF is frozen for good. Fix it or reset.

Issued invoices keep the PDF they were issued with; none of this changes them.
