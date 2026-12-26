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


-- The break-glass delete of a company whose database does not exist
-- (`obvia_cli access delete-company-without-database`, docs/integrity.md,
-- "Retention"): logged in the instance audit.
ALTER TABLE instance_audit DROP CONSTRAINT instance_audit_event_check;
ALTER TABLE instance_audit ADD CONSTRAINT instance_audit_event_check CHECK (event IN
    ('instance_admin_granted', 'instance_admin_revoked', 'recovery_grant', 'two_factor_reset',
     'company_deleted_no_database'));
