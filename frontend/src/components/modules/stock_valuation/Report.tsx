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
import { Button, Input, Label } from "@/components/ui";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import {
    layers as loadLayers,
    priceDifference,
    report as loadReport,
    reportCsv,
    reportPdf,
    runNow,
} from "./lib/api";
import type { Layer, ValuationReport } from "./lib/schemas";
import { downloadCsv, formatNumber, openPdf, formatMoney } from "./lib/helpers";

export const STOCK_VALUATION_ROUTE = "/keszletertekeles";

/**
 * Odoo's Stock Valuation report (Inventory > Reporting > Valuation): per
 * product the quantity, unit value and value on a date, the stock
 * accounts against the books, and the layers of a product.
 */
export default function StockValuationReport() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canExport = useCan("stock_valuation", "export");
    const canUpdate = useCan("stock_valuation", "update");
    const canPost = useCan("stock_valuation", "post");
    const [date, setDate] = React.useState(today());
    const [report, setReport] = React.useState<ValuationReport | null>(null);
    const [product, setProduct] = React.useState<string | null>(null);
    const [layers, setLayers] = React.useState<Layer[]>([]);

    const reload = useCallback(() => {
        const request = dispatch(loadReport({ date }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setReport(data),
                }),
            )
            .catch(() => undefined);
        return request;
    }, [dispatch, date]);

    useEffect(() => {
        const request = reload();
        return () => request.abort();
    }, [reload]);

    const showLayers = useCallback(
        (productId: string) => {
            setProduct(productId);
            dispatch(loadLayers({ productId }))
                .unwrap()
                .then((result) =>
                    handleApiResult(result, {
                        onSuccess: ({ data }) => setLayers(data),
                    }),
                )
                .catch(() => undefined);
        },
        [dispatch],
    );

    const run = () => {
        dispatch(runNow({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        toast.add({
                            type: "success",
                            title: t("stock_valuation.run_done", {
                                valued: data.valued,
                                posted: data.posted,
                            }),
                        });
                        reload();
                    },
                }),
            )
            .catch(() => undefined);
    };

    const addPriceDifference = (layer: Layer) => {
        const unitCost = window.prompt(
            t("stock_valuation.price_difference_prompt", {
                cost: formatNumber(layer.unit_cost, 4),
            }),
        );
        if (unitCost === null || unitCost.trim() === "") return;
        dispatch(
            priceDifference({
                layer_id: layer.id,
                unit_cost: unitCost.trim(),
                purchase_invoice_id: null,
                date: today(),
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({
                            type: "success",
                            title: t("stock_valuation.saved"),
                        });
                        showLayers(layer.product_id);
                        reload();
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                    <CardTitle>{t("nav.stock_valuation")}</CardTitle>
                    <div className="flex flex-wrap gap-2">
                        {canUpdate ? (
                            <Button variant="outline" onClick={run}>
                                {t("stock_valuation.run")}
                            </Button>
                        ) : null}
                        {canExport ? (
                            <>
                                <Button
                                    variant="outline"
                                    onClick={() =>
                                        downloadCsv(
                                            () =>
                                                dispatch(
                                                    reportCsv({ date }),
                                                ).unwrap(),
                                            `stock-valuation-${date}.csv`,
                                        )
                                    }
                                >
                                    {t("stock_valuation.export_csv")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() =>
                                        openPdf(() =>
                                            dispatch(
                                                reportPdf({ date }),
                                            ).unwrap(),
                                        )
                                    }
                                >
                                    {t("stock_valuation.export_pdf")}
                                </Button>
                            </>
                        ) : null}
                        <Button variant="outline" asChild>
                            <Link to={`${STOCK_VALUATION_ROUTE}/beallitasok`}>
                                {t("stock_valuation.settings_title")}
                            </Link>
                        </Button>
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-end gap-2">
                        <div className="space-y-1">
                            <Label htmlFor="as-of">
                                {t("stock_valuation.as_of")}
                            </Label>
                            <Input
                                id="as-of"
                                type="date"
                                value={date}
                                onChange={(e) => setDate(e.target.value)}
                            />
                        </div>
                    </div>
                    {report?.warnings.map((warning) => (
                        <p
                            key={warning}
                            className="text-sm text-destructive"
                            role="alert"
                        >
                            {t(`stock_valuation.warning.${warning}`, {
                                defaultValue: warning,
                            })}
                        </p>
                    ))}
                    {report !== null && report.failures.length > 0 ? (
                        <ul className="list-disc space-y-1 pl-5 text-sm text-destructive">
                            {report.failures.map((failure, i) => (
                                <li key={i}>
                                    {formatDate(failure.date)}{" "}
                                    {failure.product_name}:{" "}
                                    {t(
                                        `stock_valuation.failure.${failure.kind}`,
                                        {
                                            defaultValue: failure.kind,
                                        },
                                    )}{" "}
                                    - {failure.error}
                                </li>
                            ))}
                        </ul>
                    ) : null}
                    {report !== null && report.rows.length === 0 ? (
                        <p className="text-muted-foreground">
                            {t("stock_valuation.nothing")}
                        </p>
                    ) : null}
                    {report !== null && report.rows.length > 0 ? (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("stock_valuation.product")}
                                    </TableHead>
                                    <TableHead>
                                        {t("stock_valuation.category")}
                                    </TableHead>
                                    <TableHead>
                                        {t("stock_valuation.cost_method")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.quantity")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.unit_value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.value")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {report.rows.map((row) => (
                                    <React.Fragment key={row.product_id}>
                                        <TableRow>
                                            <TableCell>
                                                <button
                                                    type="button"
                                                    className="underline"
                                                    onClick={() =>
                                                        showLayers(
                                                            row.product_id,
                                                        )
                                                    }
                                                >
                                                    {row.product_name}
                                                </button>
                                            </TableCell>
                                            <TableCell>
                                                {row.category_name}
                                            </TableCell>
                                            <TableCell>
                                                {t(
                                                    `stock_valuation.method.${row.cost_method}`,
                                                    {
                                                        defaultValue:
                                                            row.cost_method,
                                                    },
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatNumber(row.quantity)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatNumber(
                                                    row.unit_value,
                                                    4,
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatMoney(row.value)}
                                            </TableCell>
                                        </TableRow>
                                        {row.locations.map((location) => (
                                            <TableRow
                                                key={location.warehouse_name}
                                                className="text-muted-foreground"
                                            >
                                                <TableCell className="pl-8">
                                                    {location.warehouse_name}
                                                </TableCell>
                                                <TableCell />
                                                <TableCell />
                                                <TableCell className="text-right">
                                                    {formatNumber(
                                                        location.quantity,
                                                    )}
                                                </TableCell>
                                                <TableCell />
                                                <TableCell className="text-right">
                                                    {formatMoney(
                                                        location.value,
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </React.Fragment>
                                ))}
                                {report.categories.map((category) => (
                                    <TableRow
                                        key={category.name}
                                        className="font-medium"
                                    >
                                        <TableCell colSpan={5}>
                                            {t("stock_valuation.total_of", {
                                                name: category.name,
                                            })}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(category.value)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                                <TableRow className="font-semibold">
                                    <TableCell colSpan={5}>
                                        {t("stock_valuation.total")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatMoney(report.total)}
                                    </TableCell>
                                </TableRow>
                            </TableBody>
                        </Table>
                    ) : null}
                </CardContent>
            </Card>
            {report !== null && report.accounts.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>
                            {t("stock_valuation.accounts_title")}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("stock_valuation.account")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.books")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.difference")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {report.accounts.map((account) => (
                                    <TableRow key={account.account_id}>
                                        <TableCell>
                                            {account.account_code}{" "}
                                            {account.account_name}
                                            {account.periodic ? (
                                                <Badge
                                                    variant="outline"
                                                    className="ml-2"
                                                >
                                                    {t(
                                                        "stock_valuation.periodic_note",
                                                    )}
                                                </Badge>
                                            ) : null}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(account.valuation)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(account.book_balance)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(account.difference)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            ) : null}
            {product !== null ? (
                <Card>
                    <CardHeader>
                        <CardTitle>
                            {t("stock_valuation.layers_title", {
                                name: layers[0]?.product_name ?? "",
                            })}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("stock_valuation.date")}
                                    </TableHead>
                                    <TableHead>
                                        {t("stock_valuation.kind")}
                                    </TableHead>
                                    <TableHead>
                                        {t("stock_valuation.warehouse")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.quantity")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.unit_cost")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.remaining")}
                                    </TableHead>
                                    <TableHead>
                                        {t("stock_valuation.entry")}
                                    </TableHead>
                                    <TableHead />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {layers.map((layer) => (
                                    <TableRow key={layer.id}>
                                        <TableCell>
                                            {formatDate(layer.layer_date)}
                                        </TableCell>
                                        <TableCell>
                                            {t(
                                                `stock_valuation.layer_kind.${layer.kind}`,
                                                { defaultValue: layer.kind },
                                            )}
                                        </TableCell>
                                        <TableCell>
                                            {layer.warehouse_name ?? ""}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatNumber(layer.quantity)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatNumber(layer.unit_cost, 4)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(layer.value)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatNumber(layer.remaining_qty)}
                                        </TableCell>
                                        <TableCell>
                                            {layer.entry_number ??
                                                (layer.needs_entry
                                                    ? t(
                                                          "stock_valuation.waiting",
                                                      )
                                                    : "")}
                                        </TableCell>
                                        <TableCell>
                                            {canPost && layer.kind === "in" ? (
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        addPriceDifference(
                                                            layer,
                                                        )
                                                    }
                                                >
                                                    {t(
                                                        "stock_valuation.price_difference",
                                                    )}
                                                </Button>
                                            ) : null}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}
