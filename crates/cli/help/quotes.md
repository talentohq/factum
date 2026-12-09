# factum help quotes — quotes

A quote is drafted, issued and printed like an invoice, in its own series (P-2026-012), with
"This is a quote, not an invoice" and room to sign instead of the payment block.

    factum quote new --client fjord
    factum quote add-line D-60 --name "Migration plan" --quantity 60 --price 110
    factum quote issue D-60                     → P-2026-012, valid 30 days (invoice.quote_days)
    factum quote pdf P-2026-012
    factum quote accept P-2026-012              (or reject)
    factum quote convert P-2026-012             → a draft invoice with the same lines and terms

Status: draft, issued/sent, accepted, rejected, expired (validity passed without an answer)
and converted. Quotes are not paid, chased, corrected or counted in the quarter. Converting
accepts it; a rejected quote cannot be converted (make a new one).
