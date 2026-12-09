-- 0001 · Initial schema.
-- Amounts in integer cents. Quantities and tax rates as exact decimal text
-- ("41.2", "21"): the core converts them to scaled integers for calculations.
-- Dates in ISO 8601 (YYYY-MM-DD); instants in UTC (YYYY-MM-DDTHH:MM:SSZ).
-- Changes after this one go in new numbered files (0002_…); this one is never edited.

CREATE TABLE issuer (
    id             INTEGER PRIMARY KEY CHECK (id = 1),   -- a single issuer
    name           TEXT NOT NULL,
    vat_id         TEXT,
    address        TEXT,
    postcode       TEXT,
    city           TEXT,
    country        TEXT NOT NULL,                        -- ISO 3166-1 alpha-2
    email          TEXT,
    iban           TEXT,
    tax_id         TEXT,                                 -- Steuernummer, non-VAT tax number…
    bic            TEXT,
    web            TEXT,
    language       TEXT,                                 -- default language of its documents
    small_business INTEGER NOT NULL DEFAULT 0,
    withholding    TEXT,                                 -- "IRPF:pro": applies to domestic B2B
    logo           TEXT,                                 -- logo path (copied to ~/.config/factum/assets/)
    brand_color    TEXT,                                 -- "#2a6f97": the rule at the top of the PDF
    registration   TEXT,                                 -- "Reg. Merc. Madrid, T. 41.203…", SIRET…: goes in the footer
    bank           TEXT                                  -- bank name, next to the IBAN
);

CREATE TABLE clients (
    id           INTEGER PRIMARY KEY,
    slug         TEXT NOT NULL UNIQUE,                -- how the CLI names it: "nordlicht"
    name         TEXT NOT NULL,
    vat_id       TEXT,
    country      TEXT NOT NULL,
    address      TEXT,
    postcode     TEXT,
    city         TEXT,
    email        TEXT,
    language     TEXT,                                -- language of their documents
    currency     TEXT NOT NULL DEFAULT 'EUR',
    payment_days INTEGER,
    archived     INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL,
    treatment    TEXT                                 -- NULL = the one factum suggests
);

CREATE TABLE items (                                  -- catalogue: services or rates
    id           INTEGER PRIMARY KEY,
    slug         TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    description  TEXT,
    unit         TEXT,                                -- UN/ECE: HUR, DAY, MON, C62…
    unit_price   INTEGER NOT NULL,
    vat_rate_key TEXT NOT NULL DEFAULT 'general',
    archived     INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL
);

-- Invoices, credit notes and quotes.
CREATE TABLE invoices (
    id                INTEGER PRIMARY KEY,
    kind              TEXT NOT NULL DEFAULT 'invoice' CHECK (kind IN ('invoice', 'credit_note', 'quote')),
    status            TEXT NOT NULL CHECK (status IN ('draft', 'issued', 'void')),
    series            TEXT NOT NULL DEFAULT 'invoice',
    number            TEXT,
    client_id         INTEGER NOT NULL REFERENCES clients(id),
    treatment         TEXT,
    issue_date        TEXT,
    due_date          TEXT,                              -- on a quote: valid until
    period_start      TEXT,
    period_end        TEXT,
    currency          TEXT NOT NULL,
    tax_currency      TEXT,
    exchange_rate     TEXT,
    rate_date         TEXT,
    rate_source       TEXT,
    withholding       TEXT,
    language          TEXT,
    reference         TEXT,
    notes             TEXT,
    corrects_id       INTEGER REFERENCES invoices(id),
    correction_reason TEXT,
    sent_at           TEXT,
    issued_at         TEXT,
    snapshot          TEXT,                              -- JSON frozen on issue
    pdf               TEXT,                              -- path of the PDF saved on issue
    quote_state       TEXT CHECK (quote_state IN ('accepted', 'rejected', 'converted')),
    converted_to      INTEGER REFERENCES invoices(id),   -- quote → its invoice
    imported          INTEGER NOT NULL DEFAULT 0,        -- brought in from another tool
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    UNIQUE (series, number),
    CHECK (status = 'draft' OR number IS NOT NULL)
);
CREATE INDEX invoices_client ON invoices(client_id);
CREATE INDEX invoices_corrects ON invoices(corrects_id);

CREATE TABLE invoice_lines (
    id           INTEGER PRIMARY KEY,
    invoice_id   INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    name         TEXT NOT NULL,
    description  TEXT,
    quantity     TEXT NOT NULL,
    unit         TEXT,
    unit_price   INTEGER NOT NULL,                    -- cents
    vat_category TEXT NOT NULL,                       -- EN 16931 category: S, AE, E, O, Z…
    vat_rate     TEXT NOT NULL,
    vat_rate_key TEXT,                                -- drafts: the rate is resolved by date
    item_id      INTEGER REFERENCES items(id)
);
CREATE INDEX invoice_lines_invoice ON invoice_lines(invoice_id, position);

