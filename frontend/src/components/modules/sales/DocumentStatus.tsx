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

const STATUSES = [
    "draft",
    "issued",
    "accepted",
    "rejected",
    "invoiced",
    "final",
] as const;
type Status = (typeof STATUSES)[number];

function isStatus(value: string): value is Status {
    return (STATUSES as readonly string[]).includes(value);
}

export function DocumentStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!isStatus(status)) return <Badge variant="destructive">{status}</Badge>;
    const variant =
        status === "draft"
            ? "secondary"
            : status === "rejected"
              ? "destructive"
              : "default";
    return <Badge variant={variant}>{t(`sales.status.${status}`)}</Badge>;
}

export function KindBadge({ kind }: { kind: string }) {
    const { t } = useTranslation();
    return kind === "credit_note" ? (
        <Badge variant="outline">{t("invoices.kind.credit_note")}</Badge>
    ) : null;
}

const ORDER_STATUSES = ["draft", "confirmed", "done", "cancelled"] as const;
const DELIVERY_STATUSES = ["to_deliver", "partial", "delivered"] as const;
const INVOICE_STATUSES = ["to_invoice", "partial", "invoiced"] as const;

function oneOf<T extends string>(
    list: readonly T[],
    value: string,
): value is T {
    return (list as readonly string[]).includes(value);
}

/** The status of an order: draft, confirmed, done or cancelled. */
export function OrderStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!oneOf(ORDER_STATUSES, status))
        return <Badge variant="destructive">{status}</Badge>;
    const variant =
        status === "draft"
            ? "secondary"
            : status === "cancelled"
              ? "destructive"
              : "default";
    return <Badge variant={variant}>{t(`orders.status.${status}`)}</Badge>;
}

/** What is delivered of the goods; nothing shown without goods. */
export function DeliveryStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!oneOf(DELIVERY_STATUSES, status)) return null;
    return (
        <Badge variant={status === "delivered" ? "default" : "outline"}>
            {t(`orders.delivery_status.${status}`)}
        </Badge>
    );
}

/** What is invoiced; nothing shown when there is nothing to invoice. */
export function InvoiceStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!oneOf(INVOICE_STATUSES, status)) return null;
    return (
        <Badge variant={status === "invoiced" ? "default" : "outline"}>
            {t(`orders.invoice_status.${status}`)}
        </Badge>
    );
}

/** The status of a delivery note: draft, validated or cancelled. */
export function DeliveryNoteStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    const known =
        status === "draft" || status === "validated" || status === "cancelled";
    if (!known) return null;
    return (
        <span
            className={
                status === "cancelled"
                    ? "text-destructive"
                    : status === "draft"
                      ? "text-muted-foreground"
                      : ""
            }
        >
            {t(`deliveries.status.${status}`)}
        </span>
    );
}
