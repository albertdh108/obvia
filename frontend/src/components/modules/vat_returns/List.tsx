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
import { Eye, MoreHorizontal, Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { ButtonGroup } from "@/components/ui/button-group";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx";
import { Paginator } from "@/components/ui/pagination.tsx";
import {
    SortableTableHead,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import type { VatReturn } from "./lib/schemas";
import { create, list, remove } from "./lib/slice";
import { VAT_RETURN_ROUTE } from "./lib/route";
import { gridAmount } from "./lib/grids";
import { periodLabel } from "./lib/helpers";
import { ReturnStatus } from "./ReturnStatus";
import { Can } from "@/components/modules/access/Can";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";

/** The VAT returns, one per period. */
export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const [busy, setBusy] = React.useState(false);
    // The server says when the company's country has no VAT return: no
    // new return then, the returns made before stay viewable.
    const pack = useCompanyPack();
    const unavailable =
        pack?.unavailable_reports?.includes("vat_returns") === true;
    const [data, setData] = React.useState<VatReturn[]>([]);
    const {
        rawQuery,
        page,
        setPage,
        setLimit,
        setTotal,
        orderBy,
        order,
        paginatorSelect,
        orderSelect,
        totalPages,
    } = useDataDisplayCommon({
        defaultOrderBy: "period_start",
        defaultOrder: "desc",
    });

    const refresh = useCallback(() => {
        dispatch(list({ query: rawQuery }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ meta, data }) => {
                        if (meta) {
                            setPage(meta.page);
                            setLimit(meta.limit);
                            setTotal(meta.total);
                        }
                        setData(data);
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleCreate = async () => {
        setBusy(true);
        const result = await dispatch(create({ period_start: "" })).unwrap();
        setBusy(false);
        // Errors (no open period, period locked) are shown by the thunk.
        if (result.kind !== "success") return;
        toast.add({ type: "success", title: t("vat.created") });
        navigate(`${VAT_RETURN_ROUTE}/reszletek/${result.data.data.id}`);
    };

    const handleDelete = (id: string) => {
        dispatch(remove({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({ type: "success", title: t("vat.deleted") });
                        refresh();
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.vat_returns")}</CardTitle>
            </CardHeader>
            <CardContent>
                {unavailable ? (
                    <Alert className="mb-5" data-testid="vat-unavailable">
                        <AlertDescription>
                            {pack?.country
                                ? t("vat.not_available", {
                                      country: pack.country,
                                  })
                                : t("vat.not_available_unknown")}
                        </AlertDescription>
                    </Alert>
                ) : (
                    <ButtonGroup
                        orientation="responsive"
                        className="ml-auto mb-5"
                    >
                        <Can module="vat_returns" action="create">
                            <Button
                                style={{ color: "green" }}
                                variant="outline"
                                disabled={busy}
                                onClick={() => void handleCreate()}
                            >
                                {t("vat.new_return")} <Plus color="green" />
                            </Button>
                        </Can>
                    </ButtonGroup>
                )}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <SortableTableHead
                                field="period_start"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("vat.period")}
                            </SortableTableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead className="text-right">
                                {t("vat.total_due")} (71)
                            </TableHead>
                            <TableHead className="text-right">
                                {t("vat.total_refund")} (72)
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => {
                            const view = `${VAT_RETURN_ROUTE}/reszletek/${item.id}`;
                            return (
                                <TableRow
                                    key={item.id}
                                    data-testid="return-row"
                                >
                                    <TableCell>
                                        <DropdownMenu>
                                            <DropdownMenuTrigger asChild>
                                                <Button
                                                    variant="ghost"
                                                    className="h-8 w-8 p-0"
                                                >
                                                    <span className="sr-only">
                                                        {t("common.open_menu")}
                                                    </span>
                                                    <MoreHorizontal />
                                                </Button>
                                            </DropdownMenuTrigger>
                                            <DropdownMenuContent
                                                side="bottom"
                                                align="start"
                                            >
                                                <DropdownMenuLabel>
                                                    {t("common.actions")}
                                                </DropdownMenuLabel>
                                                <Link to={view}>
                                                    <DropdownMenuItem>
                                                        <Eye />{" "}
                                                        {t("common.details")}
                                                    </DropdownMenuItem>
                                                </Link>
                                                {item.status === "draft" ? (
                                                    <>
                                                        <DropdownMenuSeparator />
                                                        <Can
                                                            module="vat_returns"
                                                            action="delete"
                                                        >
                                                            <DropdownMenuItem
                                                                className="cursor-pointer"
                                                                onClick={() =>
                                                                    handleDelete(
                                                                        item.id,
                                                                    )
                                                                }
                                                            >
                                                                <Trash />{" "}
                                                                {t(
                                                                    "common.delete",
                                                                )}
                                                            </DropdownMenuItem>
                                                        </Can>
                                                    </>
                                                ) : null}
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    </TableCell>
                                    <TableCell>
                                        <Link className="underline" to={view}>
                                            {periodLabel(
                                                item.period_start,
                                                item.period_end,
                                            )}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        <ReturnStatus status={item.status} />
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(gridAmount(item, "71"))}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(gridAmount(item, "72"))}
                                    </TableCell>
                                </TableRow>
                            );
                        })}
                    </TableBody>
                </Table>
                <Paginator
                    page={page}
                    totalPages={totalPages}
                    onPageChange={paginatorSelect}
                />
            </CardContent>
        </Card>
    );
}
