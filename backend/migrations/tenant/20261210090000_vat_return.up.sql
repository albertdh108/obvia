/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

-- VAT return and listings, Belgian country pack (docs/vat-return.md).

-- Grid amounts per posting line, computed by the country pack when a sales
-- or purchase document is posted. Signed: a negative amount lowers the grid
-- (purchase credit notes lower 81/82/83 and 86/87/88, as the official form
-- asks). Grids 46/48 carry the listing code (46L, 46T, 48L, 48T, 48S).
CREATE TABLE accounting_line_vat_grids (
    line_id uuid          NOT NULL REFERENCES accounting_entry_lines (id) ON DELETE CASCADE,
    grid    varchar(4)    NOT NULL CHECK (grid ~ '^[0-9]{2}[A-Z]?$'),
    amount  numeric(15, 2) NOT NULL,
    PRIMARY KEY (line_id, grid)
);

CREATE TABLE vat_returns (
    id                  uuid PRIMARY KEY     DEFAULT uuidv7(),
    period_start        date        NOT NULL,
    period_end          date        NOT NULL,
    status              varchar(20) NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'closed')),
    grids               jsonb       NOT NULL DEFAULT '{}',
    manual_grids        jsonb       NOT NULL DEFAULT '{}',
    settlement_entry_id uuid REFERENCES accounting_entries (id),
    xml                 text,
    closed_at           timestamptz,
    closed_by_id        uuid REFERENCES users (id),
    created_by_id       uuid        NOT NULL REFERENCES users (id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    UNIQUE (period_start, period_end),
    CHECK (period_end > period_start),
    CHECK ((status = 'closed') = (closed_at IS NOT NULL AND closed_by_id IS NOT NULL AND xml IS NOT NULL))
);

-- Periods never overlap.
ALTER TABLE vat_returns ADD CONSTRAINT vat_returns_no_overlap
    EXCLUDE USING gist (daterange(period_start, period_end, '[]') WITH &&);

ALTER TABLE invoicing_settings
    ADD COLUMN vat_period varchar(10) NOT NULL DEFAULT 'quarter' CHECK (vat_period IN ('month', 'quarter')),
    ADD COLUMN vat_settlement_payable_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN vat_settlement_recoverable_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN vat_locked_until date;

ALTER TABLE taxes
    ADD COLUMN supply_kind varchar(20) CHECK (supply_kind IN ('goods', 'services', 'triangular'));

-- A closed return never changes and is never deleted.
CREATE OR REPLACE FUNCTION vat_returns_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF OLD.status = 'closed' THEN
        RAISE EXCEPTION 'closed VAT return % cannot be changed or deleted', OLD.id
            USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    NEW.updated_at = clock_timestamp();
    RETURN NEW;
END;
$$;

CREATE TRIGGER vat_returns_guard
    BEFORE UPDATE OR DELETE ON vat_returns
    FOR EACH ROW EXECUTE FUNCTION vat_returns_guard();

-- Nothing is posted with a date in a closed VAT period. SQLSTATE OBV01 is
-- turned into a translated message by the server.
CREATE OR REPLACE FUNCTION accounting_entries_vat_lock() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    locked_until date;
BEGIN
    IF NEW.status = 'posted' AND OLD.status IS DISTINCT FROM 'posted' THEN
        SELECT vat_locked_until INTO locked_until FROM invoicing_settings ORDER BY id LIMIT 1;
        IF locked_until IS NOT NULL AND NEW.entry_date <= locked_until THEN
            RAISE EXCEPTION 'the VAT period of % is closed (locked until %)', NEW.entry_date, locked_until
                USING ERRCODE = 'OBV01';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounting_entries_vat_lock
    BEFORE UPDATE ON accounting_entries
    FOR EACH ROW EXECUTE FUNCTION accounting_entries_vat_lock();

-- Grid amounts are written once: added while the period is open, never
-- changed or removed once their entry is posted.
CREATE OR REPLACE FUNCTION accounting_line_vat_grids_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
DECLARE
    entry_status varchar(20);
    entry_date   date;
    locked_until date;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT e.status, e.entry_date INTO entry_status, entry_date
        FROM accounting_entry_lines l JOIN accounting_entries e ON e.id = l.entry_id
        WHERE l.id = NEW.line_id;
        SELECT vat_locked_until INTO locked_until FROM invoicing_settings ORDER BY id LIMIT 1;
        IF locked_until IS NOT NULL AND entry_date <= locked_until THEN
            RAISE EXCEPTION 'the VAT period of % is closed (locked until %)', entry_date, locked_until
                USING ERRCODE = 'OBV01';
        END IF;
        RETURN NEW;
    END IF;
    IF EXISTS (SELECT 1 FROM accounting_entry_lines l JOIN accounting_entries e ON e.id = l.entry_id
               WHERE l.id = OLD.line_id AND e.status = 'posted') THEN
        RAISE EXCEPTION 'VAT grids of a posted entry cannot change' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounting_line_vat_grids_guard
    BEFORE INSERT OR UPDATE OR DELETE ON accounting_line_vat_grids
    FOR EACH ROW EXECUTE FUNCTION accounting_line_vat_grids_guard();

-- The VAT current accounts of Belgian practice (4112 VAT to recover, 4512
-- VAT to pay) for the settlement entry, added where the chart has 411 and
-- 451, and set as the default settlement accounts.
INSERT INTO accounting_accounts (code, name, created_by_id)
SELECT v.code, v.name, u.id
FROM (VALUES ('4112', '411', 'Terug te vorderen btw: rekening-courant btw'),
             ('4512', '451', 'Te betalen btw: rekening-courant btw')) AS v(code, parent, name)
JOIN accounting_accounts p ON p.code = v.parent
CROSS JOIN LATERAL (SELECT id FROM users ORDER BY created_at, id LIMIT 1) u
WHERE NOT EXISTS (SELECT 1 FROM accounting_accounts a WHERE a.code = v.code);

UPDATE invoicing_settings SET
    vat_settlement_recoverable_account_id =
        (SELECT id FROM accounting_accounts WHERE code = '4112' AND allows_posting AND is_active),
    vat_settlement_payable_account_id =
        (SELECT id FROM accounting_accounts WHERE code = '4512' AND allows_posting AND is_active);

CREATE INDEX idx_accounting_entry_lines_customer ON accounting_entry_lines (customer_id)
    WHERE customer_id IS NOT NULL;
