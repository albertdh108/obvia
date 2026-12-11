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

import type { ListItem } from "./schemas";

const LABEL_LANGUAGES = ["nl", "fr", "en", "de"];

/** The label of a list item in the interface language (English otherwise). */
export function listLabel(item: ListItem, language: string): string {
    const code = language.slice(0, 2);
    const lang = LABEL_LANGUAGES.includes(code) ? code : "en";
    return item.label[lang] ?? item.label.en ?? item.code;
}

/** The key of a rubric typed in: `current.9087`, `previous.9087`. */
export const cellKey = (period: string, code: string) => `${period}.${code}`;

/** Splits the rubrics typed in into this year and last year. */
export function splitValues(values: Record<string, string>) {
    const current: Record<string, string> = {};
    const previous: Record<string, string> = {};
    for (const [key, value] of Object.entries(values)) {
        const [period, code] = [
            key.slice(0, key.indexOf(".")),
            key.slice(key.indexOf(".") + 1),
        ];
        if (period === "current") current[code] = value;
        else if (period === "previous") previous[code] = value;
    }
    return { current, previous };
}
