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
import { apiRequest, isApiErrorBody } from "@/lib/api/request";
import {
    paginatedSuccessResponseSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";
import type { ApiResult } from "@/lib/api/types";

/** The screens of members, invitations, roles and the audit log (R4b). */

const roleRefSchema = z.looseObject({
    id: z.string(),
    key: z.string(),
    name: z.string(),
});

export const memberSchema = z.looseObject({
    user_id: z.string(),
    email: z.string(),
    first_name: z.string().nullish(),
    last_name: z.string().nullish(),
    /** `active` or `suspended`. */
    status: z.string(),
    account_active: z.boolean(),
    since: z.string(),
    roles: z.array(roleRefSchema),
});

export const invitationSchema = z.looseObject({
    id: z.string(),
    email: z.string(),
    roles: z.array(roleRefSchema),
    invited_by: z.string(),
    created_at: z.string(),
    expires_at: z.string(),
    expired: z.boolean(),
    sent_count: z.number(),
});

export const roleSchema = z.looseObject({
    id: z.string(),
    key: z.string(),
    name: z.string(),
    description: z.string(),
    standard: z.boolean(),
    all_permissions: z.boolean(),
    permissions: z.array(z.string()),
    holders: z.number(),
});

export const auditEntrySchema = z.looseObject({
    id: z.string(),
    at: z.string(),
    actor_user_id: z.string().nullish(),
    actor_kind: z.string(),
    event: z.string(),
    subject_user_id: z.string().nullish(),
    role_id: z.string().nullish(),
    detail: z.unknown(),
});

export const previewSchema = z.looseObject({
    company_name: z.string(),
    email: z.string(),
    expires_at: z.string(),
});

const messageSchema = z.looseObject({ message: z.string() });
const invitedSchema = z.looseObject({
    id: z.string(),
    expires_at: z.string(),
    message: z.string(),
});
const createdSchema = z.looseObject({ id: z.string() });

export type RoleRef = z.infer<typeof roleRefSchema>;
export type Member = z.infer<typeof memberSchema>;
export type Invitation = z.infer<typeof invitationSchema>;
export type Role = z.infer<typeof roleSchema>;
export type AuditEntry = z.infer<typeof auditEntrySchema>;
export type InvitationPreview = z.infer<typeof previewSchema>;

/** The field errors of the forms here: field name to message. */
export type FieldErrors = Record<string, string | null | undefined>;
const isFieldErrors = (value: unknown): value is FieldErrors =>
    typeof value === "object" && value !== null;

const guards = {
    members: schemaGuard(successResponseSchema(z.array(memberSchema))),
    invitations: schemaGuard(successResponseSchema(z.array(invitationSchema))),
    roles: schemaGuard(successResponseSchema(z.array(roleSchema))),
    audit: schemaGuard(
        paginatedSuccessResponseSchema(z.array(auditEntrySchema)),
    ),
    preview: schemaGuard(successResponseSchema(previewSchema)),
    message: schemaGuard(successResponseSchema(messageSchema)),
    invited: schemaGuard(successResponseSchema(invitedSchema)),
    created: schemaGuard(successResponseSchema(createdSchema)),
};

type Token = string | null;
const q = encodeURIComponent;

export const listMembers = (token: Token, signal?: AbortSignal) =>
    apiRequest("/api/members/list", { token, signal, guard: guards.members });

export const setMemberRoles = (
    user_id: string,
    role_ids: string[],
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/members/roles", {
        method: "PUT",
        token,
        signal,
        body: { user_id, role_ids },
        guard: guards.message,
    });

export const suspendMember = (
    user_id: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/members/suspend", {
        method: "POST",
        token,
        signal,
        body: { user_id },
        guard: guards.message,
    });

export const reactivateMember = (
    user_id: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/members/reactivate", {
        method: "POST",
        token,
        signal,
        body: { user_id },
        guard: guards.message,
    });

export const removeMember = (
    user_id: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest(`/api/members/delete?uuid=${q(user_id)}`, {
        method: "DELETE",
        token,
        signal,
        guard: guards.message,
    });

export const listInvitations = (token: Token, signal?: AbortSignal) =>
    apiRequest("/api/invitations/list", {
        token,
        signal,
        guard: guards.invitations,
    });

export const createInvitation = (
    email: string,
    role_ids: string[],
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/invitations/create", {
        method: "POST",
        token,
        signal,
        body: { email, role_ids },
        guard: guards.invited,
        formErrorGuard: isFieldErrors,
    });

