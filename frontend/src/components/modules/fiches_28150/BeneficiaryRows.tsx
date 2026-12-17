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
import { TableCell, TableRow } from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import type { Beneficiary } from "./lib/schemas";
import { getBeneficiary } from "./lib/slice";
import { notifyUnlessRefused } from "@/lib/api/notifyApiErrors";

/**
 * The 281.50 rows of a supplier's page: the flag and, masked, the national
 * register number.
 */
export default function BeneficiaryRows({
    customerId,
}: {
    customerId: string;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<Beneficiary | null>(null);

    useEffect(() => {
        // Optional rows: without the permission they stay hidden, silently.
        const request = dispatch(
            getBeneficiary({ customer_id: customerId, silent: true }),
        );
        request
            .unwrap()
            .then((result) => {
                notifyUnlessRefused(result);
                handleApiResult(result, {
                    onSuccess: ({ data }) => setData(data),
                });
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, customerId]);

    if (data === null) return null;
    return (
        <>
            <TableRow>
                <TableCell>{t("fiches_28150.is_beneficiary")}</TableCell>
                <TableCell data-testid="fiche-28150-flag">
                    {data.is_beneficiary ? t("common.yes") : t("common.no")}
                </TableCell>
            </TableRow>
            {data.is_beneficiary && data.customer_type === "natural" ? (
                <TableRow>
                    <TableCell>{t("fiches_28150.national_number")}</TableCell>
                    <TableCell
                        className="font-mono"
                        data-testid="fiche-28150-national-number"
                    >
                        {data.national_number_masked ??
                            t("fiches_28150.missing")}
                    </TableCell>
                </TableRow>
            ) : null}
            {data.is_beneficiary && data.profession ? (
                <TableRow>
                    <TableCell>{t("fiches_28150.profession")}</TableCell>
                    <TableCell>{data.profession}</TableCell>
                </TableRow>
            ) : null}
        </>
    );
}
