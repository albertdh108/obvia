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

DROP TRIGGER IF EXISTS taxes_vat_facts_guard ON taxes;
DROP FUNCTION IF EXISTS taxes_vat_facts_guard();
DROP FUNCTION IF EXISTS tax_vat_facts_fixed(uuid);
DROP TABLE IF EXISTS import_declaration_purchase_invoices;
DROP TABLE IF EXISTS import_declarations;
DROP FUNCTION IF EXISTS import_declaration_links_guard();
DROP FUNCTION IF EXISTS import_declarations_guard();
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS import_vat_deferral;
ALTER TABLE invoice_lines DROP COLUMN IF EXISTS margin_purchase;
ALTER TABLE invoice_lines DROP COLUMN IF EXISTS margin_base;
ALTER TABLE invoice_lines DROP COLUMN IF EXISTS margin_vat;
ALTER TABLE invoice_lines DROP COLUMN IF EXISTS purchase_price;
ALTER TABLE sales_order_lines DROP COLUMN IF EXISTS purchase_price;
ALTER TABLE quote_lines DROP COLUMN IF EXISTS purchase_price;
ALTER TABLE taxes DROP CONSTRAINT IF EXISTS taxes_rate_country_code_tax_category_supply_kind_deleted_at_key;
UPDATE taxes SET supply_kind = NULL WHERE supply_kind IN ('immovable_works', 'margin');
ALTER TABLE taxes ADD CONSTRAINT taxes_rate_country_code_tax_category_deleted_at_key
    UNIQUE NULLS NOT DISTINCT (rate, country_code, tax_category, deleted_at);
ALTER TABLE taxes DROP CONSTRAINT IF EXISTS taxes_supply_kind_check;
ALTER TABLE taxes ADD CONSTRAINT taxes_supply_kind_check
    CHECK (supply_kind IN ('goods', 'services', 'triangular', 'exempt_other'));
