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

import { useEffect, useState } from "react";
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { ChevronRight } from "lucide-react";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks";
import {
    moduleActive,
    useAccess,
    useCan,
} from "@/components/modules/access/lib/use_access";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { listMembers } from "@/components/modules/access/lib/admin_slice";
import { transitionalMembers } from "@/components/modules/access/lib/admin";
import { toApprove } from "@/components/modules/payments/lib/slice";
import { count as followupCount } from "@/components/modules/followup/lib/slice";
import { count as assetCount } from "@/components/modules/assets/lib/api";
import { count as valuationCount } from "@/components/modules/stock_valuation/lib/api";
import { orderCounts } from "@/components/modules/purchase_orders/lib/api";
import { pendingCount } from "@/components/modules/approvals/lib/api";
import { list as listVatReturns } from "@/components/modules/vat_returns/lib/slice";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { cn } from "@/lib/utils";
import {
    type DraftKind,
    type TodoFacts,
    type VatDue,
    countDrafts,
    nextVatReturn,
    todoLines,
} from "./lib/todo";

/** The number of drafts of one kind, read when the user may see them. */
function useDraftCount(kind: DraftKind, allowed: boolean): number | undefined {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState<number | undefined>(undefined);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(countDrafts({ kind, silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setCount(result.data.meta.total);
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch, kind]);
    return allowed ? count : undefined;
}

/** The next VAT return due, by the pack's rule. */
function useVatDue(allowed: boolean, dueDays: number | null): VatDue | null {
    const dispatch = useAppDispatch();
    const [due, setDue] = useState<VatDue | null>(null);
    const asks = allowed && dueDays !== null;
    useEffect(() => {
        if (!asks) return;
        const request = dispatch(listVatReturns({ query: null, silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setDue(nextVatReturn(result.data.data, dueDays, today()));
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [asks, dispatch, dueDays]);
    return asks ? due : null;
}

/** The batch payments waiting for approval. */
function useBatchesToApprove(allowed: boolean): number | undefined {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState<number | undefined>(undefined);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(toApprove({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setCount(result.data.data);
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? count : undefined;
}

/** The customers a follow-up is due for today. */
function useFollowupDue(allowed: boolean): number | undefined {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState<number | undefined>(undefined);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(followupCount({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setCount(result.data.data);
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? count : undefined;
}

/** Assets to confirm and depreciation lines due. */
function useAssetTodo(allowed: boolean): TodoFacts["assets"] {
    const dispatch = useAppDispatch();
    const [todo, setTodo] = useState<TodoFacts["assets"]>(undefined);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(assetCount({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setTodo({
                        toConfirm: result.data.data.to_confirm,
                        dueLines: result.data.data.due_lines,
                    });
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? todo : undefined;
}

/** Stock movements not valued and layers waiting for an entry. */
function useValuationTodo(allowed: boolean): TodoFacts["stockValuation"] {
    const dispatch = useAppDispatch();
    const [todo, setTodo] = useState<TodoFacts["stockValuation"]>(undefined);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(valuationCount({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setTodo({
                        pending: result.data.data.pending_movements,
                        waiting: result.data.data.waiting_entries,
                        failed: result.data.data.failed,
                    });
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? todo : undefined;
}

/**
 * Bill lines whose price difference could not be booked. A build without
 * purchase orders never asks, so their API code is not in it
 * (docs/build-profiles.md).
 */
function usePriceDifferenceTodo(allowed: boolean): number | undefined {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState<number | undefined>(undefined);
    useEffect(() => {
        if (!__OBVIA_PURCHASE_ORDERS__ || !allowed) return;
        const request = dispatch(orderCounts({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setCount(result.data.data.price_differences ?? 0);
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? count : undefined;
}

/**
 * The requests of integrations that wait for a person. A build without
 * approvals never asks, so their API code is not in it.
 */
function usePendingApprovals(allowed: boolean): number | undefined {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState<number | undefined>(undefined);
    useEffect(() => {
        if (!__OBVIA_APPROVALS__ || !allowed) return;
        const request = dispatch(pendingCount({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setCount(result.data.data.pending);
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? count : undefined;
}

/** The members still on the transitional role lid (overgang). */
function useTransitional(allowed: boolean): number {
    const dispatch = useAppDispatch();
    const [count, setCount] = useState(0);
    useEffect(() => {
        if (!allowed) return;
        const request = dispatch(listMembers({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setCount(transitionalMembers(result.data.data).length);
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [allowed, dispatch]);
    return allowed ? count : 0;
}

/**
 * The short list of what waits, each line a link: drafts, the next VAT
 * return, members on the transitional role. Each is read only with the
 * permission to see it.
 */
export function Todo() {
    const { t } = useTranslation();
    const { hasActiveDatabase: company } = useAuth();
    const pack = useCompanyPack();
    const sales = useCan("sales_invoices", "view") && company;
    const orders = useCan("sales_orders", "view") && company;
    const deliveries = useCan("deliveries", "view") && company;
    const purchases = useCan("purchase_invoices", "view") && company;
    const bank = useCan("bank", "view") && company;
    // Purchase orders left out of this build: no lines that link to their
    // pages (docs/build-profiles.md).
    const purchaseOrders =
        useCan("purchase_orders", "view") &&
        company &&
        __OBVIA_PURCHASE_ORDERS__;
    const approvesOrders =
        useCan("purchase_orders", "approve") &&
        company &&
        __OBVIA_PURCHASE_ORDERS__;
    const receipts =
        useCan("receipts", "view") && company && __OBVIA_PURCHASE_ORDERS__;
    const vat =
        useCan("vat_returns", "view") &&
        company &&
        pack !== null &&
        pack.reports.includes("vat_returns");
    const access = useAccess();
    const approvals =
        useCan("approvals", "view") &&
        moduleActive(access, "approvals") &&
        company &&
        __OBVIA_APPROVALS__;
    const administers = useCan("users", "administer") && company;
    const approves = useCan("payments", "approve") && company;
    const followup = useCan("followup", "view") && company;
    const assets = useCan("assets", "view") && company;
    const valuation = useCan("stock_valuation", "view") && company;
    const facts: TodoFacts = {
        drafts: {
            sales: useDraftCount("sales", sales),
            orders: useDraftCount("orders", orders),
            deliveries: useDraftCount("deliveries", deliveries),
            purchases: useDraftCount("purchases", purchases),
            bank: useDraftCount("bank", bank),
            purchase_to_approve: useDraftCount(
                "purchase_to_approve",
                approvesOrders,
            ),
            purchase_to_bill: useDraftCount("purchase_to_bill", purchaseOrders),
            receipts: useDraftCount("receipts", receipts),
        },
        vat: useVatDue(vat, pack?.vat_return_due_days ?? null),
        transitional: useTransitional(administers),
        approvalsPending: usePendingApprovals(approvals),
        batchesToApprove: useBatchesToApprove(approves),
        followupDue: useFollowupDue(followup),
        assets: useAssetTodo(assets),
        stockValuation: useValuationTodo(valuation),
        priceDifferences: usePriceDifferenceTodo(purchaseOrders),
    };
    if (!company) return null;
    const lines = todoLines(facts, formatDate);
    return (
        <Card data-testid="todo">
            <CardHeader>
                <CardTitle>{t("todo.title")}</CardTitle>
            </CardHeader>
            <CardContent>
                {lines.length === 0 ? (
                    <p className="text-sm text-muted-foreground">
                        {t("todo.nothing")}
                    </p>
                ) : (
                    <ul className="divide-y">
                        {lines.map((line) => (
                            <li key={line.key}>
                                <Link
                                    to={line.to}
                                    className={cn(
                                        "flex items-center justify-between gap-2 py-2 text-sm hover:underline",
                                        line.urgent ? "text-destructive" : "",
                                    )}
                                >
                                    {t(line.text, line.values)}
                                    <ChevronRight className="size-4 shrink-0" />
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </CardContent>
        </Card>
    );
}
