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
import { Eye, Funnel, MoreHorizontal, Pencil, Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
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
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import { deleteItem, list } from "./lib/slice";
import type { EntrySummary } from "./lib/schemas";
import { EntryStatus } from "./EntryStatus";
import { Can } from "@/components/modules/access/Can";

const FILTER_FIELDS = [
    "journal_id",
    "fiscal_year_id",
    "status",
    "description",
] as const;
type FilterField = (typeof FILTER_FIELDS)[number];

function isFilterField(value: string): value is FilterField {
    return (FILTER_FIELDS as readonly string[]).includes(value);
}

export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<EntrySummary[]>([]);
    const [filterField, setFilterField] =
        React.useState<FilterField>("journal_id");
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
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
        defaultOrderBy: "entry_date",
        defaultOrder: "desc",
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

    const applyFilter = (value: string) => {
        setFilterValue(value);
        filterSelect(filterField, value);
    };

    const filterOptions =
        filterField === "journal_id"
            ? journals
            : filterField === "fiscal_year_id"
              ? fiscalYears
              : filterField === "status"
                ? [
                      { value: "draft", title: t("common.draft") },
                      {
                          value: "posted",
                          title: t("journal_entries.status_posted"),
                      },
                  ]
                : null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.journal_entries")}</CardTitle>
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
                            <div className="grid grid-cols-3 items-center gap-4">
                                <Label htmlFor="filter_field">
                                    {t("journal_entries.filter_on")}
                                </Label>
                                <Select
                                    value={filterField}
                                    onValueChange={(value) => {
                                        if (isFilterField(value)) {
                                            setFilterField(value);
                                            setFilterValue("");
                                        }
                                    }}
                                >
                                    <SelectTrigger
                                        id="filter_field"
                                        className="col-span-2 h-8 w-full"
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="journal_id">
                                            {t("journals.entity")}
                                        </SelectItem>
                                        <SelectItem value="fiscal_year_id">
                                            {t("fiscal_years.entity")}
                                        </SelectItem>
                                        <SelectItem value="status">
                                            {t("common.status")}
                                        </SelectItem>
                                        <SelectItem value="description">
                                            {t("common.description")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <Label htmlFor="filter_value">
                                    {t("common.filter")}
                                </Label>
                                {filterOptions === null ? (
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
                                ) : (
                                    <Select
                                        value={filterValue}
                                        onValueChange={applyFilter}
                                    >
                                        <SelectTrigger
                                            id="filter_value"
                                            className="col-span-2 h-8 w-full"
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {filterOptions.map((option) => (
                                                <SelectItem
                                                    key={option.value}
                                                    value={option.value}
                                                >
                                                    {option.title}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                            </div>
                        </PopoverContent>
                    </Popover>
                    <Can module="journal_entries" action="create">
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to="/konyveles/letrehozas">
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <TableHead>{t("journal_entries.number")}</TableHead>
                            <SortableTableHead
                                field="entry_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("accounting.date")}
                            </SortableTableHead>
                            <TableHead>{t("journals.entity")}</TableHead>
                            <TableHead>{t("common.description")}</TableHead>
                            <TableHead className="text-right">
                                {t("accounting.total")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => {
                            const draft = item.status === "draft";
                            return (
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
                                                    to={`/konyveles/reszletek/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Eye />{" "}
                                                        {t("common.details")}
                                                    </DropdownMenuItem>
                                                </Link>
                                                {draft ? (
                                                    <>
                                                        <Can
                                                            module="journal_entries"
                                                            action="update"
                                                        >
                                                            <Link
                                                                to={`/konyveles/modositas/${item.id}`}
                                                            >
                                                                <DropdownMenuItem>
                                                                    <Pencil />{" "}
                                                                    {t(
                                                                        "common.edit",
                                                                    )}
                                                                </DropdownMenuItem>
                                                            </Link>
                                                        </Can>
                                                        <DropdownMenuSeparator />
                                                        <Can
                                                            module="journal_entries"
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
                                    <TableCell className="font-mono">
                                        <Link
                                            className="underline"
                                            to={`/konyveles/reszletek/${item.id}`}
                                        >
                                            {item.display_number ?? "–"}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.entry_date)}
                                    </TableCell>
                                    <TableCell>{item.journal_code}</TableCell>
                                    <TableCell>{item.description}</TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.total_debit)}
                                    </TableCell>
                                    <TableCell>
                                        <EntryStatus status={item.status} />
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
