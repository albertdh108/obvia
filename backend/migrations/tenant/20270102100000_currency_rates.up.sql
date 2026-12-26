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

-- The currency module (docs/currency.md, crate obvia-currency): the
-- currencies a company uses besides its own, their rates and the accounts
-- of exchange differences. Odoo: res.currency (active), res.currency.rate
-- and the settings "Automatic Currency Rates" and "Exchange Difference".

-- The currencies switched on for documents (Odoo: an active currency).
CREATE TABLE company_currencies (
    currency_code varchar(3) PRIMARY KEY REFERENCES currencies (code),
    created_at    timestamptz NOT NULL DEFAULT now(),
    created_by_id uuid REFERENCES users (id)
);

-- One rate a day per currency: units of the currency for one unit of the
-- company currency (1 EUR = 1.0850 USD), as the ECB quotes it.
CREATE TABLE currency_rates (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    currency_code varchar(3)     NOT NULL REFERENCES currencies (code),
    rate_date     date           NOT NULL,
    rate          numeric(30, 18) NOT NULL CHECK (rate > 0),
    source        text           NOT NULL CHECK (source IN ('manual', 'ecb')),
    created_by_id uuid REFERENCES users (id),
    created_at    timestamptz    NOT NULL DEFAULT now(),
    updated_at    timestamptz    NOT NULL DEFAULT now(),
    UNIQUE (currency_code, rate_date)
);

-- Every change of a rate stays (who, when, before and after): a document
-- keeps the rate it was made with, the history says where it came from.
-- Kept by the down migration as well (audit rows are never deleted).
CREATE TABLE IF NOT EXISTS currency_rate_history (
    id            uuid PRIMARY KEY DEFAULT uuidv7(),
    currency_code varchar(3)     NOT NULL,
    rate_date     date           NOT NULL,
    action        text           NOT NULL CHECK (action IN ('insert', 'update', 'delete')),
    old_rate      numeric(30, 18),
    new_rate      numeric(30, 18),
    source        text           NOT NULL,
    user_id       uuid,
    at            timestamptz    NOT NULL DEFAULT now()
);

CREATE OR REPLACE FUNCTION currency_rate_history_log() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'DELETE' THEN
        INSERT INTO currency_rate_history (currency_code, rate_date, action, old_rate, source, user_id)
        VALUES (OLD.currency_code, OLD.rate_date, 'delete', OLD.rate, OLD.source,
                nullif(current_setting('obvia.user_id', true), '')::uuid);
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.rate = OLD.rate AND NEW.source = OLD.source THEN
        RETURN NEW;
    END IF;
    INSERT INTO currency_rate_history (currency_code, rate_date, action, old_rate, new_rate, source, user_id)
    VALUES (NEW.currency_code, NEW.rate_date, lower(TG_OP),
            CASE WHEN TG_OP = 'UPDATE' THEN OLD.rate END, NEW.rate, NEW.source, NEW.created_by_id);
    RETURN NEW;
END
$$;

CREATE TRIGGER currency_rate_history_log
    AFTER INSERT OR UPDATE OR DELETE ON currency_rates
    FOR EACH ROW EXECUTE FUNCTION currency_rate_history_log();

CREATE OR REPLACE FUNCTION currency_rate_history_keep() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    RAISE EXCEPTION 'the rate history is kept' USING ERRCODE = 'check_violation';
END
$$;

CREATE OR REPLACE TRIGGER currency_rate_history_keep
    BEFORE UPDATE OR DELETE ON currency_rate_history
    FOR EACH ROW EXECUTE FUNCTION currency_rate_history_keep();

-- The settings: where rates come from, whether they are fetched every
-- day, the accounts of realised exchange differences and the last fetch.
CREATE TABLE currency_settings (
    id                 boolean PRIMARY KEY DEFAULT true CHECK (id),
    rate_source        text        NOT NULL DEFAULT 'manual' CHECK (rate_source IN ('manual', 'ecb')),
    auto_fetch         boolean     NOT NULL DEFAULT false,
    gain_account_id    uuid REFERENCES accounting_accounts (id),
    loss_account_id    uuid REFERENCES accounting_accounts (id),
    last_fetch_at      timestamptz,
    last_fetch_ok      boolean,
    last_fetch_message text        NOT NULL DEFAULT '',
    last_rate_date     date,
    updated_at         timestamptz NOT NULL DEFAULT now()
);

INSERT INTO currency_settings (id) VALUES (true);

-- The module (ADR 0017): active, as every module for the companies that
-- exist; without a second currency nothing changes.
INSERT INTO company_modules (module, active) VALUES ('currency', true)
ON CONFLICT (module) DO NOTHING;
