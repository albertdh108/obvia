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

-- Apps per company (ADR 0017, docs/modules.md): which modules the company
-- uses. A module without a row has the default of its manifest
-- (obvia::modules::CATALOGUE). Deactivating only sets active = false:
-- the module's own tables and rows are never deleted.
CREATE TABLE company_modules (
    module text PRIMARY KEY CHECK (module ~ '^[a-z][a-z0-9_]*$'),
    active boolean NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT now(),
    changed_by_id uuid
);

-- Every company that exists keeps every module, so nothing changes for
-- it. A new company runs this migration too; right after it the server
-- writes the default set (obvia::modules::repository::apply_defaults).
INSERT INTO company_modules (module, active) VALUES
    ('partner_reports', true),
    ('followup', true),
    ('payments', true),
    ('stock_valuation', true),
    ('assets', true),
    ('sales_orders', true),
    ('vat_regimes', true),
    ('peppol', true),
    ('be_intervat', true);
