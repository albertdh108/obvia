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
import { Button, Checkbox } from "@/components/ui";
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
import { useCan } from "../access/lib/use_access";
import { formatDateTime, useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import { saveBlob } from "../vat_returns/lib/helpers";
import {
    type DataExport as Export,
    downloadExport,
    listExports,
    startExport,
} from "./lib/service";
import { size } from "./lib/labels";

/**
 * The full data export of the company (docs/data-export.md): start one,
 * follow it, download it while it lasts (decision 32: the
 * bedrijfsbeheerder and the externe accountant).
 */
export default function DataExport() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const exports_ = useCan("data_export", "export");
    const [list, setList] = useState<Export[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [withPdfs, setWithPdfs] = useState(true);
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        dispatch(listExports({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setList(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") setStatus("failed");
            })
            .catch(() => setStatus("failed"));
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    // While one runs, look again every five seconds.
    const running = list.some((e) => e.status === "running");
    useEffect(() => {
        if (!running) return;
        const timer = setInterval(load, 5000);
        return () => clearInterval(timer);
    }, [running, load]);

    const start = () => {
        void run(
            () =>
                dispatch(
                    startExport({ with_pdfs: withPdfs, silent: true }),
                ).unwrap(),
            () => {
                toast.add({ type: "success", title: t("data_export.started") });
                load();
            },
        );
    };

    const download = (entry: Export) => {
        void run(
            () =>
                dispatch(
                    downloadExport({ id: entry.id, silent: true }),
                ).unwrap(),
            (file) => {
                saveBlob(
                    file.blob,
                    `obvia-export-${entry.created_at.slice(0, 10)}.zip`,
                );
                load();
            },
        );
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("data_export.title")}</CardTitle>
                <p className="text-muted-foreground text-sm">
                    {t("data_export.intro")}
                </p>
            </CardHeader>
            <CardContent>
                <Problem message={problem} />
                {exports_ && (
                    <div className="mb-4 flex flex-wrap items-center gap-4">
                        <label className="flex items-center gap-2 text-sm">
                            <Checkbox
                                checked={withPdfs}
                                onCheckedChange={(on) =>
                                    setWithPdfs(on === true)
                                }
                                data-testid="with-pdfs"
                            />
                            {t("data_export.with_pdfs")}
                        </label>
                        <Button
                            disabled={busy || running}
                            onClick={start}
                            data-testid="start-export"
                        >
                            {t("data_export.start")}
                        </Button>
                    </div>
                )}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("data_export.when")}</TableHead>
                            <TableHead>{t("data_export.by")}</TableHead>
                            <TableHead>{t("data_export.state")}</TableHead>
                            <TableHead>{t("data_export.file")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={list.length}
                            columns={5}
                            empty={t("data_export.empty")}
                        />
                        {list.map((entry) => (
                            <TableRow key={entry.id} data-testid="export-row">
                                <TableCell>
                                    {formatDateTime(entry.created_at)}
                                </TableCell>
                                <TableCell>{entry.requested_by}</TableCell>
                                <TableCell>
                                    <Badge
                                        variant={
                                            entry.status === "done"
                                                ? "default"
                                                : entry.status === "failed"
                                                  ? "destructive"
                                                  : "secondary"
                                        }
                                    >
                                        {t(
                                            `data_export.status.${entry.status}`,
                                            {
                                                defaultValue: entry.status,
                                            },
                                        )}
                                    </Badge>
                                    {entry.error && (
                                        <div className="text-muted-foreground text-xs">
                                            {entry.error}
                                        </div>
                                    )}
                                </TableCell>
                                <TableCell className="text-xs">
                                    {size(entry.size_bytes)}
                                    {entry.status === "done" &&
                                        entry.expires_at && (
                                            <div className="text-muted-foreground">
                                                {t("data_export.until", {
                                                    at: formatDateTime(
                                                        entry.expires_at,
                                                    ),
                                                })}
                                            </div>
                                        )}
                                    {entry.sha256 && (
                                        <div className="text-muted-foreground break-all">
                                            SHA-256 {entry.sha256}
                                        </div>
                                    )}
                                </TableCell>
                                <TableCell className="text-right">
                                    {exports_ &&
                                        entry.status === "done" &&
                                        entry.mine && (
                                            <Button
                                                size="sm"
                                                disabled={busy}
                                                onClick={() => download(entry)}
                                                data-testid="download-export"
                                            >
                                                {t("data_export.download")}
                                            </Button>
                                        )}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
