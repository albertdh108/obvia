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

import React, { useEffect } from "react";
import { useTranslation } from "react-i18next";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { apiToCents, formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { paymentStatusLabel } from "@/components/modules/bank_statements/lib/helpers";
import type { OpenItem } from "./lib/schemas";
import { openItems } from "./lib/slice";

/**
 * The open documents of a contact from the opening balance (from before
 * Obvia), with the total still open; nothing when there are none.
 */
export default function OpenItems({ contactId }: { contactId: string }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [items, setItems] = React.useState<OpenItem[]>([]);

    useEffect(() => {
        const pending = dispatch(
            openItems({ contact_id: contactId, silent: true }),
        );
        pending
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setItems(data),
                }),
            )
            .catch(() => undefined);
        return () => pending.abort();
    }, [dispatch, contactId]);

    if (items.length === 0) return null;

    // Receivables count positive, payables negative.
    const total = items.reduce(
        (sum, item) =>
            sum + (item.incoming ? 1 : -1) * apiToCents(item.open_amount),
        0,
    );

    return (
        <Card className="max-w-3xl mx-auto mt-6" data-testid="open-items">
            <CardHeader>
                <CardTitle>{t("opening_balance.open_items_title")}</CardTitle>
            </CardHeader>
            <CardContent>
                <div className="w-full overflow-x-auto [contain:inline-size]">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("opening_balance.document_number")}
                                </TableHead>
                                <TableHead>
                                    {t("opening_balance.document_date")}
                                </TableHead>
                                <TableHead>
                                    {t("opening_balance.due_date")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("opening_balance.open_amount")}
                                </TableHead>
                                <TableHead>{t("common.status")}</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {items.map((item) => (
                                <TableRow key={item.id}>
                                    <TableCell>
                                        {item.document_number}{" "}
                                        <span className="text-muted-foreground">
                                            (
                                            {item.incoming
                                                ? t(
                                                      "opening_balance.receivable",
                                                  )
                                                : t("opening_balance.payable")}
                                            )
                                        </span>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.document_date)}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.due_date)}
                                    </TableCell>
                                    <TableCell className="text-right tabular-nums">
                                        {formatAmount(item.open_amount)}
                                    </TableCell>
                                    <TableCell>
                                        {paymentStatusLabel(
                                            t,
                                            item.payment_status,
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={3}>
                                    {total >= 0
                                        ? t("opening_balance.total_receivable")
                                        : t("opening_balance.total_payable")}
                                </TableCell>
                                <TableCell
                                    className="text-right tabular-nums"
                                    data-testid="open-items-total"
                                >
                                    {formatAmount(Math.abs(total))}
                                </TableCell>
                                <TableCell />
                            </TableRow>
                        </TableFooter>
                    </Table>
                </div>
            </CardContent>
        </Card>
    );
}
