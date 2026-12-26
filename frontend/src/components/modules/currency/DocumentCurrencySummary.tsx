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
    TableRow,
} from "@/components/ui/table.tsx";
import { currencyName, formatMoney, formatRate } from "@/lib/amount";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { type CurrencyOfDocument, inForeignCurrency } from "./lib/helpers";

/**
 * The currency of a document in another currency than the company's: the
 * rate and, once final, the totals in company currency as booked (the VAT
 * in company currency is what the VAT return holds).
 */
export function DocumentCurrencySummary({
    document,
}: {
    document: CurrencyOfDocument;
}) {
    const { t } = useTranslation();
    if (!inForeignCurrency(document)) return null;
    const code = document.currency_code ?? "";
    const company = document.company_currency ?? "";
    const rateDate = document.currency_rate_manual
        ? t("currency.document_rate")
        : formatDate(document.currency_rate_date);
    return (
        <Table className="w-auto min-w-72" data-testid="currency-summary">
            <TableBody>
                <TableRow>
                    <TableCell>{t("currency.document_currency")}</TableCell>
                    <TableCell className="text-right">
                        {code} – {currencyName(code)}
                    </TableCell>
                </TableRow>
                <TableRow>
                    <TableCell>{t("currency.rate")}</TableCell>
                    <TableCell className="text-right">
                        {formatRate(document.currency_rate, company, code)}
                        {rateDate ? ` (${rateDate})` : ""}
                    </TableCell>
                </TableRow>
                {document.total_company ? (
                    <>
                        <TableRow>
                            <TableCell colSpan={2} className="font-medium">
                                {t("currency.company_totals", {
                                    currency: company,
                                })}
                            </TableCell>
                        </TableRow>
                        <TableRow>
                            <TableCell>{t("sales.total_excl")}</TableCell>
                            <TableCell className="text-right">
                                {formatMoney(
                                    document.total_net_company,
                                    company,
                                )}
                            </TableCell>
                        </TableRow>
                        <TableRow>
                            <TableCell>{t("sales.total_vat")}</TableCell>
                            <TableCell className="text-right">
                                {formatMoney(
                                    document.total_vat_company,
                                    company,
                                )}
                            </TableCell>
                        </TableRow>
                        <TableRow className="font-semibold">
                            <TableCell>{t("sales.total_incl")}</TableCell>
                            <TableCell
                                className="text-right"
                                data-testid="currency-total-company"
                            >
                                {formatMoney(document.total_company, company)}
                            </TableCell>
                        </TableRow>
                    </>
                ) : null}
            </TableBody>
        </Table>
    );
}
