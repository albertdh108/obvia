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

import { useCallback, useEffect, useState } from "react";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { countryName } from "@/i18n/names";
import { accessChanged, useCan } from "../access/lib/use_access";
import { useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import {
    type ModuleInfo,
    activateModule,
    deactivateModule,
    listModules,
    nameIn,
} from "./lib/service";

/**
 * The Apps screen (ADR 0017, Odoo's Apps): the modules of this server for
 * the active company. Only the bedrijfsbeheerder activates or deactivates
 * them (decision 30); the others see the list.
 */
export default function Apps() {
    const { t, i18n } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("company", "administer");
    const [modules, setModules] = useState<ModuleInfo[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listModules({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setModules(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") setStatus("failed");
            })
            .catch(() => setStatus("failed"));
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const name = (id: string) => {
        const found = modules.find((m) => m.id === id);
        return found === undefined ? id : nameIn(found.name, i18n.language);
    };
    const names = (ids: string[]) => ids.map(name).join(", ");

    const change = (module: ModuleInfo, activate: boolean) => {
        const before = new Set(
            modules.filter((m) => m.active).map((m) => m.id),
        );
        void run(
            () =>
                dispatch(
                    (activate ? activateModule : deactivateModule)({
                        id: module.id,
                        silent: true,
                    }),
                ).unwrap(),
            (data) => {
                const after = data.data;
                setModules(after);
                // The menus, tiles and "to do" lines follow the new state.
                accessChanged();
                if (activate) {
                    const switched = after
                        .filter((m) => m.active && !before.has(m.id))
                        .map((m) => nameIn(m.name, i18n.language));
                    toast.add({
                        type: "success",
                        title: t("modules.activated", {
                            names:
                                switched.length > 0
                                    ? switched.join(", ")
                                    : nameIn(module.name, i18n.language),
                        }),
                    });
                } else {
                    toast.add({
                        type: "success",
                        title: t("modules.deactivated", {
                            name: nameIn(module.name, i18n.language),
                        }),
                    });
                }
            },
        );
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("modules.title")}</CardTitle>
                <p className="text-muted-foreground text-sm">
                    {t("modules.intro")}
                </p>
                {!administers && (
                    <p
                        className="text-muted-foreground text-sm"
                        data-testid="only-admin"
                    >
                        {t("modules.only_admin")}
                    </p>
                )}
            </CardHeader>
            <CardContent>
                <Problem message={problem} />
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("modules.module")}</TableHead>
                            <TableHead>{t("modules.state")}</TableHead>
                            {administers && <TableHead />}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={modules.length}
                            columns={administers ? 3 : 2}
                            empty={t("modules.empty")}
                        />
                        {modules.map((module) => (
                            <TableRow
                                key={module.id}
                                data-testid={`module-${module.id}`}
                            >
                                <TableCell>
                                    <div className="font-medium">
                                        {nameIn(module.name, i18n.language)}
                                    </div>
                                    <div className="text-muted-foreground text-sm">
                                        {nameIn(module.summary, i18n.language)}
                                    </div>
                                    {module.depends.length > 0 && (
                                        <div className="text-muted-foreground text-xs">
                                            {t("modules.depends", {
                                                names: names(module.depends),
                                            })}
                                        </div>
                                    )}
                                    {module.required_by.length > 0 && (
                                        <div
                                            className="text-muted-foreground text-xs"
                                            data-testid={`required-${module.id}`}
                                        >
                                            {t("modules.required_by", {
                                                names: names(
                                                    module.required_by,
                                                ),
                                            })}
                                        </div>
                                    )}
                                    {module.country !== null && (
                                        <div className="text-muted-foreground text-xs">
                                            {t("modules.country_only", {
                                                country: countryName(
                                                    module.country,
                                                    module.country,
                                                ),
                                            })}
                                        </div>
                                    )}
                                </TableCell>
                                <TableCell>
                                    {!module.available ? (
                                        <Badge variant="outline">
                                            {t("modules.not_available")}
                                        </Badge>
                                    ) : module.active ? (
                                        <Badge>{t("modules.active")}</Badge>
                                    ) : (
                                        <Badge variant="secondary">
                                            {t("modules.inactive")}
                                        </Badge>
                                    )}
                                </TableCell>
                                {administers && (
                                    <TableCell className="text-right">
                                        {module.available &&
                                            (module.active ? (
                                                <Button
                                                    variant="outline"
                                                    size="sm"
                                                    disabled={
                                                        busy ||
                                                        module.required_by
                                                            .length > 0
                                                    }
                                                    onClick={() =>
                                                        change(module, false)
                                                    }
                                                    data-testid={`deactivate-${module.id}`}
                                                >
                                                    {t("modules.deactivate")}
                                                </Button>
                                            ) : (
                                                <Button
                                                    size="sm"
                                                    disabled={busy}
                                                    onClick={() =>
                                                        change(module, true)
                                                    }
                                                    data-testid={`activate-${module.id}`}
                                                >
                                                    {t("modules.activate")}
                                                </Button>
                                            ))}
                                    </TableCell>
                                )}
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
