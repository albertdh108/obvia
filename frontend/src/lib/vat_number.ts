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

/** Shows a VAT number readably: BE0123456749 becomes "BE 0123.456.749". */
export function formatVatNumber(vatNumber: string | null | undefined): string {
    if (!vatNumber) {
        return "";
    }
    const belgian = /^BE([01]\d{3})(\d{3})(\d{3})$/.exec(vatNumber);
    return belgian ? `BE ${belgian[1]}.${belgian[2]}.${belgian[3]}` : vatNumber;
}
