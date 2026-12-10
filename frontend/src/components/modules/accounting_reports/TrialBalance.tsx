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
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Info } from "lucide-react";
import { Button, Input } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { trial_balance } from "./lib/slice";
import {
    type TrialBalance as TrialBalanceData,
    toTrialBalance,
} from "./lib/schemas";

export default function TrialBalance() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
    );
    const [chosenFiscalYear, setChosenFiscalYear] = React.useState("");
    const [dateTo, setDateTo] = React.useState("");
    // The end date applies when the user clicks "Show".
    const [appliedDateTo, setAppliedDateTo] = React.useState("");
    const [report, setReport] = React.useState<TrialBalanceData | null>(null);
    // Until the user chooses, the first fiscal year of the list (the most recent).
    const fiscalYearId =
        chosenFiscalYear !== ""
            ? chosenFiscalYear
            : (fiscalYears[0]?.value ?? "");

    useEffect(() => {
        if (fiscalYearId === "") return;
        dispatch(
            trial_balance({
                fiscal_year_id: fiscalYearId,
                date_to: appliedDateTo === "" ? null : appliedDateTo,
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setReport(toTrialBalance(data)),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, fiscalYearId, appliedDateTo]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.trial_balance")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <FieldGroup className="grid items-end gap-4 md:grid-cols-3">
                    <Field>
                        <FieldLabel htmlFor="fiscal_year_id">
                            {t("fiscal_years.entity")}
                        </FieldLabel>
                        <OptionSelect
                            id="fiscal_year_id"
                            options={fiscalYears}
                            value={fiscalYearId}
                            onChange={setChosenFiscalYear}
                            placeholder={t("reports.choose_fiscal_year")}
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="date_to">
                            {t("reports.date_to")}
                        </FieldLabel>
                        <Input
                            id="date_to"
                            type="date"
                            value={dateTo}
                            onChange={(e) => setDateTo(e.target.value)}
                        />
                    </Field>
                    <Button
                        onClick={() => setAppliedDateTo(dateTo)}
                        disabled={fiscalYearId === ""}
                    >
                        {t("reports.show")}
                    </Button>
                </FieldGroup>
                {report !== null && report.rows.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("reports.no_data")}
                    </p>
                ) : null}
                {report?.provisional ? (
                    <Alert data-testid="opening-provisional">
                        <Info />
                        <AlertDescription>
                            {t("reports.opening_provisional")}
                        </AlertDescription>
                    </Alert>
                ) : null}
                {report !== null && report.rows.length > 0 ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("accounts.code")}</TableHead>
                                <TableHead>{t("common.name")}</TableHead>
                                {report.provisional ? (
                                    <>
                                        <TableHead className="text-right">
                                            {t("reports.opening_debit")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("reports.opening_credit")}
                                        </TableHead>
                                    </>
                                ) : null}
                                <TableHead className="text-right">
                                    {t("accounting.debit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.credit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.balance_debit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.balance_credit")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {report.rows.map((row) => (
                                <TableRow key={row.account_id}>
                                    <TableCell className="font-mono">
                                        <Link
                                            className="underline"
                                            to={`/fokonyvi-karton?account_id=${row.account_id}&fiscal_year_id=${fiscalYearId}`}
                                        >
                                            {row.account_code}
                                        </Link>
                                    </TableCell>
                                    <TableCell>{row.account_name}</TableCell>
                                    {report.provisional ? (
                                        <>
                                            <TableCell className="text-right">
                                                {formatAmount(
                                                    row.opening_debit,
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatAmount(
                                                    row.opening_credit,
                                                )}
                                            </TableCell>
                                        </>
                                    ) : null}
                                    <TableCell className="text-right">
                                        {formatAmount(row.debit)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(row.credit)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(row.balance_debit)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(row.balance_credit)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={2}>
                                    {t("accounting.total")}
                                </TableCell>
                                {report.provisional ? (
                                    <>
                                        <TableCell className="text-right">
                                            {formatAmount(
                                                report.totals.opening_debit,
                                            )}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(
                                                report.totals.opening_credit,
                                            )}
                                        </TableCell>
                                    </>
                                ) : null}
                                <TableCell className="text-right">
                                    {formatAmount(report.totals.debit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(report.totals.credit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(report.totals.balance_debit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(report.totals.balance_credit)}
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    </Table>
                ) : null}
            </CardContent>
        </Card>
    );
}
