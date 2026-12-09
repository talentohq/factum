# factum · countries

- 31 European countries have tax data: 21 from gobl (AT BE CH CZ DE DK GR ES FI FR GB HR IE
  IT NL NO PL PT RO SE SK) and 10 minimal and **unverified** (BG CY EE HU LT LU LV MT SI IS).
  factum warns when it uses unverified data: tell the person and suggest checking the rate.
- Treatments (factum suggests one per client; `factum help taxes`): domestic, eu-b2b-services
  (reverse charge), eu-b2b-goods, export, outside-scope, small-business.
- **Italy and Portugal**: invoices must go through SdI / certified software, which factum
  does not do. Invoicing clients there is fine; if the person IS there, factum warns.
- Any other client country (US, CA…) is outside the EU: outside-scope.
- Legal mentions come in 8 languages (EN ES DE FR IT PT NL PL); a language added by the person
  counts as reviewed by them.
- France: invoices to businesses carry `b2b-terms` (late payment penalties, the €40 fee). If the
  person agreed other terms, change it in taxes.d/fr.toml (`factum help taxes`).
- VAT ID checks (VIES) and exchange rates (ECB) need the network: you do them.
