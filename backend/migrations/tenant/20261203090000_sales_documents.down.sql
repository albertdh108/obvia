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

DROP TABLE invoice_lines;
DROP TABLE quote_lines;
DROP TABLE invoices;
DROP TABLE quotes;
DROP FUNCTION invoices_guard();
DROP FUNCTION invoice_lines_guard();
DROP FUNCTION quote_lines_guard();
DROP FUNCTION quotes_guard();
ALTER TABLE taxes DROP COLUMN account_id;
ALTER TABLE products DROP COLUMN revenue_account_id;
ALTER TABLE products DROP COLUMN default_tax_id;
ALTER TABLE products DROP COLUMN sale_price;
ALTER TABLE customers DROP COLUMN payment_days;
ALTER TABLE customers DROP COLUMN language;
DROP TABLE invoicing_settings;
