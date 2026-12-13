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
import { FieldErrorV2, Input } from "@/components/ui";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { currentLocale } from "@/i18n";
import { formatAmount } from "@/lib/amount";
import type { FormRow, VatReturn, VatReturnErrors } from "./lib/schemas";
import { pickText } from "./lib/helpers";

/** Whole euros as typed on the form: "1.050" in Dutch. */
function euros(value: string | undefined): string {
    if (value === undefined) return "0";
    return new Intl.NumberFormat(currentLocale(), {
        maximumFractionDigits: 0,
    }).format(Number(value));
}

/**
 * A return on a form with a layout (the Netherlands): the lines in the
 * order of the form with their turnover and VAT column, in whole euros as
 * typed over on the tax authority's site, the exact amount below.
 */
export function FormView({
    data,
    manual,
    onManual,
    errors,
    onLines,
}: {
    data: VatReturn;
    manual: Record<string, string>;
    onManual: (code: string, value: string) => void;
    errors: VatReturnErrors | null;
    onLines: (grid: string, label: string) => void;
}) {
    const { t, i18n } = useTranslation();
    const draft = data.status === "draft";
    const whole = data.whole_euros;
    const manualCodes = data.manual_codes ?? [];

    const cell = (row: FormRow, grid: string | null | undefined) => {
        if (!grid) return null;
        const label = pickText(row.label, i18n.language);
        if (draft && manualCodes.includes(grid)) {
            const error = errors?.[`grid_${grid}`];
            return (
                <div className="ml-auto w-36">
                    <Input
                        id={`grid_${grid}`}
                        aria-label={`${row.code} ${label}`}
                        className="text-right"
                        inputMode="decimal"
                        value={manual[grid] ?? ""}
                        aria-invalid={!!error}
                        onChange={(e) => onManual(grid, e.target.value)}
                    />
                    <FieldErrorV2
                        error={typeof error === "string" ? error : undefined}
                    />
                </div>
            );
        }
        const exact = data.grids?.[grid];
        const text = euros(whole?.grids[grid]);
        return (
            <div data-testid={`form-${grid}`}>
                {exact != null && !manualCodes.includes(grid) ? (
                    <button
                        type="button"
                        className="underline tabular-nums"
                        onClick={() => onLines(grid, label)}
                    >
                        {text}
                    </button>
                ) : (
                    <span className="tabular-nums">{text}</span>
                )}
                {exact != null ? (
                    <div className="text-xs text-muted-foreground tabular-nums">
                        {formatAmount(String(exact))}
                    </div>
                ) : null}
            </div>
        );
    };

    const computed = (row: FormRow) => {
        if (!whole) return null;
        const value =
            row.computed === "due"
                ? whole.due
                : row.computed === "deductible"
                  ? whole.deductible
                  : whole.balance;
        return (
            <strong
                className="tabular-nums"
                data-testid={`form-${row.computed}`}
            >
                {euros(value)}
            </strong>
        );
    };

    return (
        <>
            <p className="text-sm text-muted-foreground">
                {t("vat.whole_euros_hint")}
            </p>
            {(data.layout ?? []).map((section, index) => (
                <section key={index} data-testid="form-section">
                    <h3 className="mb-2 font-semibold">
                        {pickText(section.title, i18n.language)}
                    </h3>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead className="w-12" />
                                <TableHead />
                                <TableHead className="w-40 text-right">
                                    {t("vat.form_turnover")}
                                </TableHead>
                                <TableHead className="w-40 text-right">
                                    {t("vat.form_vat")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {section.rows.map((row) => (
                                <TableRow
                                    key={row.code || "total"}
                                    data-testid={`form-row-${row.code || "total"}`}
                                >
                                    <TableCell className="font-mono">
                                        {row.code}
                                    </TableCell>
                                    <TableCell>
                                        {row.computed ? (
                                            <strong>
                                                {pickText(
                                                    row.label,
                                                    i18n.language,
                                                )}
                                            </strong>
                                        ) : (
                                            pickText(row.label, i18n.language)
                                        )}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {cell(row, row.turnover)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {row.computed
                                            ? computed(row)
                                            : cell(row, row.vat)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </section>
            ))}
        </>
    );
}
