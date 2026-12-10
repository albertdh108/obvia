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
import { Link, useSearchParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Info } from "lucide-react";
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
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { general_ledger } from "./lib/slice";
import {
    type GeneralLedger as GeneralLedgerData,
    toGeneralLedger,
} from "./lib/schemas";

export default function GeneralLedger() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [searchParams, setSearchParams] = useSearchParams();
    const accountId = searchParams.get("account_id") ?? "";
    const fiscalYearParam = searchParams.get("fiscal_year_id") ?? "";
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
    );
    const fiscalYearId =
        fiscalYearParam !== ""
            ? fiscalYearParam
            : (fiscalYears[0]?.value ?? "");
    // The ledger with the account and fiscal year it was loaded for.
    const [loaded, setLoaded] = React.useState<{
        key: string;
        ledger: GeneralLedgerData;
    } | null>(null);
    const key = `${accountId}|${fiscalYearId}`;
    const ledger = loaded !== null && loaded.key === key ? loaded.ledger : null;

    const setParam = (name: string, value: string) => {
        const next = new URLSearchParams(searchParams);
        if (value === "") next.delete(name);
        else next.set(name, value);
        setSearchParams(next);
    };

    useEffect(() => {
        if (accountId === "" || fiscalYearId === "") return;
        const requested = `${accountId}|${fiscalYearId}`;
        dispatch(
            general_ledger({
                account_id: accountId,
                fiscal_year_id: fiscalYearId,
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setLoaded({
                            key: requested,
                            ledger: toGeneralLedger(data),
                        }),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, accountId, fiscalYearId]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.general_ledger")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <FieldGroup className="grid gap-4 md:grid-cols-2">
                    <Field>
                        <FieldLabel htmlFor="account_id">
                            {t("accounts.entity")}
                        </FieldLabel>
                        <OptionCombobox
                            id="account_id"
                            options={accounts}
                            value={accountId}
                            onChange={(value) => setParam("account_id", value)}
                            placeholder={t("journal_entries.choose_account")}
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="fiscal_year_id">
                            {t("fiscal_years.entity")}
                        </FieldLabel>
                        <OptionSelect
                            id="fiscal_year_id"
                            options={fiscalYears}
                            value={fiscalYearId}
                            onChange={(value) =>
                                setParam("fiscal_year_id", value)
                            }
                            placeholder={t("reports.choose_fiscal_year")}
                        />
                    </Field>
                </FieldGroup>
                {ledger?.provisional ? (
                    <Alert data-testid="opening-provisional">
                        <Info />
                        <AlertDescription>
                            {t("reports.opening_provisional")}
                        </AlertDescription>
                    </Alert>
                ) : null}
                {ledger !== null ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("accounting.date")}</TableHead>
                                <TableHead>
                                    {t("journal_entries.number")}
                                </TableHead>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.debit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.credit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("reports.running_balance")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow>
                                <TableCell colSpan={5}>
                                    {t("reports.opening_balance")}
                                    {ledger.provisional
                                        ? ` (${t("reports.provisional")})`
                                        : ""}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(ledger.opening)}
                                </TableCell>
                            </TableRow>
                            {ledger.lines.map((line, index) => (
                                <TableRow key={`${line.entry_id}-${index}`}>
                                    <TableCell>
                                        {formatDate(line.entry_date)}
                                    </TableCell>
                                    <TableCell className="font-mono">
                                        <Link
                                            className="underline"
                                            to={`/konyveles/reszletek/${line.entry_id}`}
                                        >
                                            {line.display_number ?? "–"}
                                        </Link>
                                    </TableCell>
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell className="text-right">
                                        {Number(line.debit) !== 0
                                            ? formatAmount(line.debit)
                                            : ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {Number(line.credit) !== 0
                                            ? formatAmount(line.credit)
                                            : ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(line.running_balance)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={3}>
                                    {t("reports.closing_balance")}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(ledger.debit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(ledger.credit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(ledger.closing)}
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    </Table>
                ) : null}
                {ledger !== null && ledger.lines.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("reports.no_data")}
                    </p>
                ) : null}
            </CardContent>
        </Card>
    );
}
