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

const q = encodeURIComponent;

/** The path of the XAF file of a fiscal year, or of a period of it. */
export function xafPath(
    fiscal_year_id: string,
    period_start = "",
    period_end = "",
): string {
    const period =
        (period_start ? `&period_start=${q(period_start)}` : "") +
        (period_end ? `&period_end=${q(period_end)}` : "");
    return `/api/audit_file/xaf?fiscal_year_id=${q(fiscal_year_id)}${period}`;
}
