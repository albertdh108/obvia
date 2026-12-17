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
import {
    Eye,
    Funnel,
    MoreHorizontal,
    Pencil,
    Plus,
    Trash,
    Upload,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { Button, Input, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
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
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@/components/ui/popover.tsx";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { deleteItem, list, load_template } from "./lib/slice";
import type { Account } from "./lib/schemas";
import { Can } from "@/components/modules/access/Can";

export default function List() {
    const { t } = useTranslation();
    // The MAR template only for a company whose pack has it; shown while
    // unknown (the server refuses what the pack lacks).
    const companyPack = useCompanyPack();
    const marTemplate = companyPack?.chart_templates.includes("be_mar") ?? true;
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<Account[]>([]);
    const [filterField, setFilterField] = React.useState<"code" | "name">(
        "code",
    );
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
        filterSelect,
        totalPages,
        filterValue,
        setFilterValue,
    } = useDataDisplayCommon({
        defaultOrderBy: "code",
        defaultOrder: "asc",
    });

    const refresh = useCallback(() => {
        dispatch(list({ query: rawQuery }))
            .unwrap()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: ({ meta, data }) => {
                        if (meta) {
                            setPage(meta.page);
                            setLimit(meta.limit);
                            setTotal(meta.total);
                        }
                        if (data) setData(data);
                    },
                });
            })
            .catch(() => undefined);
    }, [dispatch, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleDelete = (id: string) => {
        dispatch(deleteItem({ uuid: id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: refresh }))
            .catch(() => undefined);
    };

    const handleLoadTemplate = () => {
        dispatch(load_template({ template: "be_mar" }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        toast.add({
                            type: "success",
                            title: t("accounts.template_loaded", {
                                count: data.added,
                            }),
                        });
                        refresh();
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.accounts")}</CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    <Popover>
                        <PopoverTrigger asChild>
                            <Button variant="outline">
                                {t("common.filter")} <Funnel />
                            </Button>
                        </PopoverTrigger>
                        <PopoverContent className="w-80">
                            <div className="grid gap-4">
                                <p className="text-muted-foreground text-sm">
                                    {t("common.filter_hint")}
                                </p>
                                <div className="grid grid-cols-3 items-center gap-4">
                                    <Label htmlFor="filter_field">
                                        {t("accounts.filter_field")}
                                    </Label>
                                    <Select
                                        value={filterField}
                                        onValueChange={(value) =>
                                            setFilterField(
                                                value === "name"
                                                    ? "name"
                                                    : "code",
                                            )
                                        }
                                    >
                                        <SelectTrigger
                                            id="filter_field"
                                            className="col-span-2 h-8 w-full"
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="code">
                                                {t("accounts.code")}
                                            </SelectItem>
                                            <SelectItem value="name">
                                                {t("common.name")}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Label htmlFor="filter_value">
                                        {t("common.filter")}
                                    </Label>
                                    <Input
                                        id="filter_value"
                                        value={filterValue}
                                        onChange={(e) =>
                                            setFilterValue(e.target.value)
                                        }
                                        onBlur={(e) =>
                                            filterSelect(
                                                filterField,
                                                e.target.value,
                                            )
                                        }
                                        className="col-span-2 h-8"
                                    />
                                </div>
                            </div>
                        </PopoverContent>
                    </Popover>
                    {marTemplate ? (
                        <Can module="accounts" action="administer">
                            <Button
                                variant="outline"
                                onClick={handleLoadTemplate}
                            >
                                {t("accounts.load_template")} <Upload />
                            </Button>
                        </Can>
                    ) : null}
                    <Can module="accounts" action="create">
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to="/fokonyvi-szamla/letrehozas">
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <SortableTableHead
                                field="code"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("accounts.code")}
                            </SortableTableHead>
                            <SortableTableHead
                                field="name"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("common.name")}
                            </SortableTableHead>
                            <TableHead>
                                {t("accounts.allows_posting")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => (
                            <TableRow key={item.id}>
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
                                            <Link
                                                to={`/fokonyvi-szamla/reszletek/${item.id}`}
                                            >
                                                <DropdownMenuItem>
                                                    <Eye />{" "}
                                                    {t("common.details")}
                                                </DropdownMenuItem>
                                            </Link>
                                            <Can
                                                module="accounts"
                                                action="update"
                                            >
                                                <Link
                                                    to={`/fokonyvi-szamla/modositas/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Pencil />{" "}
                                                        {t("common.edit")}
                                                    </DropdownMenuItem>
                                                </Link>
                                            </Can>
                                            <DropdownMenuSeparator />
                                            <Can
                                                module="accounts"
                                                action="delete"
                                            >
                                                <DropdownMenuItem
                                                    className="cursor-pointer"
                                                    onClick={() =>
                                                        handleDelete(item.id)
                                                    }
                                                >
                                                    <Trash />{" "}
                                                    {t("common.delete")}
                                                </DropdownMenuItem>
                                            </Can>
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                </TableCell>
                                <TableCell className="font-mono">
                                    {item.code}
                                </TableCell>
                                <TableCell>{item.name}</TableCell>
                                <TableCell>
                                    {item.allows_posting
                                        ? t("common.yes")
                                        : t("common.no")}
                                </TableCell>
                                <TableCell>
                                    <Badge
                                        variant={
                                            item.is_active
                                                ? "default"
                                                : "secondary"
                                        }
                                    >
                                        {item.is_active
                                            ? t("common.active")
                                            : t("common.inactive")}
                                    </Badge>
                                </TableCell>
                            </TableRow>
                        ))}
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
