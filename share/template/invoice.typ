// ═══════════════════════════════════════════════════════════════════════════
//  factum · invoice.typ — invoice, credit note and quote template (Typst 0.14)
// ═══════════════════════════════════════════════════════════════════════════
//
//  WHAT THIS IS
//    One template for every document factum prints: invoices, credit notes
//    and quotes. factum fills it with ONE JSON file (schema
//    `factum.render/1`) in which every amount is already calculated AND already
//    formatted for the document's language (`*_fmt` fields). This template
//    never does tax maths: it only lays things out.
//
//  HOW TO CUSTOMISE (you, or your AI) · `factum help template`
//    1. The common things need no template work: the KNOBS just below are set from
//       `[pdf]` in ~/.config/factum/config.toml (logo_position = "right", accent…).
//    2. Wording: ~/.config/factum/template/i18n/<lang>.toml with only the keys you
//       change (e.g. "Fees" instead of "Description"); it works with or without step 3.
//    3. For anything else, `factum template eject` copies this file to
//       ~/.config/factum/template/invoice.typ and factum uses it from then on. Every
//       block is a small function with a comment (logo-block, parties, lines-table,
//       totals, payment-block, footer…). Move them, restyle them, delete what you do
//       not need. It is plain Typst: https://typst.app/docs
//    4. `factum check` compiles it against sample invoices and WARNS if a legally
//       required field (VAT Directive art. 226) is no longer printed. See
//       "factum-field" below for how that works. If it does not compile, issuing
//       stops before giving a number (an issued PDF is frozen for good).
//    5. After an update, `factum template diff` shows what changed in the package
//       template; `factum template reset` goes back to it.
//
//  THE DATA
//    `data` below is the invoice, as factum prepares it for printing. To see the
//    real one: `factum invoice pdf 2026-048 --data`. Amounts: integers in cents
//    (`net`) + display strings already in the document's language (`net_fmt`).
//    Use the `_fmt` ones for printing.
//
//  RENDER BY HAND
//    factum invoice pdf 2026-048 --data > data.json
//    typst compile --root . --input data=data.json invoice.typ out.pdf
//    Any knob can also be overridden from the command line for a quick test:
//    --input knob.logo-position=right --input knob.accent=#1f6b52
// ═══════════════════════════════════════════════════════════════════════════

#let knob(name, default) = {
  let v = sys.inputs.at("knob." + name, default: none)
  if v == none { return default }
  if type(default) == bool { v == "true" } else if type(default) == length { eval(v) } else if type(default) == array { v.split(",").map(str.trim) } else { v }
}

// ─── KNOBS ─────────────────────────────────────────────────────────────────
// Paper size: "a4" or "us-letter".
#let paper = knob("paper", "a4")
// Where the logo goes: "left" or "right" (the title takes the other side).
#let logo-position = knob("logo-position", "left")
// Accent colour, used ONLY for the thin rule at the top and the logo fallback.
// "auto" = the brand colour you chose in factum (issuer.brand_color), "none" = black,
// or any hex colour like "#1f6b52". Paper is for printing: keep it subtle.
#let accent = knob("accent", "auto")
// Text font, then fallbacks. factum ships Inter (static, OFL) for this; Typst bundles
// Libertinus Serif. Your own fonts go in ~/.config/factum/fonts/ (.ttf/.otf). Variable
// fonts (like the system's Adwaita Sans) do not render reliably in Typst 0.14: prefer
// static ones.
#let font = knob("font", ("Inter", "Libertinus Serif"))
// Font for the title and the amount due. Set it to the same as `font` for an
// all-sans look, e.g. ("Inter",).
#let display-font = knob("display-font", ("Libertinus Serif",))
// Base text size. 9.5pt reads well on paper and stays legible in factum's preview.
#let size = knob("size", 9.5pt)
// SEPA payment QR (EPC "GiroCode"). Only appears for EUR invoices with an IBAN.
#let show-qr = knob("show-qr", true)
// Footer text: "auto" = your name, address and IDs. Or write your own sentence.
#let footer-text = knob("footer", "auto")
// ───────────────────────────────────────────────────────────────────────────
// Everything below is "edit the template". Read on.

#let data = json(sys.inputs.at("data", default: "data.json"))

