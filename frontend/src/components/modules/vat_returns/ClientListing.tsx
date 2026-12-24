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
import type { ClientListingRow } from "./lib/schemas";
import { clientListing, download } from "./lib/slice";
import { xmlPath } from "./lib/service";
import { saveBlob } from "./lib/helpers";
import { AppOn, Can } from "@/components/modules/access/Can";

const text = (value: string | number | null | undefined) =>
    value == null ? null : String(value);

/** The annual listing of the Belgian VAT customers. */
export default function ClientListing({
    today = new Date(),
}: {
    today?: Date;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [year, setYear] = React.useState(String(today.getFullYear() - 1));
    const [shown, setShown] = React.useState(year);
    const [rows, setRows] = React.useState<ClientListingRow[]>([]);

    const load = useCallback(() => {
        dispatch(clientListing({ year: shown }))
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
            download({ path: xmlPath.clients(shown) }),
        ).unwrap();
        if (result.kind === "success")
            saveBlob(result.data, `klantenlisting-${shown}.xml`);
    };

    // A Belgian number that is not valid: shown apart, not in the totals;
    // the XML is refused until it is corrected.
    const invalid = rows.filter((row) => row.invalid === true);
    // A number whose country is in doubt: shown apart as a warning, not in
    // the XML, the XML not refused.
    const doubtful = rows.filter(
        (row) => row.invalid !== true && row.warning != null,
    );
    const listed = rows.filter(
        (row) => row.invalid !== true && row.warning == null,
    );
    const warningText = (warning: string | null | undefined) =>
        warning === "country_unknown" || warning === "foreign_address"
            ? t(`vat.listing_warnings.${warning}`)
            : (warning ?? "");
    const sum = (pick: (row: ClientListingRow) => string | null) =>
        listed.reduce((total, row) => total + apiToCents(pick(row)), 0);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("vat.client_listing")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <p className="text-sm text-muted-foreground">
                    {t("vat.client_listing_hint")}
                </p>
                <form
                    className="flex flex-wrap items-end gap-3"
                    onSubmit={(e) => {
                        e.preventDefault();
                        setShown(year.trim());
                    }}
                >
                    <div className="grid gap-1">
                        <Label htmlFor="listing_year">{t("vat.year")}</Label>
                        <Input
                            id="listing_year"
                            className="w-28"
                            inputMode="numeric"
                            value={year}
                            onChange={(e) => setYear(e.target.value)}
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
                                    listed.length === 0 || invalid.length > 0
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
                            <p>{t("vat.client_listing_invalid")}</p>
                            <ul className="mt-2 list-disc pl-5">
                                {invalid.map((row, index) => (
                                    <li key={row.customer_id ?? index}>
                                        {row.name ?? ""}:{" "}
                                        <span className="font-mono">
                                            {row.vat_number ?? ""}
                                        </span>{" "}
                                        ({t("vat.turnover")}{" "}
                                        {formatAmount(text(row.turnover))},{" "}
                                        {t("vat.vat_amount")}{" "}
                                        {formatAmount(text(row.vat))})
                                    </li>
                                ))}
                            </ul>
                        </AlertDescription>
                    </Alert>
                ) : null}
                {doubtful.length > 0 ? (
                    <Alert data-testid="listing-warnings">
                        <AlertDescription>
                            <p>{t("vat.client_listing_warnings")}</p>
                            <ul className="mt-2 list-disc pl-5">
                                {doubtful.map((row, index) => (
                                    <li key={row.customer_id ?? index}>
                                        {row.name ?? ""}:{" "}
                                        <span className="font-mono">
                                            {row.vat_number ?? ""}
                                        </span>{" "}
                                        ({warningText(row.warning)};{" "}
                                        {t("vat.turnover")}{" "}
                                        {formatAmount(text(row.turnover))})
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
                                <TableHead className="text-right">
                                    {t("vat.turnover")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("vat.vat_amount")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {listed.map((row, index) => (
                                <TableRow
                                    key={row.customer_id ?? index}
                                    data-testid="listing-row"
                                >
                                    <TableCell>{row.name ?? ""}</TableCell>
                                    <TableCell className="font-mono">
                                        {row.vat_number ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(text(row.turnover))}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(text(row.vat))}
                                    </TableCell>
                                </TableRow>
                            ))}
                            <TableRow className="font-semibold">
                                <TableCell colSpan={2}>
                                    {t("vat.total")}
                                </TableCell>
                                <TableCell
                                    className="text-right"
                                    data-testid="total-turnover"
                                >
                                    {formatAmount(
                                        sum((row) => text(row.turnover)),
                                    )}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(sum((row) => text(row.vat)))}
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                )}
            </CardContent>
        </Card>
    );
}
