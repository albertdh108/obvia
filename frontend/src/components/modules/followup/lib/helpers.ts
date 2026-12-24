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

import type {
    Credit,
    CustomerFollowup,
    FollowupStatus,
    HistoryEntry,
    Level,
} from "./schemas";

export const LANGUAGES = ["nl", "fr", "en", "hu"] as const;

/** A text of a level in `lang`, else Dutch, English, French, Hungarian. */
export function textIn(texts: Record<string, string>, lang: string): string {
    for (const key of [lang, "nl", "en", "fr", "hu"]) {
        const text = texts[key];
        if (text !== undefined && text.trim() !== "") return text;
    }
    return "";
}

export function levelName(level: Level, lang: string): string {
    return textIn(level.names, lang) || String(level.sequence);
}

/** Badge colour per status: the ones to act on stand out. */
export function statusVariant(
    status: FollowupStatus,
): "destructive" | "secondary" | "outline" {
    if (status === "action") return "destructive";
    if (status === "overdue") return "secondary";
    return "outline";
}

/** The rows in the order of the Odoo list: to act on first, oldest first. */
export function sortOverview(rows: CustomerFollowup[]): CustomerFollowup[] {
    const order: Record<FollowupStatus, number> = {
        action: 0,
        overdue: 1,
        excluded: 2,
        none: 3,
    };
    return [...rows].sort(
        (a, b) =>
            order[a.status] - order[b.status] ||
            (a.oldest_due_date ?? "").localeCompare(b.oldest_due_date ?? "") ||
            a.customer_name.localeCompare(b.customer_name),
    );
}

export const CREDIT_KINDS = [
    "invoice",
    "payment",
    "opening_item",
    "other",
] as const;

/** The kind of a credit for its label; unknown kinds are "other". */
export function creditKind(credit: Credit): (typeof CREDIT_KINDS)[number] {
    return (CREDIT_KINDS as readonly string[]).includes(credit.kind)
        ? (credit.kind as (typeof CREDIT_KINDS)[number])
        : "other";
}

/** An e-mail whose outcome is unknown: it stayed `sending`. */
export function hasUnknownMail(history: HistoryEntry[]): boolean {
    return history.some(
        (entry) => entry.kind === "communication" && entry.status === "sending",
    );
}

/** Why the automatic follow-up skipped the customer, when known. */
export function skipReason(entry: HistoryEntry): "no_email" | "credit" | null {
    if (entry.kind !== "event" || entry.what !== "auto_skipped") return null;
    const detail = entry.detail as { reason?: unknown } | null;
    const reason = detail?.reason;
    return reason === "no_email" || reason === "credit" ? reason : null;
}
