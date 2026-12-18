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
import { Button } from "@/components/ui";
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
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "../Can";
import { refreshAccess, useAccess } from "../lib/use_access";
import type { Member, Role } from "../lib/admin_service";
import {
    LID_OVERGANG,
    changeRefusal,
    memberName,
    removalRefusal,
    roleLabel,
} from "../lib/admin";
import {
    listMembers,
    listRoles,
    reactivateMember,
    removeMember,
    setMemberRoles,
    suspendMember,
} from "../lib/admin_slice";
import { formatDate, useRunner } from "../lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "./common";
import { RoleChoice } from "./RoleChoice";
import { TransitionNotice } from "./TransitionNotice";

type Confirming = { kind: "remove" | "suspend"; member: Member } | null;

/** The members of the active company: roles, suspension, removal. */
export default function Members() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const access = useAccess();
    const { claims } = useAuth();
    const actorId = claims?.sub ?? null;
    const [members, setMembers] = useState<Member[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [roles, setRoles] = useState<Role[]>([]);
    const [editing, setEditing] = useState<string | null>(null);
    const [chosen, setChosen] = useState<string[]>([]);
    const [confirming, setConfirming] = useState<Confirming>(null);
    const { busy, problem, setProblem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listMembers({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setMembers(result.data.data);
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

    const done = (text: string) => () => {
        toast.add({ type: "success", title: text });
        setEditing(null);
        setConfirming(null);
        load();
        refreshAccess(true);
    };

    const startEditing = (member: Member) => {
        setProblem(null);
        setConfirming(null);
        setEditing(member.user_id);
        setChosen(member.roles.map((role) => role.id));
    };

    const saveRoles = (member: Member) => {
        if (chosen.length === 0) {
            setProblem(t("access.members.at_least_one_role"));
            return;
        }
        void run(
            () =>
                dispatch(
                    setMemberRoles({
                        user_id: member.user_id,
                        role_ids: chosen,
                        silent: true,
                    }),
                ).unwrap(),
            done(t("access.members.saved")),
        );
    };

    const confirm = () => {
        if (confirming === null) return;
        const { kind, member } = confirming;
        const action =
            kind === "remove"
                ? removeMember({ id: member.user_id, silent: true })
                : suspendMember({ id: member.user_id, silent: true });
        void run(
            () => dispatch(action).unwrap(),
            done(
                t(
                    kind === "remove"
                        ? "access.members.removed"
                        : "access.members.suspended",
                ),
            ),
        );
    };

    const reactivate = (member: Member) => {
        void run(
            () =>
                dispatch(
                    reactivateMember({ id: member.user_id, silent: true }),
                ).unwrap(),
            done(t("access.members.reactivated")),
        );
    };

    // The transitional role is offered only to who holds it already.
    const offered = (member: Member) =>
        roles.filter(
            (role) =>
                role.key !== LID_OVERGANG ||
                member.roles.some((held) => held.id === role.id),
        );

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("access.members.title")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Can module="users" action="administer">
                    <TransitionNotice members={members} link={false} />
                </Can>
                <Problem message={problem} />
                {confirming !== null && (
                    <div
                        className="mb-4 flex flex-wrap items-center gap-3 rounded-lg border p-3"
                        data-testid="confirm"
                    >
                        <span>
                            {t(
                                confirming.kind === "remove"
                                    ? "access.members.confirm_remove"
                                    : "access.members.confirm_suspend",
                                { name: memberName(confirming.member) },
                            )}
                        </span>
                        <Button
                            variant="destructive"
                            disabled={busy}
                            onClick={confirm}
                        >
                            {t("access.members.confirm")}
                        </Button>
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={() => setConfirming(null)}
                        >
                            {t("access.cancel")}
                        </Button>
                    </div>
                )}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("access.members.name")}</TableHead>
                            <TableHead>{t("access.members.email")}</TableHead>
                            <TableHead>{t("access.members.roles")}</TableHead>
                            <TableHead>{t("access.members.status")}</TableHead>
                            <TableHead>{t("access.members.since")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={members.length}
                            columns={6}
                            empty={t("access.members.empty")}
                        />
                        {members.map((member) => {
                            const refusal = changeRefusal(
                                access.data,
                                actorId,
                                member,
                                roles,
                            );
                            const removal = removalRefusal(
                                access.data,
                                actorId,
                                member,
                                members,
                                roles,
                            );
                            const suspended = member.status !== "active";
                            return (
                                <React.Fragment key={member.user_id}>
                                    <TableRow data-testid="member-row">
                                        <TableCell>
                                            {memberName(member)}{" "}
                                            {member.user_id === actorId && (
                                                <Badge variant="secondary">
                                                    {t("access.you")}
                                                </Badge>
                                            )}
                                        </TableCell>
                                        <TableCell>{member.email}</TableCell>
                                        <TableCell>
                                            {member.roles
                                                .map((role) =>
                                                    roleLabel(t, role),
                                                )
                                                .join(", ")}
                                        </TableCell>
                                        <TableCell>
                                            <Badge
                                                variant={
                                                    suspended
                                                        ? "destructive"
                                                        : "outline"
                                                }
                                            >
                                                {suspended
                                                    ? t(
                                                          "access.status_suspended",
                                                      )
                                                    : t("access.status_active")}
                                            </Badge>
                                            {!member.account_active && (
                                                <div className="text-muted-foreground text-xs">
                                                    {t(
                                                        "access.account_blocked",
                                                    )}
                                                </div>
                                            )}
                                        </TableCell>
                                        <TableCell>
                                            {formatDate(member.since)}
                                        </TableCell>
                                        <TableCell>
                                            <Can
                                                module="users"
                                                action="administer"
                                            >
                                                {refusal !== null ? (
                                                    <span
                                                        className="text-muted-foreground text-xs"
                                                        data-testid="refusal"
                                                    >
                                                        {t(
                                                            `access.refusals.${refusal}`,
                                                        )}
                                                    </span>
                                                ) : (
                                                    <div className="flex flex-wrap gap-2">
                                                        <Button
                                                            variant="outline"
                                                            size="sm"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                startEditing(
                                                                    member,
                                                                )
                                                            }
                                                        >
                                                            {t(
                                                                "access.members.edit_roles",
                                                            )}
                                                        </Button>
                                                        {suspended ? (
                                                            <Button
                                                                variant="outline"
                                                                size="sm"
                                                                disabled={busy}
                                                                onClick={() =>
                                                                    reactivate(
                                                                        member,
                                                                    )
                                                                }
                                                            >
                                                                {t(
                                                                    "access.members.reactivate",
                                                                )}
                                                            </Button>
                                                        ) : (
                                                            <Button
                                                                variant="outline"
                                                                size="sm"
                                                                disabled={
                                                                    busy ||
                                                                    removal !==
                                                                        null
                                                                }
                                                                onClick={() =>
                                                                    setConfirming(
                                                                        {
                                                                            kind: "suspend",
                                                                            member,
                                                                        },
                                                                    )
                                                                }
                                                            >
                                                                {t(
                                                                    "access.members.suspend",
                                                                )}
                                                            </Button>
                                                        )}
                                                        <Button
                                                            variant="outline"
                                                            size="sm"
                                                            disabled={
                                                                busy ||
                                                                removal !== null
                                                            }
                                                            onClick={() =>
                                                                setConfirming({
                                                                    kind: "remove",
                                                                    member,
                                                                })
                                                            }
                                                        >
                                                            {t(
                                                                "access.members.remove",
                                                            )}
                                                        </Button>
                                                        {removal !== null && (
                                                            <span
                                                                className="text-muted-foreground text-xs"
                                                                data-testid="refusal"
                                                            >
                                                                {t(
                                                                    `access.refusals.${removal}`,
                                                                )}
                                                            </span>
                                                        )}
                                                    </div>
                                                )}
                                            </Can>
                                        </TableCell>
                                    </TableRow>
                                    {editing === member.user_id && (
                                        <TableRow data-testid="role-editor">
                                            <TableCell colSpan={6}>
                                                <div className="mb-2 font-medium">
                                                    {t(
                                                        "access.members.roles_of",
                                                        {
                                                            name: memberName(
                                                                member,
                                                            ),
                                                        },
                                                    )}
                                                </div>
                                                <RoleChoice
                                                    roles={offered(member)}
                                                    chosen={chosen}
                                                    onChange={setChosen}
                                                    actor={access.data}
                                                    name={`member-${member.user_id}`}
                                                />
                                                <div className="mt-3 flex gap-2">
                                                    <Button
                                                        disabled={busy}
                                                        onClick={() =>
                                                            saveRoles(member)
                                                        }
                                                    >
                                                        {t("access.save")}
                                                    </Button>
                                                    <Button
                                                        variant="outline"
                                                        disabled={busy}
                                                        onClick={() =>
                                                            setEditing(null)
                                                        }
                                                    >
                                                        {t("access.cancel")}
                                                    </Button>
                                                </div>
                                            </TableCell>
                                        </TableRow>
                                    )}
                                </React.Fragment>
                            );
                        })}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