-- Numbering without gaps: the last number given per series and period ("2026").
CREATE TABLE series_counters (
    series  TEXT NOT NULL,
    period  TEXT NOT NULL,
    last    INTEGER NOT NULL,
    PRIMARY KEY (series, period)
);

CREATE TABLE payments (
    id          INTEGER PRIMARY KEY,
    invoice_id  INTEGER NOT NULL REFERENCES invoices(id),
    date        TEXT NOT NULL,
    amount      INTEGER NOT NULL,                     -- cents, in the invoice currency
    reference   TEXT,
    created_at  TEXT NOT NULL,
    note        TEXT
);
CREATE INDEX payments_invoice ON payments(invoice_id);
CREATE INDEX payments_reference ON payments(reference);

CREATE TABLE reminders (
    id          INTEGER PRIMARY KEY,
    invoice_id  INTEGER NOT NULL REFERENCES invoices(id),
    level       INTEGER NOT NULL CHECK (level IN (1, 2, 3)),
    date        TEXT NOT NULL,
    via         TEXT,                                 -- "email", "phone"…
    note        TEXT,
    created_at  TEXT NOT NULL
);
CREATE INDEX reminders_invoice ON reminders(invoice_id);

CREATE TABLE recurring (
    id          INTEGER PRIMARY KEY,
    source_id   INTEGER NOT NULL REFERENCES invoices(id),
    every       TEXT NOT NULL CHECK (every IN ('month', 'quarter', 'year')),
    next_date   TEXT NOT NULL,                       -- the next time it is due
    active      INTEGER NOT NULL DEFAULT 1,
    created_at  TEXT NOT NULL
);

CREATE TABLE time_entries (
    id          INTEGER PRIMARY KEY,
    date        TEXT NOT NULL,
    hours       TEXT NOT NULL,                       -- exact decimal: "2.5"
    client_id   INTEGER NOT NULL REFERENCES clients(id),
    project     TEXT,
    note        TEXT,
    rate        INTEGER,                             -- cents per hour; NULL = the item's rate
    item_id     INTEGER REFERENCES items(id),
    invoice_id  INTEGER REFERENCES invoices(id),
    source      TEXT,                                -- "toggl", "harvest"…
    created_at  TEXT NOT NULL
);
CREATE INDEX time_entries_client ON time_entries(client_id, date);
CREATE INDEX time_entries_invoice ON time_entries(invoice_id);

-- Expenses (received invoices).
CREATE TABLE expenses (
    id               INTEGER PRIMARY KEY,            -- the "69" in E-69
    supplier         TEXT NOT NULL,
    supplier_vat_id  TEXT,
    supplier_country TEXT NOT NULL,
    number           TEXT,                           -- the number of THEIR invoice
    date             TEXT NOT NULL,                  -- date of their invoice
    currency         TEXT NOT NULL DEFAULT 'EUR',
    exchange_rate    TEXT,                           -- to your currency
    rate_date        TEXT,
    rate_source      TEXT,
    category         TEXT,
    deductible       INTEGER NOT NULL DEFAULT 100,   -- % of the VAT that is deductible
    reverse_charge   INTEGER NOT NULL DEFAULT 0,     -- reverse charge: VAT owed by you and deductible at the same time
    withholding_rate TEXT,                           -- withholding YOU apply (IRPF to a professional)
    attachment       TEXT,                           -- <sha256>.<ext> in attachments/
    attachment_name  TEXT,                           -- original file name
    paid_date        TEXT,
    notes            TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);
CREATE INDEX expenses_date ON expenses(date);

CREATE TABLE expense_taxes (
    expense_id INTEGER NOT NULL REFERENCES expenses(id) ON DELETE CASCADE,
    rate       TEXT NOT NULL,
    base       INTEGER NOT NULL,                     -- cents, in the expense currency
    tax        INTEGER NOT NULL
);
CREATE INDEX expense_taxes_expense ON expense_taxes(expense_id);

-- What the agent proposed and waits for your yes (shown in the window).
CREATE TABLE proposals (
    id          INTEGER PRIMARY KEY,
    code        TEXT NOT NULL UNIQUE,
    command     TEXT NOT NULL,
    summary     TEXT NOT NULL,
    preview     TEXT NOT NULL,
    actor       TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'confirmed', 'stale', 'dismissed')),
    created_at  TEXT NOT NULL,
    decided_at  TEXT
);

-- History of who did what: append-only.
CREATE TABLE audit (
    id          INTEGER PRIMARY KEY,
    at          TEXT NOT NULL,
    actor       TEXT NOT NULL CHECK (actor IN ('human', 'agent', 'system')),
    action      TEXT NOT NULL,                        -- "invoice.issue", "demo.create"…
    entity      TEXT NOT NULL,                        -- "invoice", "client", "database"…
    entity_id   INTEGER,
    summary     TEXT NOT NULL,
    detail      TEXT                                  -- optional JSON
);
CREATE INDEX audit_entity ON audit(entity, entity_id);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit
BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit
BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;
