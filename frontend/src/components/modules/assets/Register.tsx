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
import { Button, Input, Label } from "@/components/ui";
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
import { formatMoney } from "@/components/modules/stock_valuation/lib/helpers";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { formatDate } from "@/components/modules/accounting_shared/format";
import {
    downloadCsv,
    openPdf,
} from "@/components/modules/stock_valuation/lib/helpers";
import { register as loadRegister, registerCsv, registerPdf } from "./lib/api";
import type { Register } from "./lib/schemas";
import { ASSETS_ROUTE } from "./List";

export const ASSET_REGISTER_ROUTE = "/targyi-eszkoz-nyilvantartas";

const COLUMNS = [
    "gross_start",
    "additions",
    "disposals",
    "gross_end",
    "depreciation_start",
    "depreciation_year",
    "depreciation_removed",
    "depreciation_end",
    "book_end",
] as const;

function yearOf(date: Date) {
    return date.getFullYear();
}

/**
 * The asset register of a period (Odoo: Depreciation Schedule): gross
 * values, additions and disposals, depreciation and book value per asset.
 */
export default function AssetRegister() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canExport = useCan("assets", "export");
    const year = yearOf(new Date());
    const [from, setFrom] = React.useState(`${year}-01-01`);
    const [to, setTo] = React.useState(`${year}-12-31`);
    const [register, setRegister] = React.useState<Register | null>(null);

    useEffect(() => {
        if (from === "" || to === "") return;
        const request = dispatch(loadRegister({ from, to }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRegister(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, from, to]);

    return (
        <Card>
            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                <CardTitle>{t("nav.asset_register")}</CardTitle>
                {canExport ? (
                    <div className="flex gap-2">
                        <Button
                            variant="outline"
                            onClick={() =>
                                downloadCsv(
                                    () =>
                                        dispatch(
                                            registerCsv({ from, to }),
                                        ).unwrap(),
                                    `asset-register-${to}.csv`,
                                )
                            }
                        >
                            {t("assets.export_csv")}
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                openPdf(() =>
                                    dispatch(
                                        registerPdf({ from, to }),
                                    ).unwrap(),
                                )
                            }
                        >
                            {t("assets.export_pdf")}
                        </Button>
                    </div>
                ) : null}
            </CardHeader>
            <CardContent className="space-y-4">
                <div className="flex flex-wrap items-end gap-2">
                    <div className="space-y-1">
                        <Label htmlFor="from">{t("assets.from")}</Label>
                        <Input
                            id="from"
                            type="date"
                            value={from}
                            onChange={(e) => setFrom(e.target.value)}
                        />
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="to">{t("assets.to")}</Label>
                        <Input
                            id="to"
                            type="date"
                            value={to}
                            onChange={(e) => setTo(e.target.value)}
                        />
                    </div>
                </div>
                {register !== null && register.rows.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("assets.nothing")}
                    </p>
                ) : null}
                {register !== null && register.rows.length > 0 ? (
                    <Table className="text-xs">
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("assets.name")}</TableHead>
                                <TableHead>
                                    {t("assets.acquisition_date")}
                                </TableHead>
                                {COLUMNS.map((c) => (
                                    <TableHead
                                        key={c}
                                        className="text-right whitespace-normal"
                                    >
                                        {t(`assets.register.${c}`)}
                                    </TableHead>
                                ))}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {register.rows.map((row) => (
                                <TableRow key={row.asset_id}>
                                    <TableCell>
                                        <Link
                                            className="underline"
                                            to={`${ASSETS_ROUTE}/reszletek/${row.asset_id}`}
                                        >
                                            {row.name}
                                        </Link>
                                        <div className="text-xs text-muted-foreground">
                                            {row.model_name}
                                        </div>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(row.acquisition_date)}
                                    </TableCell>
                                    {COLUMNS.map((c) => (
                                        <TableCell
                                            key={c}
                                            className="text-right"
                                        >
                                            {formatMoney(row[c])}
                                        </TableCell>
                                    ))}
                                </TableRow>
                            ))}
                            <TableRow className="font-semibold">
                                <TableCell colSpan={2}>
                                    {t("assets.total")}
                                </TableCell>
                                {COLUMNS.map((c) => (
                                    <TableCell key={c} className="text-right">
                                        {formatMoney(register.total[c])}
                                    </TableCell>
                                ))}
                            </TableRow>
                        </TableBody>
                    </Table>
                ) : null}
            </CardContent>
        </Card>
    );
}
