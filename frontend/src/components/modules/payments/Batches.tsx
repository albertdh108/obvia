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

import React, { useCallback, useEffect } from "react";
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Checkbox, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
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
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { formatDate } from "@/components/modules/accounting_shared/format";
import type { Batch } from "./lib/schemas";
import { batches, saveSettings, settings } from "./lib/slice";
import { BATCH_ROUTE } from "./lib/route";
import { batchStatusLabel } from "./lib/helpers";

export function BatchStatusBadge({ status }: { status: string }) {
    const { t } = useTranslation();
    return (
        <Badge
            variant={
                status === "to_approve"
                    ? "destructive"
                    : status === "reconciled"
                      ? "default"
                      : "outline"
            }
        >
            {batchStatusLabel(t, status)}
        </Badge>
    );
}

/**
 * The company setting "approval of batch payments" (on by default): an
 * addition of Obvia, not in Odoo.
 */
function ApprovalSetting() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [on, setOn] = React.useState<boolean | null>(null);
    useEffect(() => {
        dispatch(settings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setOn(data.batch_approval),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);
    if (on === null) return null;
    const change = (value: boolean) => {
        dispatch(saveSettings({ batch_approval: value }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setOn(data.batch_approval),
                }),
            )
            .catch(() => undefined);
    };
    return (
        <div className="mb-5 flex items-center gap-2">
            <Checkbox
                id="batch_approval"
                checked={on}
                onCheckedChange={(checked) => change(checked === true)}
            />
            <Label htmlFor="batch_approval">
                {t("payments.approval_setting")}
            </Label>
        </div>
    );
}

/** The batch payments (Batchbetalingen). */
export default function Batches() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("company", "administer");
    const [data, setData] = React.useState<Batch[]>([]);

    const refresh = useCallback(() => {
        dispatch(batches({ status: null }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setData(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("payments.batches")}</CardTitle>
            </CardHeader>
            <CardContent>
                {administers ? <ApprovalSetting /> : null}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("payments.reference")}</TableHead>
                            <TableHead>
                                {t("payments.execution_date")}
                            </TableHead>
                            <TableHead>{t("bank.journal")}</TableHead>
                            <TableHead className="text-right">
                                {t("payments.payments")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("bank.amount")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((b) => (
                            <TableRow key={b.id} data-testid="batch-row">
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={`${BATCH_ROUTE}/reszletek/${b.id}`}
                                    >
                                        {b.reference}
                                    </Link>
                                </TableCell>
                                <TableCell>
                                    {formatDate(b.execution_date)}
                                </TableCell>
                                <TableCell className="font-mono">
                                    {b.journal_code}
                                </TableCell>
                                <TableCell className="text-right">
                                    {b.payment_count}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(b.total)}
                                </TableCell>
                                <TableCell>
                                    <BatchStatusBadge status={b.status} />
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
