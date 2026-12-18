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
import * as api from "./service";

// The screens pass `silent` and show a refusal next to what was refused.
type Code = { code: string };
type Password = { password: string };

export const twoFactorStatus = createApiThunk(
    "two_factor/status",
    (_args: object, token, signal) => api.getStatus(token, signal),
);
export const twoFactorStart = createApiThunk(
    "two_factor/setup",
    (args: Password, token, signal) =>
        api.startSetup(args.password, token, signal),
);
export const twoFactorConfirm = createApiThunk(
    "two_factor/confirm",
    (args: Code & Password, token, signal) =>
        api.confirmSetup(args.code, args.password, token, signal),
);
export const twoFactorRenewCodes = createApiThunk(
    "two_factor/recovery_codes",
    (args: Code, token, signal) =>
        api.renewRecoveryCodes(args.code, token, signal),
);
export const twoFactorDisable = createApiThunk(
    "two_factor/disable",
    (args: Code, token, signal) => api.disable(args.code, token, signal),
);
