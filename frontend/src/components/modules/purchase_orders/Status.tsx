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

import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import {
    BILLING_STATUSES,
    ORDER_STATUSES,
    RECEIPT_STATUSES,
} from "./lib/schemas";

function oneOf<T extends string>(
    list: readonly T[],
    value: string,
): value is T {
    return (list as readonly string[]).includes(value);
}

/** RFQ, RFQ Sent, To Approve, Purchase Order, Locked, Cancelled. */
export function PurchaseStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!oneOf(ORDER_STATUSES, status))
        return <Badge variant="destructive">{status}</Badge>;
    const variant =
        status === "cancel"
            ? "destructive"
            : status === "purchase" || status === "done"
              ? "default"
              : "secondary";
    return (
        <Badge variant={variant}>{t(`purchase_orders.status.${status}`)}</Badge>
    );
}

/** Nothing to Bill, Waiting Bills, Fully Billed. */
export function BillingStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!oneOf(BILLING_STATUSES, status)) return null;
    return (
        <Badge variant={status === "to_bill" ? "default" : "outline"}>
            {t(`purchase_orders.billing.${status}`)}
        </Badge>
    );
}

/** Not Received, Partially Received, Fully Received. */
export function ReceiptStatus({ status }: { status: string | null }) {
    const { t } = useTranslation();
    if (status === null || !oneOf(RECEIPT_STATUSES, status)) return null;
    return (
        <Badge variant="outline">
            {t(`purchase_orders.receipt.${status}`)}
        </Badge>
    );
}
