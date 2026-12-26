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

import "i18next";
import type { Translation } from "./locales/hu";
import type { ApprovalsTranslation } from "./locales/approvals/hu";
import type { PurchaseOrdersTranslation } from "./locales/purchase_orders/hu";

// Makes t("...") type-checked: an unknown key is a compile error.
declare module "i18next" {
    interface CustomTypeOptions {
        defaultNS: "translation";
        resources: {
            translation: Translation & {
                purchase_orders: PurchaseOrdersTranslation;
                approvals: ApprovalsTranslation;
            };
        };
    }
}
