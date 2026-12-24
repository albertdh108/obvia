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
import { Link, useNavigate } from "react-router";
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
import { formatMoney } from "@/components/modules/stock_valuation/lib/helpers";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import {
    dismissPurchaseLine,
    fromPurchase,
    list,
    postUntil,
    purchaseLines,
} from "./lib/api";
import { ASSET_STATUSES, type AssetRow, type Candidate } from "./lib/schemas";
import { assetStatusVariant } from "./lib/helpers";

export const ASSETS_ROUTE = "/targyi-eszkoz";

const FILTERS = ["", ...ASSET_STATUSES] as const;

/**
 * Odoo's Assets list (Accounting > Accounting > Assets): status, value,
 * book value, the next depreciation; the purchase lines that can become
 * assets; posting what is due.
 */
export default function AssetList() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const canCreate = useCan("assets", "create");
    const canPost = useCan("assets", "post");
    const canDelete = useCan("assets", "delete");
    const [filter, setFilter] = React.useState<string>("");
    const [rows, setRows] = React.useState<AssetRow[] | null>(null);
    const [candidates, setCandidates] = React.useState<Candidate[]>([]);
    const [until, setUntil] = React.useState(today());

    const reload = useCallback(() => {
        const request = dispatch(list({ status: filter }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRows(data),
                }),
            )
            .catch(() => undefined);
        dispatch(purchaseLines({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setCandidates(data),
                }),
            )
            .catch(() => undefined);
        return request;
    }, [dispatch, filter]);

    useEffect(() => {
        const request = reload();
        return () => request.abort();
    }, [reload]);

    const post = () => {
        dispatch(postUntil({ id: null, date: until }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        toast.add({
                            type:
                                data.blocked.length > 0 ? "warning" : "success",
                            title: t("assets.posted", { count: data.posted }),
                            description:
                                data.blocked.length > 0
                                    ? t("assets.blocked", {
                                          names: data.blocked.join(", "),
                                      })
                                    : undefined,
                        });
                        reload();
                    },
                }),
            )
            .catch(() => undefined);
    };

    const make = (candidate: Candidate) => {
        dispatch(fromPurchase({ line_id: candidate.line_id, model_id: null }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        navigate(`${ASSETS_ROUTE}/reszletek/${data.id}`),
                }),
            )
            .catch(() => undefined);
    };

    const dismiss = (candidate: Candidate) => {
        dispatch(dismissPurchaseLine({ line_id: candidate.line_id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => reload(),
                }),
            )
            .catch(() => undefined);
    };

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                    <CardTitle>{t("nav.assets")}</CardTitle>
                    <div className="flex flex-wrap items-end gap-2">
                        {canPost ? (
                            <>
                                <div className="space-y-1">
                                    <Label htmlFor="post-until">
                                        {t("assets.post_until")}
                                    </Label>
                                    <Input
                                        id="post-until"
                                        type="date"
                                        value={until}
                                        onChange={(e) =>
                                            setUntil(e.target.value)
                                        }
                                    />
                                </div>
                                <Button variant="outline" onClick={post}>
                                    {t("assets.post")}
                                </Button>
                            </>
                        ) : null}
                        {canCreate ? (
                            <Button asChild>
                                <Link to={`${ASSETS_ROUTE}/letrehozas`}>
                                    {t("assets.new")}
                                </Link>
                            </Button>
                        ) : null}
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-wrap gap-2" role="tablist">
                        {FILTERS.map((key) => (
                            <Button
                                key={key === "" ? "all" : key}
                                role="tab"
                                aria-selected={filter === key}
                                variant={filter === key ? "default" : "outline"}
                                size="sm"
                                onClick={() => setFilter(key)}
                            >
                                {t(`assets.status.${key === "" ? "all" : key}`)}
                            </Button>
                        ))}
                    </div>
                    {rows !== null && rows.length === 0 ? (
                        <p className="text-muted-foreground">
                            {t("assets.nothing")}
                        </p>
                    ) : null}
                    {rows !== null && rows.length > 0 ? (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>{t("assets.name")}</TableHead>
                                    <TableHead>{t("assets.model")}</TableHead>
                                    <TableHead>
                                        {t("assets.acquisition_date")}
                                    </TableHead>
                                    <TableHead>
                                        {t("assets.status_label")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.original_value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.book_value")}
                                    </TableHead>
                                    <TableHead>{t("assets.next")}</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {rows.map((row) => (
                                    <TableRow key={row.id}>
                                        <TableCell>
                                            <Link
                                                className="underline"
                                                to={`${ASSETS_ROUTE}/reszletek/${row.id}`}
                                            >
                                                {row.name}
                                            </Link>
                                        </TableCell>
                                        <TableCell>
                                            {row.model_name ?? ""}
                                        </TableCell>
                                        <TableCell>
                                            {formatDate(row.acquisition_date)}
                                        </TableCell>
                                        <TableCell>
                                            <Badge
                                                variant={assetStatusVariant(
                                                    row.status,
                                                )}
                                            >
                                                {t(
                                                    `assets.status.${row.status}`,
                                                    {
                                                        defaultValue:
                                                            row.status,
                                                    },
                                                )}
                                            </Badge>
                                            {row.disposal ? (
                                                <Badge
                                                    variant="outline"
                                                    className="ml-2"
                                                >
                                                    {t(
                                                        `assets.disposal.${row.disposal}`,
                                                        {
                                                            defaultValue:
                                                                row.disposal,
                                                        },
                                                    )}
                                                </Badge>
                                            ) : null}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(row.original_value)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(row.book_value)}
                                        </TableCell>
                                        <TableCell>
                                            {row.next_date
                                                ? `${formatDate(row.next_date)}: ${formatMoney(row.next_amount)}`
                                                : ""}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    ) : null}
                </CardContent>
            </Card>
            {candidates.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("assets.candidates_title")}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("assets.invoice_date")}
                                    </TableHead>
                                    <TableHead>
                                        {t("assets.supplier")}
                                    </TableHead>
                                    <TableHead>
                                        {t("assets.description")}
                                    </TableHead>
                                    <TableHead>{t("assets.model")}</TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.original_value")}
                                    </TableHead>
                                    <TableHead />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {candidates.map((c) => (
                                    <TableRow key={c.line_id}>
                                        <TableCell>
                                            {formatDate(c.invoice_date)}
                                        </TableCell>
                                        <TableCell>
                                            {c.supplier_name} (
                                            {c.supplier_number})
                                        </TableCell>
                                        <TableCell>{c.description}</TableCell>
                                        <TableCell>
                                            {c.account_code} {c.model_name}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(c.value)}
                                            {c.below_threshold ? (
                                                <Badge
                                                    variant="outline"
                                                    className="ml-2"
                                                >
                                                    {t(
                                                        "assets.below_threshold",
                                                    )}
                                                </Badge>
                                            ) : null}
                                        </TableCell>
                                        <TableCell>
                                            {canCreate ? (
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() => make(c)}
                                                >
                                                    {t("assets.make_asset")}
                                                </Button>
                                            ) : null}
                                            {canDelete ? (
                                                <Button
                                                    size="sm"
                                                    variant="ghost"
                                                    className="ml-2"
                                                    onClick={() => dismiss(c)}
                                                >
                                                    {t("assets.dismiss_line")}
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
