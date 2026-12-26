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
import { Link, useSearchParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui";
import { ButtonGroup } from "@/components/ui/button-group";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDateTime } from "../access/lib/admin_run";
import { StatusRow, type LoadStatus } from "../access/admin/common";
import { type Approval, listApprovals } from "./lib/api";
import {
    APPROVALS_ROUTE,
    FILTERS,
    type Filter,
    filterOf,
    operationName,
    statusKey,
    statusVariant,
    summaryLines,
} from "./lib/helpers";
import { OperationLabel, SummaryValue } from "./Labels";

/**
 * Goedkeuringen (docs/approvals.md): the requests of integrations that
 * wait for a person, and the decided ones, newest first; each opens on
 * its detail, where it is approved or rejected.
 */
export default function ApprovalList() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [params, setParams] = useSearchParams();
    const filter = filterOf(params.get("status"));
    // What was read for which tab: another tab reads as loading until its
    // answer comes.
    const [loaded, setLoaded] = useState<{
        filter: Filter;
        rows: Approval[];
        status: LoadStatus;
    } | null>(null);
    const current = loaded?.filter === filter ? loaded : null;
    const rows = current?.rows ?? [];
    const status: LoadStatus = current?.status ?? "loading";

    useEffect(() => {
        const request = dispatch(listApprovals({ status: filter }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setLoaded({
                        filter,
                        rows: result.data.data,
                        status: "ready",
                    });
                } else if (result.kind !== "aborted") {
                    setLoaded({ filter, rows: [], status: "failed" });
                }
            })
            .catch(() => setLoaded({ filter, rows: [], status: "failed" }));
        return () => request.abort();
    }, [dispatch, filter]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("approvals.title")}</CardTitle>
                <p className="text-muted-foreground text-sm">
                    {t("approvals.intro")}
                </p>
            </CardHeader>
            <CardContent>
                <ButtonGroup className="mb-5" aria-label={t("common.status")}>
                    {FILTERS.map((choice) => (
                        <Button
                            key={choice}
                            variant={filter === choice ? "default" : "outline"}
                            aria-pressed={filter === choice}
                            onClick={() => setParams({ status: choice })}
                            data-testid={`approvals-filter-${choice}`}
                        >
                            {t(`approvals.filter.${choice}`)}
                        </Button>
                    ))}
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("approvals.requested_at")}</TableHead>
                            <TableHead>{t("approvals.integration")}</TableHead>
                            <TableHead>{t("approvals.operation")}</TableHead>
                            <TableHead>{t("approvals.what")}</TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead>{t("approvals.expires_at")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={rows.length}
                            columns={6}
                            empty={t("approvals.empty")}
                        />
                        {status === "ready" &&
                            rows.map((row) => (
                                <TableRow
                                    key={row.id}
                                    data-testid="approval-row"
                                >
                                    <TableCell>
                                        <Link
                                            className="underline"
                                            to={`${APPROVALS_ROUTE}/reszletek/${row.id}`}
                                        >
                                            {formatDateTime(row.requested_at)}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        {row.integration_name}
                                    </TableCell>
                                    <TableCell>
                                        <OperationLabel
                                            name={operationName(row.operation)}
                                        />
                                    </TableCell>
                                    <TableCell className="text-sm">
                                        {summaryLines(row.summary)
                                            .filter(
                                                (line) =>
                                                    line.field !==
                                                    "send_peppol",
                                            )
                                            .map((line, index) => (
                                                <span key={line.field}>
                                                    {index > 0 ? " · " : ""}
                                                    <SummaryValue line={line} />
                                                </span>
                                            ))}
                                    </TableCell>
                                    <TableCell>
                                        <Badge
                                            variant={statusVariant(row.status)}
                                        >
                                            {t(statusKey(row.status))}
                                        </Badge>
                                    </TableCell>
                                    <TableCell>
                                        {row.status === "pending"
                                            ? formatDateTime(row.expires_at)
                                            : ""}
                                    </TableCell>
                                </TableRow>
                            ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