export const resendInvitation = (
    id: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/invitations/resend", {
        method: "POST",
        token,
        signal,
        body: { id },
        guard: guards.invited,
    });

export const revokeInvitation = (
    id: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/invitations/revoke", {
        method: "POST",
        token,
        signal,
        body: { id },
        guard: guards.message,
    });

/** The invitation link before it is accepted (public). */
export const previewInvitation = (invitation: string, signal?: AbortSignal) =>
    apiRequest("/api/invitations/preview", {
        method: "POST",
        signal,
        body: { token: invitation },
        guard: guards.preview,
    });

/** Accept as the logged-in user. */
export const acceptInvitation = (
    invitation: string,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/invitations/accept", {
        method: "POST",
        token,
        signal,
        body: { token: invitation },
        guard: guards.message,
    });

export interface Registration {
    token: string;
    first_name: string;
    last_name: string;
    password: string;
    password_confirm: string;
}

/** A new account through the invitation link (public). */
export const registerInvited = (input: Registration, signal?: AbortSignal) =>
    apiRequest("/api/invitations/register", {
        method: "POST",
        signal,
        body: input,
        guard: guards.message,
        formErrorGuard: isFieldErrors,
    });

export const listRoles = (token: Token, signal?: AbortSignal) =>
    apiRequest("/api/roles/list", { token, signal, guard: guards.roles });

export interface NewRole {
    name: string;
    description: string;
    copy_from: string | null;
    permissions: string[];
}

export const createRole = (
    input: NewRole,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/roles/create", {
        method: "POST",
        token,
        signal,
        body: input,
        guard: guards.created,
        formErrorGuard: isFieldErrors,
    });

export interface RoleChange {
    id: string;
    name: string;
    description: string;
    permissions: string[];
}

export const updateRole = (
    input: RoleChange,
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest("/api/roles/update", {
        method: "PUT",
        token,
        signal,
        body: input,
        guard: guards.message,
        formErrorGuard: isFieldErrors,
    });

export const deleteRole = (id: string, token: Token, signal?: AbortSignal) =>
    apiRequest(`/api/roles/delete?uuid=${q(id)}`, {
        method: "DELETE",
        token,
        signal,
        guard: guards.message,
    });

export interface AuditFilter {
    event: string;
    user_id: string;
}

function filterQuery({ event, user_id }: AuditFilter): string {
    return [
        event ? `&event=${q(event)}` : "",
        user_id ? `&user_id=${q(user_id)}` : "",
    ].join("");
}

export const listAudit = (
    args: AuditFilter & { page: number; limit: number },
    token: Token,
    signal?: AbortSignal,
) =>
    apiRequest(
        `/api/audit_log/list?page=${args.page}&limit=${args.limit}${filterQuery(args)}`,
        { token, signal, guard: guards.audit },
    );

/** The CSV export of a period; `truncated` when the period held more rows. */
export interface AuditCsv {
    blob: Blob;
    truncated: boolean;
    rows: number;
}

export async function exportAudit(
    args: AuditFilter & { from: string; to: string },
    token: Token,
    signal?: AbortSignal,
): Promise<ApiResult<AuditCsv, FieldErrors>> {
    const path = `/api/audit_log/export?from=${q(args.from)}&to=${q(args.to)}${filterQuery(args)}`;
    let response: Response;
    try {
        response = await fetch(path, {
            method: "GET",
            headers: {
                "Accept-Language": currentLocale(),
                ...(token ? { Authorization: `Bearer ${token}` } : {}),
            },
            signal,
        });
        if (response.ok) {
            return {
                kind: "success",
                status: response.status,
                data: {
                    blob: await response.blob(),
                    truncated:
                        response.headers.get("x-obvia-truncated") === "true",
                    rows: Number(response.headers.get("x-obvia-rows") ?? 0),
                },
            };
        }
    } catch {
        return signal?.aborted
            ? { kind: "aborted" }
            : { kind: "network_error", offline: !navigator.onLine };
    }
    let body: unknown;
    try {
        body = await response.json();
    } catch {
        body = undefined;
    }
    return {
        kind: "http_error",
        status: response.status,
        body: isApiErrorBody(body, isFieldErrors) ? body : undefined,
    };
}
