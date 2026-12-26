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
import { apiRequest } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/**
 * The approvals of sensitive requests of integrations
 * (`/api/approvals`, docs/approvals.md): the requests that wait for a
 * person, the decisions, and the company's policy.
 */

export const approvalSchema = z.looseObject({
    id: z.string(),
    integration_id: z.string(),
    integration_name: z.string(),
    key_id: z.string(),
    channel: z.string(),
    operation: z.string(),
    summary: z.record(z.string(), z.unknown()),
    body: z.string(),
    body_sha256: z.string(),
    idempotency_key: z.string().nullish(),
    reason: z.string(),
    status: z.string(),
    requested_at: z.string(),
    expires_at: z.string(),
    decided_by_id: z.string().nullish(),
    decided_by_name: z.string().nullish(),
    decided_at: z.string().nullish(),
    decision_note: z.string(),
    result_status: z.number().nullish(),
    result_body: z.unknown().optional(),
    finished_at: z.string().nullish(),
});

export const operationPolicySchema = z.looseObject({
    operation: z.string(),
    permission: z.string(),
    required: z.boolean(),
    default_required: z.boolean(),
    has_amount: z.boolean(),
    min_amount: z.string().nullish(),
});

export const integrationModeSchema = z.looseObject({
    integration_id: z.string(),
    integration_name: z.string(),
    active: z.boolean(),
    mode: z.string(),
});

export const policySchema = z.looseObject({
    expiry_days: z.number(),
    operations: z.array(operationPolicySchema),
    integrations: z.array(integrationModeSchema),
});

export type Approval = z.infer<typeof approvalSchema>;
export type OperationPolicy = z.infer<typeof operationPolicySchema>;
export type IntegrationMode = z.infer<typeof integrationModeSchema>;
export type Policy = z.infer<typeof policySchema>;

const guards = {
    list: schemaGuard(successResponseSchema(z.array(approvalSchema))),
    one: schemaGuard(successResponseSchema(approvalSchema)),
    count: schemaGuard(
        successResponseSchema(z.looseObject({ pending: z.number() })),
    ),
    policy: schemaGuard(successResponseSchema(policySchema)),
};

type Token = string | null;
const A = "/api/approvals";

export const listApprovals = createApiThunk(
    "approvals/list",
    (args: { status: string }, token: Token, signal) =>
        apiRequest(`${A}/list?status=${encodeURIComponent(args.status)}`, {
            token,
            signal,
            guard: guards.list,
        }),
);

export const getApproval = createApiThunk(
    "approvals/get",
    (args: { uuid: string }, token: Token, signal) =>
        apiRequest(`${A}/get?uuid=${encodeURIComponent(args.uuid)}`, {
            token,
            signal,
            guard: guards.one,
        }),
);

/** The requests that wait for a person (the start page). */
export const pendingCount = createApiThunk(
    "approvals/pending_count",
    (_args: object, token: Token, signal) =>
        apiRequest(`${A}/pending_count`, {
            token,
            signal,
            guard: guards.count,
        }),
);

export type Decision = "approve" | "reject";

/** Approves (and so runs) or rejects a request. */
export const decide = createApiThunk(
    "approvals/decide",
    (
        args: { decision: Decision; id: string; note: string },
        token: Token,
        signal,
    ) =>
        apiRequest(`${A}/${args.decision}`, {
            method: "POST",
            token,
            signal,
            body: { id: args.id, note: args.note },
            guard: guards.one,
        }),
);

export const getPolicy = createApiThunk(
    "approvals/policy",
    (_args: object, token: Token, signal) =>
        apiRequest(`${A}/policy`, { token, signal, guard: guards.policy }),
);

export interface PolicyInput {
    expiry_days: number;
    operations?: {
        operation: string;
        required: boolean;
        min_amount: string | null;
    }[];
    integrations?: { integration_id: string; mode: string }[];
}

export const savePolicy = createApiThunk(
    "approvals/save_policy",
    (args: { input: PolicyInput }, token: Token, signal) =>
        apiRequest(`${A}/policy/update`, {
            method: "PUT",
            token,
            signal,
            body: args.input,
            guard: guards.policy,
        }),
);
