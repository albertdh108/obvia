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

-- Peppol: deleting the draft purchase invoice made of a received document
-- puts the document back in the Peppol inbox.

CREATE FUNCTION peppol_documents_unlink_purchase() RETURNS trigger AS $$
BEGIN
    UPDATE peppol_documents
    SET status = 'received', purchase_invoice_id = NULL, updated_at = now()
    WHERE purchase_invoice_id = OLD.id;
    RETURN OLD;
END
$$ LANGUAGE plpgsql;

CREATE TRIGGER peppol_documents_unlink_purchase
    BEFORE DELETE ON purchase_invoices
    FOR EACH ROW EXECUTE FUNCTION peppol_documents_unlink_purchase();

-- Drafts deleted before this trigger existed.
UPDATE peppol_documents SET status = 'received', updated_at = now()
WHERE direction = 'in' AND status = 'imported' AND purchase_invoice_id IS NULL;
