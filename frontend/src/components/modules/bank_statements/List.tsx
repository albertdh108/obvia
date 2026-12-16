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
import { Eye, Funnel, MoreHorizontal, Trash, Upload } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { Button, Label } from "@/components/ui";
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
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import type { StatementSummary } from "./lib/schemas";
import { importCoda, list, remove } from "./lib/slice";
import { BANK_ROUTE } from "./lib/route";
import { StatementStatus } from "./StatementStatus";
import { statementNumber } from "./lib/helpers";
import { Can } from "@/components/modules/access/Can";

const STATUSES = ["draft", "posted"] as const;

/** The bank statements read from CODA or camt.053 files. */
export default function List() {
    const { t } = useTranslation();
    // The import for a company whose pack reads a bank format (CODA,
    // camt.053); shown while unknown (the server refuses what the pack
    // lacks). The server tells the format by the file.
    const companyPack = useCompanyPack();
    const formats = companyPack?.bank_formats ?? ["coda"];
    const canImport = formats.length > 0;
    const importLabel = formats.includes("camt053")
        ? t("bank.import_camt053")
        : t("bank.import_coda");
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const input = React.useRef<HTMLInputElement>(null);
    const [busy, setBusy] = React.useState(false);
    const [data, setData] = React.useState<StatementSummary[]>([]);
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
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
        filterBy,
        filterValue,
    } = useDataDisplayCommon({
        defaultOrderBy: "display_number",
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
                        if (data) setData(data);
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleDelete = (id: string) => {
        dispatch(remove({ uuid: id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: refresh }))
            .catch(() => undefined);
    };

    const upload = async (files: FileList | null) => {
        const file = files?.[0];
        if (input.current) input.current.value = "";
        if (!file) return;
        setBusy(true);
        const result = await dispatch(importCoda({ file })).unwrap();
        setBusy(false);
        // Errors (wrong file, already read, unknown IBAN) are shown by the thunk.
        if (result.kind !== "success") return;
        const ids = result.data;
        toast.add({
            type: "success",
            title: t("bank.imported", { count: ids.length }),
        });
        if (ids.length === 1) navigate(`${BANK_ROUTE}/reszletek/${ids[0]}`);
        else refresh();
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.bank_statements")}</CardTitle>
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
                                <Label htmlFor="filter_status">
                                    {t("common.status")}
                                </Label>
                                <Select
                                    value={
                                        filterBy === "status" ? filterValue : ""
                                    }
                                    onValueChange={(value) =>
                                        filterSelect("status", value)
                                    }
                                >
                                    <SelectTrigger
                                        id="filter_status"
                                        className="col-span-2 h-8 w-full"
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {STATUSES.map((status) => (
                                            <SelectItem
                                                key={status}
                                                value={status}
                                            >
                                                {status === "draft"
                                                    ? t("bank.status_draft")
                                                    : t("bank.status_posted")}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Label htmlFor="filter_journal">
                                    {t("bank.journal")}
                                </Label>
                                <div className="col-span-2">
                                    <OptionCombobox
                                        id="filter_journal"
                                        options={journals}
                                        value={
                                            filterBy === "journal_id"
                                                ? filterValue
                                                : ""
                                        }
                                        onChange={(value) =>
                                            filterSelect("journal_id", value)
                                        }
                                        placeholder={t(
                                            "invoicing_settings.choose_journal",
                                        )}
                                    />
                                </div>
                            </div>
                        </PopoverContent>
                    </Popover>
                    {canImport ? (
                        <>
                            <input
                                ref={input}
                                type="file"
                                className="hidden"
                                data-testid="coda-input"
                                onChange={(e) => {
                                    void upload(e.target.files);
                                }}
                            />
                            <Can module="bank" action="create">
                                <Button
                                    style={{ color: "green" }}
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => input.current?.click()}
                                >
                                    {importLabel} <Upload color="green" />
                                </Button>
                            </Can>
                        </>
                    ) : null}
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <TableHead>{t("bank.number")}</TableHead>
                            <SortableTableHead
                                field="new_balance_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("bank.date")}
                            </SortableTableHead>
                            <TableHead>{t("bank.journal")}</TableHead>
                            <TableHead className="text-right">
                                {t("bank.old_balance")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("bank.new_balance")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => {
                            const view = `${BANK_ROUTE}/reszletek/${item.id}`;
                            return (
                                <TableRow
                                    key={item.id}
                                    data-testid="statement-row"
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
                                                            module="bank"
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
                                        <Link className="underline" to={view}>
                                            {statementNumber(t, item)}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.new_balance_date)}
                                    </TableCell>
                                    <TableCell className="font-mono">
                                        {item.journal_code ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.old_balance)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.new_balance)}
                                    </TableCell>
                                    <TableCell>
                                        <StatementStatus status={item.status} />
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
