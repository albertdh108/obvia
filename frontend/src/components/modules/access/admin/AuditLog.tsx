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

import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert.tsx";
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
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import { currentLocale } from "@/i18n";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "../Can";
import { useCan } from "../lib/use_access";
import type { AuditEntry, Member, Role } from "../lib/admin_service";
import {
    AUDIT_EVENTS,
    EXPORT_MAX_ROWS,
    describeDetail,
    eventLabel,
    memberName,
    roleLabel,
} from "../lib/admin";
import {
    exportAudit,
    listAudit,
    listMembers,
    listRoles,
} from "../lib/admin_slice";
import { formatDateTime, useRunner } from "../lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "./common";

const PAGE_SIZE = 50;
const SELECT =
    "border-input bg-transparent h-9 rounded-md border px-3 text-sm shadow-xs";

/** The access log of the company: filters, pages, CSV export of a period. */
export default function AuditLog() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const seesUsers = useCan("users", "view");
    const [entries, setEntries] = useState<AuditEntry[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [total, setTotal] = useState(0);
    const [page, setPage] = useState(1);
    const [event, setEvent] = useState("");
    const [user, setUser] = useState("");
    const [members, setMembers] = useState<Member[]>([]);
    const [roles, setRoles] = useState<Role[]>([]);
    const [from, setFrom] = useState("");
    const [to, setTo] = useState("");
    const [truncated, setTruncated] = useState<number | null>(null);
    const { busy, problem, setProblem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listAudit({ event, user_id: user, page, limit: PAGE_SIZE }))
            .unwrap()
            .then((result) => {
                if (result.kind === "aborted") return;
                if (result.kind !== "success") {
                    setStatus("failed");
                    return;
                }
                setEntries(result.data.data);
                setTotal(result.data.meta.total);
                setStatus("ready");
            })
            .catch(() => setStatus("failed"));
    }, [dispatch, event, user, page]);

    useEffect(() => {
        load();
    }, [load]);

    // Names of members and roles, for who may read them (users.view).
    useEffect(() => {
        if (!seesUsers) return;
        dispatch(listMembers({ silent: true }))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setMembers(result.data.data);
            })
            .catch(() => undefined);
        dispatch(listRoles({ silent: true }))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setRoles(result.data.data);
            })
            .catch(() => undefined);
    }, [dispatch, seesUsers]);

    const names = useMemo(
        () => new Map(members.map((m) => [m.user_id, memberName(m)])),
        [members],
    );
    const roleNames = useMemo(
        () => new Map(roles.map((r) => [r.id, roleLabel(t, r)])),
        [roles, t],
    );
    const person = (id: string | null | undefined) =>
        id === null || id === undefined
            ? ""
            : (names.get(id) ?? id.slice(0, 8));
    const pages = Math.max(1, Math.ceil(total / PAGE_SIZE));

    const download = (e: React.SubmitEvent) => {
        e.preventDefault();
        setTruncated(null);
        if (from === "" || to === "") {
            setProblem(t("access.audit.period_required"));
            return;
        }
        void run(
            () =>
                dispatch(
                    exportAudit({
                        from,
                        to,
                        event,
                        user_id: user,
                        silent: true,
                    }),
                ).unwrap(),
            (csv) => {
                saveBlob(csv.blob, `access-log-${from}-${to}.csv`);
                if (csv.truncated) setTruncated(csv.rows);
                else
                    toast.add({
                        type: "success",
                        title: t("access.audit.exported"),
                    });
            },
        );
    };

    const number = (value: number) => value.toLocaleString(currentLocale());

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("access.audit.title")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Problem message={problem} />
                {truncated !== null && (
                    <Alert className="mb-4" data-testid="truncated">
                        <AlertDescription>
                            {t("access.audit.truncated", {
                                rows: number(truncated),
                                max: number(EXPORT_MAX_ROWS),
                            })}
                        </AlertDescription>
                    </Alert>
                )}
                <div className="mb-4 flex flex-wrap items-end gap-4">
                    <div className="space-y-1">
                        <Label htmlFor="audit-event">
                            {t("access.audit.event")}
                        </Label>
                        <select
                            id="audit-event"
                            className={SELECT}
                            value={event}
                            onChange={(e) => {
                                setEvent(e.target.value);
                                setPage(1);
                            }}
                        >
                            <option value="">
                                {t("access.audit.all_events")}
                            </option>
                            {AUDIT_EVENTS.map((key) => (
                                <option key={key} value={key}>
                                    {eventLabel(t, key)}
                                </option>
                            ))}
                        </select>
                    </div>
                    {seesUsers && (
                        <div className="space-y-1">
                            <Label htmlFor="audit-user">
                                {t("access.audit.user")}
                            </Label>
                            <select
                                id="audit-user"
                                className={SELECT}
                                value={user}
                                onChange={(e) => {
                                    setUser(e.target.value);
                                    setPage(1);
                                }}
                            >
                                <option value="">
                                    {t("access.audit.all_users")}
                                </option>
                                {members.map((member) => (
                                    <option
                                        key={member.user_id}
                                        value={member.user_id}
                                    >
                                        {memberName(member)}
                                    </option>
                                ))}
                            </select>
                        </div>
                    )}
                </div>
                <Can module="audit_log" action="export">
                    <form
                        onSubmit={download}
                        className="mb-6 flex flex-wrap items-end gap-4 rounded-lg border p-4"
                        data-testid="export-form"
                    >
                        <div className="font-medium w-full">
                            {t("access.audit.export")}{" "}
                            <span className="text-muted-foreground text-sm font-normal">
                                ({t("access.audit.period_hint")})
                            </span>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="audit-from">
                                {t("access.audit.from")}
                            </Label>
                            <Input
                                id="audit-from"
                                type="date"
                                value={from}
                                onChange={(e) => setFrom(e.target.value)}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="audit-to">
                                {t("access.audit.to")}
                            </Label>
                            <Input
                                id="audit-to"
                                type="date"
                                value={to}
                                onChange={(e) => setTo(e.target.value)}
                            />
                        </div>
                        <Button type="submit" variant="outline" disabled={busy}>
                            {t("access.audit.download")}
                        </Button>
                    </form>
                </Can>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("access.audit.at")}</TableHead>
                            <TableHead>{t("access.audit.event")}</TableHead>
                            <TableHead>{t("access.audit.actor")}</TableHead>
                            <TableHead>{t("access.audit.subject")}</TableHead>
                            <TableHead>{t("access.audit.role")}</TableHead>
                            <TableHead>{t("access.audit.detail")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={entries.length}
                            columns={6}
                            empty={t("access.audit.empty")}
                        />
                        {entries.map((entry) => (
                            <TableRow key={entry.id} data-testid="audit-row">
                                <TableCell>
                                    {formatDateTime(entry.at)}
                                </TableCell>
                                <TableCell>
                                    {eventLabel(t, entry.event)}
                                </TableCell>
                                <TableCell>
                                    {entry.actor_integration
                                        ? t("access.audit.integration", {
                                              name: entry.actor_integration,
                                          })
                                        : entry.actor_user_id
                                          ? person(entry.actor_user_id)
                                          : t("access.audit.system")}
                                </TableCell>
                                <TableCell>
                                    {entry.subject_integration
                                        ? t("access.audit.integration", {
                                              name: entry.subject_integration,
                                          })
                                        : person(entry.subject_user_id)}
                                </TableCell>
                                <TableCell>
                                    {entry.role_id
                                        ? (roleNames.get(entry.role_id) ?? "")
                                        : ""}
                                </TableCell>
                                <TableCell>
                                    {describeDetail(t, entry)}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                <div className="mt-4 flex items-center gap-3">
                    <Button
                        variant="outline"
                        size="sm"
                        disabled={page <= 1}
                        onClick={() => setPage(page - 1)}
                    >
                        {t("access.audit.previous")}
                    </Button>
                    <span className="text-sm">
                        {t("access.audit.page", { page, pages })}
                    </span>
                    <Button
                        variant="outline"
                        size="sm"
                        disabled={page >= pages}
                        onClick={() => setPage(page + 1)}
                    >
                        {t("access.audit.next")}
                    </Button>
                </div>
            </CardContent>
        </Card>
    );
}
