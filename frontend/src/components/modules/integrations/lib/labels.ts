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

import type { TFunction } from "i18next";
import { scopeParts } from "./service";

/** "Klanten en leveranciers: Bekijken" for `contacts:view`. */
export function scopeLabel(t: TFunction, scope: string): string {
    const { module, action } = scopeParts(scope);
    return `${t(`access.modules.${module}`, { defaultValue: module })}: ${t(
        `access.actions.${action}`,
        { defaultValue: action },
    )}`;
}

/** The label of an event (`invoice.finalized`). */
export function eventName(t: TFunction, event: string): string {
    return t(`integrations.event_names.${event.replace(".", "_")}`, {
        defaultValue: event,
    });
}

/** "12.4 MB" */
export function size(bytes: number | null | undefined): string {
    if (bytes === null || bytes === undefined) return "";
    if (bytes < 1024 * 1024)
        return `${Math.max(1, Math.round(bytes / 1024))} kB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
