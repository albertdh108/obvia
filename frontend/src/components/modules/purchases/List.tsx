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
import { PeppolReceivedBadge } from "@/components/modules/peppol/PeppolStatus";
import React, { useCallback, useEffect } from "react";
import { Link } from "react-router";
import { Eye, Funnel, MoreHorizontal, Pencil, Plus, Trash } from "lucide-react";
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
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import {
    DocumentStatus,
    KindBadge,
} from "@/components/modules/sales/DocumentStatus";
import {
    PaymentStatusBadge,
    PaymentStatusFilter,
} from "@/components/modules/bank_statements/PaymentStatus";
import type { PurchaseInvoiceSummary } from "./lib/schemas";
import { list, remove } from "./lib/slice";
import { PURCHASE_ROUTE } from "./lib/route";
import { Can } from "@/components/modules/access/Can";
import { useCan } from "@/components/modules/access/lib/use_access";
import { PayBillsButton } from "@/components/modules/payments/PayBillsButton";
import { Checkbox } from "@/components/ui";

const STATUSES = ["draft", "final"] as const;
const KIND_FILTERS = ["all", "invoice", "credit_note"] as const;
type KindFilter = (typeof KIND_FILTERS)[number];

function isKindFilter(value: string): value is KindFilter {
    return (KIND_FILTERS as readonly string[]).includes(value);
}

/** The purchase invoices and purchase credit notes. */
export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<PurchaseInvoiceSummary[]>([]);
    // Bills ticked for Betalen (Odoo: select bills, Pay).
    const canPay = useCan("payments", "create");
    const [picked, setPicked] = React.useState<Set<string>>(new Set());
    const payable = (item: PurchaseInvoiceSummary) =>
        item.status === "final" && Number(item.open_amount ?? 0) > 0;
    const suppliers = useSelectOptions(
        useCallback(
            () => dispatch(selectContacts({ role: "supplier" })).unwrap(),
            [dispatch],
        ),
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
        defaultOrderBy: "invoice_date",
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
                        setPicked(new Set());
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

    // The list filters on one field at a time: kind, status or supplier.
    const kindFilter: KindFilter =
        filterBy === "kind" && isKindFilter(filterValue) ? filterValue : "all";

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.purchase_invoices")}</CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    <Select
                        value={kindFilter}
                        onValueChange={(value) => {
                            if (!isKindFilter(value)) return;
                            filterSelect("kind", value === "all" ? "" : value);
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
                    <Popover>
                        <PopoverTrigger asChild>
                            <Button variant="outline">
                                {t("common.filter")} <Funnel />
                            </Button>
                        </PopoverTrigger>
                        <PopoverContent className="w-80">
                            <div className="grid grid-cols-3 items-center gap-4">
                                <Label htmlFor="filter_status">
                                    {t("purchases.filter_status")}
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
                                                {t(`sales.status.${status}`)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Label htmlFor="filter_supplier">
                                    {t("purchases.filter_supplier")}
                                </Label>
                                <div className="col-span-2">
                                    <OptionCombobox
                                        id="filter_supplier"
                                        options={suppliers}
                                        value={
                                            filterBy === "supplier_id"
                                                ? filterValue
                                                : ""
                                        }
                                        onChange={(value) =>
                                            filterSelect("supplier_id", value)
                                        }
                                        placeholder={t(
                                            "purchases.choose_supplier",
                                        )}
                                    />
                                </div>
                                <PaymentStatusFilter
                                    value={
                                        filterBy === "payment_status"
                                            ? filterValue
                                            : ""
                                    }
                                    onChange={(value) =>
                                        filterSelect("payment_status", value)
                                    }
                                />
                            </div>
                        </PopoverContent>
                    </Popover>
                    {canPay ? (
                        <PayBillsButton ids={[...picked]} onPaid={refresh} />
                    ) : null}
                    <Can module="purchase_invoices" action="create">
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to={`${PURCHASE_ROUTE}/letrehozas`}>
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            {canPay ? <TableHead /> : null}
                            <TableHead />
                            <TableHead>{t("purchases.own_number")}</TableHead>
                            <SortableTableHead
                                field="invoice_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("sales.invoice_date")}
                            </SortableTableHead>
                            <TableHead>{t("purchases.supplier")}</TableHead>
                            <TableHead>
                                {t("purchases.supplier_number")}
                            </TableHead>
                            <TableHead>{t("sales.due_date")}</TableHead>
                            <TableHead className="text-right">
                                {t("sales.total_incl")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("bank.open_amount")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => {
                            const view = `${PURCHASE_ROUTE}/reszletek/${item.id}`;
                            return (
                                <TableRow
                                    key={item.id}
                                    data-testid="purchase-row"
                                >
                                    {canPay ? (
                                        <TableCell>
                                            {payable(item) ? (
                                                <Checkbox
                                                    aria-label={t(
                                                        "payments.pick_bill",
                                                    )}
                                                    checked={picked.has(
                                                        item.id,
                                                    )}
                                                    onCheckedChange={(
                                                        checked,
                                                    ) => {
                                                        const next = new Set(
                                                            picked,
                                                        );
                                                        if (checked === true)
                                                            next.add(item.id);
                                                        else
                                                            next.delete(
                                                                item.id,
                                                            );
                                                        setPicked(next);
                                                    }}
                                                />
                                            ) : null}
                                        </TableCell>
                                    ) : null}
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
                                                        <Can
                                                            module="purchase_invoices"
                                                            action="update"
                                                        >
                                                            <Link
                                                                to={`${PURCHASE_ROUTE}/modositas/${item.id}`}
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
                                                            module="purchase_invoices"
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
                                            {item.display_number ??
                                                t("sales.draft_number")}
                                        </Link>{" "}
                                        <KindBadge kind={item.kind} />{" "}
                                        <PeppolReceivedBadge
                                            received={item.peppol_received}
                                        />
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.invoice_date)}
                                    </TableCell>
                                    <TableCell>
                                        {item.supplier_name ?? ""}
                                    </TableCell>
                                    <TableCell>
                                        {item.supplier_number}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.due_date)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.total)}
                                    </TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="open-amount"
                                    >
                                        {item.open_amount
                                            ? formatAmount(item.open_amount)
                                            : ""}
                                    </TableCell>
                                    <TableCell className="space-x-1">
                                        <DocumentStatus status={item.status} />
                                        <PaymentStatusBadge
                                            status={item.payment_status}
                                        />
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
