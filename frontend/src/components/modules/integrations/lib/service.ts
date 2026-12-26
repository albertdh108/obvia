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
import { apiRequest, type FileAnswer } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/**
 * Settings > Integraties (docs/integrations.md): integrations with their
 * roles and API keys, webhooks with their deliveries (`/api/integrations`),
 * and the full data export (`/api/data_export`).
 */

const roleRefSchema = z.looseObject({
    id: z.string(),
    key: z.string(),
    name: z.string(),
});

export const keySchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    shown: z.string(),
    scopes: z.array(z.string()),
    ip_allowlist: z.array(z.string()),
    expires_at: z.string().nullish(),
    revoked_at: z.string().nullish(),
    last_used_at: z.string().nullish(),
    created_at: z.string(),
});

export const integrationSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    description: z.string(),
    active: z.boolean(),
    roles: z.array(roleRefSchema),
    permissions: z.array(z.string()),
    keys: z.array(keySchema),
    created_at: z.string(),
});

export const optionsSchema = z.looseObject({
    roles: z.array(roleRefSchema),
    scopes: z.array(z.string()),
    events: z.array(
        z.looseObject({ name: z.string(), permission: z.string() }),
    ),
});

export const webhookSchema = z.looseObject({
    id: z.string(),
    integration_id: z.string(),
    integration_name: z.string(),
    name: z.string(),
    url: z.string(),
    events: z.array(z.string()),
    active: z.boolean(),
    pending: z.number(),
    dead: z.number(),
    last_delivered_at: z.string().nullish(),
    created_at: z.string(),
});

export const deliverySchema = z.looseObject({
    id: z.string(),
    event_id: z.string(),
    event_type: z.string(),
    status: z.string(),
    attempts: z.number(),
    next_attempt_at: z.string(),
    last_attempt_at: z.string().nullish(),
    response_status: z.number().nullish(),
    last_error: z.string().nullish(),
    delivered_at: z.string().nullish(),
    created_at: z.string(),
});

export const exportSchema = z.looseObject({
    id: z.string(),
    requested_by_id: z.string(),
    requested_by: z.string(),
    mine: z.boolean(),
    status: z.string(),
    size_bytes: z.number().nullish(),
    sha256: z.string().nullish(),
    error: z.string().nullish(),
    created_at: z.string(),
    finished_at: z.string().nullish(),
    expires_at: z.string().nullish(),
    downloads: z.number(),
});

export const mcpSettingSchema = z.looseObject({
    integration_id: z.string(),
    integration_name: z.string(),
    enabled: z.boolean(),
    write_tools: z.boolean(),
    updated_at: z.string().nullish(),
});

export const mcpSettingsSchema = z.looseObject({
    endpoint: z.string(),
    protocol_versions: z.array(z.string()),
    integrations: z.array(mcpSettingSchema),
});

export type Integration = z.infer<typeof integrationSchema>;
export type ApiKey = z.infer<typeof keySchema>;
export type Options = z.infer<typeof optionsSchema>;
export type Webhook = z.infer<typeof webhookSchema>;
export type Delivery = z.infer<typeof deliverySchema>;
export type DataExport = z.infer<typeof exportSchema>;
export type McpSetting = z.infer<typeof mcpSettingSchema>;
export type McpSettings = z.infer<typeof mcpSettingsSchema>;

const guards = {
    integrations: schemaGuard(
        successResponseSchema(z.array(integrationSchema)),
    ),
    options: schemaGuard(successResponseSchema(optionsSchema)),
    createdKey: schemaGuard(
        successResponseSchema(
            z.looseObject({ key: keySchema, token: z.string() }),
        ),
    ),
    webhooks: schemaGuard(successResponseSchema(z.array(webhookSchema))),
    savedWebhook: schemaGuard(
        successResponseSchema(
            z.looseObject({
                webhook: webhookSchema,
                secret: z.string().nullish(),
            }),
        ),
    ),
    deliveries: schemaGuard(successResponseSchema(z.array(deliverySchema))),
    delivery: schemaGuard(successResponseSchema(deliverySchema)),
    exports: schemaGuard(successResponseSchema(z.array(exportSchema))),
    mcp: schemaGuard(successResponseSchema(mcpSettingsSchema)),
    started: schemaGuard(
        successResponseSchema(z.looseObject({ id: z.string() })),
    ),
};

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

type Token = string | null;

export interface IntegrationInput {
    id?: string;
    name: string;
    description: string;
    active?: boolean;
    role_ids: string[];
}

export interface KeyInput {
    integration_id: string;
    name: string;
    scopes: string[];
    expires_at?: string | null;
    ip_allowlist: string[];
}

export interface WebhookInput {
    id?: string;
    integration_id?: string;
    name: string;
    url: string;
    events: string[];
    active?: boolean;
    new_secret?: boolean;
}

export const listIntegrations = createApiThunk(
    "integrations/list",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/integrations/list", {
            token,
            signal,
            guard: guards.integrations,
        }),
);

