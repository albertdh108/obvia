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
import { Download } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { apiToCents, formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import type { IntraListingRow } from "./lib/schemas";
import { download, intraListing } from "./lib/slice";
import { xmlPath } from "./lib/service";
import { previousQuarter, saveBlob } from "./lib/helpers";
import { AppOn, Can } from "@/components/modules/access/Can";

const CODES = ["L", "T", "S"] as const;
type Code = (typeof CODES)[number];
const isCode = (value: string | null | undefined): value is Code =>
    (CODES as readonly (string | null | undefined)[]).includes(value);

const PROBLEMS = ["vat_missing", "vat_invalid", "xi_services"] as const;
type Problem = (typeof PROBLEMS)[number];
const isProblem = (value: string | null | undefined): value is Problem =>
    (PROBLEMS as readonly (string | null | undefined)[]).includes(value);

const text = (value: string | number | null | undefined) =>
    value == null ? null : String(value);

/** The intra-Community listing of a period. */
export default function IntraListing({ today = new Date() }: { today?: Date }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [initialStart, initialEnd] = previousQuarter(today);
    const [start, setStart] = React.useState(initialStart);
    const [end, setEnd] = React.useState(initialEnd);
    const [shown, setShown] = React.useState<[string, string]>([
        initialStart,
        initialEnd,
    ]);
    const [rows, setRows] = React.useState<IntraListingRow[]>([]);

    const load = useCallback(() => {
        dispatch(intraListing({ period_start: shown[0], period_end: shown[1] }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRows(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, shown]);

    useEffect(() => {
        load();
    }, [load]);

    const handleDownload = async () => {
        const result = await dispatch(
            download({ path: xmlPath.intra(shown[0], shown[1]) }),
        ).unwrap();
        if (result.kind === "success")
            saveBlob(result.data, `intracommunautaire-opgave-${shown[0]}.xml`);
    };

    // A row that cannot be filed: shown apart before the download, not in
    // the total; the XML is refused until it is corrected.
    const invalid = rows.filter((row) => row.problem != null);
    const listed = rows.filter((row) => row.problem == null);
    const total = listed.reduce(
        (sum, row) => sum + apiToCents(text(row.amount)),
        0,
    );

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("vat.intra_listing")}</CardTitle>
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
                    <AppOn app="be_intervat">
                        <Can module="vat_listings" action="file">
                            <Button
                                type="button"
                                variant="outline"
                                className="ml-auto"
                                disabled={
                                    rows.length === 0 || invalid.length > 0
                                }
                                onClick={() => void handleDownload()}
                            >
                                {t("vat.download_xml")} <Download />
                            </Button>
                        </Can>
                    </AppOn>
                </form>
                {invalid.length > 0 ? (
                    <Alert variant="destructive" data-testid="listing-invalid">
                        <AlertDescription>
                            <p>{t("vat.intra_listing_invalid")}</p>
                            <ul className="mt-2 list-disc pl-5">
                                {invalid.map((row, index) => (
                                    <li
                                        key={`${row.customer_id ?? index}-${row.code ?? ""}`}
                                    >
                                        {row.name ?? ""}:{" "}
                                        <span className="font-mono">
                                            {row.vat_number ?? ""}
                                        </span>{" "}
                                        ({row.code ?? ""},{" "}
                                        {formatAmount(text(row.amount))}):{" "}
                                        {isProblem(row.problem)
                                            ? t(
                                                  `vat.intra_problems.${row.problem}`,
                                              )
                                            : (row.problem ?? "")}
                                    </li>
                                ))}
                            </ul>
                        </AlertDescription>
                    </Alert>
                ) : null}
                {rows.length === 0 ? (
                    <p className="text-sm">{t("vat.no_rows")}</p>
                ) : (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("vat.name")}</TableHead>
                                <TableHead>{t("vat.vat_number")}</TableHead>
                                <TableHead>{t("vat.code")}</TableHead>
                                <TableHead className="text-right">
                                    {t("vat.amount")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {listed.map((row, index) => (
                                <TableRow
                                    key={`${row.customer_id ?? index}-${row.code ?? ""}`}
                                    data-testid="listing-row"
                                >
                                    <TableCell>{row.name ?? ""}</TableCell>
                                    <TableCell className="font-mono">
                                        {row.vat_number ?? ""}
                                    </TableCell>
                                    <TableCell>
                                        {isCode(row.code)
                                            ? t(`vat.codes.${row.code}`)
                                            : (row.code ?? "")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(text(row.amount))}
                                    </TableCell>
                                </TableRow>
                            ))}
                            <TableRow className="font-semibold">
                                <TableCell colSpan={3}>
                                    {t("vat.total")}
                                </TableCell>
                                <TableCell
                                    className="text-right"
                                    data-testid="total-amount"
                                >
                                    {formatAmount(total)}
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                )}
            </CardContent>
        </Card>
    );
}
