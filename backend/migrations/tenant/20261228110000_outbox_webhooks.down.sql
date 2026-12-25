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

DROP TRIGGER IF EXISTS outbox_inventory ON inventory;
DROP TRIGGER IF EXISTS outbox_customers ON customers;
DROP TRIGGER IF EXISTS outbox_batch_payments ON batch_payments;
DROP TRIGGER IF EXISTS outbox_purchase_invoices ON purchase_invoices;
DROP TRIGGER IF EXISTS outbox_purchase_receipts ON purchase_receipts;
DROP TRIGGER IF EXISTS outbox_purchase_orders ON purchase_orders;
DROP TRIGGER IF EXISTS outbox_delivery_notes ON delivery_notes;
DROP TRIGGER IF EXISTS outbox_sales_orders ON sales_orders;
DROP TRIGGER IF EXISTS outbox_bank_allocations ON bank_allocations;
DROP TRIGGER IF EXISTS outbox_invoices ON invoices;
DROP FUNCTION IF EXISTS outbox_inventory();
DROP FUNCTION IF EXISTS outbox_customers();
DROP FUNCTION IF EXISTS outbox_batch_payments();
DROP FUNCTION IF EXISTS outbox_purchase_invoices();
DROP FUNCTION IF EXISTS outbox_purchase_receipts();
DROP FUNCTION IF EXISTS outbox_purchase_orders();
DROP FUNCTION IF EXISTS outbox_delivery_notes();
DROP FUNCTION IF EXISTS outbox_sales_orders();
DROP FUNCTION IF EXISTS outbox_bank_allocations();
DROP FUNCTION IF EXISTS outbox_invoices();
DROP FUNCTION IF EXISTS outbox_invoice_paid(uuid);
DROP FUNCTION IF EXISTS outbox_emit(text, text, uuid, jsonb);
DROP TABLE IF EXISTS webhook_deliveries;
DROP TABLE IF EXISTS webhook_subscriptions;
DROP TABLE IF EXISTS outbox_events;
