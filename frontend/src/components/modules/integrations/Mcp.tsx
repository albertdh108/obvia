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
import { Button, Checkbox, Label } from "@/components/ui";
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
import { moduleActive, useAccess, useCan } from "../access/lib/use_access";
import { useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import {
    type McpSetting,
    type McpSettings,
    listMcpSettings,
    mcpClientConfig,
    saveMcpSetting,
} from "./lib/service";

/**
 * Settings > Integraties > MCP server (docs/mcp.md, ADR 0020): per
 * integration, whether an AI assistant may use its API keys through MCP,
 * and whether it may also use the write tools; the configuration an MCP
 * client needs. Only while the app MCP server is active; only the
 * bedrijfsbeheerder changes the settings (decision 34, approved by
 * the owner on 26 Dec 2026).
 */
export default function Mcp() {
    const access = useAccess();
    if (!moduleActive(access, "mcp")) return null;
    return <McpCard />;
}

function McpCard() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("integrations", "administer");
    const [settings, setSettings] = useState<McpSettings | null>(null);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        void dispatch(listMcpSettings({ silent: true }))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setSettings(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") {
                    setStatus("failed");
                }
            })
            .catch(() => setStatus("failed"));
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const save = (row: McpSetting, enabled: boolean, writeTools: boolean) =>
        void run(
            () =>
                dispatch(
                    saveMcpSetting({
                        integration_id: row.integration_id,
                        enabled,
                        // Write tools need MCP on (the server refuses
                        // otherwise); MCP off takes them off too.
                        write_tools: enabled && writeTools,
                        silent: true,
                    }),
                ).unwrap(),
            (data) => {
                setSettings(data.data);
                toast.add({
                    type: "success",
                    title: t("integrations.mcp.saved"),
                });
            },
        );

    const config = settings
        ? mcpClientConfig(
              settings.endpoint,
              t("integrations.mcp.key_placeholder"),
          )
        : "";

    return (
        <Card data-testid="mcp-card">
            <CardHeader>
                <CardTitle>{t("integrations.mcp.title")}</CardTitle>
                <p className="text-muted-foreground text-sm">
                    {t("integrations.mcp.intro")}
                </p>
            </CardHeader>
            <CardContent className="flex flex-col gap-4">
                <Problem message={problem} />
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("integrations.integration")}
                            </TableHead>
                            <TableHead>
                                {t("integrations.mcp.enabled")}
                            </TableHead>
                            <TableHead>
                                {t("integrations.mcp.write_tools")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            empty={t("integrations.empty")}
                            count={settings?.integrations.length ?? 0}
                            columns={3}
                        />
                        {status === "ready" &&
                            settings?.integrations.map((row) => (
                                <TableRow
                                    key={row.integration_id}
                                    data-testid={`mcp-${row.integration_name}`}
                                >
                                    <TableCell>
                                        {row.integration_name}
                                    </TableCell>
                                    <TableCell>
                                        <Label className="flex items-center gap-2">
                                            <Checkbox
                                                checked={row.enabled}
                                                disabled={!administers || busy}
                                                onCheckedChange={(on) =>
                                                    save(
                                                        row,
                                                        on === true,
                                                        row.write_tools,
                                                    )
                                                }
                                                data-testid={`mcp-enabled-${row.integration_name}`}
                                            />
                                            {t(
                                                "integrations.mcp.enabled_short",
                                            )}
                                        </Label>
                                    </TableCell>
                                    <TableCell>
                                        <Label className="flex items-center gap-2">
                                            <Checkbox
                                                checked={row.write_tools}
                                                disabled={
                                                    !administers ||
                                                    busy ||
                                                    !row.enabled
                                                }
                                                onCheckedChange={(on) =>
                                                    save(
                                                        row,
                                                        row.enabled,
                                                        on === true,
                                                    )
                                                }
                                                data-testid={`mcp-write-${row.integration_name}`}
                                            />
                                            {t("integrations.mcp.write_short")}
                                        </Label>
                                    </TableCell>
                                </TableRow>
                            ))}
                    </TableBody>
                </Table>
                <p className="text-muted-foreground text-sm">
                    {t("integrations.mcp.write_hint")}
                </p>
                {settings && (
                    <div className="flex flex-col gap-2">
                        <div className="text-sm font-medium">
                            {t("integrations.mcp.config")}
                        </div>
                        <p className="text-muted-foreground text-sm">
                            {t("integrations.mcp.config_hint", {
                                endpoint: settings.endpoint,
                            })}
                        </p>
                        <pre
                            className="bg-muted overflow-x-auto rounded-md p-3 text-xs"
                            data-testid="mcp-config"
                        >
                            {config}
                        </pre>
                        <div>
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() =>
                                    void navigator.clipboard
                                        ?.writeText(config)
                                        .then(() =>
                                            toast.add({
                                                type: "success",
                                                title: t("integrations.copied"),
                                            }),
                                        )
                                }
                                data-testid="mcp-copy"
                            >
                                {t("integrations.copy")}
                            </Button>
                        </div>
                        <p className="text-muted-foreground text-sm">
                            {t("integrations.mcp.untrusted_hint")}
                        </p>
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
