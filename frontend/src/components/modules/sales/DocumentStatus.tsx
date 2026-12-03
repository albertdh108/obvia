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
import { Badge } from "@/components/ui/badge";

const STATUSES = [
    "draft",
    "issued",
    "accepted",
    "rejected",
    "invoiced",
    "final",
] as const;
type Status = (typeof STATUSES)[number];

function isStatus(value: string): value is Status {
    return (STATUSES as readonly string[]).includes(value);
}

export function DocumentStatus({ status }: { status: string }) {
    const { t } = useTranslation();
    if (!isStatus(status)) return <Badge variant="destructive">{status}</Badge>;
    const variant =
        status === "draft"
            ? "secondary"
            : status === "rejected"
              ? "destructive"
              : "default";
    return <Badge variant={variant}>{t(`sales.status.${status}`)}</Badge>;
}

export function KindBadge({ kind }: { kind: string }) {
    const { t } = useTranslation();
    return kind === "credit_note" ? (
        <Badge variant="outline">{t("invoices.kind.credit_note")}</Badge>
    ) : null;
}
