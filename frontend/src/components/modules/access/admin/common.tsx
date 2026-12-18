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
import { AlertCircle } from "lucide-react";
import { TableCell, TableRow } from "@/components/ui/table.tsx";
import { Alert, AlertDescription } from "@/components/ui/alert.tsx";

/** A refusal of the server or a guard, shown where it happened. */
export function Problem({ message }: { message: string | null }) {
    if (message === null) return null;
    return (
        <Alert variant="destructive" className="mb-4" data-testid="problem">
            <AlertCircle />
            <AlertDescription>{message}</AlertDescription>
        </Alert>
    );
}

export type LoadStatus = "loading" | "ready" | "failed";

/**
 * The row of a list that has no rows to show: loading, failed (the error
 * itself is shown by the request), or really empty.
 */
export function StatusRow({
    status,
    count,
    columns,
    empty,
}: {
    status: LoadStatus;
    count: number;
    columns: number;
    empty: string;
}) {
    const { t } = useTranslation();
    if (status === "ready" && count > 0) return null;
    if (status === "loading" && count > 0) return null;
    const text =
        status === "loading"
            ? t("access.loading")
            : status === "failed"
              ? t("access.load_failed")
              : empty;
    return (
        <TableRow>
            <TableCell colSpan={columns} data-testid={`list-${status}`}>
                {text}
            </TableCell>
        </TableRow>
    );
}
