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
import { apiToCents } from "@/lib/amount";
import type { BatchFull, Payable } from "./schemas";

export function paymentStatusLabel(t: TFunction, status: string): string {
    switch (status) {
        case "in_process":
            return t("payments.status_in_process");
        case "paid":
            return t("payments.status_paid");
        case "cancelled":
            return t("payments.status_cancelled");
        default:
            return status;
    }
}

export function batchStatusLabel(t: TFunction, status: string): string {
    switch (status) {
        case "draft":
            return t("payments.batch_draft");
        case "to_approve":
            return t("payments.batch_to_approve");
        case "approved":
            return t("payments.batch_approved");
        case "validated":
            return t("payments.batch_validated");
        case "reconciled":
            return t("payments.batch_reconciled");
        case "cancelled":
            return t("payments.status_cancelled");
        default:
            return status;
    }
}

export function methodLabel(t: TFunction, method: string): string {
    return method === "sepa_ct"
        ? t("payments.method_sepa_ct")
        : t("payments.method_manual");
}

const EVENTS = {
    payment_registered: "payments.event_payment_registered",
    payment_changed: "payments.event_payment_changed",
    payment_cancelled: "payments.event_payment_cancelled",
    payment_paid: "payments.event_payment_paid",
    payment_removed: "payments.event_payment_removed",
    batch_created: "payments.event_batch_created",
    batch_changed: "payments.event_batch_changed",
    batch_submitted: "payments.event_batch_submitted",
    batch_approved: "payments.event_batch_approved",
    batch_approval_reset: "payments.event_batch_approval_reset",
    batch_approval_refused: "payments.event_batch_approval_refused",
    batch_validated: "payments.event_batch_validated",
    batch_downloaded: "payments.event_batch_downloaded",
    batch_cancelled: "payments.event_batch_cancelled",
    batch_reconciled: "payments.event_batch_reconciled",
    iban_trusted: "payments.event_iban_trusted",
    iban_untrusted: "payments.event_iban_untrusted",
    iban_trust_refused: "payments.event_iban_trust_refused",
    payment_not_executed: "payments.event_payment_not_executed",
    settings_changed: "payments.event_settings_changed",
} as const;

export function eventLabel(t: TFunction, event: string): string {
    return event in EVENTS ? t(EVENTS[event as keyof typeof EVENTS]) : event;
}

/** The buttons a batch offers, by its status and who the user is. */
export interface BatchActions {
    edit: boolean;
    submit: boolean;
    approve: boolean;
    /** The user may approve by permission but prepared the batch. */
    approveOwn: boolean;
    validate: boolean;
    cancel: boolean;
    download: boolean;
    reconcile: boolean;
}

export function batchActions(
    batch: Pick<
        BatchFull,
        "status" | "approval_required" | "created_by_id" | "submitted_by_id"
    >,
    user: string | null,
): BatchActions {
    const open = ["draft", "to_approve", "approved"].includes(batch.status);
    const own =
        user !== null &&
        (batch.created_by_id === user || batch.submitted_by_id === user);
    const toApprove = batch.status === "to_approve";
    return {
        edit: open,
        submit: batch.status === "draft" && batch.approval_required,
        approve: toApprove && !own,
        approveOwn: toApprove && own,
        validate:
            batch.status === "approved" ||
            (batch.status === "draft" && !batch.approval_required),
        cancel: open,
        download: ["validated", "reconciled"].includes(batch.status),
        reconcile: batch.status === "validated",
    };
}

/** The sum of what is still free to pay, in cents (credit notes negative). */
export function availableCents(rows: Payable[]): number {
    return rows.reduce((sum, row) => sum + apiToCents(row.available), 0);
}

/** Why a row cannot go into a SEPA payment, or null. */
export function sepaBlock(
    t: TFunction,
    row: Pick<Payable, "iban" | "iban_trusted">,
): string | null {
    if (!row.iban) return t("payments.no_iban");
    if (!row.iban_trusted) return t("payments.untrusted");
    return null;
}
