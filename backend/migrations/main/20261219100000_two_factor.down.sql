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

-- Fails while instance_audit holds a two_factor_reset (append-only).
-- The encrypted secrets go: without a plain one the second factor is off.
UPDATE users SET is_mfa_enabled = false WHERE is_mfa_enabled AND mfa_secret IS NULL;
ALTER TABLE instance_audit DROP CONSTRAINT instance_audit_event_check;
ALTER TABLE instance_audit ADD CONSTRAINT instance_audit_event_check CHECK (event IN
    ('instance_admin_granted', 'instance_admin_revoked', 'recovery_grant'));
DROP TABLE mfa_recovery_codes;
ALTER TABLE users
    DROP COLUMN mfa_secret_enc,
    DROP COLUMN mfa_pending_secret_enc,
    DROP COLUMN mfa_last_step,
    DROP COLUMN mfa_failures,
    DROP COLUMN mfa_locked_until,
    DROP COLUMN mfa_required_at;
