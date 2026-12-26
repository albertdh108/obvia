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


-- Only the TRUNCATE guards go; no row is touched.
DROP TRIGGER IF EXISTS followup_events_retention ON followup_events;
DROP TRIGGER IF EXISTS payment_events_retention ON payment_events;
DROP TRIGGER IF EXISTS vat_returns_retention ON vat_returns;
DROP TRIGGER IF EXISTS purchase_invoice_attachments_retention ON purchase_invoice_attachments;
DROP TRIGGER IF EXISTS purchase_invoice_lines_retention ON purchase_invoice_lines;
DROP TRIGGER IF EXISTS purchase_invoices_retention ON purchase_invoices;
DROP TRIGGER IF EXISTS invoice_lines_retention ON invoice_lines;
DROP TRIGGER IF EXISTS invoices_retention ON invoices;
DROP TRIGGER IF EXISTS accounting_fiscal_years_retention ON accounting_fiscal_years;
DROP TRIGGER IF EXISTS accounting_entry_lines_retention ON accounting_entry_lines;
DROP TRIGGER IF EXISTS accounting_entries_retention ON accounting_entries;
DROP FUNCTION IF EXISTS retention_no_truncate();
