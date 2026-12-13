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

import React, { useCallback, useEffect } from "react";
import { FileText } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useAppDispatch } from "@/store/hooks.ts";
import type { IcpView } from "./lib/schemas";
import { download, icpView } from "./lib/slice";
import { xmlPath } from "./lib/service";
import { previousQuarter, saveBlob, wholeEuros } from "./lib/helpers";

const PERIODS = ["month", "two_months", "quarter"] as const;
type Period = (typeof PERIODS)[number];
const isPeriod = (value: string | null | undefined): value is Period =>
    (PERIODS as readonly (string | null | undefined)[]).includes(value);

const PROBLEMS = ["no_vat_number", "not_eu"] as const;
type Problem = (typeof PROBLEMS)[number];
const isProblem = (value: string | null | undefined): value is Problem =>
    (PROBLEMS as readonly (string | null | undefined)[]).includes(value);

/** The Dutch ICP listing (opgaaf ICP) of a period, to type over. */
export default function IcpListing({ today = new Date() }: { today?: Date }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [initialStart, initialEnd] = previousQuarter(today);
    const [start, setStart] = React.useState(initialStart);
    const [end, setEnd] = React.useState(initialEnd);
    const [shown, setShown] = React.useState<[string, string]>([
        initialStart,
        initialEnd,
    ]);
    const [view, setView] = React.useState<IcpView | null>(null);
    const [error, setError] = React.useState<string | null>(null);

    const load = useCallback(() => {
        dispatch(icpView({ period_start: shown[0], period_end: shown[1] }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setView(data);
                        setError(null);
                    },
                    onError: (message) => {
                        setView(null);
                        setError(message);
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, shown]);

    useEffect(() => {
        load();
    }, [load]);

    const handlePdf = async () => {
        const result = await dispatch(
            download({ path: xmlPath.icpPdf(shown[0], shown[1]) }),
        ).unwrap();
        if (result.kind === "success")
            saveBlob(result.data, `opgaaf-icp-${shown[0]}.pdf`);
    };

    const rows = view?.rows ?? [];
    const difference = view?.difference ?? "0";

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("vat.icp.title")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <form
                    className="flex flex-wrap items-end gap-3"
                    onSubmit={(e) => {
                        e.preventDefault();
                        setShown([start, end]);
                    }}
                >
                    <div className="grid gap-1">
                        <Label htmlFor="period_start">
                            {t("vat.period_start")}
                        </Label>
                        <Input
                            id="period_start"
                            type="date"
                            value={start}
                            onChange={(e) => setStart(e.target.value)}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="period_end">
                            {t("vat.period_end")}
                        </Label>
                        <Input
                            id="period_end"
                            type="date"
                            value={end}
                            onChange={(e) => setEnd(e.target.value)}
                        />
                    </div>
                    <Button type="submit" variant="outline">
                        {t("vat.show")}
                    </Button>
                    <Button
                        type="button"
                        variant="outline"
                        className="ml-auto"
                        disabled={rows.length === 0}
                        onClick={() => void handlePdf()}
                    >
                        {t("vat.download_pdf")} <FileText />
                    </Button>
                </form>
                <p className="text-muted-foreground text-sm">
                    {t("vat.icp.period_hint")}
                </p>
                {error !== null && (
                    <p role="alert" className="text-destructive text-sm">
                        {error}
                    </p>
                )}
                {view !== null && (
                    <>
                        <p className="text-sm" data-testid="icp-deadline">
                            {isPeriod(view.period)
                                ? t(`vat.icp.periods.${view.period}`)
                                : ""}
                            {" · "}
                            {t("vat.icp.deadline", {
                                date: formatDate(view.deadline ?? ""),
                            })}
                        </p>
                        <p className="text-muted-foreground text-sm">
                            {t("vat.icp.hint")}
                        </p>
                        {rows.length === 0 ? (
                            <p className="text-sm">{t("vat.icp.no_rows")}</p>
                        ) : (
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("vat.icp.country")}
                                        </TableHead>
                                        <TableHead>
                                            {t("vat.vat_number")}
                                        </TableHead>
                                        <TableHead>{t("vat.name")}</TableHead>
                                        <TableHead className="text-right">
                                            {t("vat.icp.goods")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("vat.icp.services")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("vat.icp.triangular")}
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {rows.map((row, index) => (
                                        <TableRow
                                            key={`${row.customer_id ?? index}-${row.vat_number ?? ""}`}
                                            data-testid="icp-row"
                                            className={
                                                row.problem
                                                    ? "text-muted-foreground"
                                                    : undefined
                                            }
                                        >
                                            <TableCell className="font-mono">
                                                {row.country ?? ""}
                                            </TableCell>
                                            <TableCell className="font-mono">
                                                {row.vat_number ?? ""}
                                            </TableCell>
                                            <TableCell>
                                                {row.name ?? ""}
                                                {isProblem(row.problem) && (
                                                    <span className="text-destructive block text-xs">
                                                        {t(
                                                            `vat.icp.problems.${row.problem}`,
                                                        )}
                                                    </span>
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {wholeEuros(row.goods)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {wholeEuros(row.services)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {wholeEuros(row.triangular)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        )}
                        <Table className="max-w-md">
                            <TableBody>
                                <TableRow className="font-semibold">
                                    <TableCell>{t("vat.icp.total")}</TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="icp-total"
                                    >
                                        {wholeEuros(view.total)}
                                    </TableCell>
                                </TableRow>
                                <TableRow>
                                    <TableCell>
                                        {t("vat.icp.return_3b")}
                                    </TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="icp-3b"
                                    >
                                        {wholeEuros(view.return_3b)}
                                    </TableCell>
                                </TableRow>
                                <TableRow className="font-semibold">
                                    <TableCell>
                                        {t("vat.icp.difference")}
                                    </TableCell>
                                    <TableCell
                                        className={
                                            difference === "0"
                                                ? "text-right"
                                                : "text-destructive text-right"
                                        }
                                        data-testid="icp-difference"
                                    >
                                        {wholeEuros(difference)}
                                    </TableCell>
                                </TableRow>
                            </TableBody>
                        </Table>
                        {difference !== "0" && (
                            <p className="text-sm">
                                {t("vat.icp.difference_hint")}
                            </p>
                        )}
                    </>
                )}
            </CardContent>
        </Card>
    );
}
