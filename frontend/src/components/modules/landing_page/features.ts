/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import {
    Boxes,
    ClipboardList,
    Database,
    HandCoins,
    MessageSquareText,
    Package,
    Printer,
    ShieldCheck,
    UsersRound,
    Warehouse,
    type LucideIcon,
} from "lucide-react";
import type { Translation } from "@/i18n/locales/hu";

export type LandingFeatureStatus = "available" | "beta" | "coming_soon";

/** Each id has a title and description in the language files. */
export type LandingFeatureId =
    keyof Translation["landing"]["features"]["items"];

export interface LandingFeature {
    id: LandingFeatureId;
    icon: LucideIcon;
    status?: LandingFeatureStatus;
}

export const LANDING_FEATURES: readonly LandingFeature[] = [
    { id: "multi-tenant", icon: Database },
    { id: "auth", icon: ShieldCheck },
    { id: "customers", icon: UsersRound },
    { id: "products-services", icon: Package },
    { id: "inventory", icon: Warehouse },
    { id: "taxes", icon: HandCoins },
    { id: "tasks-worksheets", icon: ClipboardList },
    { id: "comments-activity", icon: MessageSquareText },
    { id: "pdf-print", icon: Printer },
    { id: "modular", icon: Boxes, status: "coming_soon" },
];