export const integrationOptions = createApiThunk(
    "integrations/options",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/integrations/options", {
            token,
            signal,
            guard: guards.options,
        }),
);

export const saveIntegration = createApiThunk(
    "integrations/save",
    (args: IntegrationInput, token: Token, signal) =>
        apiRequest(
            args.id ? "/api/integrations/update" : "/api/integrations/create",
            {
                method: args.id ? "PUT" : "POST",
                token,
                signal,
                body: args,
                guard: guards.integrations,
            },
        ),
);

export const createKey = createApiThunk(
    "integrations/create_key",
    (args: KeyInput, token: Token, signal) =>
        apiRequest("/api/integrations/keys/create", {
            method: "POST",
            token,
            signal,
            body: args,
            guard: guards.createdKey,
        }),
);

export const revokeKey = createApiThunk(
    "integrations/revoke_key",
    (args: { id: string }, token: Token, signal) =>
        apiRequest("/api/integrations/keys/revoke", {
            method: "POST",
            token,
            signal,
            body: { id: args.id },
            guard: guards.integrations,
        }),
);

export const listWebhooks = createApiThunk(
    "integrations/webhooks",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/integrations/webhooks/list", {
            token,
            signal,
            guard: guards.webhooks,
        }),
);

export const saveWebhook = createApiThunk(
    "integrations/save_webhook",
    (args: WebhookInput, token: Token, signal) =>
        apiRequest(
            args.id
                ? "/api/integrations/webhooks/update"
                : "/api/integrations/webhooks/create",
            {
                method: args.id ? "PUT" : "POST",
                token,
                signal,
                body: args,
                guard: guards.savedWebhook,
            },
        ),
);

export const deleteWebhook = createApiThunk(
    "integrations/delete_webhook",
    (args: { id: string }, token: Token, signal) =>
        apiRequest("/api/integrations/webhooks/delete", {
            method: "POST",
            token,
            signal,
            body: { id: args.id },
            guard: guards.webhooks,
        }),
);

export const listDeliveries = createApiThunk(
    "integrations/deliveries",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(
            `/api/integrations/webhooks/deliveries?uuid=${encodeURIComponent(args.id)}`,
            { token, signal, guard: guards.deliveries },
        ),
);

export const resendDelivery = createApiThunk(
    "integrations/resend",
    (args: { id: string }, token: Token, signal) =>
        apiRequest("/api/integrations/webhooks/resend", {
            method: "POST",
            token,
            signal,
            body: { id: args.id },
            guard: guards.delivery,
        }),
);

export const listExports = createApiThunk(
    "data_export/list",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/data_export/list", {
            token,
            signal,
            guard: guards.exports,
        }),
);

export const startExport = createApiThunk(
    "data_export/start",
    (args: { with_pdfs: boolean }, token: Token, signal) =>
        apiRequest("/api/data_export/start", {
            method: "POST",
            token,
            signal,
            body: { with_pdfs: args.with_pdfs },
            guard: guards.started,
        }),
);

export const downloadExport = createApiThunk(
    "data_export/download",
    (args: { id: string }, token: Token, signal) =>
        apiRequest(
            `/api/data_export/download?uuid=${encodeURIComponent(args.id)}`,
            { token, signal, file: true, guard: isFileAnswer },
        ),
);

/** The MCP setting of every integration and the endpoint (docs/mcp.md). */
export const listMcpSettings = createApiThunk(
    "mcp/settings",
    (_args: object, token: Token, signal) =>
        apiRequest("/api/mcp/settings", {
            token,
            signal,
            guard: guards.mcp,
        }),
);

export interface McpSettingInput {
    integration_id: string;
    enabled: boolean;
    write_tools: boolean;
}

export const saveMcpSetting = createApiThunk(
    "mcp/save_setting",
    (args: McpSettingInput, token: Token, signal) =>
        apiRequest("/api/mcp/settings/update", {
            method: "PUT",
            token,
            signal,
            body: {
                integration_id: args.integration_id,
                enabled: args.enabled,
                write_tools: args.write_tools,
            },
            guard: guards.mcp,
        }),
);

/**
 * The configuration an MCP client needs (the `mcpServers` form most
 * clients read): the endpoint and the API key as a bearer header. The key
 * itself is only shown once, when it is made; here it is a placeholder.
 */
export function mcpClientConfig(endpoint: string, key: string): string {
    return JSON.stringify(
        {
            mcpServers: {
                obvia: {
                    type: "http",
                    url: endpoint,
                    headers: { Authorization: `Bearer ${key}` },
                },
            },
        },
        null,
        2,
    );
}

/** `module:action` as the screen shows it: "Klanten en leveranciers: Bekijken". */
export function scopeParts(scope: string): { module: string; action: string } {
    const [module, action] = scope.split(":");
    return { module: module ?? "", action: action ?? "" };
}

/** Addresses typed one per line or separated by commas. */
export function parseList(text: string): string[] {
    return text
        .split(/[\s,]+/)
        .map((part) => part.trim())
        .filter((part) => part !== "");
}
