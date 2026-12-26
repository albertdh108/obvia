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

import { z } from "zod";
import type { ParseKeys } from "i18next";
import { apiRequest } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import { paginatedSuccessResponseSchema, schemaGuard } from "@/lib/api/schemas";
import { encode_url_encoded_get_query } from "@/lib/get_query";

interface CountSource {
    api: string;
    page: string;
    /** The filter counted; the drafts when absent. */
    filter?: { filter_by: string; value: string };
    /** The link, when it is not the list filtered the same way. */
    link?: string;
}

/**
 * What the start page counts: list endpoint, list page and filter. The
 * orders to invoice and the deliveries ready to ship (decision 26) are
 * counted as the drafts.
 */
export const DRAFT_COUNTS = {
    sales: { api: "/api/invoices/list", page: "/szamla/lista" },
    orders: {
        api: "/api/sales_orders/list",
        page: "/szamlazando-rendeles",
        filter: { filter_by: "invoice_status", value: "to_invoice" },
        link: "/szamlazando-rendeles",
    },
    deliveries: {
        api: "/api/delivery_notes/list",
        page: "/szallitolevel/lista",
        filter: { filter_by: "agenda", value: "open" },
    },
    purchases: {
        api: "/api/purchase_invoices/list",
        page: "/bejovo-szamla/lista",
    },
    bank: { api: "/api/bank_statements/list", page: "/bankkivonat/lista" },
    purchase_to_approve: {
        api: "/api/purchase_orders/list",
        page: "/ajanlatkeres/lista",
        filter: { filter_by: "status", value: "to_approve" },
    },
    purchase_to_bill: {
        api: "/api/purchase_orders/list",
        page: "/szamlazando-beszerzes",
        filter: { filter_by: "billing_status", value: "to_bill" },
        link: "/szamlazando-beszerzes",
    },
    receipts: {
        api: "/api/purchase_receipts/list",
        page: "/bevetelezes/lista",
        filter: { filter_by: "agenda", value: "today" },
    },
} as const satisfies Record<string, CountSource>;

export type DraftKind = keyof typeof DRAFT_COUNTS;

const DRAFTS = { filter_by: "status", value: "draft" };

function filterOf(kind: DraftKind): { filter_by: string; value: string } {
    const source: CountSource = DRAFT_COUNTS[kind];
    return source.filter ?? DRAFTS;
}

/** The filter on drafts, for the count and for the link to the list. */
export function draftQuery(limit?: number, kind?: DraftKind): string {
    return encode_url_encoded_get_query({
        ...(limit === undefined ? {} : { paging: { page: 1, limit } }),
        filtering: kind === undefined ? DRAFTS : filterOf(kind),
    });
}

/** Where a count line leads. */
export function countLink(kind: DraftKind): string {
    const source: CountSource = DRAFT_COUNTS[kind];
    return source.link ?? `${source.page}?q=${draftQuery(undefined, kind)}`;
}

const isCountResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(z.unknown())),
);

/** The number of drafts: the total of a one-row page of the filtered list. */
export const countDrafts = createApiThunk(
    "dashboard/countDrafts",
    (args: { kind: DraftKind }, token, signal) =>
        apiRequest(
            `${DRAFT_COUNTS[args.kind].api}?q=${draftQuery(1, args.kind)}`,
            {
                token,
                signal,
                guard: isCountResponse,
            },
        ),
);

export interface VatReturnPeriod {
    id: string;
    period_start: string;
    period_end: string;
    status: string;
}

export interface VatDue {
    from: string;
    to: string;
    due: string;
    overdue: boolean;
    /** The draft return of the period, if made. */
    id: string | null;
}

function parse(date: string): Date {
    const [year, month, day] = date.slice(0, 10).split("-").map(Number);
    return new Date(Date.UTC(year, month - 1, day));
}

function iso(date: Date): string {
    return date.toISOString().slice(0, 10);
}

function addDays(date: string, days: number): string {
    const result = parse(date);
    result.setUTCDate(result.getUTCDate() + days);
    return iso(result);
}

/** The last day of the period of `months` months starting on `start`. */
function periodEnd(start: string, months: number): string {
    const date = parse(start);
    return iso(
        new Date(
            Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + months, 0),
        ),
    );
}

function monthsOf(period: VatReturnPeriod): number {
    const start = parse(period.period_start);
    const end = parse(period.period_end);
    return (
        (end.getUTCFullYear() - start.getUTCFullYear()) * 12 +
        end.getUTCMonth() -
        start.getUTCMonth() +
        1
    );
}

/**
 * The next VAT return due: the oldest draft, else the period after the
 * last closed return, as long as that one. `dueDays` is the pack's rule
 * (days after the period end); without a rule or a return: none.
 */
export function nextVatReturn(
    returns: VatReturnPeriod[],
    dueDays: number | null | undefined,
    today: string,
): VatDue | null {
    if (dueDays === null || dueDays === undefined) return null;
    const byStart = [...returns].sort((a, b) =>
        a.period_start.localeCompare(b.period_start),
    );
    const draft = byStart.find((period) => period.status === "draft");
    let period: { from: string; to: string; id: string | null };
    if (draft !== undefined) {
        period = {
            from: draft.period_start,
            to: draft.period_end,
            id: draft.id,
        };
    } else {
        const last = byStart[byStart.length - 1];
        if (last === undefined) return null;
        const from = addDays(last.period_end, 1);
        period = { from, to: periodEnd(from, monthsOf(last)), id: null };
    }
    const due = addDays(period.to, dueDays);
    return { ...period, due, overdue: due < today };
}

