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

import React, { useEffect } from "react";
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import type { GridLine } from "./lib/schemas";
import { lines as fetchLines, withoutGrids } from "./lib/slice";
import { type GridCode, isLayoutGrid } from "./lib/grids";
import { documentLink } from "./lib/helpers";
import { useAccess } from "@/components/modules/access/lib/use_access";
import { moduleActive } from "@/components/modules/access/lib/modules";

/** The lines behind one grid of a return, or (grid "none") the
 * documents of the period that have no grids. */
export function GridLinesDialog({
    returnId,
    grid,
    onClose,
}: {
    returnId: string;
    grid: string;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const imports = moduleActive(useAccess(), "vat_regimes");
    const dispatch = useAppDispatch();
    const [rows, setRows] = React.useState<GridLine[] | null>(null);

    useEffect(() => {
        let active = true;
        const request =
            grid === "none"
                ? withoutGrids({ id: returnId })
                : fetchLines({ id: returnId, grid });
        dispatch(request)
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setRows(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch, returnId, grid]);

    return (
        <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
            <DialogContent className="sm:max-w-3xl">
                <DialogHeader>
                    <DialogTitle>
                        {grid === "none"
                            ? t("vat.without_grids_title")
                            : t("vat.lines_title", { grid })}
                    </DialogTitle>
                    <DialogDescription>
                        {grid === "none"
                            ? t("vat.without_grids_description")
                            : isLayoutGrid(grid)
                              ? t(`vat.grids.g${grid as GridCode}`)
                              : null}
                    </DialogDescription>
                </DialogHeader>
                {rows === null ? null : rows.length === 0 ? (
                    <p className="text-sm text-muted-foreground">
                        {t("vat.no_lines")}
                    </p>
                ) : (
                    <div className="max-h-[60vh] overflow-y-auto">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>{t("vat.date")}</TableHead>
                                    <TableHead>{t("vat.document")}</TableHead>
                                    <TableHead>{t("vat.contact")}</TableHead>
                                    <TableHead>{t("vat.entry")}</TableHead>
                                    {grid === "none" ? null : (
                                        <TableHead className="text-right">
                                            {t("vat.amount")}
                                        </TableHead>
                                    )}
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {rows.map((line, index) => {
                                    // ADR 0017: no link to an import
                                    // declaration while that app is off.
                                    const link =
                                        line.document_kind ===
                                            "import_declaration" && !imports
                                            ? null
                                            : documentLink(line);
                                    return (
                                        <TableRow
                                            key={`${line.entry_id ?? ""}-${index}`}
                                            data-testid="grid-line"
                                        >
                                            <TableCell>
                                                {formatDate(line.entry_date)}
                                            </TableCell>
                                            <TableCell className="font-mono">
                                                {link ? (
                                                    <Link
                                                        className="underline"
                                                        to={link}
                                                    >
                                                        {line.document_display_number ??
                                                            t("common.details")}
                                                    </Link>
                                                ) : (
                                                    (line.document_display_number ??
                                                    "")
                                                )}
                                            </TableCell>
                                            <TableCell>
                                                {line.contact_name ?? ""}
                                            </TableCell>
                                            <TableCell className="font-mono">
                                                {line.entry_id ? (
                                                    <Link
                                                        className="underline"
                                                        to={`/konyveles/reszletek/${line.entry_id}`}
                                                    >
                                                        {line.entry_display_number ??
                                                            t("common.details")}
                                                    </Link>
                                                ) : null}
                                            </TableCell>
                                            {grid === "none" ? null : (
                                                <TableCell className="text-right">
                                                    {formatAmount(
                                                        line.amount == null
                                                            ? null
                                                            : String(
                                                                  line.amount,
                                                              ),
                                                    )}
                                                </TableCell>
                                            )}
                                        </TableRow>
                                    );
                                })}
                            </TableBody>
                        </Table>
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
