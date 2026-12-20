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
    FileText,
    Funnel,
    MoreHorizontal,
    Pencil,
    Plus,
    Trash,
} from "lucide-react";
import { useTranslation } from "react-i18next";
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
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectCustomers } from "@/components/modules/customers/lib/slice";
import type { InvoiceSummary, QuoteSummary } from "./lib/schemas";
import type { DocumentKind } from "./lib/service";
import { deleteDocument, listInvoices, listQuotes } from "./lib/slice";
import { DOCUMENT_ROUTE } from "./document_helpers";
import { DocumentStatus, KindBadge } from "./DocumentStatus";
import {
    PaymentStatusBadge,
    PaymentStatusFilter,
} from "@/components/modules/bank_statements/PaymentStatus";
import {
    PeppolProblemFilter,
    PeppolStatusBadge,
} from "@/components/modules/peppol/PeppolStatus";
import { openDocumentPdf } from "./print";
import { Can } from "@/components/modules/access/Can";

type Summary = QuoteSummary | InvoiceSummary;

const QUOTE_STATUSES = [
    "draft",
    "issued",
    "accepted",
    "rejected",
    "invoiced",
] as const;
const INVOICE_STATUSES = ["draft", "final"] as const;
const KIND_FILTERS = ["all", "invoice", "credit_note"] as const;
type KindFilter = (typeof KIND_FILTERS)[number];

function isKindFilter(value: string): value is KindFilter {
    return (KIND_FILTERS as readonly string[]).includes(value);
}

function isInvoiceSummary(item: Summary): item is InvoiceSummary {
    return "invoice_date" in item;
}

