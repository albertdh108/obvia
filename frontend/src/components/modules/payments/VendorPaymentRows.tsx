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
import { Button } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { TableCell, TableRow } from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { ApiResult } from "@/lib/api/types";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import type { VendorPayment } from "./lib/schemas";
import { setMethod, trust, vendor } from "./lib/slice";
import { methodLabel } from "./lib/helpers";

/**
 * The vendor's payment rows: preferred method and whether the IBAN is
 * trusted (Vertrouwd). Only a trusted IBAN gets SEPA payments; marking it
 * needs contacts:approve and a changed IBAN is untrusted again.
 */
export function VendorPaymentRows({ customerId }: { customerId: string }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canView = useCan("payments", "view");
    const canTrust = useCan("contacts", "approve");
    const canUpdate = useCan("contacts", "update");
    const [data, setData] = React.useState<VendorPayment | null>(null);

    useEffect(() => {
        if (!canView) return;
        const request = dispatch(vendor({ uuid: customerId, silent: true }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setData(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [canView, customerId, dispatch]);

    if (!canView || data === null) return null;
    const show = (result: ApiResult<{ data: VendorPayment }>) =>
        handleApiResult(result, { onSuccess: ({ data }) => setData(data) });

    return (
        <>
            <TableRow>
                <TableCell>{t("payments.preferred_method")}</TableCell>
                <TableCell>
                    {canUpdate ? (
                        <Select
                            value={data.payment_method}
                            onValueChange={(value) => {
                                void dispatch(
                                    setMethod({
                                        customer_id: customerId,
                                        payment_method: value,
                                    }),
                                )
                                    .unwrap()
                                    .then(show);
                            }}
                        >
                            <SelectTrigger
                                aria-label={t("payments.preferred_method")}
                                className="h-8 w-56"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="manual">
                                    {t("payments.method_manual")}
                                </SelectItem>
                                <SelectItem value="sepa_ct">
                                    {t("payments.method_sepa_ct")}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    ) : (
                        methodLabel(t, data.payment_method)
                    )}
                </TableCell>
            </TableRow>
            {data.iban ? (
                <TableRow>
                    <TableCell>{t("payments.bank_account")}</TableCell>
                    <TableCell>
                        <span className="flex flex-wrap items-center gap-2">
                            <span className="font-mono">{data.iban}</span>
                            {data.iban_trusted ? (
                                <Badge data-testid="iban-trusted">
                                    {t("payments.trusted")}
                                </Badge>
                            ) : (
                                <Badge variant="destructive">
                                    {t("payments.untrusted_short")}
                                </Badge>
                            )}
                            {data.iban_trusted && data.iban_trusted_by ? (
                                <span className="text-sm text-muted-foreground">
                                    {data.iban_trusted_by}
                                </span>
                            ) : null}
                            {canTrust ? (
                                <Button
                                    variant="outline"
                                    size="sm"
                                    onClick={() => {
                                        void dispatch(
                                            trust({
                                                customer_id: customerId,
                                                trusted: !data.iban_trusted,
                                                iban: data.iban ?? null,
                                            }),
                                        )
                                            .unwrap()
                                            .then(show);
                                    }}
                                >
                                    {data.iban_trusted
                                        ? t("payments.distrust")
                                        : t("payments.trust")}
                                </Button>
                            ) : null}
                        </span>
                    </TableCell>
                </TableRow>
            ) : null}
        </>
    );
}
