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

import { useTranslation } from "react-i18next";
import { Checkbox, Label } from "@/components/ui";
import type { AccessData } from "../lib/service";
import type { Role } from "../lib/admin_service";
import { holdsRoles, roleLabel } from "../lib/admin";

/**
 * Checkboxes of roles. A role with a permission the user does not hold is
 * shown but cannot be ticked (the server refuses it: escalation).
 */
export function RoleChoice({
    roles,
    chosen,
    onChange,
    actor,
    name,
}: {
    roles: Role[];
    chosen: string[];
    onChange: (chosen: string[]) => void;
    actor: AccessData | null;
    name: string;
}) {
    const { t } = useTranslation();
    return (
        <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
            {roles.map((role) => {
                const mine = holdsRoles(actor, [role]);
                const id = `${name}-${role.id}`;
                const checked = chosen.includes(role.id);
                return (
                    <div
                        key={role.id}
                        className="flex items-center gap-2"
                        title={
                            mine
                                ? undefined
                                : t("access.members.role_not_yours")
                        }
                    >
                        <Checkbox
                            id={id}
                            aria-label={roleLabel(t, role)}
                            disabled={!mine}
                            checked={checked}
                            onCheckedChange={(on) =>
                                onChange(
                                    on === true
                                        ? [...chosen, role.id]
                                        : chosen.filter((x) => x !== role.id),
                                )
                            }
                        />
                        <Label htmlFor={id}>{roleLabel(t, role)}</Label>
                    </div>
                );
            })}
        </div>
    );
}
