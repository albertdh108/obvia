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

DROP TABLE IF EXISTS followup_events;
DROP TABLE IF EXISTS followup_interest_lines;
DROP TABLE IF EXISTS followup_lines;
DROP TABLE IF EXISTS followup_communications;
DROP FUNCTION IF EXISTS followup_append_only();
DROP FUNCTION IF EXISTS followup_communication_status();
DROP FUNCTION IF EXISTS followup_line_void();
DROP TABLE IF EXISTS followup_blocked;
DROP TABLE IF EXISTS followup_partners;
DROP TABLE IF EXISTS followup_levels;
DROP TABLE IF EXISTS followup_settings;
