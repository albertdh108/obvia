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

import { z } from "zod";
import { currentLocale } from "@/i18n";
import { apiRequest, isApiErrorBody, type FileAnswer } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import type { ApiResult } from "@/lib/api/types";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/**
 * Gegevens importeren (docs/migration.md, `/api/data_import`): upload a
 * file, map its columns, test, execute; templates and Odoo connections.
 */

const BASE = "/api/data_import";
const q = encodeURIComponent;

export const fieldSchema = z.looseObject({
    key: z.string(),
    required: z.boolean(),
    kind: z.string(),
    example: z.string(),
});

export const targetSchema = z.looseObject({
    key: z.string(),
    fields: z.array(fieldSchema),
    available: z.boolean(),
    allowed: z.boolean(),
    tabular: z.boolean(),
    from_odoo: z.boolean(),
    source_model: z.string(),
});

export const optionsSchema = z.looseObject({
    separator: z.string(),
    header: z.boolean(),
    decimal: z.string(),
    dates: z.string(),
    match_existing: z.boolean(),
    create_accounts: z.boolean(),
});

const summarySchema = z.looseObject({
    rows: z.number(),
    created: z.number(),
    updated: z.number(),
    unchanged: z.number(),
    errors: z.number(),
    warnings: z.number(),
    committed: z.boolean(),
});

export const jobSchema = z.looseObject({
    id: z.string(),
    target: z.string(),
    source: z.string(),
    source_system: z.string(),
    source_name: z.string().optional(),
    status: z.string(),
    file_name: z.string(),
    file_format: z.string(),
    file_size: z.number(),
    options: z.looseObject({}),
    columns: z.array(z.string()),
    preview: z.array(z.array(z.string())),
    row_count: z.number().nullish(),
    mapping: z.record(z.string(), z.number()),
    odoo_model: z.string().nullish(),
    summary: summarySchema.nullish(),
    error_count: z.number(),
    error: z.string().nullish(),
    created_by: z.string(),
    created_at: z.string(),
    finished_at: z.string().nullish(),
    file_deleted: z.boolean(),
});

export const errorSchema = z.looseObject({
    row_number: z.number(),
    level: z.string(),
    field: z.string().nullish(),
    message: z.string(),
    value: z.string().nullish(),
});

export const detailSchema = z.looseObject({
    job: jobSchema,
    errors: z.array(errorSchema),
    fields: z.array(fieldSchema),
});

export const templateSchema = z.looseObject({
    id: z.string(),
    target: z.string(),
    name: z.string(),
});

export const connectionSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    url: z.string(),
    database: z.string(),
    login: z.string(),
    last_checked_at: z.string().nullish(),
    last_check: z.string().nullish(),
});

export type Field = z.infer<typeof fieldSchema>;
export type Target = z.infer<typeof targetSchema>;
export type ImportOptions = z.infer<typeof optionsSchema>;
export type Job = z.infer<typeof jobSchema>;
export type JobError = z.infer<typeof errorSchema>;
export type JobDetail = z.infer<typeof detailSchema>;
export type Template = z.infer<typeof templateSchema>;
export type Connection = z.infer<typeof connectionSchema>;
/** Field key to column index. */
export type Mapping = Record<string, number>;

const guards = {
    targets: schemaGuard(successResponseSchema(z.array(targetSchema))),
    jobs: schemaGuard(successResponseSchema(z.array(jobSchema))),
    job: schemaGuard(successResponseSchema(jobSchema)),
    detail: schemaGuard(successResponseSchema(detailSchema)),
    templates: schemaGuard(successResponseSchema(z.array(templateSchema))),
    template: schemaGuard(successResponseSchema(templateSchema)),
    connections: schemaGuard(successResponseSchema(z.array(connectionSchema))),
    connection: schemaGuard(successResponseSchema(connectionSchema)),
    check: schemaGuard(
        successResponseSchema(
            z.looseObject({ ok: z.boolean(), message: z.string() }),
        ),
    ),
    deleted: schemaGuard(
        successResponseSchema(z.looseObject({ id: z.string() })),
    ),
};

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

type Token = string | null;

/** A test or execution runs (or Odoo is read): look again soon. */
export function isBusy(status: string): boolean {
    return ["testing", "running", "fetching"].includes(status);
}

/** The field each column is mapped to (`""`: none). */
export function fieldsByColumn(columns: string[], mapping: Mapping): string[] {
    return columns.map(
        (_, index) =>
            Object.entries(mapping).find(
                ([, column]) => column === index,
            )?.[0] ?? "",
    );
}

/**
 * The mapping with `column` set to `field` (`""`: the column is not
 * imported); a field takes one column, a column one field.
 */
export function mapColumn(
    mapping: Mapping,
    column: number,
    field: string,
): Mapping {
    const next: Mapping = {};
    for (const [key, index] of Object.entries(mapping)) {
        if (index !== column && key !== field) next[key] = index;
    }
    if (field !== "") next[field] = column;
    return next;
}

/** The required fields without a column. */
export function missingRequired(fields: Field[], mapping: Mapping): string[] {
    return fields
        .filter((f) => f.required && mapping[f.key] === undefined)
        .map((f) => f.key);
}

export const listTargets = createApiThunk(
    "data_import/targets",
    (_args: object, token: Token, signal) =>
        apiRequest(`${BASE}/targets`, { token, signal, guard: guards.targets }),
);

export const listJobs = createApiThunk(
    "data_import/list",
    (_args: object, token: Token, signal) =>
        apiRequest(`${BASE}/list`, { token, signal, guard: guards.jobs }),
);

