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

import type { TFunction } from "i18next";
import type { AccessData } from "./service";
import type { AuditEntry, Member, Role, RoleRef } from "./admin_service";
import { type AccessAction, type AccessModule, MODULES } from "./permissions";

/**
 * The rules the screens of members and roles show before the server
 * refuses (`backend/src/access/admin.rs`): nobody changes himself, a user
 * changes only members and roles whose permissions he holds, the last
 * active bedrijfsbeheerder stays. The server decides; these only explain.
 */

export const BEDRIJFSBEHEERDER = "bedrijfsbeheerder";
export const LID_OVERGANG = "lid_overgang";

export const STANDARD_ROLE_KEYS = [
    BEDRIJFSBEHEERDER,
    "financieel_directeur",
    "boekhouder",
    "verkoper",
    "aankoper",
    "magazijnmedewerker",
    "auditor",
    "externe_accountant",
    LID_OVERGANG,
] as const;

type StandardRoleKey = (typeof STANDARD_ROLE_KEYS)[number];

export const ACTIONS: readonly AccessAction[] = [
    "view",
    "create",
    "update",
    "delete",
    "approve",
    "post",
    "export",
    "file",
    "close",
    "administer",
];

export const AUDIT_EVENTS = [
    "role_created",
    "role_changed",
    "role_deleted",
    "role_granted",
    "role_revoked",
    "scope_changed",
    "member_invited",
    "member_joined",
    "member_removed",
    "member_blocked",
    "member_unblocked",
    "invitation_resent",
    "invitation_revoked",
    "recovery_grant",
    "denied",
    "sod_refused",
    "integration_created",
    "integration_changed",
    "api_key_created",
    "api_key_revoked",
    "webhook_created",
    "webhook_changed",
    "webhook_deleted",
    "data_export",
    "data_import",
    "mcp_tool_call",
    "approval_requested",
    "approval_approved",
    "approval_rejected",
    "approval_executed",
    "approval_expired",
    "approval_cancelled",
    "approval_policy_changed",
] as const;

function isStandardKey(key: string): key is StandardRoleKey {
    return (STANDARD_ROLE_KEYS as readonly string[]).includes(key);
}

function isModule(module: string): module is AccessModule {
    return (MODULES as readonly string[]).includes(module);
}

function isAction(action: string): action is AccessAction {
    return (ACTIONS as readonly string[]).includes(action);
}

/** A standard role in the user's language; a custom role by its name. */
export function roleLabel(t: TFunction, role: RoleRef | Role): string {
    return isStandardKey(role.key)
        ? t(`access.role_names.${role.key}`)
        : role.name;
}

export function moduleLabel(t: TFunction, module: string): string {
    return isModule(module) ? t(`access.modules.${module}`) : module;
}

export function actionLabel(t: TFunction, action: string): string {
    return isAction(action) ? t(`access.actions.${action}`) : action;
}

/** "Verkoopfacturen: definitief maken" for `sales_invoices:post`. */
export function permissionLabel(t: TFunction, key: string): string {
    const [module, action] = key.split(":");
    const verb = actionLabel(t, action ?? "");
    return `${moduleLabel(t, module)}: ${verb.charAt(0).toLocaleLowerCase()}${verb.slice(1)}`;
}

type AuditEvent = (typeof AUDIT_EVENTS)[number];

export function isAuditEvent(event: string): event is AuditEvent {
    return (AUDIT_EVENTS as readonly string[]).includes(event);
}

export function eventLabel(t: TFunction, event: string): string {
    return isAuditEvent(event) ? t(`access.events.${event}`) : event;
}

/**
 * The catalogue as the grid shows it: per module (in the order of the
 * menu map) the actions it has, read from the role with every permission.
 */
export function catalogue(
    roles: Role[],
): { module: AccessModule; actions: AccessAction[] }[] {
    const all = roles.find((role) => role.all_permissions);
    const pairs = new Set(all?.permissions ?? []);
    return MODULES.map((module) => ({
        module,
        actions: ACTIONS.filter((action) => pairs.has(`${module}:${action}`)),
    })).filter((row) => row.actions.length > 0);
}

