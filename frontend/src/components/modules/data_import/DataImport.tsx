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
import { Button, Input, Label } from "@/components/ui";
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
import type { ApiResult } from "@/lib/api/types";
import { useCan } from "../access/lib/use_access";
import { formatDateTime, useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import { saveBlob } from "../vat_returns/lib/helpers";
import {
    type Connection,
    type Job,
    type JobDetail,
    type Mapping,
    type Target,
    type Template,
    checkConnection,
    deleteConnection,
    deleteJob,
    downloadErrors,
    downloadExample,
    executeJob,
    fetchOdoo,
    fieldsByColumn,
    getJob,
    isBusy,
    listConnections,
    listJobs,
    listTargets,
    listTemplates,
    mapColumn,
    missingRequired,
    saveConnection,
    saveMapping,
    saveTemplate,
    testJob,
    uploadFile,
} from "./lib/service";

const SELECT =
    "border-input bg-transparent h-9 rounded-md border px-3 text-sm shadow-xs";

/**
 * Gegevens importeren (docs/migration.md, decision 33): a file
 * or Odoo into one target; the columns mapped, a test that changes
 * nothing, then the import, all rows or none. As Odoo's import: upload,
 * map, Test, Import.
 */
export default function DataImport() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canCreate = useCan("data_import", "create");
    const canPost = useCan("data_import", "post");
    const canDelete = useCan("data_import", "delete");
    const canAdminister = useCan("data_import", "administer");
    const { busy, problem, run } = useRunner();

    const [targets, setTargets] = useState<Target[]>([]);
    const [jobs, setJobs] = useState<Job[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [detail, setDetail] = useState<JobDetail | null>(null);
    const [mapping, setMapping] = useState<Mapping>({});
    const [target, setTarget] = useState("contacts");
    const [sourceSystem, setSourceSystem] = useState("import");
    const [sourceName, setSourceName] = useState("");
    const [file, setFile] = useState<File | null>(null);
    const [templates, setTemplates] = useState<Template[]>([]);
    const [templateId, setTemplateId] = useState("");
    const [templateName, setTemplateName] = useState("");
    const [connections, setConnections] = useState<Connection[]>([]);
    const [connectionId, setConnectionId] = useState("");
    const [form, setForm] = useState({
        name: "",
        url: "",
        database: "",
        login: "",
        api_key: "",
    });

    const fetchList = useCallback(
        <T,>(
            action: { unwrap: () => Promise<ApiResult<{ data: T }, unknown>> },
            set: (data: T) => void,
            onFail?: () => void,
        ) => {
            action
                .unwrap()
                .then((result) => {
                    if (result.kind === "success") set(result.data.data);
                    else if (result.kind !== "aborted") onFail?.();
                })
                .catch(() => onFail?.());
        },
        [],
    );

    const loadJobs = useCallback(() => {
        fetchList<Job[]>(
            dispatch(listJobs({})),
            (data) => {
                setJobs(data);
                setStatus("ready");
            },
            () => setStatus("failed"),
        );
    }, [dispatch, fetchList]);

    const open = useCallback(
        (id: string) => {
            fetchList<JobDetail>(dispatch(getJob({ id })), (data) => {
                setDetail(data);
                setMapping(data.job.mapping);
            });
        },
        [dispatch, fetchList],
    );

    useEffect(() => {
        fetchList<Target[]>(dispatch(listTargets({})), setTargets);
        fetchList<Connection[]>(dispatch(listConnections({})), setConnections);
        loadJobs();
    }, [dispatch, fetchList, loadJobs]);

    useEffect(() => {
        fetchList<Template[]>(
            dispatch(listTemplates({ target })),
            setTemplates,
        );
    }, [dispatch, fetchList, target]);

    // While a test, an execution or a fetch runs, look again.
    const current = detail?.job;
    const running = current !== undefined && isBusy(current.status);
    useEffect(() => {
        if (!running || current === undefined) return;
        const timer = setInterval(() => {
            open(current.id);
            loadJobs();
        }, 3000);
        return () => clearInterval(timer);
    }, [running, current, open, loadJobs]);

    const usable = targets.filter((x) => x.available && x.allowed);
    const chosen = targets.find((x) => x.key === target);
    const targetLabel = (key: string) =>
        t(`data_import.targets.${key}`, { defaultValue: key });
    const fieldLabel = (key: string) =>
        t(`data_import.fields.${key}`, { defaultValue: key });

    const afterJob = (job: { id: string }) => {
        open(job.id);
        loadJobs();
    };

    const upload = () => {
        if (file === null) return;
        void run(
            () =>
                dispatch(
                    uploadFile({
                        file,
                        target,
                        source_system: sourceSystem,
                        source_name: sourceName.trim() || undefined,
                        template_id: templateId || undefined,
                        silent: true,
                    }),
                ).unwrap(),
            (answer) => {
                setFile(null);
                afterJob(answer.data);
            },
        );
    };

    const example = () => {
        void run(
            () => dispatch(downloadExample({ target, silent: true })).unwrap(),
            (answer) => saveBlob(answer.blob, `obvia-import-${target}.csv`),
        );
    };

    const step = (action: "map" | "test" | "execute" | "delete") => {
        if (current === undefined) return;
        const id = current.id;
        if (action === "map") {
            void run(
                () =>
                    dispatch(
                        saveMapping({ id, mapping, silent: true }),
                    ).unwrap(),
                (answer) => afterJob(answer.data),
            );
        } else if (action === "test") {
            void run(
                () => dispatch(testJob({ id, silent: true })).unwrap(),
                (answer) => afterJob(answer.data),
            );
        } else if (action === "execute") {
            if (!window.confirm(t("data_import.execute_confirm"))) return;
            void run(
                () => dispatch(executeJob({ id, silent: true })).unwrap(),
                (answer) => afterJob(answer.data),
            );
        } else {
            void run(
                () => dispatch(deleteJob({ id, silent: true })).unwrap(),
                () => {
                    setDetail(null);
                    loadJobs();
                },
            );
        }
    };

    const report = () => {
        if (current === undefined) return;
        void run(
            () =>
                dispatch(
                    downloadErrors({ id: current.id, silent: true }),
                ).unwrap(),
            (answer) =>
                saveBlob(answer.blob, `import-${current.target}-errors.csv`),
        );
    };

    const keepTemplate = () => {
        if (current === undefined || templateName.trim() === "") return;
        void run(
            () =>
                dispatch(
                    saveTemplate({
                        job_id: current.id,
                        name: templateName,
                        silent: true,
                    }),
                ).unwrap(),
            () => {
                setTemplateName("");
                toast.add({
                    type: "success",
                    title: t("data_import.template_saved"),
                });
                fetchList<Template[]>(
                    dispatch(listTemplates({ target })),
                    setTemplates,
                );
            },
        );
    };

    const addConnection = () => {
        void run(
            () => dispatch(saveConnection({ ...form, silent: true })).unwrap(),
            () => {
                setForm({
                    name: "",
                    url: "",
                    database: "",
                    login: "",
                    api_key: "",
                });
                fetchList<Connection[]>(
                    dispatch(listConnections({})),
                    setConnections,
                );
            },
        );
    };

    const check = (id: string) => {
        void run(
            () => dispatch(checkConnection({ id, silent: true })).unwrap(),
            (answer) => {
                toast.add({
                    type: answer.data.ok ? "success" : "error",
                    title: answer.data.message,
                });
                fetchList<Connection[]>(
                    dispatch(listConnections({})),
                    setConnections,
                );
            },
        );
    };

    const removeConnection = (id: string) => {
        void run(
            () => dispatch(deleteConnection({ id, silent: true })).unwrap(),
            () =>
                fetchList<Connection[]>(
                    dispatch(listConnections({})),
                    setConnections,
                ),
        );
    };

    const fetch = () => {
        if (connectionId === "") return;
        void run(
            () =>
                dispatch(
                    fetchOdoo({
                        connection_id: connectionId,
                        target,
                        silent: true,
                    }),
                ).unwrap(),
            (answer) => afterJob(answer.data),
        );
    };

    const columnFields = current
        ? fieldsByColumn(current.columns, mapping)
        : [];
    const missing = detail ? missingRequired(detail.fields, mapping) : [];
    const mappingChanged =
        current !== undefined &&
        JSON.stringify(current.mapping) !== JSON.stringify(mapping);
    const tabular = current !== undefined && current.columns.length > 0;

    return (
        <div className="flex flex-col gap-4">
            <Card>
                <CardHeader>
                    <CardTitle>{t("data_import.title")}</CardTitle>
                    <p className="text-muted-foreground text-sm">
                        {t("data_import.intro")}
                    </p>
                </CardHeader>
                <CardContent className="flex flex-col gap-4">
                    <Problem message={problem} />
                    <div className="flex flex-wrap items-end gap-4">
                        <Label className="flex flex-col items-start gap-1">
                            {t("data_import.target")}
                            <select
                                className={SELECT}
                                value={target}
                                onChange={(e) => {
                                    setTarget(e.target.value);
                                    setTemplateId("");
                                }}
                                data-testid="target"
                            >
                                {usable.map((x) => (
                                    <option key={x.key} value={x.key}>
                                        {targetLabel(x.key)}
                                    </option>
                                ))}
                            </select>
                        </Label>
                        {chosen?.tabular !== false && (
                            <Label className="flex flex-col items-start gap-1">
                                {t("data_import.source")}
                                <select
                                    className={SELECT}
                                    value={sourceSystem}
                                    onChange={(e) =>
                                        setSourceSystem(e.target.value)
                                    }
                                    data-testid="source-system"
                                >
                                    <option value="import">
                                        {t("data_import.source_file")}
                                    </option>
                                    <option value="odoo">
                                        {t("data_import.source_odoo_csv")}
                                    </option>
                                </select>
                            </Label>
                        )}
                        {chosen?.tabular !== false && (
                            <Label
                                className="flex flex-col items-start gap-1"
                                title={t("data_import.source_name_help")}
                            >
                                {t("data_import.source_name")}
                                <Input
                                    value={sourceName}
                                    onChange={(e) =>
                                        setSourceName(e.target.value)
                                    }
                                    data-testid="source-name"
                                />
                            </Label>
                        )}
                        {templates.length > 0 && (
                            <Label className="flex flex-col items-start gap-1">
                                {t("data_import.template")}
                                <select
                                    className={SELECT}
                                    value={templateId}
                                    onChange={(e) =>
                                        setTemplateId(e.target.value)
                                    }
                                    data-testid="template"
                                >
                                    <option value="">
                                        {t("data_import.template_suggest")}
                                    </option>
                                    {templates.map((x) => (
                                        <option key={x.id} value={x.id}>
                                            {x.name}
                                        </option>
                                    ))}
                                </select>
                            </Label>
                        )}
                        <Label className="flex flex-col items-start gap-1">
                            {t("data_import.file")}
                            <input
                                type="file"
                                accept={
                                    chosen?.tabular === false
                                        ? ".xml,.zip"
                                        : ".csv,.txt,.xlsx"
                                }
                                className="text-sm"
                                data-testid="import-file"
                                onChange={(e) =>
                                    setFile(e.target.files?.[0] ?? null)
                                }
                            />
                        </Label>
                        {canCreate && (
                            <Button
                                disabled={busy || file === null}
                                onClick={upload}
                                data-testid="upload"
                            >
                                {t("data_import.upload")}
                            </Button>
                        )}
                        {chosen?.tabular !== false && (
                            <Button
                                variant="outline"
                                disabled={busy}
                                onClick={example}
                                data-testid="example"
                            >
                                {t("data_import.example")}
                            </Button>
                        )}
                    </div>
                    {connections.length > 0 &&
                        canCreate &&
                        chosen?.from_odoo !== false && (
                            <div className="flex flex-wrap items-end gap-4">
                                <Label className="flex flex-col items-start gap-1">
                                    {t("data_import.odoo_connection")}
                                    <select
                                        className={SELECT}
                                        value={connectionId}
                                        onChange={(e) =>
                                            setConnectionId(e.target.value)
                                        }
                                        data-testid="connection"
                                    >
                                        <option value="">-</option>
                                        {connections.map((c) => (
                                            <option key={c.id} value={c.id}>
                                                {c.name}
                                            </option>
                                        ))}
                                    </select>
                                </Label>
                                <Button
                                    variant="outline"
                                    disabled={busy || connectionId === ""}
                                    onClick={fetch}
                                    data-testid="fetch-odoo"
                                >
                                    {t("data_import.fetch_odoo")}
                                </Button>
                            </div>
                        )}
                </CardContent>
            </Card>

            {current !== undefined && detail !== null && (
                <Card data-testid="job">
                    <CardHeader>
                        <CardTitle>
                            {targetLabel(current.target)}: {current.file_name}
                        </CardTitle>
                        <div className="flex flex-wrap items-center gap-2 text-sm">
                            <Badge
                                variant={
                                    current.status === "done"
                                        ? "default"
                                        : ["invalid", "failed"].includes(
                                                current.status,
                                            )
                                          ? "destructive"
                                          : "secondary"
                                }
                                data-testid="job-status"
                            >
                                {t(`data_import.status.${current.status}`, {
                                    defaultValue: current.status,
                                })}
                            </Badge>
                            {current.row_count != null && (
                                <span className="text-muted-foreground">
                                    {t("data_import.rows", {
                                        count: current.row_count,
                                    })}
                                </span>
                            )}
                            {current.error && (
                                <span className="text-destructive">
                                    {current.error}
                                </span>
                            )}
                        </div>
                        {current.summary && (
                            <p className="text-sm" data-testid="summary">
                                {t("data_import.summary", {
                                    created: current.summary.created,
                                    updated: current.summary.updated,
                                    unchanged: current.summary.unchanged,
                                    errors: current.summary.errors,
                                    warnings: current.summary.warnings,
                                })}
                            </p>
                        )}
                    </CardHeader>
                    <CardContent className="flex flex-col gap-4">
                        {tabular && (
                            <div className="overflow-x-auto">
                                <Table data-testid="mapping">
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>
                                                {t("data_import.column")}
                                            </TableHead>
                                            <TableHead>
                                                {t("data_import.field")}
                                            </TableHead>
                                            <TableHead>
                                                {t("data_import.preview")}
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {current.columns.map((column, i) => (
                                            <TableRow key={`${column}-${i}`}>
                                                <TableCell>{column}</TableCell>
                                                <TableCell>
                                                    <select
                                                        className={SELECT}
                                                        value={columnFields[i]}
                                                        disabled={
                                                            !canCreate ||
                                                            running ||
                                                            current.status ===
                                                                "done"
                                                        }
                                                        onChange={(e) =>
                                                            setMapping(
                                                                mapColumn(
                                                                    mapping,
                                                                    i,
                                                                    e.target
                                                                        .value,
                                                                ),
                                                            )
                                                        }
                                                        data-testid={`map-${i}`}
                                                    >
                                                        <option value="">
                                                            {t(
                                                                "data_import.not_imported",
                                                            )}
                                                        </option>
                                                        {detail.fields.map(
                                                            (f) => (
                                                                <option
                                                                    key={f.key}
                                                                    value={
                                                                        f.key
                                                                    }
                                                                >
                                                                    {fieldLabel(
                                                                        f.key,
                                                                    )}
                                                                    {f.required
                                                                        ? " *"
                                                                        : ""}
                                                                </option>
                                                            ),
                                                        )}
                                                    </select>
                                                </TableCell>
                                                <TableCell className="text-muted-foreground text-xs">
                                                    {current.preview
                                                        .slice(0, 3)
                                                        .map((r) => r[i] ?? "")
                                                        .join(" | ")}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </div>
                        )}
                        {missing.length > 0 && (
                            <p
                                className="text-destructive text-sm"
                                data-testid="missing"
                            >
                                {t("data_import.missing", {
                                    fields: missing.map(fieldLabel).join(", "),
                                })}
                            </p>
                        )}
                        <div className="flex flex-wrap gap-2">
                            {canCreate && mappingChanged && (
                                <Button
                                    disabled={busy || running}
                                    onClick={() => step("map")}
                                    data-testid="save-mapping"
                                >
                                    {t("data_import.save_mapping")}
                                </Button>
                            )}
                            {canCreate && (
                                <Button
                                    variant="outline"
                                    disabled={
                                        busy ||
                                        running ||
                                        mappingChanged ||
                                        missing.length > 0 ||
                                        current.status === "done" ||
                                        current.file_deleted
                                    }
                                    onClick={() => step("test")}
                                    data-testid="test"
                                >
                                    {t("data_import.test")}
                                </Button>
                            )}
                            {canPost && (
                                <Button
                                    disabled={
                                        busy ||
                                        running ||
                                        current.status !== "tested"
                                    }
                                    onClick={() => step("execute")}
                                    data-testid="execute"
                                >
                                    {t("data_import.execute")}
                                </Button>
                            )}
                            {current.error_count > 0 ||
                            (current.summary?.warnings ?? 0) > 0 ? (
                                <Button
                                    variant="outline"
                                    disabled={busy}
                                    onClick={report}
                                    data-testid="report"
                                >
                                    {t("data_import.report")}
                                </Button>
                            ) : null}
                            {canDelete && !running && (
                                <Button
                                    variant="destructive"
                                    disabled={busy}
                                    onClick={() => step("delete")}
                                    data-testid="delete-job"
                                >
                                    {t("data_import.delete")}
                                </Button>
                            )}
                        </div>
                        {canCreate && tabular && (
                            <div className="flex flex-wrap items-end gap-2">
                                <Label className="flex flex-col items-start gap-1">
                                    {t("data_import.template_name")}
                                    <Input
                                        value={templateName}
                                        onChange={(e) =>
                                            setTemplateName(e.target.value)
                                        }
                                        data-testid="template-name"
                                    />
                                </Label>
                                <Button
                                    variant="outline"
                                    disabled={
                                        busy || templateName.trim() === ""
                                    }
                                    onClick={keepTemplate}
                                    data-testid="save-template"
                                >
                                    {t("data_import.save_template")}
                                </Button>
                            </div>
                        )}
                        {detail.errors.length > 0 && (
                            <Table data-testid="errors">
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("data_import.row")}
                                        </TableHead>
                                        <TableHead>
                                            {t("data_import.field")}
                                        </TableHead>
                                        <TableHead>
                                            {t("data_import.message")}
                                        </TableHead>
                                        <TableHead>
                                            {t("data_import.value")}
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {detail.errors.map((e, i) => (
                                        <TableRow
                                            key={i}
                                            data-testid="error-row"
                                            className={
                                                e.level === "warning"
                                                    ? "text-muted-foreground"
                                                    : ""
                                            }
                                        >
                                            <TableCell>
                                                {e.row_number === 0
                                                    ? t(
                                                          "data_import.whole_file",
                                                      )
                                                    : e.row_number}
                                            </TableCell>
                                            <TableCell>
                                                {e.field
                                                    ? fieldLabel(e.field)
                                                    : ""}
                                            </TableCell>
                                            <TableCell>{e.message}</TableCell>
                                            <TableCell>
                                                {e.value ?? ""}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        )}
                    </CardContent>
                </Card>
            )}

            <Card>
                <CardHeader>
                    <CardTitle>{t("data_import.history")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("data_import.when")}</TableHead>
                                <TableHead>{t("data_import.target")}</TableHead>
                                <TableHead>{t("data_import.file")}</TableHead>
                                <TableHead>{t("data_import.by")}</TableHead>
                                <TableHead>{t("data_import.state")}</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <StatusRow
                                status={status}
                                count={jobs.length}
                                columns={5}
                                empty={t("data_import.empty")}
                            />
                            {jobs.map((job) => (
                                <TableRow
                                    key={job.id}
                                    className="cursor-pointer"
                                    onClick={() => open(job.id)}
                                    data-testid="job-row"
                                >
                                    <TableCell>
                                        {formatDateTime(job.created_at)}
                                    </TableCell>
                                    <TableCell>
                                        {targetLabel(job.target)}
                                    </TableCell>
                                    <TableCell>{job.file_name}</TableCell>
                                    <TableCell>{job.created_by}</TableCell>
                                    <TableCell>
                                        {t(`data_import.status.${job.status}`, {
                                            defaultValue: job.status,
                                        })}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            {canAdminister && (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("data_import.odoo_title")}</CardTitle>
                        <p className="text-muted-foreground text-sm">
                            {t("data_import.odoo_intro")}
                        </p>
                    </CardHeader>
                    <CardContent className="flex flex-col gap-4">
                        {connections.map((c) => (
                            <div
                                key={c.id}
                                className="flex flex-wrap items-center gap-2 text-sm"
                                data-testid="connection-row"
                            >
                                <strong>{c.name}</strong>
                                <span>
                                    {c.url} / {c.database} / {c.login}
                                </span>
                                {c.last_check && (
                                    <span className="text-muted-foreground">
                                        {c.last_check}
                                    </span>
                                )}
                                <Button
                                    size="sm"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => check(c.id)}
                                >
                                    {t("data_import.check")}
                                </Button>
                                <Button
                                    size="sm"
                                    variant="destructive"
                                    disabled={busy}
                                    onClick={() => removeConnection(c.id)}
                                >
                                    {t("data_import.delete")}
                                </Button>
                            </div>
                        ))}
                        <div className="flex flex-wrap items-end gap-2">
                            {(
                                [
                                    "name",
                                    "url",
                                    "database",
                                    "login",
                                    "api_key",
                                ] as const
                            ).map((key) => (
                                <Label
                                    key={key}
                                    className="flex flex-col items-start gap-1"
                                >
                                    {t(`data_import.odoo.${key}`)}
                                    <Input
                                        type={
                                            key === "api_key"
                                                ? "password"
                                                : "text"
                                        }
                                        autoComplete="off"
                                        value={form[key]}
                                        onChange={(e) =>
                                            setForm({
                                                ...form,
                                                [key]: e.target.value,
                                            })
                                        }
                                        data-testid={`odoo-${key}`}
                                    />
                                </Label>
                            ))}
                            <Button
                                disabled={busy}
                                onClick={addConnection}
                                data-testid="save-connection"
                            >
                                {t("data_import.add_connection")}
                            </Button>
                        </div>
                    </CardContent>
                </Card>
            )}
        </div>
    );
}