export function DocumentList({
    kind,
}: {
    kind: Exclude<DocumentKind, "order">;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const route = DOCUMENT_ROUTE[kind];
    const [data, setData] = React.useState<Summary[]>([]);
    const customers = useSelectOptions(
        useCallback(() => dispatch(selectCustomers({})).unwrap(), [dispatch]),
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
        const keep = ({
            meta,
            data,
        }: {
            meta?: { page: number; limit: number; total: number } | null;
            data?: Summary[];
        }) => {
            if (meta) {
                setPage(meta.page);
                setLimit(meta.limit);
                setTotal(meta.total);
            }
            if (data) setData(data);
        };
        const request =
            kind === "quote"
                ? dispatch(listQuotes({ query: rawQuery }))
                      .unwrap()
                      .then((result) =>
                          handleApiResult(result, { onSuccess: keep }),
                      )
                : dispatch(listInvoices({ query: rawQuery }))
                      .unwrap()
                      .then((result) =>
                          handleApiResult(result, { onSuccess: keep }),
                      );
        request.catch(() => undefined);
    }, [dispatch, kind, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleDelete = (id: string) => {
        dispatch(deleteDocument({ kind, uuid: id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: refresh }))
            .catch(() => undefined);
    };

    // The list filters on one field at a time; the kind choice of the
    // invoices is that filter on "kind".
    const kindFilter: KindFilter =
        filterBy === "kind" && isKindFilter(filterValue) ? filterValue : "all";
    const statuses = kind === "quote" ? QUOTE_STATUSES : INVOICE_STATUSES;

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {kind === "quote" ? t("nav.quotes") : t("nav.invoices")}
                </CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    {kind === "invoice" ? (
                        <Select
                            value={kindFilter}
                            onValueChange={(value) => {
                                if (!isKindFilter(value)) return;
                                filterSelect(
                                    "kind",
                                    value === "all" ? "" : value,
                                );
                            }}
                        >
                            <SelectTrigger
                                aria-label={t("invoices.show")}
                                className="w-48"
                                data-testid="kind-filter"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="all">
                                    {t("invoices.filter_all")}
                                </SelectItem>
                                <SelectItem value="invoice">
                                    {t("invoices.filter_invoices")}
                                </SelectItem>
                                <SelectItem value="credit_note">
                                    {t("invoices.filter_credit_notes")}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    ) : null}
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
                                        {statuses.map((status) => (
                                            <SelectItem
                                                key={status}
                                                value={status}
                                            >
                                                {t(`sales.status.${status}`)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Label htmlFor="filter_customer">
                                    {t("sales.customer")}
                                </Label>
                                <div className="col-span-2">
                                    <OptionCombobox
                                        id="filter_customer"
                                        options={customers}
                                        value={
                                            filterBy === "customer_id"
                                                ? filterValue
                                                : ""
                                        }
                                        onChange={(value) =>
                                            filterSelect("customer_id", value)
                                        }
                                        placeholder={t("sales.choose_customer")}
                                    />
                                </div>
                                {kind === "invoice" ? (
                                    <PaymentStatusFilter
                                        value={
                                            filterBy === "payment_status"
                                                ? filterValue
                                                : ""
                                        }
                                        onChange={(value) =>
                                            filterSelect(
                                                "payment_status",
                                                value,
                                            )
                                        }
                                    />
                                ) : null}
                                {kind === "invoice" ? (
                                    <PeppolProblemFilter
                                        checked={
                                            filterBy === "peppol_problem" &&
                                            filterValue === "true"
                                        }
                                        onChange={(checked) =>
                                            filterSelect(
                                                "peppol_problem",
                                                checked ? "true" : "",
                                            )
                                        }
                                    />
                                ) : null}
                            </div>
                        </PopoverContent>
                    </Popover>
                    <Can
                        module={kind === "quote" ? "quotes" : "sales_invoices"}
                        action="create"
                    >
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to={`${route}/letrehozas`}>
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <TableHead>{t("sales.number")}</TableHead>
                            <SortableTableHead
                                field={
                                    kind === "quote"
                                        ? "quote_date"
                                        : "invoice_date"
                                }
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {kind === "quote"
                                    ? t("sales.quote_date")
                                    : t("sales.invoice_date")}
                            </SortableTableHead>
                            <TableHead>{t("sales.customer")}</TableHead>
                            <TableHead>
                                {kind === "quote"
                                    ? t("sales.valid_until")
                                    : t("sales.due_date")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("sales.total_incl")}
                            </TableHead>
                            {kind === "invoice" ? (
                                <TableHead className="text-right">
                                    {t("bank.open_amount")}
                                </TableHead>
                            ) : null}
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => {
                            const invoice = isInvoiceSummary(item)
                                ? item
                                : null;
                            const quote = invoice
                                ? null
                                : (item as QuoteSummary);
                            const draft = item.status === "draft";
                            return (
                                <TableRow
                                    key={item.id}
                                    data-testid="document-row"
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
                                                <Link
                                                    to={`${route}/reszletek/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Eye />{" "}
                                                        {t("common.details")}
                                                    </DropdownMenuItem>
                                                </Link>
                                                <DropdownMenuItem
                                                    className="cursor-pointer"
                                                    onClick={() =>
                                                        openDocumentPdf(
                                                            dispatch,
                                                            kind,
                                                            item.id,
                                                        )
                                                    }
                                                >
                                                    <FileText />{" "}
                                                    {t("sales.pdf")}
                                                </DropdownMenuItem>
                                                {draft ? (
                                                    <>
                                                        <Can
                                                            module={
                                                                kind === "quote"
                                                                    ? "quotes"
                                                                    : "sales_invoices"
                                                            }
                                                            action="update"
                                                        >
                                                            <Link
                                                                to={`${route}/modositas/${item.id}`}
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
                                                            module={
                                                                kind === "quote"
                                                                    ? "quotes"
                                                                    : "sales_invoices"
                                                            }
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
                                            to={`${route}/reszletek/${item.id}`}
                                        >
                                            {item.display_number ??
                                                t("sales.draft_number")}
                                        </Link>{" "}
                                        {invoice ? (
                                            <KindBadge kind={invoice.kind} />
                                        ) : null}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(
                                            invoice
                                                ? invoice.invoice_date
                                                : quote?.quote_date,
                                        )}
                                    </TableCell>
                                    <TableCell>
                                        {item.customer_name ?? ""}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(
                                            invoice
                                                ? invoice.due_date
                                                : quote?.valid_until,
                                        )}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.total)}
                                    </TableCell>
                                    {invoice ? (
                                        <TableCell
                                            className="text-right"
                                            data-testid="open-amount"
                                        >
                                            {invoice.open_amount
                                                ? formatAmount(
                                                      invoice.open_amount,
                                                  )
                                                : ""}
                                        </TableCell>
                                    ) : null}
                                    <TableCell className="space-x-1">
                                        <DocumentStatus status={item.status} />
                                        {invoice ? (
                                            <PaymentStatusBadge
                                                status={invoice.payment_status}
                                            />
                                        ) : null}
                                        {invoice ? (
                                            <PeppolStatusBadge
                                                status={invoice.peppol_status}
                                            />
                                        ) : null}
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
