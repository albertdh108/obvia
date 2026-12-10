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
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { apiToCents, formatAmount } from "@/lib/amount";
import type { PreviewLine } from "./lib/schemas";

interface PreviewLinesProps {
    title: string;
    empty: string;
    lines: PreviewLine[];
    showContact?: boolean;
    testId: string;
}

/** The lines of an entry the closing would post. */
export function PreviewLines({
    title,
    empty,
    lines,
    showContact,
    testId,
}: PreviewLinesProps) {
    const { t } = useTranslation();
    const debit = lines.reduce((sum, line) => sum + apiToCents(line.debit), 0);
    const credit = lines.reduce(
        (sum, line) => sum + apiToCents(line.credit),
        0,
    );
    const amount = (value: string) =>
        apiToCents(value) === 0 ? "" : formatAmount(value);
    return (
        <section data-testid={testId}>
            <h3 className="font-semibold mb-2">{title}</h3>
            {lines.length === 0 ? (
                <p className="text-sm text-muted-foreground">{empty}</p>
            ) : (
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("year_end.account")}</TableHead>
                            {showContact ? (
                                <TableHead>{t("year_end.contact")}</TableHead>
                            ) : null}
                            <TableHead className="text-right">
                                {t("year_end.debit")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("year_end.credit")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {lines.map((line, index) => (
                            <TableRow key={`${line.account_code}-${index}`}>
                                <TableCell>
                                    <span className="font-mono">
                                        {line.account_code}
                                    </span>{" "}
                                    {line.account_name ?? ""}
                                </TableCell>
                                {showContact ? (
                                    <TableCell>
                                        {line.contact_name ?? ""}
                                    </TableCell>
                                ) : null}
                                <TableCell className="text-right tabular-nums">
                                    {amount(line.debit)}
                                </TableCell>
                                <TableCell className="text-right tabular-nums">
                                    {amount(line.credit)}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                    <TableFooter>
                        <TableRow>
                            <TableCell colSpan={showContact ? 2 : 1}>
                                {t("year_end.total")}
                            </TableCell>
                            <TableCell className="text-right tabular-nums">
                                {formatAmount(debit)}
                            </TableCell>
                            <TableCell className="text-right tabular-nums">
                                {formatAmount(credit)}
                            </TableCell>
                        </TableRow>
                    </TableFooter>
                </Table>
            )}
        </section>
    );
}
