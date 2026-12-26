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
import type { SummaryField } from "./lib/helpers";

const OPERATIONS = [
    "customers_create",
    "customers_update",
    "quotes_create",
    "quotes_issue",
    "sales_orders_create",
    "sales_orders_confirm",
    "delivery_notes_validate",
    "invoices_create",
    "invoices_finalize",
    "invoices_credit",
    "purchase_invoices_create",
    "purchase_orders_create",
    "purchase_orders_confirm",
    "purchase_receipts_validate",
] as const;

const DOCUMENTS = [
    "invoice",
    "quote",
    "sales_order",
    "delivery_note",
    "purchase_order",
    "receipt",
    "contact",
] as const;

function known<T extends string>(list: readonly T[], value: string): T | null {
    return (list as readonly string[]).includes(value) ? (value as T) : null;
}

/** The name of an operation; a new one reads as its path. */
export function OperationLabel({ name }: { name: string }) {
    const { t } = useTranslation();
    const op = known(OPERATIONS, name);
    return <>{op === null ? name : t(`approvals.operations.${op}`)}</>;
}

/** One part of the summary: the document kind in words, the rest as is. */
export function SummaryValue({
    line,
}: {
    line: { field: SummaryField; value: string };
}) {
    const { t } = useTranslation();
    if (line.field === "document") {
        const kind = known(DOCUMENTS, line.value);
        return (
            <>{kind === null ? line.value : t(`approvals.documents.${kind}`)}</>
        );
    }
    if (line.field === "send_peppol") {
        return <>{line.value === "true" ? t("common.yes") : t("common.no")}</>;
    }
    return <>{line.value}</>;
}
