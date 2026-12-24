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
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { landedCosts } from "./lib/api";
import type { LandedCostHead } from "./lib/schemas";
import { statusVariant, formatMoney } from "./lib/helpers";

export const LANDED_COSTS_ROUTE = "/beszerzesi-mellekkoltseg";

/** Odoo's Landed Costs list (Inventory > Operations > Landed Costs). */
export default function LandedCostList() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canCreate = useCan("stock_valuation", "create");
    const [rows, setRows] = React.useState<LandedCostHead[] | null>(null);

    useEffect(() => {
        const request = dispatch(landedCosts({}));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRows(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch]);

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-2">
                <CardTitle>{t("nav.landed_costs")}</CardTitle>
                {canCreate ? (
                    <Button asChild>
                        <Link to={`${LANDED_COSTS_ROUTE}/letrehozas`}>
                            {t("landed_costs.new")}
                        </Link>
                    </Button>
                ) : null}
            </CardHeader>
            <CardContent>
                {rows !== null && rows.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("landed_costs.nothing")}
                    </p>
                ) : null}
                {rows !== null && rows.length > 0 ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("landed_costs.number")}
                                </TableHead>
                                <TableHead>{t("landed_costs.date")}</TableHead>
                                <TableHead>
                                    {t("landed_costs.description")}
                                </TableHead>
                                <TableHead>
                                    {t("landed_costs.vendor_bill")}
                                </TableHead>
                                <TableHead>
                                    {t("landed_costs.status_label")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("landed_costs.receipt_count")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("landed_costs.total")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {rows.map((row) => (
                                <TableRow key={row.id}>
                                    <TableCell>
                                        <Link
                                            className="underline"
                                            to={`${LANDED_COSTS_ROUTE}/reszletek/${row.id}`}
                                        >
                                            {row.number ??
                                                t("landed_costs.draft")}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(row.cost_date)}
                                    </TableCell>
                                    <TableCell>{row.description}</TableCell>
                                    <TableCell>
                                        {row.purchase_invoice_number ?? ""}
                                    </TableCell>
                                    <TableCell>
                                        <Badge
                                            variant={statusVariant(row.status)}
                                        >
                                            {t(
                                                `landed_costs.status.${row.status}`,
                                                {
                                                    defaultValue: row.status,
                                                },
                                            )}
                                        </Badge>
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {row.receipt_count}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatMoney(row.amount_total)}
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
