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
import { useTranslation } from "react-i18next";
import { Button, Input } from "@/components/ui";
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
import { useCan } from "@/components/modules/access/lib/use_access";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import {
    partnerLedger,
    type LedgerQuery,
    type PartnerLedger as LedgerData,
    type Side,
} from "./lib/partner";
import { exportReport } from "./lib/partner_helpers";

/**
 * Odoo's Partner Ledger: the movements on the receivable or payable
 * accounts per partner in a period, with the balance before it and a
 * running balance.
 */
export default function PartnerLedger() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canExport = useCan("accounting_reports", "export");
    const start = `${today().slice(0, 4)}-01-01`;
    const [form, setForm] = React.useState<LedgerQuery>({
        side: "receivable",
        date_from: start,
        date_to: today(),
    });
    const [applied, setApplied] = React.useState<LedgerQuery>(form);
    const [ledger, setLedger] = React.useState<LedgerData | null>(null);

    useEffect(() => {
        const request = dispatch(partnerLedger(applied));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setLedger(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, applied]);

    const sides = [
        { value: "receivable", title: t("reports.side_receivable") },
        { value: "payable", title: t("reports.side_payable") },
    ];

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-2">
                <CardTitle>{t("nav.partner_ledger")}</CardTitle>
                {canExport ? (
                    <div className="flex gap-2">
                        <Button
                            variant="outline"
                            onClick={() =>
                                exportReport(
                                    dispatch,
                                    "partner_ledger",
                                    "csv",
                                    applied,
                                )
                            }
                        >
                            CSV
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                exportReport(
                                    dispatch,
                                    "partner_ledger",
                                    "pdf",
                                    applied,
                                )
                            }
                        >
                            PDF
                        </Button>
                    </div>
                ) : null}
            </CardHeader>
            <CardContent className="space-y-6">
                <FieldGroup className="grid items-end gap-4 md:grid-cols-4">
                    <Field>
                        <FieldLabel htmlFor="side">
                            {t("reports.accounts")}
                        </FieldLabel>
                        <OptionSelect
                            id="side"
                            options={sides}
                            value={form.side}
                            onChange={(value) =>
                                setForm({ ...form, side: value as Side })
                            }
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="date_from">
                            {t("reports.date_from")}
                        </FieldLabel>
                        <Input
                            id="date_from"
                            type="date"
                            value={form.date_from}
                            onChange={(e) =>
                                setForm({ ...form, date_from: e.target.value })
                            }
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="date_to">
                            {t("reports.date_to")}
                        </FieldLabel>
                        <Input
                            id="date_to"
                            type="date"
                            value={form.date_to}
                            onChange={(e) =>
                                setForm({ ...form, date_to: e.target.value })
                            }
                        />
                    </Field>
                    <Button onClick={() => setApplied(form)}>
                        {t("reports.show")}
                    </Button>
                </FieldGroup>
                {ledger !== null && ledger.partners.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("reports.no_data")}
                    </p>
                ) : null}
                {ledger !== null && ledger.partners.length > 0 ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("reports.date")}</TableHead>
                                <TableHead>{t("reports.entry")}</TableHead>
                                <TableHead>
                                    {t("reports.description")}
                                </TableHead>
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
                            {ledger.partners.map((partner) => (
                                <React.Fragment
                                    key={partner.customer_id ?? "none"}
                                >
                                    <TableRow className="font-medium">
                                        <TableCell colSpan={3}>
                                            {partner.name} (
                                            {t("reports.opening_balance")})
                                        </TableCell>
                                        <TableCell />
                                        <TableCell />
                                        <TableCell className="text-right">
                                            {formatAmount(partner.opening)}
                                        </TableCell>
                                    </TableRow>
                                    {partner.lines.map((line, index) => (
                                        <TableRow
                                            key={`${line.entry_id}-${index}`}
                                        >
                                            <TableCell>
                                                {formatDate(line.date)}
                                            </TableCell>
                                            <TableCell className="font-mono">
                                                {line.display_number}
                                            </TableCell>
                                            <TableCell>
                                                {line.description}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {Number(line.debit) === 0
                                                    ? ""
                                                    : formatAmount(line.debit)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {Number(line.credit) === 0
                                                    ? ""
                                                    : formatAmount(line.credit)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatAmount(line.balance)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </React.Fragment>
                            ))}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={3}>
                                    {t("accounting.total")}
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
            </CardContent>
        </Card>
    );
}
