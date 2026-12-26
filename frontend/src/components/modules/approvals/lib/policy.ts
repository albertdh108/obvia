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

import type { Policy, PolicyInput } from "./api";

/**
 * The policy as the server takes it: every operation and integration as
 * shown; an empty or blank threshold is none (always), a decimal comma is
 * a point.
 */
export function policyInput(policy: Policy): PolicyInput {
    return {
        expiry_days: policy.expiry_days,
        operations: policy.operations.map((o) => {
            const amount = (o.min_amount ?? "").trim().replace(",", ".");
            return {
                operation: o.operation,
                required: o.required,
                min_amount:
                    o.has_amount && o.required && amount !== "" ? amount : null,
            };
        }),
        integrations: policy.integrations.map((i) => ({
            integration_id: i.integration_id,
            mode: i.mode,
        })),
    };
}
