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

import type { ReactNode } from "react";
import type { AccessAction, AccessModule } from "./lib/permissions";
import { useAccess, useCan } from "./lib/use_access";
import { moduleActive } from "./lib/modules";

/**
 * Shows its children only with the permission (buttons, menu entries). The
 * server still refuses a request without it.
 */
export function Can({
    module,
    action,
    children,
}: {
    module: AccessModule;
    action: AccessAction;
    children: ReactNode;
}) {
    return useCan(module, action) ? children : null;
}

/**
 * Shows its children only while the app is active for the company: the
 * parts of an app that owns no permission of its own (ADR 0017).
 */
export function AppOn({ app, children }: { app: string; children: ReactNode }) {
    return moduleActive(useAccess(), app) ? children : null;
}
