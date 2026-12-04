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
import { Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { formatAmount } from "@/lib/amount";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { PAYMENT_STATUSES, isPaymentStatus, type Payment } from "./lib/schemas";
import { paymentStatusLabel } from "./lib/helpers";

/** Open, partly paid or paid; nothing for drafts (no payment status). */
export function PaymentStatusBadge({
    status,
}: {
    status: string | null | undefined;
}) {
    const { t } = useTranslation();
    if (!status || !isPaymentStatus(status)) return null;
    const variant =
        status === "paid"
            ? "default"
            : status === "partial"
              ? "secondary"
              : "outline";
    return (
        <Badge variant={variant} data-testid="payment-status">
            {paymentStatusLabel(t, status)}
        </Badge>
    );
}

/** The bank payments of an invoice or purchase invoice. */
export function PaymentsTable({
    payments,
}: {
    payments: Payment[] | null | undefined;
}) {
    const { t } = useTranslation();
    if (!payments || payments.length === 0) return null;
    return (
        <section className="space-y-2" data-testid="payments">
            <h3 className="font-medium">{t("bank.payments")}</h3>
            <Table className="w-auto min-w-96">
                <TableHeader>
                    <TableRow>
                        <TableHead>{t("bank.date")}</TableHead>
                        <TableHead>{t("bank.statement")}</TableHead>
                        <TableHead className="text-right">
                            {t("bank.amount")}
                        </TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    {payments.map((payment, index) => (
                        <TableRow key={index}>
                            <TableCell>
                                {formatDate(payment.entry_date)}
                            </TableCell>
                            <TableCell className="font-mono">
                                {payment.statement_display_number ?? ""}
                            </TableCell>
                            <TableCell className="text-right">
                                {formatAmount(payment.amount)}
                            </TableCell>
                        </TableRow>
                    ))}
                </TableBody>
            </Table>
        </section>
    );
}

/** The payment status filter of a list (label and select, grid of 3). */
export function PaymentStatusFilter({
    value,
    onChange,
}: {
    value: string;
    onChange: (value: string) => void;
}) {
    const { t } = useTranslation();
    return (
        <>
            <Label htmlFor="filter_payment_status">
                {t("bank.payment_status")}
            </Label>
            <Select value={value} onValueChange={onChange}>
                <SelectTrigger
                    id="filter_payment_status"
                    className="col-span-2 h-8 w-full"
                >
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {PAYMENT_STATUSES.map((status) => (
                        <SelectItem key={status} value={status}>
                            {paymentStatusLabel(t, status)}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        </>
    );
}
