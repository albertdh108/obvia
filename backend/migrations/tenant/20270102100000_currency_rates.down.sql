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

-- The module's own tables go; the documents keep their currency and rate
-- (core migration 20270102090000). The rate history stays, with the
-- trigger that keeps it: audit rows are never deleted.
DELETE FROM company_modules WHERE module = 'currency';
DROP TABLE currency_settings;
DROP TRIGGER currency_rate_history_log ON currency_rates;
DROP FUNCTION currency_rate_history_log();
DROP TABLE currency_rates;
DROP TABLE company_currencies;
