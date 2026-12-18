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

/** Where the login goes, with the history state for that page. */
export interface NextPage {
    path: string;
    state: unknown;
}

/**
 * Where the login goes: the page that sent the user here (the invitation
 * page passes `next` and its own state, e.g. the token, in the history
 * state, never in the address), else the dashboard. Only a path of this
 * app: one slash, no backslash (browsers read `/\host` as another site).
 */
export function nextPage(state: unknown): NextPage {
    const given =
        typeof state === "object" && state !== null
            ? (state as { next?: unknown; nextState?: unknown })
            : {};
    const next = given.next;
    return typeof next === "string" &&
        next.startsWith("/") &&
        !next.startsWith("//") &&
        !next.includes("\\")
        ? { path: next, state: given.nextState ?? null }
        : { path: "/vezerlopult", state: null };
}
