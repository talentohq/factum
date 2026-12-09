# factum help countries — tax data per country

factum ships one file per European country with its VAT rates (and their dates), its
withholdings and its own legal mentions: /usr/share/factum/countries/<cc>.toml.

21 countries come from gobl (Apache-2.0, by Invopop): AT BE CH CZ DE DK GR ES FI FR GB HR IE
IT NL NO PL PT RO SE SK. The other 10 (BG CY EE HU LT LU LV MT SI IS) only have the standard
rate and are **not verified**: factum warns when it uses them. Check them with your tax office
or TEDB (https://ec.europa.eu/taxation_customs/tedb/).

To change or add anything, create ~/.config/factum/taxes.d/<cc>.toml with only what changes.
It wins key by key over the packaged file, and survives updates. Example (a new rate):

    [vat]
    general = [{ since = "2027-01-01", rate = "22" }, { since = "2012-09-01", rate = "21" }]

Rates are listed newest first; the first whose `since` is on or before the date of the
service applies.

Italy and Portugal: issuing there needs SdI or certified software, which factum does not do.
You can still invoice clients in those countries; factum warns if you, the issuer, are there.

A client in a country factum has no file for (US, CA…) is treated as outside the EU.
