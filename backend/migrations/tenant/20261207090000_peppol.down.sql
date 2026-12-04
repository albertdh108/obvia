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

DROP TABLE IF EXISTS peppol_documents;
ALTER TABLE taxes DROP COLUMN IF EXISTS exemption_reason_code;
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS default_expense_account_id;
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS peppol_verification_url;
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS peppol_company_ref;
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS peppol_provider;
ALTER TABLE invoicing_settings DROP COLUMN IF EXISTS peppol_enabled;
ALTER TABLE customers DROP COLUMN IF EXISTS peppol_checked_at;
ALTER TABLE customers DROP COLUMN IF EXISTS on_peppol;
ALTER TABLE customers DROP COLUMN IF EXISTS peppol_id;
