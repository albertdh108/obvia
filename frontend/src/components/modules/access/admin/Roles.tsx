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
import { Check } from "lucide-react";
import { Button, Checkbox, FieldErrorV2, Input, Label } from "@/components/ui";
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
import { Textarea } from "@/components/ui/textarea.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "../Can";
import { refreshAccess, useAccess } from "../lib/use_access";
import type { FieldErrors, Role } from "../lib/admin_service";
import {
    ACTIONS,
    actionLabel,
    catalogue,
    holdsPermission,
    moduleLabel,
    roleLabel,
} from "../lib/admin";
import {
    createRole,
    deleteRole,
    listRoles,
    updateRole,
} from "../lib/admin_slice";
import { useRunner } from "../lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "./common";

type Editor =
    | { mode: "view"; role: Role }
    | {
          mode: "create" | "edit";
          role: Role | null;
          name: string;
          description: string;
          permissions: string[];
      };

/** Every pair of a role, also of a role with all permissions. */
function rolePermissions(role: Role, all: string[]): string[] {
    return role.all_permissions ? all : role.permissions;
}

/**
 * The roles of the company: the standard ones (read only, copy to adapt)
 * and the custom ones (edit, delete), with their permissions as a grid of
 * areas and actions.
 */
export default function Roles() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const access = useAccess();
    const [roles, setRoles] = useState<Role[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [editor, setEditor] = useState<Editor | null>(null);
    const [deleting, setDeleting] = useState<Role | null>(null);
    const [fields, setFields] = useState<FieldErrors>({});
    const { busy, problem, setProblem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listRoles({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setRoles(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") setStatus("failed");
            })
            .catch(() => setStatus("failed"));
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const grid = useMemo(() => catalogue(roles), [roles]);
    const allPairs = useMemo(
        () =>
            grid.flatMap(({ module, actions }) =>
                actions.map((action) => `${module}:${action}`),
            ),
        [grid],
    );
    const columns = ACTIONS.filter((action) =>
        grid.some((row) => row.actions.includes(action)),
    );

    const open = (next: Editor) => {
        setProblem(null);
        setFields({});
        setDeleting(null);
        setEditor(next);
    };

    // A copy keeps only the permissions the user may give.
    const copy = (role: Role) =>
        open({
            mode: "create",
            role: null,
            name: t("access.roles.copy_of", { name: roleLabel(t, role) }),
            description: role.description,
            permissions: rolePermissions(role, allPairs).filter((key) =>
                holdsPermission(access.data, key),
            ),
        });

    const save = (event: React.SubmitEvent) => {
        event.preventDefault();
        if (editor === null || editor.mode === "view") return;
        if (editor.name.trim() === "") {
            setFields({ name: t("access.roles.name_required") });
            return;
        }
        const after = (text: string) => () => {
            toast.add({ type: "success", title: text });
            setEditor(null);
            load();
            refreshAccess(true);
        };
        if (editor.mode === "edit" && editor.role !== null) {
            const id = editor.role.id;
            void run(
                () =>
                    dispatch(
                        updateRole({
                            input: {
                                id,
                                name: editor.name.trim(),
                                description: editor.description,
                                permissions: editor.permissions,
                            },
                            silent: true,
                        }),
                    ).unwrap(),
                after(t("access.roles.saved")),
                setFields,
            );
            return;
        }
        void run(
            () =>
                dispatch(
                    createRole({
                        input: {
                            name: editor.name.trim(),
                            description: editor.description,
                            copy_from: null,
                            permissions: editor.permissions,
                        },
                        silent: true,
                    }),
                ).unwrap(),
            after(t("access.roles.created")),
            setFields,
        );
    };

    const remove = (role: Role) =>
        void run(
            () => dispatch(deleteRole({ id: role.id, silent: true })).unwrap(),
            () => {
                toast.add({
                    type: "success",
                    title: t("access.roles.deleted"),
                });
                setDeleting(null);
                if (editor !== null && editor.role?.id === role.id)
                    setEditor(null);
                load();
            },
        );

    const toggle = (key: string, on: boolean) =>
        setEditor((current) =>
            current === null || current.mode === "view"
                ? current
                : {
                      ...current,
                      permissions: on
                          ? [...current.permissions, key]
                          : current.permissions.filter((x) => x !== key),
                  },
        );

    const shown =
        editor === null
            ? null
            : editor.mode === "view"
              ? rolePermissions(editor.role, allPairs)
              : editor.permissions;

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("access.roles.title")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Problem message={problem} />
                <Can module="users" action="administer">
                    <Button
                        variant="outline"
                        className="mb-4"
                        onClick={() =>
                            open({
                                mode: "create",
                                role: null,
                                name: "",
                                description: "",
                                permissions: [],
                            })
                        }
                    >
                        {t("access.roles.new")}
                    </Button>
                </Can>
                {deleting !== null && (
                    <div
                        className="mb-4 flex flex-wrap items-center gap-3 rounded-lg border p-3"
                        data-testid="confirm"
                    >
                        <span>
                            {t("access.roles.confirm_delete", {
                                name: roleLabel(t, deleting),
                            })}
                        </span>
                        <Button
                            variant="destructive"
                            disabled={busy}
                            onClick={() => remove(deleting)}
                        >
                            {t("access.members.confirm")}
                        </Button>
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={() => setDeleting(null)}
                        >
                            {t("access.cancel")}
                        </Button>
                    </div>
                )}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("access.roles.name")}</TableHead>
                            <TableHead>
                                {t("access.roles.description")}
                            </TableHead>
                            <TableHead>{t("access.roles.holders")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={roles.length}
                            columns={4}
                            empty={t("access.roles.empty")}
                        />
                        {roles.map((role) => (
                            <TableRow key={role.id} data-testid="role-row">
                                <TableCell>
                                    {roleLabel(t, role)}{" "}
                                    <Badge
                                        variant={
                                            role.standard
                                                ? "secondary"
                                                : "outline"
                                        }
                                    >
                                        {role.standard
                                            ? t("access.roles.standard")
                                            : t("access.roles.custom")}
                                    </Badge>
                                </TableCell>
                                <TableCell>{role.description}</TableCell>
                                <TableCell>{role.holders}</TableCell>
                                <TableCell>
                                    <div className="flex flex-wrap gap-2">
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            onClick={() =>
                                                open({ mode: "view", role })
                                            }
                                        >
                                            {t("access.roles.view")}
                                        </Button>
                                        <Can module="users" action="administer">
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                onClick={() => copy(role)}
                                            >
                                                {t("access.roles.copy")}
                                            </Button>
                                            {!role.standard && (
                                                <>
                                                    <Button
                                                        variant="outline"
                                                        size="sm"
                                                        onClick={() =>
                                                            open({
                                                                mode: "edit",
                                                                role,
                                                                name: role.name,
                                                                description:
                                                                    role.description,
                                                                permissions: [
                                                                    ...role.permissions,
                                                                ],
                                                            })
                                                        }
                                                    >
                                                        {t("access.roles.edit")}
                                                    </Button>
                                                    <Button
                                                        variant="outline"
                                                        size="sm"
                                                        onClick={() => {
                                                            setEditor(null);
                                                            setDeleting(role);
                                                        }}
                                                    >
                                                        {t(
                                                            "access.roles.delete",
                                                        )}
                                                    </Button>
                                                </>
                                            )}
                                        </Can>
                                    </div>
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                {editor !== null && shown !== null && (
                    <form
                        onSubmit={save}
                        className="mt-6 space-y-3 rounded-lg border p-4"
                        data-testid="role-editor"
                    >
                        {editor.mode === "view" ? (
                            <div className="space-y-1">
                                <div className="font-medium">
                                    {roleLabel(t, editor.role)}
                                </div>
                                {editor.role.all_permissions && (
                                    <p className="text-sm">
                                        {t("access.roles.all_permissions")}
                                    </p>
                                )}
                                {editor.role.standard && (
                                    <p className="text-muted-foreground text-sm">
                                        {t("access.roles.standard_readonly")}
                                    </p>
                                )}
                            </div>
                        ) : (
                            <>
                                <div className="max-w-md space-y-1">
                                    <Label htmlFor="role-name">
                                        {t("access.roles.name")}
                                    </Label>
                                    <Input
                                        id="role-name"
                                        value={editor.name}
                                        aria-invalid={!!fields.name}
                                        onChange={(e) =>
                                            setEditor({
                                                ...editor,
                                                name: e.target.value,
                                            })
                                        }
                                    />
                                    <FieldErrorV2
                                        error={fields.name ?? undefined}
                                    />
                                </div>
                                <div className="max-w-md space-y-1">
                                    <Label htmlFor="role-description">
                                        {t("access.roles.description")}
                                    </Label>
                                    <Textarea
                                        id="role-description"
                                        value={editor.description}
                                        onChange={(e) =>
                                            setEditor({
                                                ...editor,
                                                description: e.target.value,
                                            })
                                        }
                                    />
                                </div>
                                <p className="text-muted-foreground text-sm">
                                    {t("access.roles.not_yours")}
                                </p>
                            </>
                        )}
                        <div className="overflow-x-auto">
                            <Table data-testid="permission-grid">
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("access.roles.module")}
                                        </TableHead>
                                        {columns.map((action) => (
                                            <TableHead
                                                key={action}
                                                className="text-center"
                                            >
                                                {actionLabel(t, action)}
                                            </TableHead>
                                        ))}
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {grid.map(({ module, actions }) => (
                                        <TableRow key={module}>
                                            <TableCell>
                                                {moduleLabel(t, module)}
                                            </TableCell>
                                            {columns.map((action) => {
                                                const key = `${module}:${action}`;
                                                const label = `${moduleLabel(t, module)}: ${actionLabel(t, action)}`;
                                                const has = shown.includes(key);
                                                return (
                                                    <TableCell
                                                        key={action}
                                                        className="text-center"
                                                    >
                                                        {!actions.includes(
                                                            action,
                                                        ) ? null : editor.mode ===
                                                          "view" ? (
                                                            has && (
                                                                <Check
                                                                    className="mx-auto size-4"
                                                                    aria-label={
                                                                        label
                                                                    }
                                                                />
                                                            )
                                                        ) : (
                                                            <Checkbox
                                                                aria-label={
                                                                    label
                                                                }
                                                                checked={has}
                                                                disabled={
                                                                    !holdsPermission(
                                                                        access.data,
                                                                        key,
                                                                    )
                                                                }
                                                                onCheckedChange={(
                                                                    on,
                                                                ) =>
                                                                    toggle(
                                                                        key,
                                                                        on ===
                                                                            true,
                                                                    )
                                                                }
                                                            />
                                                        )}
                                                    </TableCell>
                                                );
                                            })}
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </div>
                        <div className="flex gap-2">
                            {editor.mode !== "view" && (
                                <Button type="submit" disabled={busy}>
                                    {t("access.save")}
                                </Button>
                            )}
                            <Button
                                type="button"
                                variant="outline"
                                disabled={busy}
                                onClick={() => setEditor(null)}
                            >
                                {editor.mode === "view"
                                    ? t("access.roles.close")
                                    : t("access.cancel")}
                            </Button>
                        </div>
                    </form>
                )}
            </CardContent>
        </Card>
    );
}
