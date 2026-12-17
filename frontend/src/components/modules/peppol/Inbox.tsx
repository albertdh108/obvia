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
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@/components/ui/card";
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
import { formatDateLocal } from "@/lib/utils.ts";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks.ts";
import type { InboxItem } from "./lib/schemas";
import { fetchPeppol, peppolInbox, retryImport } from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

/**
 * Received Peppol documents that could not become a draft purchase invoice
 * (unknown tax rate, unreadable), with the reason and a retry once the
 * setting is fixed. "Fetch now" reads the access point's inbox.
 */
export default function PeppolInbox() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const { claims } = useAuth();
    const [items, setItems] = React.useState<InboxItem[] | null>(null);
    const [busy, setBusy] = React.useState(false);

    const load = useCallback(async () => {
        const result = await dispatch(peppolInbox({})).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setItems(data) });
    }, [dispatch]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    const fetchNow = async () => {
        setBusy(true);
        const result = await dispatch(fetchPeppol({})).unwrap();
        setBusy(false);
        if (result.kind === "success")
            toast.add({ type: "success", title: t("peppol.fetched") });
        if (result.kind !== "aborted") void load();
    };

    const retry = async (id: string) => {
        setBusy(true);
        const result = await dispatch(retryImport({ id })).unwrap();
        setBusy(false);
        if (result.kind === "success")
            toast.add({ type: "success", title: t("peppol.retried") });
        if (result.kind !== "aborted") void load();
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("peppol.inbox_title")}</CardTitle>
                <CardDescription>{t("peppol.inbox_hint")}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                <div className="flex justify-end">
                    <Can module="purchase_invoices" action="create">
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={() => void fetchNow()}
                        >
                            {t("peppol.fetch")}
                        </Button>
                    </Can>
                </div>
                {items !== null && items.length === 0 ? (
                    <p
                        className="text-sm text-muted-foreground"
                        data-testid="inbox-empty"
                    >
                        {t("peppol.inbox_empty")}
                    </p>
                ) : (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("peppol.received_at")}</TableHead>
                                <TableHead>{t("peppol.sender")}</TableHead>
                                <TableHead>
                                    {t("peppol.document_number")}
                                </TableHead>
                                <TableHead>{t("peppol.reason")}</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {(items ?? []).map((item) => (
                                <TableRow key={item.id} data-testid="inbox-row">
                                    <TableCell>
                                        {item.received_at
                                            ? formatDateLocal(
                                                  item.received_at,
                                                  claims?.tz,
                                              )
                                            : ""}
                                    </TableCell>
                                    <TableCell>
                                        {item.supplier_name ?? ""}
                                        {item.counterparty_id ? (
                                            <div className="font-mono text-xs text-muted-foreground">
                                                {item.counterparty_id}
                                            </div>
                                        ) : null}
                                    </TableCell>
                                    <TableCell>
                                        {item.document_number ?? ""}
                                    </TableCell>
                                    <TableCell className="text-destructive">
                                        {item.reason ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        <Can
                                            module="purchase_invoices"
                                            action="create"
                                        >
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() =>
                                                    void retry(item.id)
                                                }
                                            >
                                                {t("peppol.retry")}
                                            </Button>
                                        </Can>
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                )}
            </CardContent>
        </Card>
    );
}
