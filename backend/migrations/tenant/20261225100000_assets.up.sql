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

-- Fixed assets (docs/assets.md). The flow and the names follow Odoo 18
-- Accounting > Assets (public documentation only: asset models, the
-- depreciation board, Draft, Running, Paused, Closed, sell or dispose,
-- modify); the logic follows OCA account_asset_management (AGPL-3.0),
-- rebuilt here. Belgian rules come from the country pack. No existing
-- table changes; nothing is filled in for existing companies.

CREATE TABLE asset_settings (
    id                boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- Purchase lines below this amount (net) on an asset account become
    -- no asset: small items are expensed (0: off).
    expense_threshold numeric(15, 2) NOT NULL DEFAULT 0 CHECK (expense_threshold >= 0),
    -- The job posts the depreciation entries that are due.
    auto_post         boolean        NOT NULL DEFAULT true,
    journal_id        uuid REFERENCES accounting_journals (id),
    gain_account_id   uuid REFERENCES accounting_accounts (id),
    loss_account_id   uuid REFERENCES accounting_accounts (id),
    updated_at        timestamptz    NOT NULL DEFAULT now()
);
INSERT INTO asset_settings DEFAULT VALUES;

CREATE TABLE asset_models (
    id                      uuid PRIMARY KEY      DEFAULT uuidv7(),
    name                    varchar(255) NOT NULL,
    -- linear, degressive, degressive_then_linear (Odoo's names).
    method                  varchar(30)  NOT NULL DEFAULT 'linear'
        CHECK (method IN ('linear', 'degressive', 'degressive_then_linear')),
    -- The duration: method_number periods of method_period months.
    method_number           integer      NOT NULL CHECK (method_number BETWEEN 1 AND 1200),
    method_period           integer      NOT NULL DEFAULT 12 CHECK (method_period IN (1, 12)),
    degressive_factor       numeric(6, 4) NOT NULL DEFAULT 0 CHECK (degressive_factor >= 0 AND degressive_factor < 1),
    -- none: whole first period; daily: prorata temporis per day.
    prorata                 varchar(20)  NOT NULL DEFAULT 'daily' CHECK (prorata IN ('none', 'daily')),
    asset_account_id        uuid         NOT NULL REFERENCES accounting_accounts (id),
    depreciation_account_id uuid         NOT NULL REFERENCES accounting_accounts (id),
    expense_account_id      uuid         NOT NULL REFERENCES accounting_accounts (id),
    journal_id              uuid REFERENCES accounting_journals (id),
    -- Purchase lines on the asset account become draft assets.
    auto_create             boolean      NOT NULL DEFAULT false,
    active                  boolean      NOT NULL DEFAULT true,
    created_by_id           uuid         NOT NULL REFERENCES users (id),
    created_at              timestamptz  NOT NULL DEFAULT now(),
    updated_at              timestamptz  NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX asset_models_name ON asset_models (lower(name));
CREATE TRIGGER update_updated_at_on_asset_models_table
    BEFORE UPDATE ON asset_models
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

CREATE TABLE assets (
    id                       uuid PRIMARY KEY        DEFAULT uuidv7(),
    name                     varchar(255)   NOT NULL,
    model_id                 uuid REFERENCES asset_models (id),
    -- draft, open (Running), paused, close (Closed), cancelled.
    status                   varchar(20)    NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'open', 'paused', 'close', 'cancelled')),
    -- How a closed asset left: sold or disposed; empty: fully depreciated.
    disposal                 varchar(20) CHECK (disposal IN ('sold', 'disposed')),
    acquisition_date         date           NOT NULL,
    -- The first day of depreciation (Odoo: prorata date).
    prorata_date             date           NOT NULL,
    -- The last day of depreciation, set at confirmation.
    end_date                 date,
    original_value           numeric(15, 2) NOT NULL CHECK (original_value > 0),
    salvage_value            numeric(15, 2) NOT NULL DEFAULT 0 CHECK (salvage_value >= 0),
    -- Depreciation booked before Obvia (OCA: depreciation lines marked as
    -- booked in an earlier software), up to and including
    -- depreciated_until: the board starts the day after.
    already_depreciated      numeric(15, 2) NOT NULL DEFAULT 0 CHECK (already_depreciated >= 0),
    depreciated_until        date,
    method                   varchar(30)    NOT NULL
        CHECK (method IN ('linear', 'degressive', 'degressive_then_linear')),
    method_number            integer        NOT NULL CHECK (method_number BETWEEN 1 AND 1200),
    method_period            integer        NOT NULL CHECK (method_period IN (1, 12)),
    degressive_factor        numeric(6, 4)  NOT NULL DEFAULT 0,
    prorata                  varchar(20)    NOT NULL CHECK (prorata IN ('none', 'daily')),
    asset_account_id         uuid           NOT NULL REFERENCES accounting_accounts (id),
    depreciation_account_id  uuid           NOT NULL REFERENCES accounting_accounts (id),
    expense_account_id       uuid           NOT NULL REFERENCES accounting_accounts (id),
    journal_id               uuid REFERENCES accounting_journals (id),
    purchase_invoice_id      uuid REFERENCES purchase_invoices (id),
    purchase_invoice_line_id uuid UNIQUE REFERENCES purchase_invoice_lines (id),
    paused_on                date,
    -- Depreciation goes on from this day after a pause.
    resumed_on               date,
    -- The days of all pauses: the end date moves by them.
    paused_days              integer        NOT NULL DEFAULT 0 CHECK (paused_days >= 0),
    disposal_date            date,
    sale_amount              numeric(15, 2),
    sale_account_id          uuid REFERENCES accounting_accounts (id),
    sale_invoice_id          uuid REFERENCES invoices (id),
    disposal_entry_id        uuid REFERENCES accounting_entries (id),
    note                     text           NOT NULL DEFAULT '',
    created_by_id            uuid           NOT NULL REFERENCES users (id),
    created_at               timestamptz    NOT NULL DEFAULT now(),
    updated_at               timestamptz    NOT NULL DEFAULT now(),
    CHECK (salvage_value + already_depreciated <= original_value),
    CHECK (already_depreciated = 0 OR depreciated_until IS NOT NULL),
    CHECK ((status = 'draft' OR status = 'cancelled') OR end_date IS NOT NULL),
    CHECK ((disposal IS NOT NULL) = (disposal_date IS NOT NULL)),
    CHECK (disposal IS NULL OR status = 'close')
);
CREATE INDEX assets_status ON assets (status);
CREATE TRIGGER update_updated_at_on_assets_table
    BEFORE UPDATE ON assets
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

