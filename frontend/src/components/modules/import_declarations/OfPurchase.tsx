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
import { Button } from "@/components/ui";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "@/components/modules/access/Can";
import type { ImportDeclaration } from "./lib/schemas";
import { looksDeductedTwice } from "./lib/form";
import { list } from "./lib/slice";
import { IMPORT_ROUTE } from "./lib/route";

/** The customs declarations of a purchase invoice, and a new one. */
export default function OfPurchase({
    purchaseInvoiceId,
    deductibleVat,
}: {
    purchaseInvoiceId: string;
    /** The deductible VAT amounts of the purchase invoice. */
    deductibleVat: readonly (string | null | undefined)[];
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<ImportDeclaration[]>([]);

    useEffect(() => {
        let active = true;
        dispatch(list({ purchaseInvoiceId }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setData(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch, purchaseInvoiceId]);

    return (
        <section className="space-y-2" data-testid="purchase-imports">
            <h3 className="font-medium">{t("nav.import_declarations")}</h3>
            {looksDeductedTwice(
                data.map((d) => d.vat_amount),
                deductibleVat,
            ) ? (
                <p
                    className="text-sm text-destructive"
                    role="alert"
                    data-testid="import-vat-twice"
                >
                    {t("imports.vat_twice")}
                </p>
            ) : null}
            <ul className="text-sm">
                {data.map((d) => (
                    <li key={d.id}>
                        <Link
                            className="underline"
                            to={`${IMPORT_ROUTE}/reszletek/${d.id}`}
                        >
                            {d.document_number}
                        </Link>
                        {` · ${formatDate(d.declaration_date)} · ${t("imports.vat_amount")} ${formatAmount(d.vat_amount)} · `}
                        {d.status === "final"
                            ? t("imports.status_final")
                            : t("imports.status_draft")}
                    </li>
                ))}
            </ul>
            <Can module="purchase_invoices" action="create">
                <Button variant="outline" asChild>
                    <Link
                        to={`${IMPORT_ROUTE}/letrehozas?purchase_invoice_id=${purchaseInvoiceId}`}
                    >
                        {t("imports.new")}
                    </Link>
                </Button>
            </Can>
        </section>
    );
}
