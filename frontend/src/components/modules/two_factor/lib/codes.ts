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

/** The text file of the recovery codes: a title, a note, one code a line. */
export function recoveryCodesText(
    codes: string[],
    title: string,
    note: string,
): string {
    return [title, note, "", ...codes, ""].join("\n");
}

/** Offers the recovery codes as a text file to save. */
export function downloadRecoveryCodes(text: string, fileName: string) {
    const blob = new Blob([text], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = fileName;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
}

/** The setup key in groups of four, easier to type. */
export function groupedKey(secret: string): string {
    return secret.replace(/(.{4})(?=.)/g, "$1 ");
}
