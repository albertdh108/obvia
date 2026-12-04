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

UPDATE peppol_documents SET status = 'queued' WHERE status = 'sending';
ALTER TABLE peppol_documents DROP CONSTRAINT IF EXISTS peppol_documents_status_check;
ALTER TABLE peppol_documents DROP CONSTRAINT IF EXISTS peppol_documents_out_status_check;
ALTER TABLE peppol_documents ADD CONSTRAINT peppol_documents_status_check
    CHECK (status IN ('queued', 'sent', 'delivered', 'failed', 'received', 'imported'));
ALTER TABLE peppol_documents ADD CONSTRAINT peppol_documents_out_status_check
    CHECK (direction = 'in' OR status IN ('queued', 'sent', 'delivered', 'failed'));
DROP INDEX IF EXISTS peppol_documents_open;
CREATE INDEX peppol_documents_open
    ON peppol_documents (status)
    WHERE status IN ('queued', 'sent', 'received');
