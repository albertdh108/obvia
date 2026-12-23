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

-- The stock movements of validated delivery notes stay (reference_type
-- 'delivery_notes'): the stock they changed is real. Only the numbering
-- of the two documents goes.
DELETE FROM document_counters WHERE document_type IN ('sales_order', 'delivery_note');
DROP VIEW sales_order_line_quantities;
DROP TABLE delivery_note_lines;
DROP TABLE delivery_notes;
DROP FUNCTION delivery_note_lines_guard();
DROP FUNCTION delivery_notes_guard();
ALTER TABLE invoice_lines DROP COLUMN sales_order_line_id;
ALTER TABLE invoices DROP COLUMN sales_order_id;
DROP TABLE sales_order_lines;
DROP TABLE sales_orders;
DROP FUNCTION sales_order_lines_guard();
DROP FUNCTION sales_orders_guard();
