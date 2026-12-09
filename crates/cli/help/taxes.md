# factum help taxes — how VAT works in factum

Every invoice has a **tax treatment**, a preset that decides its VAT category, rate and legal
mention. factum suggests it from the client; you can fix it per client or per invoice.

| treatment          | when                                             | category | mention        |
|--------------------|--------------------------------------------------|----------|----------------|
| `domestic`         | client in your country                           | S        | —              |
| `eu-b2b-services`  | services to a business in another EU country     | AE (0 %) | Reverse charge |
| `eu-b2b-goods`     | goods to a business in another EU country        | K (0 %)  | intra-Community supply |
| `export`           | goods leaving the EU                             | G (0 %)  | export         |
| `outside-scope`    | services to a client outside the EU              | O        | not subject    |
| `small-business`   | you are VAT-exempt (Kleinunternehmer, KOR…)      | E (0 %)  | your country's |

Suggestion rules: you are a small business → `small-business`; same country → `domestic`;
both in the EU and the client has a VAT number → `eu-b2b-services`; EU client without VAT
number → `domestic` with a warning (a consumer; check OSS); otherwise → `outside-scope`.

Some countries add a mention to every invoice to a business (a client with a VAT number),
whatever the treatment: `b2b-terms`. France has one (late payment penalties at three times
the legal rate, the €40 recovery fee and no early-payment discount, Code de commerce L441-10
and D441-5). If you agreed other terms, put yours in ~/.config/factum/taxes.d/fr.toml under
`[mentions.b2b-terms]`. Any country can have one the same way.

Domestic lines use a **rate key** of your country (`general`, `reduced`, `super_reduced`…,
see `factum help countries`). The rate is the one in force on the date of the service (end of
the period, else the issue date) and it is frozen when the invoice is issued.

VAT is computed per category and rate on the sum of the lines (EN 16931, BR-CO-17), not line
by line. A **withholding** (`IRPF:pro` in Spain) is computed on the net amount and reduces
what the client pays, not the invoice total.

Legal mentions come in the document's language for the 8 languages, worded after the VAT
Directive and each country's VAT law; corrections are welcome on GitHub. A language you add
yourself warns until you mark it reviewed. To change one, put yours in
~/.config/factum/taxes.d/mentions.toml (same shape as /usr/share/factum/mentions.toml).