/** Whether the user holds every permission of these roles. */
export function holdsRoles(
    actor: AccessData | null,
    roles: Pick<Role, "all_permissions" | "permissions">[],
): boolean {
    if (actor === null) return false;
    if (actor.all) return true;
    return roles.every(
        (role) =>
            !role.all_permissions &&
            role.permissions.every((key) => actor.permissions.includes(key)),
    );
}

/** Whether the user holds the permission himself (to give it). */
export function holdsPermission(
    actor: AccessData | null,
    key: string,
): boolean {
    return actor !== null && (actor.all || actor.permissions.includes(key));
}

function fullRoles(member: Member, roles: Role[]): Role[] {
    const ids = new Set(member.roles.map((role) => role.id));
    return roles.filter((role) => ids.has(role.id));
}

export type ChangeRefusal = "self" | "escalation" | "last_admin";

function isActiveAdmin(member: Member): boolean {
    return (
        member.status === "active" &&
        member.roles.some((role) => role.key === BEDRIJFSBEHEERDER)
    );
}

/** The only active bedrijfsbeheerder of the company. */
export function isLastAdmin(member: Member, members: Member[]): boolean {
    return isActiveAdmin(member) && members.filter(isActiveAdmin).length === 1;
}

/**
 * Why the user may not change this member at all (roles, suspend, remove),
 * or null. The last admin may still get roles added; suspending, removing
 * or taking the role is refused (`removalRefusal`).
 */
export function changeRefusal(
    actor: AccessData | null,
    actorId: string | null,
    member: Member,
    roles: Role[],
): ChangeRefusal | null {
    if (actorId !== null && member.user_id === actorId) return "self";
    if (!holdsRoles(actor, fullRoles(member, roles))) return "escalation";
    return null;
}

/** Why the member may not be suspended or removed, or null. */
export function removalRefusal(
    actor: AccessData | null,
    actorId: string | null,
    member: Member,
    members: Member[],
    roles: Role[],
): ChangeRefusal | null {
    return (
        changeRefusal(actor, actorId, member, roles) ??
        (isLastAdmin(member, members) ? "last_admin" : null)
    );
}

/** The members who still hold the transitional role lid (overgang). */
export function transitionalMembers(members: Member[]): Member[] {
    return members.filter((member) =>
        member.roles.some((role) => role.key === LID_OVERGANG),
    );
}

export function memberName(member: Member): string {
    const name = [member.first_name, member.last_name]
        .filter((part) => part !== null && part !== undefined && part !== "")
        .join(" ");
    return name === "" ? member.email : name;
}

/** The most rows of one export (`EXPORT_MAX_ROWS` of the server). */
export const EXPORT_MAX_ROWS = 100_000;

function text(value: unknown): string {
    return typeof value === "string" ? value : "";
}

function pairs(value: unknown): string[] {
    return Array.isArray(value)
        ? value.filter((item): item is string => typeof item === "string")
        : [];
}

/** The detail of an entry in words: the refused permission, the change. */
export function describeDetail(t: TFunction, entry: AuditEntry): string {
    const detail =
        typeof entry.detail === "object" && entry.detail !== null
            ? (entry.detail as Record<string, unknown>)
            : {};
    const permission = text(detail.permission);
    if (permission !== "") {
        const route = `${text(detail.method)} ${text(detail.route)}`.trim();
        return route === ""
            ? permissionLabel(t, permission)
            : `${permissionLabel(t, permission)} (${route})`;
    }
    const added = pairs(detail.added).map((key) => permissionLabel(t, key));
    const removed = pairs(detail.removed).map((key) => permissionLabel(t, key));
    if (added.length > 0 || removed.length > 0) {
        return [
            ...added.map((label) => `+ ${label}`),
            ...removed.map((label) => `- ${label}`),
        ].join("; ");
    }
    // How an account joined through an invitation.
    const account = text(detail.account);
    if (account === "taken_over") return t("access.audit.taken_over");
    if (account === "registered") return t("access.audit.registered");
    const name = text(detail.name) || text(detail.key);
    return name;
}

export const INVITATION_PATH = "/meghivas";

/** The token of the link `/meghivas#<token>`: in the fragment, never sent. */
export function invitationToken(hash: string): string {
    return hash.startsWith("#") ? hash.slice(1) : hash;
}
