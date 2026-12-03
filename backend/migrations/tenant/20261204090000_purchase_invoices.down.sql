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

DROP TABLE purchase_invoice_attachments;
DROP TABLE purchase_invoice_lines;
DROP TABLE purchase_invoices;
DROP FUNCTION purchase_invoice_children_guard();
DROP FUNCTION purchase_invoices_guard();
DELETE FROM document_counters WHERE document_type = 'purchase_invoice';

ALTER TABLE invoicing_settings
    DROP COLUMN purchase_journal_id,
    DROP COLUMN payable_account_id,
    DROP COLUMN deductible_vat_account_id;

ALTER TABLE customers
    DROP COLUMN is_customer,
    DROP COLUMN is_supplier,
    DROP COLUMN iban,
    DROP COLUMN bic,
    DROP COLUMN expense_account_id;