// ─── Colours (paper does not follow the desktop theme) ─────────────────────
#let ink = rgb("#1d1d24")     // main text
#let ink2 = rgb("#5c5c68")    // secondary text: addresses, descriptions
#let ink3 = rgb("#8b8b95")    // tertiary: line numbers, captions
#let rule = rgb("#cfccc4")    // separators
#let rule-light = rgb("#e6e3dc")
#let brand = {
  let c = if accent == "auto" { data.seller.at("brand_color", default: none) } else if accent == "none" { none } else { accent }
  if c == none { ink } else { rgb(c) }
}

// ─── Strings: i18n/<lang>.toml over i18n/en.toml ───────────────────────────
#let merge(a, b) = {
  let out = a
  for (k, v) in b {
    if type(v) == dictionary and type(out.at(k, default: none)) == dictionary { out.insert(k, merge(out.at(k), v)) } else { out.insert(k, v) }
  }
  out
}
#let en = toml("i18n/en.toml")
#let strings-for(lang) = if lang == "en" { en } else { merge(en, toml("i18n/" + lang + ".toml")) }
#let S = strings-for(data.language)
// Optional second language (bilingual documents): languages = ["de", "en"].
#let S2 = {
  let ls = data.at("languages", default: (data.language,))
  if ls.len() > 1 and ls.at(1) != data.language { strings-for(ls.at(1)) } else { none }
}
#let lookup(dict, key, args) = {
  let v = key.split(".").fold(dict, (d, k) => d.at(k, default: none))
  if v == none { return key }
  for (k, x) in args { v = v.replace("{" + k + "}", x) }
  v
}
// t("totals.net") → "Base imponible". Named args fill {placeholders}.
#let t(key, ..args) = lookup(S, key, args.named())
// tt() = t() plus the second language in grey, for headings and labels.
// tt(key, stack: true) puts the second language on its own line.
#let tt(key, stack: false, ..args) = if S2 == none { t(key, ..args) } else {
  let second = lookup(S2, key, args.named())
  if stack { [#t(key, ..args)\ #text(fill: ink3, second)] } else { [#t(key, ..args)#text(fill: ink3, " / " + second)] }
}

// ─── factum-field: lets `factum check` verify art. 226 fields are still printed ──
// Wrap anything legally required in `field("seller.vat_id", …)`. It prints the
// content unchanged and leaves an invisible marker that `factum check` reads with
// `typst query invoice.typ "<factum-field>"`. Remove a field → you get a warning.
#let field(key, body) = [#metadata(key)<factum-field>#body]

// ─── Small helpers ─────────────────────────────────────────────────────────
#let kind = data.kind                       // "invoice" | "credit_note" | "quote"
#let is-draft = data.at("status", default: "issued") == "draft"
#let money(s) = data.format.money.replace("{}", s)
#let caps(body) = text(size: 0.74em, tracking: 0.09em, weight: "medium", fill: ink2, upper(body))
#let muted(body) = text(fill: ink2, body)
// Tabular figures only where columns of numbers must align (Inter widens hyphens in tnum).
#let num(body) = text(number-width: "tabular", body)
#let has(d, k) = d.at(k, default: none) not in (none, "", ())
#let title = t("doc." + kind)
#let number = if is-draft or data.number == none { "—" } else { data.number }

#let address(p, show-country) = {
  let a = p.address
  for l in a.lines [#l \ ]
  [#a.postcode #a.city]
  if show-country and has(a, "country_name") [ \ #a.country_name]
}

// ─── Page ──────────────────────────────────────────────────────────────────
#let footer-line = if footer-text != "auto" { footer-text } else {
  let s = data.seller
  let parts = (s.name, s.address.lines.join(", ") + ", " + s.address.postcode + " " + s.address.city)
  if has(s, "vat_id") { parts.push(t("parties.vat_id") + " " + s.vat_id) }
  for id in s.at("legal_ids", default: ()) { parts.push(id.label + " " + id.value) }
  parts.join("  ·  ")
}

// "Made with factum" only in the PDF metadata, never on the page.
#set document(title: title + " " + number, author: data.seller.name, keywords: ("factum",))
#set page(
  paper: paper,
  margin: (x: 18mm, top: 15mm, bottom: 19mm),
  background: {
    place(top, rect(width: 100%, height: 3pt, fill: brand))
    // Drafts carry a big faint watermark, so a printed draft is never mistaken for an invoice.
    if is-draft { place(center + horizon, rotate(-30deg, text(font: display-font, size: 110pt, fill: ink.transparentize(93%), upper(t("doc.draft"))))) }
  },
  // Running header from page 2: who + which document.
  header: context if here().page() > 1 {
    set text(size: 0.82em, fill: ink2)
    grid(columns: (1fr, auto), data.seller.name, [#title #number])
    v(-2pt)
    line(length: 100%, stroke: 0.4pt + rule-light)
  },
  footer: context {
    set text(size: 0.74em, fill: ink2)
    line(length: 100%, stroke: 0.4pt + rule-light)
    v(-2pt)
    grid(columns: (1fr, auto), column-gutter: 12pt,
      footer-line,
      align(right, [#title #number · #t("footer.page", x: str(here().page()), y: str(counter(page).final().first()))]))
  },
)
#set text(font: font, size: size, fill: ink, lang: data.language, hyphenate: false)
#set par(leading: 0.58em, spacing: 0.9em)

// ═══ 1. Header: logo + title ═══════════════════════════════════════════════
#let logo-block = {
  let s = data.seller
  if has(s, "logo") { image(s.logo, height: 24pt) } else {
    text(font: display-font, size: 17pt, weight: "semibold", fill: brand, s.at("trading_name", default: s.name))
  }
}
#let title-block(al) = align(al, {
  text(font: display-font, size: 25pt, weight: "regular", tt("doc." + kind))
  v(-11pt)
  if is-draft {
    text(size: 0.9em, fill: ink2, tracking: 0.04em)[#upper(t("doc.draft")) · #t("doc.draft_note")]
  } else {
    text(size: 1.05em)[#field("number", number)]
  }
})
#if logo-position == "right" {
  grid(columns: (1fr, auto), align: (left + bottom, right + horizon), title-block(left), logo-block)
} else {
  grid(columns: (auto, 1fr), align: (left + horizon, right + bottom), logo-block, title-block(right))
}

#v(9mm)

// ═══ 2. Parties + key facts (three columns) ════════════════════════════════
#let party(label, p, other, prefix) = {
  caps(label)
  v(-3pt)
  text(weight: "semibold", size: 1.05em, field(prefix + ".name", p.name))
  if has(p, "trading_name") and p.trading_name != p.name { linebreak(); muted(p.trading_name) }
  linebreak()
  field(prefix + ".address", address(p, p.address.country != other.address.country))
  set text(fill: ink2)
  if has(p, "vat_id") { linebreak(); [#t("parties.vat_id") ]; field(prefix + ".vat_id", p.at("vat_id_fmt", default: p.vat_id)) }
  if has(p, "tax_id") { linebreak(); [#t("parties.tax_id") #p.tax_id.value] }
  // Registry numbers of the seller (SIRET, Registro Mercantil…) go in the footer.
  if prefix == "buyer" { for id in p.at("legal_ids", default: ()) { linebreak(); [#id.label #id.value] } }
  for k in ("email", "phone", "web") { if has(p, k) { linebreak(); p.at(k) } }
  // The client's own references (PO number…) sit with the client.
  if prefix == "buyer" {
    let refs = data.at("references", default: (:))
    set text(fill: ink)
    if has(refs, "buyer_reference") { linebreak(); [#muted(t("fields.buyer_reference") + t("meta.colon")) #refs.buyer_reference] }
    if has(refs, "order") { linebreak(); [#muted(t("fields.order") + t("meta.colon")) #refs.order] }
  }
}

// Key facts in one strip, label over value, closing with the amount due in big
// figures: the two things a client looks for first.
#let facts-strip = {
  let cells = ()
  cells.push((tt("fields.issue_date", stack: true), field("issue_date", data.issue_date_fmt)))
  if has(data, "period") {
    cells.push((tt("fields.period", stack: true), field("supply_date", [#data.period.start_fmt – #data.period.end_fmt])))
  } else if has(data, "supply_date") and kind != "quote" {
    cells.push((tt("fields.supply_date", stack: true), field("supply_date", data.supply_date_fmt)))
  }
  if kind == "quote" and has(data, "valid_until") { cells.push((tt("fields.valid_until", stack: true), data.valid_until_fmt)) }
  if kind == "invoice" and has(data, "due_date") { cells.push((tt("fields.due_date", stack: true), data.due_date_fmt)) }

  let tot = data.totals
  let (label, amount) = if kind == "quote" { ("totals.total", tot.gross_fmt) } else if kind == "credit_note" { ("totals.credit", tot.due_fmt) } else { ("fields.amount_due", tot.due_fmt) }
  block(width: 100%, inset: (top: 8pt, bottom: 9pt), stroke: (top: 0.6pt + ink, bottom: 0.4pt + rule),
    grid(
      columns: cells.map(_ => auto) + (1fr, auto), column-gutter: 18pt, row-gutter: 5pt,
      align: (x, y) => if x == cells.len() + 1 { right + bottom } else { left + bottom },
      ..cells.map(((k, v)) => caps(k)), [], caps(tt(label, stack: true)),
      ..cells.map(((k, v)) => box(v)), [],
      box(text(font: display-font, size: 21pt, top-edge: "cap-height", money(amount))),
    ))
}

#grid(
  columns: (1fr, 1fr), column-gutter: 14pt,
  party(t("parties.seller"), data.seller, data.buyer, "seller"),
  party(if kind == "quote" { t("parties.buyer_quote") } else { t("parties.buyer") }, data.buyer, data.seller, "buyer"),
)
#v(7mm)
#facts-strip

// ═══ 3. Credit note: what it corrects (required: art. 219 + national law) ══
#if kind == "credit_note" {
  v(3mm)
  for p in data.preceding {
    block(inset: (left: 9pt, y: 2pt), stroke: (left: 2pt + brand), {
      field("preceding", strong(t("credit.corrects", number: p.number, date: p.issue_date_fmt)))
      if has(p, "reason") { linebreak(); muted[#t("credit.reason")#t("meta.colon") #p.reason] }
    })
  }
}

#v(6mm)

// ═══ 4. Lines ══════════════════════════════════════════════════════════════
// The VAT column only appears when the document mixes rates; otherwise the
// rate is in the totals (art. 226(9) asks for it once per rate).
#let multi-rate = data.tax_breakdown.len() > 1
#let unit(code) = lookup(S, "units." + code, (:))
#let lines-table = {
  let cols = (auto, 1fr, auto, auto) + (if multi-rate { (auto,) } else { () }) + (auto,)
  let head = (t("lines.pos"), t("lines.description"), t("lines.quantity"), t("lines.unit_price")) + (if multi-rate { (t("lines.vat"),) } else { () }) + (t("lines.amount"),)
  let n = cols.len()
  table(
    columns: cols,
    align: (x, y) => if x <= 1 { left + top } else { right + top },
    column-gutter: 0pt,
    inset: (x, y) => (left: if x == 0 { 0pt } else { 9pt }, right: 0pt, y: 6pt),
    stroke: none,
    table.header(..head.map(h => caps(h)), table.hline(stroke: 0.6pt + ink)),
    ..data.lines.map(l => {
      let desc = {
        text(weight: "medium", l.name)
        if has(l, "description") { linebreak(); text(size: 0.92em, fill: ink2, l.description) }
      }
      let vat = if l.vat.category == "S" { l.vat.rate_fmt } else { l.vat.category }
      (text(fill: ink3, l.id), field("lines.description", desc), field("lines.quantity", [#num(l.quantity_fmt) #muted(unit(l.unit))]), field("lines.unit_price", num(l.unit_price_fmt))) + (if multi-rate { (muted(vat),) } else { () }) + (field("lines.net", num(l.net_fmt)), table.hline(stroke: 0.4pt + rule-light))
    }).flatten(),
  )
}
#lines-table

// ═══ 5. Totals, tax breakdown by rate, withholdings ════════════════════════
#let totals-block = {
  let tot = data.totals
  let rows = ()
  rows.push((t("totals.net"), tot.net_fmt))
  for b in data.tax_breakdown {
    // "IVA 21 %" (+ "sobre 1.000,00" when there are several rates);
    // non-standard categories get their legal name underneath ("Reverse charge"…).
    let label = [#t("totals.vat") #b.rate_fmt]
    if multi-rate { label += [ #muted(t("totals.of_base", base: b.base_fmt))] }
    if b.category != "S" { label += [\ #text(size: 0.9em, fill: ink2, t("category." + b.category))] }
    rows.push((field("tax_breakdown", label), b.amount_fmt))
  }
  let extra = tot.withheld != 0 or tot.paid != 0
  if extra { rows.push((grid.hline(stroke: 0.4pt + rule), t("totals.total"), money(tot.gross_fmt))) }
  for w in data.withholdings {
    rows.push(([#w.label #w.rate_fmt #muted(t("totals.of_base", base: w.base_fmt))], "−" + w.amount_fmt))
  }
  if tot.paid != 0 { rows.push((t("totals.paid"), "−" + tot.paid_fmt)) }
  let final-label = if kind == "quote" { t("totals.total") } else if kind == "credit_note" { t("totals.credit") } else { t("totals.due") }
  grid(columns: (1fr, auto), column-gutter: 16pt, inset: (y: 4pt), align: (left + top, right + top),
    ..rows.flatten().map(c => if type(c) == str { num(c) } else { c }),
    grid.hline(stroke: 0.8pt + ink),
    grid.cell(inset: (top: 7pt), align: left + horizon, text(weight: "semibold", final-label)),
    grid.cell(inset: (top: 7pt), align: right + horizon,
      text(font: display-font, size: 15pt, field("totals.due", money(if kind == "quote" { tot.gross_fmt } else { tot.due_fmt })))),
  )
  // Foreign currency: VAT (and the total) also in the member-state currency (art. 230)
  let fx = data.at("exchange_rate", default: none)
  if fx != none {
    v(6pt)
    set text(size: 0.9em, fill: ink2)
    field("tax_in_tax_currency", block(width: 100%, inset: 7pt, fill: rgb("#f4f2ed"), grid(columns: (1fr, auto), column-gutter: 16pt, row-gutter: 5pt, align: (left, right),
      grid.cell(colspan: 2, caps(t("totals.in_tax_currency", cur: data.tax_currency))),
      ..data.tax_breakdown.map(b => ([#t("totals.vat") #b.rate_fmt #t("totals.of_base", base: b.base_tax_currency_fmt)], num(b.amount_tax_currency_fmt))).flatten(),
      t("totals.total"), num(tot.gross_in_tax_currency_fmt),
      grid.cell(colspan: 2, align: left, text(size: 0.92em, t("totals.exchange_rate", base: fx.base, quote: fx.quote, rate: fx.rate_fmt, source: fx.source, date: fx.date_fmt))),
    )))
  }
}
#v(2mm)
#block(breakable: false, grid(columns: (1fr, 56%), [], totals-block))

// ═══ 6. Legal mentions + notes ═════════════════════════════════════════════
// Mentions come from the country files (reverse charge, exemption reason,
// franchise, late-payment terms…), already in the document language.
#let mentions = data.at("mentions", default: ())
#if mentions.len() > 0 or data.at("notes", default: ()).len() > 0 {
  v(6mm)
  for m in mentions { block(spacing: 0.6em, field("mentions", text(size: 0.95em, m.text))) }
  for n in data.at("notes", default: ()) { block(spacing: 0.6em, muted(n)) }
}

// ═══ 7. Payment (invoices) or acceptance (quotes), at the foot of the last page
#let pay-row(k, v) = (caps(k), v)
#let payment-block(p) = {
  let qr = if show-qr and p.at("qr", default: none) != none { p.qr } else { none }
  let rows = ()
  if has(p, "holder") { rows += pay-row(t("payment.holder"), p.holder) }
  if has(p, "iban") { rows += pay-row(t("payment.iban"), field("payment.iban", text(weight: "medium", p.iban_fmt))) }
  if has(p, "bic") { rows += pay-row(t("payment.bic"), p.bic) }
  if has(p, "bank") { rows += pay-row(t("payment.bank"), p.bank) }
  if has(p, "remittance") and kind == "invoice" { rows += pay-row(t("payment.reference"), text(weight: "medium", p.remittance)) }
  block(breakable: false, width: 100%, {
    grid(columns: (1fr, auto), column-gutter: 18pt, align: (left + top, right + top),
      {
        text(weight: "semibold", tt("payment.title")); h(6pt); muted(t("payment.bank_transfer"))
        v(1pt)
        grid(columns: (auto, 1fr), column-gutter: 10pt, row-gutter: 6pt, align: (left + horizon, left), ..rows)
        if has(p, "terms") { v(4pt); muted(p.terms) }
      },
      if qr != none {
        box(width: 25mm, {
          image(bytes(qr.svg), format: "svg", width: 25mm)
          v(-2pt)
          align(center, text(size: 0.66em, fill: ink3, t("payment.qr")))
        })
      },
    )
  })
}
#let accept-block = block(breakable: false, width: 100%, grid(columns: (1fr, 46%), column-gutter: 18pt,
  muted(t("doc.quote_note")),
  { caps(t("doc.accept")); v(16mm); line(length: 100%, stroke: 0.5pt + rule) },
))

#v(1fr)
#v(8mm)
#if kind == "quote" { accept-block } else if data.at("payment", default: none) != none and kind == "invoice" {
  line(length: 100%, stroke: 0.6pt + ink)
  v(1mm)
  payment-block(data.payment)
}
