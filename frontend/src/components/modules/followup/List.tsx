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
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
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
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import { overview, overviewCsv } from "./lib/slice";
import { FOLLOWUP_STATUSES, type CustomerFollowup } from "./lib/schemas";
import { sortOverview, statusVariant } from "./lib/helpers";

export const FOLLOWUP_ROUTE = "/fizetesi-felszolitas";

/** The filters of the list: the default shows what is open. */
const FILTERS = ["", ...FOLLOWUP_STATUSES, "all"] as const;

/**
 * Odoo's follow-up list (Accounting > Customers > Follow-up Reports): the
 * customers with overdue invoices, their level, the next reminder.
 */
export default function FollowupList() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canExport = useCan("followup", "export");
    const [filter, setFilter] = React.useState<(typeof FILTERS)[number]>("");
    const [rows, setRows] = React.useState<CustomerFollowup[] | null>(null);

    useEffect(() => {
        const request = dispatch(overview({ status: filter }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRows(sortOverview(data)),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, filter]);

    const exportCsv = () => {
        dispatch(overviewCsv({ status: filter }))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    saveBlob(result.data.blob, "followup.csv");
                }
            })
            .catch(() => undefined);
    };

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-2">
                <CardTitle>{t("nav.followup")}</CardTitle>
                <div className="flex gap-2">
                    {canExport ? (
                        <Button variant="outline" onClick={exportCsv}>
                            {t("followup.export_csv")}
                        </Button>
                    ) : null}
                    <Button variant="outline" asChild>
                        <Link to={`${FOLLOWUP_ROUTE}/szintek`}>
                            {t("followup.levels_title")}
                        </Link>
                    </Button>
                </div>
            </CardHeader>
            <CardContent className="space-y-4">
                <div className="flex flex-wrap gap-2" role="tablist">
                    {FILTERS.map((key) => (
                        <Button
                            key={key === "" ? "open" : key}
                            role="tab"
                            aria-selected={filter === key}
                            variant={filter === key ? "default" : "outline"}
                            size="sm"
                            onClick={() => setFilter(key)}
                        >
                            {t(`followup.filter.${key === "" ? "open" : key}`)}
                        </Button>
                    ))}
                </div>
                {rows !== null && rows.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("followup.nothing")}
                    </p>
                ) : null}
                {rows !== null && rows.length > 0 ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("followup.customer")}</TableHead>
                                <TableHead>
                                    {t("followup.status_label")}
                                </TableHead>
                                <TableHead>{t("followup.level")}</TableHead>
                                <TableHead>
                                    {t("followup.next_reminder")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("followup.overdue_count")}
                                </TableHead>
                                <TableHead>
                                    {t("followup.oldest_due_date")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("followup.total_overdue")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("followup.total_open")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {rows.map((row) => (
                                <TableRow key={row.customer_id}>
                                    <TableCell>
                                        <Link
                                            className="underline"
                                            to={`${FOLLOWUP_ROUTE}/reszletek/${row.customer_id}`}
                                        >
                                            {row.customer_name}
                                        </Link>
                                        {Number(row.credit) !== 0 ? (
                                            <Badge
                                                variant="outline"
                                                className="ml-2"
                                            >
                                                {t("followup.credit_flag", {
                                                    amount: formatAmount(
                                                        row.credit,
                                                    ),
                                                })}
                                            </Badge>
                                        ) : null}
                                    </TableCell>
                                    <TableCell>
                                        <Badge
                                            variant={statusVariant(row.status)}
                                        >
                                            {t(`followup.status.${row.status}`)}
                                        </Badge>
                                    </TableCell>
                                    <TableCell>
                                        {row.level_due_name
                                            ? t("followup.level_due", {
                                                  level: row.level_due_name,
                                              })
                                            : (row.level_name ?? "")}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(row.next_reminder)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {row.overdue_count}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(row.oldest_due_date)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(row.total_overdue)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(row.total_open)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                ) : null}
            </CardContent>
        </Card>
    );
}