export interface TodoLine {
    key: string;
    to: string;
    text: ParseKeys;
    values: Record<string, string | number>;
    urgent?: boolean;
}

export interface TodoFacts {
    drafts: Partial<Record<DraftKind, number>>;
    vat: VatDue | null;
    transitional: number;
    /** Requests of integrations waiting for a person (approvals:view,
     * docs/approvals.md). */
    approvalsPending?: number;
    /** Batch payments waiting for approval (only with payments:approve). */
    batchesToApprove?: number;
    /** Customers a follow-up is due for (only with followup:view). */
    followupDue?: number;
    /** Assets to confirm and depreciation lines due (assets:view). */
    assets?: { toConfirm: number; dueLines: number };
    /** Stock movements not valued and layers waiting (stock_valuation:view). */
    stockValuation?: { pending: number; waiting: number; failed: number };
    /** Bill lines whose price difference could not be booked
     * (purchase_orders:view). */
    priceDifferences?: number;
}

const DRAFT_TEXTS: Record<DraftKind, ParseKeys> = {
    sales: "todo.sales_drafts",
    orders: "todo.orders_to_invoice",
    deliveries: "todo.deliveries_ready",
    purchases: "todo.purchase_drafts",
    bank: "todo.bank_drafts",
    purchase_to_approve: "todo.purchase_orders_to_approve",
    purchase_to_bill: "todo.purchase_orders_to_bill",
    receipts: "todo.receipts_ready",
};

/** The maximum of lines on the start page. */
export const MAX_TODO = 5;

/**
 * The lines of "To do", at most {@link MAX_TODO}: only what is known and
 * not zero. `format` writes a date for the reader.
 */
export function todoLines(
    facts: TodoFacts,
    format: (date: string) => string,
): TodoLine[] {
    const lines: TodoLine[] = [];
    for (const kind of Object.keys(DRAFT_COUNTS) as DraftKind[]) {
        const count = facts.drafts[kind];
        if (count === undefined || count === 0) continue;
        lines.push({
            key: kind,
            to: countLink(kind),
            text: DRAFT_TEXTS[kind],
            values: { count },
        });
    }
    if (facts.vat !== null) {
        const { vat } = facts;
        lines.push({
            key: "vat",
            to:
                vat.id === null
                    ? "/afa-bevallas/lista"
                    : `/afa-bevallas/reszletek/${vat.id}`,
            text: vat.overdue ? "todo.vat_overdue" : "todo.vat_due",
            values: {
                from: format(vat.from),
                to: format(vat.to),
                date: format(vat.due),
            },
            urgent: vat.overdue,
        });
    }
    if (facts.approvalsPending !== undefined && facts.approvalsPending > 0) {
        lines.push({
            key: "approvals",
            to: "/jovahagyas/lista",
            text: "approvals.todo_pending",
            values: { count: facts.approvalsPending },
        });
    }
    if (facts.batchesToApprove !== undefined && facts.batchesToApprove > 0) {
        lines.push({
            key: "batches",
            to: "/kifizetes-koteg/lista",
            text: "todo.batches_to_approve",
            values: { count: facts.batchesToApprove },
        });
    }
    if (facts.followupDue !== undefined && facts.followupDue > 0) {
        lines.push({
            key: "followup",
            to: "/fizetesi-felszolitas/lista",
            text: "todo.followup_due",
            values: { count: facts.followupDue },
        });
    }
    if (facts.assets !== undefined && facts.assets.toConfirm > 0) {
        lines.push({
            key: "assets_to_confirm",
            to: "/targyi-eszkoz/lista",
            text: "todo.assets_to_confirm",
            values: { count: facts.assets.toConfirm },
        });
    }
    if (facts.assets !== undefined && facts.assets.dueLines > 0) {
        lines.push({
            key: "depreciation_due",
            to: "/targyi-eszkoz/lista",
            text: "todo.depreciation_due",
            values: { count: facts.assets.dueLines },
        });
    }
    if (
        facts.stockValuation !== undefined &&
        facts.stockValuation.pending + facts.stockValuation.waiting > 0
    ) {
        lines.push({
            key: "stock_valuation",
            to: "/keszletertekeles",
            text: "todo.stock_valuation_waiting",
            values: {
                count:
                    facts.stockValuation.pending + facts.stockValuation.waiting,
            },
        });
    }
    if (facts.stockValuation !== undefined && facts.stockValuation.failed > 0) {
        lines.push({
            key: "stock_valuation_failed",
            to: "/keszletertekeles",
            text: "todo.stock_valuation_failed",
            values: { count: facts.stockValuation.failed },
        });
    }
    if (facts.priceDifferences !== undefined && facts.priceDifferences > 0) {
        lines.push({
            key: "price_differences_failed",
            to: "/bejovo-szamla/lista",
            text: "todo.price_differences_failed",
            values: { count: facts.priceDifferences },
        });
    }
    if (facts.transitional > 0) {
        lines.push({
            key: "transition",
            to: "/tagok",
            text: "todo.transition",
            values: { count: facts.transitional },
        });
    }
    // A late VAT return is never the one left out.
    const urgent = lines.filter((line) => line.urgent === true);
    const rest = lines.filter((line) => line.urgent !== true);
    return [...urgent, ...rest].slice(0, MAX_TODO);
}
