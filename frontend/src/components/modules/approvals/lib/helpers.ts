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

import type { Approval } from "./api";

/** The pages of the approvals. */
export const APPROVALS_ROUTE = "/jovahagyas";

/** The tabs of the list, as the server filters them. */
export const FILTERS = [
    "pending",
    "approved",
    "rejected",
    "expired",
    "all",
] as const;
export type Filter = (typeof FILTERS)[number];

export function filterOf(value: string | null): Filter {
    return (FILTERS as readonly string[]).includes(value ?? "")
        ? (value as Filter)
        : "pending";
}

/** The statuses of a request (docs/approvals.md). */
export const STATUSES = [
    "pending",
    "executing",
    "executed",
    "failed",
    "rejected",
    "expired",
    "cancelled",
    "unknown",
] as const;
export type Status = (typeof STATUSES)[number];

/** The text key of a status; an unknown (new) status reads as itself. */
export function statusKey(status: string): `approvals.status.${Status}` {
    return `approvals.status.${
        (STATUSES as readonly string[]).includes(status)
            ? (status as Status)
            : "unknown"
    }`;
}

export function statusVariant(
    status: string,
): "default" | "secondary" | "destructive" | "outline" {
    switch (status) {
        case "pending":
            return "secondary";
        case "executed":
            return "default";
        case "failed":
        case "unknown":
            return "destructive";
        default:
            return "outline";
    }
}

/** The reasons a request waits (docs/approvals.md). */
export const REASONS = ["policy", "amount", "integration"] as const;
export function reasonKey(
    reason: string,
): `approvals.reason.${(typeof REASONS)[number]}` {
    return `approvals.reason.${
        (REASONS as readonly string[]).includes(reason)
            ? (reason as (typeof REASONS)[number])
            : "policy"
    }`;
}

/**
 * The name of an operation (`POST /invoices/finalize` becomes
 * `invoices_finalize`), the key of its text.
 */
export function operationName(operation: string): string {
    const path = operation.split(" ")[1] ?? operation;
    return path.replace(/^\//, "").replaceAll("/", "_");
}

/** The parts of the summary shown, in this order, when present. */
export const SUMMARY_FIELDS = [
    "document",
    "number",
    "year",
    "contact",
    "name",
    "amount_net",
    "send_peppol",
] as const;
export type SummaryField = (typeof SUMMARY_FIELDS)[number];

/** The summary as label and text, without what is missing. */
export function summaryLines(
    summary: Record<string, unknown>,
): { field: SummaryField; value: string }[] {
    const lines: { field: SummaryField; value: string }[] = [];
    for (const field of SUMMARY_FIELDS) {
        const value = summary[field];
        if (value === undefined || value === null || value === "") continue;
        lines.push({
            field,
            value: typeof value === "string" ? value : JSON.stringify(value),
        });
    }
    return lines;
}

/**
 * Whether a person can still decide: pending and not past its expiry (the
 * server checks it again, and also the four eyes and the permission).
 */
export function canDecide(approval: Approval, now: Date): boolean {
    return approval.status === "pending" && new Date(approval.expires_at) > now;
}