-- The depreciation board: posted lines stay, the others are computed
-- again when the asset changes.
CREATE TABLE asset_depreciation_lines (
    id         uuid PRIMARY KEY        DEFAULT uuidv7(),
    asset_id   uuid           NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    line_no    integer        NOT NULL,
    -- The first and last day of the period of the line.
    period_start date         NOT NULL,
    line_date  date           NOT NULL,
    amount     numeric(15, 2) NOT NULL,
    -- depreciation: a line of the board; decrease: a lower value by Modify.
    kind       varchar(20)    NOT NULL DEFAULT 'depreciation' CHECK (kind IN ('depreciation', 'decrease')),
    entry_id   uuid UNIQUE REFERENCES accounting_entries (id),
    posted_at  timestamptz,
    CHECK ((entry_id IS NULL) = (posted_at IS NULL)),
    CHECK (period_start <= line_date),
    CONSTRAINT asset_depreciation_lines_no UNIQUE (asset_id, line_no) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX asset_depreciation_lines_due ON asset_depreciation_lines (line_date) WHERE entry_id IS NULL;

CREATE OR REPLACE FUNCTION asset_depreciation_lines_guard() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF OLD.entry_id IS NOT NULL AND (TG_OP = 'DELETE' OR NEW.amount <> OLD.amount
        OR NEW.line_date <> OLD.line_date OR NEW.entry_id IS DISTINCT FROM OLD.entry_id) THEN
        RAISE EXCEPTION 'a posted depreciation line does not change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
CREATE TRIGGER asset_depreciation_lines_guard
    BEFORE UPDATE OR DELETE ON asset_depreciation_lines
    FOR EACH ROW EXECUTE FUNCTION asset_depreciation_lines_guard();

-- What changed an asset after confirmation: modify (value, duration),
-- pause, resume.
CREATE TABLE asset_modifications (
    id            uuid PRIMARY KEY        DEFAULT uuidv7(),
    asset_id      uuid           NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    modify_date   date           NOT NULL,
    kind          varchar(20)    NOT NULL CHECK (kind IN ('modify', 'pause', 'resume')),
    old_value     numeric(15, 2),
    new_value     numeric(15, 2),
    old_end_date  date,
    new_end_date  date,
    -- The rise of the gross value (an increase by Modify), for the register.
    gross_increase numeric(15, 2) NOT NULL DEFAULT 0,
    entry_id      uuid REFERENCES accounting_entries (id),
    note          text           NOT NULL DEFAULT '',
    created_by_id uuid           NOT NULL REFERENCES users (id),
    created_at    timestamptz    NOT NULL DEFAULT now()
);

-- Purchase lines that are not to become an asset: dismissed by a user, or
-- the line of a draft asset that was deleted (the automatic creation does
-- not make it again).
CREATE TABLE asset_purchase_dismissals (
    purchase_invoice_line_id uuid PRIMARY KEY REFERENCES purchase_invoice_lines (id) ON DELETE CASCADE,
    dismissed_by_id          uuid        NOT NULL REFERENCES users (id),
    dismissed_at             timestamptz NOT NULL DEFAULT now()
);

-- Depreciation, Modify and Sell or Dispose entries carry no VAT (a sale
-- keeps its VAT on the sales invoice): they keep their date in a closed
-- VAT period, as the year-end entries do; an open fiscal year is still
-- needed.
ALTER TABLE accounting_entries DROP CONSTRAINT accounting_entries_kind_check;
ALTER TABLE accounting_entries ADD CONSTRAINT accounting_entries_kind_check
    CHECK (kind IN ('allocation', 'opening', 'opening_balance', 'stock_closing', 'stock_valuation', 'asset'));
