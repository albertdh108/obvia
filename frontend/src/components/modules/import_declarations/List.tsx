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
import { Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { ButtonGroup } from "@/components/ui/button-group";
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
import { formatAmount } from "@/lib/amount";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "@/components/modules/access/Can";
import type { ImportDeclaration } from "./lib/schemas";
import { list } from "./lib/slice";
import { IMPORT_ROUTE } from "./lib/route";

/** The customs declarations of imports, newest first. */
export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<ImportDeclaration[]>([]);

    const refresh = useCallback(() => {
        dispatch(list({ purchaseInvoiceId: null }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setData(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.import_declarations")}</CardTitle>
            </CardHeader>
            <CardContent>
                <p className="text-muted-foreground mb-4 text-sm">
                    {t("imports.intro")}
                </p>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    <Can module="purchase_invoices" action="create">
                        <Button
                            asChild
                            variant="outline"
                            style={{ color: "green" }}
                        >
                            <Link to={`${IMPORT_ROUTE}/letrehozas`}>
                                {t("imports.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("imports.document_number")}
                            </TableHead>
                            <TableHead>
                                {t("imports.declaration_date")}
                            </TableHead>
                            <TableHead>{t("purchases.supplier")}</TableHead>
                            <TableHead>{t("imports.regime")}</TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead className="text-right">
                                {t("imports.vat_base")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("imports.vat_amount")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.length === 0 ? (
                            <TableRow>
                                <TableCell colSpan={7}>
                                    {t("imports.none")}
                                </TableCell>
                            </TableRow>
                        ) : (
                            data.map((item) => (
                                <TableRow
                                    key={item.id}
                                    data-testid="import-row"
                                >
                                    <TableCell>
                                        <Link
                                            className="underline"
                                            to={`${IMPORT_ROUTE}/reszletek/${item.id}`}
                                        >
                                            {item.document_number}
                                        </Link>
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(item.declaration_date)}
                                    </TableCell>
                                    <TableCell>
                                        {item.supplier_name ?? ""}
                                    </TableCell>
                                    <TableCell>
                                        {item.deferred
                                            ? t("imports.deferred_short")
                                            : t("imports.paid_short")}
                                    </TableCell>
                                    <TableCell>
                                        {item.status === "final"
                                            ? t("imports.status_final")
                                            : t("imports.status_draft")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.vat_base)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(item.vat_amount)}
                                    </TableCell>
                                </TableRow>
                            ))
                        )}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
