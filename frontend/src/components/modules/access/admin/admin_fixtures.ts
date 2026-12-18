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

// Test data of the R4b screens (used by the tests only).
import type { Member, Role } from "../lib/admin_service";
import type { AccessData } from "../lib/service";

export const ALL_PAIRS = [
    "users:view",
    "users:administer",
    "audit_log:view",
    "audit_log:export",
    "contacts:view",
    "contacts:create",
    "sales_invoices:view",
    "sales_invoices:post",
    "vat_returns:view",
    "vat_returns:close",
];

export const ROLES: Role[] = [
    {
        id: "r-admin",
        key: "bedrijfsbeheerder",
        name: "Bedrijfsbeheerder",
        description: "",
        standard: true,
        all_permissions: true,
        permissions: ALL_PAIRS,
        holders: 1,
    },
    {
        id: "r-boekhouder",
        key: "boekhouder",
        name: "Boekhouder",
        description: "",
        standard: true,
        all_permissions: false,
        permissions: ["contacts:view", "vat_returns:view"],
        holders: 1,
    },
    {
        id: "r-verkoper",
        key: "verkoper",
        name: "Verkoper",
        description: "",
        standard: true,
        all_permissions: false,
        permissions: [
            "contacts:view",
            "contacts:create",
            "sales_invoices:view",
            "sales_invoices:post",
        ],
        holders: 0,
    },
    {
        id: "r-lid",
        key: "lid_overgang",
        name: "Lid (overgang)",
        description: "",
        standard: true,
        all_permissions: false,
        permissions: ["contacts:view"],
        holders: 1,
    },
    {
        id: "r-kassa",
        key: "kassa",
        name: "Kassa",
        description: "Counter sales",
        standard: false,
        all_permissions: false,
        permissions: ["sales_invoices:view"],
        holders: 0,
    },
];

const ref = (id: string) => {
    const role = ROLES.find((r) => r.id === id);
    if (role === undefined) throw new Error(id);
    return { id: role.id, key: role.key, name: role.name };
};

export function member(
    user_id: string,
    roleIds: string[],
    status = "active",
): Member {
    return {
        user_id,
        email: `${user_id}@example.com`,
        first_name: user_id,
        last_name: "Test",
        status,
        account_active: true,
        since: "2026-12-01T10:00:00Z",
        roles: roleIds.map(ref),
    };
}

export function actor(permissions: string[] | "all"): AccessData {
    return {
        tenant: "t-1",
        all: permissions === "all",
        permissions: permissions === "all" ? ALL_PAIRS : permissions,
        roles: [],
        instance_admin: false,
        can_create_company: false,
    };
}
