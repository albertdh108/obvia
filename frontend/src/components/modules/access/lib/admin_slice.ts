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

import { createApiThunk } from "@/lib/api/api_thunk";
import * as api from "./admin_service";

// The thunks of the R4b screens; the screens pass `silent` and show a
// refusal next to what was refused.
type Id = { id: string };

export const listMembers = createApiThunk(
    "access/members",
    (_args: object, token, signal) => api.listMembers(token, signal),
);
export const setMemberRoles = createApiThunk(
    "access/member_roles",
    (args: { user_id: string; role_ids: string[] }, token, signal) =>
        api.setMemberRoles(args.user_id, args.role_ids, token, signal),
);
export const suspendMember = createApiThunk(
    "access/suspend",
    (args: Id, token, signal) => api.suspendMember(args.id, token, signal),
);
export const reactivateMember = createApiThunk(
    "access/reactivate",
    (args: Id, token, signal) => api.reactivateMember(args.id, token, signal),
);
export const removeMember = createApiThunk(
    "access/remove",
    (args: Id, token, signal) => api.removeMember(args.id, token, signal),
);
export const listInvitations = createApiThunk(
    "access/invitations",
    (_args: object, token, signal) => api.listInvitations(token, signal),
);
export const createInvitation = createApiThunk(
    "access/invite",
    (args: { email: string; role_ids: string[] }, token, signal) =>
        api.createInvitation(args.email, args.role_ids, token, signal),
);
export const resendInvitation = createApiThunk(
    "access/resend",
    (args: Id, token, signal) => api.resendInvitation(args.id, token, signal),
);
export const revokeInvitation = createApiThunk(
    "access/revoke",
    (args: Id, token, signal) => api.revokeInvitation(args.id, token, signal),
);
export const acceptInvitation = createApiThunk(
    "access/accept",
    (args: { invitation: string }, token, signal) =>
        api.acceptInvitation(args.invitation, token, signal),
);
export const listRoles = createApiThunk(
    "access/roles",
    (_args: object, token, signal) => api.listRoles(token, signal),
);
export const createRole = createApiThunk(
    "access/role_create",
    (args: { input: api.NewRole }, token, signal) =>
        api.createRole(args.input, token, signal),
);
export const updateRole = createApiThunk(
    "access/role_update",
    (args: { input: api.RoleChange }, token, signal) =>
        api.updateRole(args.input, token, signal),
);
export const deleteRole = createApiThunk(
    "access/role_delete",
    (args: Id, token, signal) => api.deleteRole(args.id, token, signal),
);
export const listAudit = createApiThunk(
    "access/audit",
    (args: api.AuditFilter & { page: number; limit: number }, token, signal) =>
        api.listAudit(args, token, signal),
);
export const exportAudit = createApiThunk(
    "access/audit_export",
    (args: api.AuditFilter & { from: string; to: string }, token, signal) =>
        api.exportAudit(args, token, signal),
);