export const getJob = createApiThunk(
    "data_import/get",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(`${BASE}/get?uuid=${q(args.id)}`, {
            token,
            signal,
            guard: guards.detail,
        }),
);

export const saveMapping = createApiThunk(
    "data_import/mapping",
    (
        args: { id: string; mapping: Mapping; options?: ImportOptions },
        token: Token,
        signal,
    ) =>
        apiRequest(`${BASE}/mapping`, {
            method: "PUT",
            token,
            signal,
            body: {
                uuid: args.id,
                mapping: args.mapping,
                options: args.options,
            },
            guard: guards.job,
        }),
);

const jobAction = (name: "test" | "execute" | "delete") =>
    createApiThunk(
        `data_import/${name}`,
        (args: { id: string }, token: Token, signal) =>
            apiRequest(`${BASE}/${name}`, {
                method: "POST",
                token,
                signal,
                body: { uuid: args.id },
                guard: name === "delete" ? guards.deleted : guards.job,
            }),
    );

export const testJob = jobAction("test");
export const executeJob = jobAction("execute");
export const deleteJob = jobAction("delete");

export const downloadErrors = createApiThunk(
    "data_import/errors_csv",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(`${BASE}/errors_csv?uuid=${q(args.id)}`, {
            token,
            signal,
            file: true,
            guard: isFileAnswer,
        }),
);

export const downloadExample = createApiThunk(
    "data_import/example",
    (args: { target: string }, token: Token, signal) =>
        apiRequest(`${BASE}/example?target=${q(args.target)}`, {
            token,
            signal,
            file: true,
            guard: isFileAnswer,
        }),
);

export const listTemplates = createApiThunk(
    "data_import/templates",
    (args: { target: string }, token: Token, signal) =>
        apiRequest(`${BASE}/templates?target=${q(args.target)}`, {
            token,
            signal,
            guard: guards.templates,
        }),
);

export const saveTemplate = createApiThunk(
    "data_import/templates/save",
    (args: { job_id: string; name: string }, token: Token, signal) =>
        apiRequest(`${BASE}/templates/save`, {
            method: "POST",
            token,
            signal,
            body: { job_id: args.job_id, name: args.name },
            guard: guards.template,
        }),
);

export const listConnections = createApiThunk(
    "data_import/odoo/connections",
    (_args: object, token: Token, signal) =>
        apiRequest(`${BASE}/odoo/connections`, {
            token,
            signal,
            guard: guards.connections,
        }),
);

export interface ConnectionInput {
    id?: string;
    name: string;
    url: string;
    database: string;
    login: string;
    api_key: string;
}

export const saveConnection = createApiThunk(
    "data_import/odoo/connections/save",
    (args: ConnectionInput, token: Token, signal) =>
        apiRequest(`${BASE}/odoo/connections/save`, {
            method: "POST",
            token,
            signal,
            body: {
                id: args.id,
                name: args.name,
                url: args.url,
                database: args.database,
                login: args.login,
                api_key: args.api_key,
            },
            guard: guards.connection,
        }),
);

export const deleteConnection = createApiThunk(
    "data_import/odoo/connections/delete",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(`${BASE}/odoo/connections/delete`, {
            method: "POST",
            token,
            signal,
            body: { uuid: args.id },
            guard: guards.deleted,
        }),
);

export const checkConnection = createApiThunk(
    "data_import/odoo/connections/check",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(`${BASE}/odoo/connections/check`, {
            method: "POST",
            token,
            signal,
            body: { uuid: args.id },
            guard: guards.check,
        }),
);

export const fetchOdoo = createApiThunk(
    "data_import/odoo/fetch",
    (args: { connection_id: string; target: string }, token: Token, signal) =>
        apiRequest(`${BASE}/odoo/fetch`, {
            method: "POST",
            token,
            signal,
            body: { connection_id: args.connection_id, target: args.target },
            guard: guards.job,
        }),
);

export interface UploadInput {
    file: File;
    target: string;
    /** `import`, or `odoo` for an Odoo CSV export. */
    source_system: string;
    /** A label of the source: external ids are kept per source. */
    source_name?: string;
    template_id?: string;
}

const noFieldErrors = (_value: unknown): _value is never => false;

async function upload(
    args: UploadInput,
    token: Token,
    signal: AbortSignal,
): Promise<ApiResult<{ data: Job }>> {
    const form = new FormData();
    form.append("target", args.target);
    form.append("source_system", args.source_system);
    if (args.source_name) form.append("source_name", args.source_name);
    if (args.template_id) form.append("template_id", args.template_id);
    form.append("file", args.file, args.file.name);
    let response: Response;
    try {
        response = await fetch(`${BASE}/upload`, {
            method: "POST",
            headers: {
                Accept: "application/json",
                "Accept-Language": currentLocale(),
                ...(token ? { Authorization: `Bearer ${token}` } : {}),
            },
            body: form,
            signal,
        });
    } catch {
        return signal.aborted
            ? { kind: "aborted" }
            : { kind: "network_error", offline: !navigator.onLine };
    }
    let body: unknown;
    try {
        body = await response.json();
    } catch {
        body = undefined;
    }
    if (response.ok) {
        return guards.job(body)
            ? { kind: "success", status: response.status, data: body }
            : { kind: "invalid_response", status: response.status };
    }
    return {
        kind: "http_error",
        status: response.status,
        body: isApiErrorBody(body, noFieldErrors) ? body : undefined,
    };
}

export const uploadFile = createApiThunk("data_import/upload", upload);
