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

import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge.tsx";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "../Can";
import { useAccess } from "../lib/use_access";
import type { FieldErrors, Invitation, Role } from "../lib/admin_service";
import { LID_OVERGANG, roleLabel } from "../lib/admin";
import {
    createInvitation,
    listInvitations,
    listRoles,
    resendInvitation,
    revokeInvitation,
} from "../lib/admin_slice";
import { formatDate, formatDateTime, useRunner } from "../lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "./common";
import { RoleChoice } from "./RoleChoice";

/** Invite by e-mail with roles; the open invitations, resend, revoke. */
export default function Invitations() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const access = useAccess();
    const [invitations, setInvitations] = useState<Invitation[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [roles, setRoles] = useState<Role[]>([]);
    const [email, setEmail] = useState("");
    const [chosen, setChosen] = useState<string[]>([]);
    const [fields, setFields] = useState<FieldErrors>({});
    const { busy, problem, setProblem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listInvitations({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setInvitations(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") setStatus("failed");
            })
            .catch(() => setStatus("failed"));
        dispatch(listRoles({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setRoles(result.data.data);
            })
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const invite = (event: React.SubmitEvent) => {
        event.preventDefault();
        setFields({});
        if (email.trim() === "") {
            setFields({ email: t("access.invitations.email_required") });
            return;
        }
        if (chosen.length === 0) {
            setProblem(t("access.members.at_least_one_role"));
            return;
        }
        void run(
            () =>
                dispatch(
                    createInvitation({
                        email: email.trim(),
                        role_ids: chosen,
                        silent: true,
                    }),
                ).unwrap(),
            () => {
                toast.add({
                    type: "success",
                    title: t("access.invitations.sent"),
                });
                setEmail("");
                setChosen([]);
                load();
            },
            setFields,
        );
    };

    const resend = (invitation: Invitation) =>
        void run(
            () =>
                dispatch(
                    resendInvitation({ id: invitation.id, silent: true }),
                ).unwrap(),
            () => {
                toast.add({
                    type: "success",
                    title: t("access.invitations.resent"),
                });
                load();
            },
        );

    const revoke = (invitation: Invitation) =>
        void run(
            () =>
                dispatch(
                    revokeInvitation({ id: invitation.id, silent: true }),
                ).unwrap(),
            () => {
                toast.add({
                    type: "success",
                    title: t("access.invitations.revoked"),
                });
                load();
            },
        );

    const offered = roles.filter((role) => role.key !== LID_OVERGANG);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("access.invitations.title")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Problem message={problem} />
                <Can module="users" action="administer">
                    <form
                        onSubmit={invite}
                        className="mb-6 space-y-3 rounded-lg border p-4"
                        data-testid="invite-form"
                    >
                        <div className="font-medium">
                            {t("access.invitations.new")}
                        </div>
                        <div className="max-w-md space-y-1">
                            <Label htmlFor="invite-email">
                                {t("access.invitations.email")}
                            </Label>
                            <Input
                                id="invite-email"
                                type="email"
                                autoComplete="off"
                                value={email}
                                aria-invalid={!!fields.email}
                                onChange={(e) => {
                                    setEmail(e.target.value);
                                    setFields({});
                                }}
                            />
                            <FieldErrorV2 error={fields.email ?? undefined} />
                        </div>
                        <div className="space-y-1">
                            <div className="text-sm font-medium">
                                {t("access.invitations.roles")}
                            </div>
                            <RoleChoice
                                roles={offered}
                                chosen={chosen}
                                onChange={setChosen}
                                actor={access.data}
                                name="invite"
                            />
                            <FieldErrorV2
                                error={fields.role_ids ?? undefined}
                            />
                        </div>
                        <Button type="submit" disabled={busy}>
                            {t("access.invitations.send")}
                        </Button>
                    </form>
                </Can>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("access.invitations.email")}
                            </TableHead>
                            <TableHead>
                                {t("access.invitations.roles")}
                            </TableHead>
                            <TableHead>{t("access.members.status")}</TableHead>
                            <TableHead>
                                {t("access.invitations.expires")}
                            </TableHead>
                            <TableHead>
                                {t("access.invitations.sent_count")}
                            </TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={invitations.length}
                            columns={6}
                            empty={t("access.invitations.empty")}
                        />
                        {invitations.map((invitation) => (
                            <TableRow
                                key={invitation.id}
                                data-testid="invitation-row"
                            >
                                <TableCell>{invitation.email}</TableCell>
                                <TableCell>
                                    {invitation.roles
                                        .map((role) => roleLabel(t, role))
                                        .join(", ")}
                                </TableCell>
                                <TableCell>
                                    <Badge
                                        variant={
                                            invitation.expired
                                                ? "destructive"
                                                : "outline"
                                        }
                                    >
                                        {invitation.expired
                                            ? t("access.invitations.expired")
                                            : t("access.invitations.open")}
                                    </Badge>
                                </TableCell>
                                <TableCell>
                                    {formatDateTime(invitation.expires_at)}
                                </TableCell>
                                <TableCell>
                                    {invitation.sent_count}
                                    {" · "}
                                    {formatDate(invitation.created_at)}
                                </TableCell>
                                <TableCell>
                                    <Can module="users" action="administer">
                                        <div className="flex flex-wrap gap-2">
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                disabled={busy}
                                                onClick={() =>
                                                    resend(invitation)
                                                }
                                            >
                                                {t("access.invitations.resend")}
                                            </Button>
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                disabled={busy}
                                                onClick={() =>
                                                    revoke(invitation)
                                                }
                                            >
                                                {t("access.invitations.revoke")}
                                            </Button>
                                        </div>
                                    </Can>
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
