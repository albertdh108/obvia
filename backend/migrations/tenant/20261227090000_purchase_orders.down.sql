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

-- The stock movements of validated receipts and returns stay (reference
-- 'purchase_receipts'): the stock they changed is real. So do the price
-- difference layers and entries; only their link to the bill lines goes.
DELETE FROM company_modules WHERE module = 'purchase_orders';
DELETE FROM document_counters WHERE document_type IN ('purchase_order', 'purchase_receipt', 'purchase_return');
DROP VIEW purchase_order_line_quantities;
DROP TABLE purchase_price_match_closed;
DROP TABLE purchase_price_difference_failures;
DROP TABLE purchase_price_differences;
ALTER TABLE purchase_invoice_lines DROP COLUMN purchase_order_line_id;
ALTER TABLE purchase_invoices DROP COLUMN purchase_order_id;
DROP TABLE purchase_receipt_lines;
DROP TABLE purchase_receipts;
DROP FUNCTION purchase_receipt_lines_guard();
DROP FUNCTION purchase_receipts_guard();
DROP TABLE purchase_supplier_prices;
DROP TABLE purchase_order_lines;
DROP TABLE purchase_orders;
DROP FUNCTION purchase_order_lines_guard();
DROP FUNCTION purchase_orders_guard();
DROP TABLE purchase_settings;
ALTER TABLE inventory_movements DROP COLUMN total_price;
ALTER TABLE inventory_movements ALTER COLUMN unit_price TYPE numeric(15, 2);
ALTER TABLE inventory_movements ADD COLUMN total_price numeric(15, 2) GENERATED ALWAYS AS (
    CASE WHEN unit_price IS NOT NULL THEN unit_price * abs(quantity) END) STORED;
