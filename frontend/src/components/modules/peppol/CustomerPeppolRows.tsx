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

import React from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { TableCell, TableRow } from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatDateLocal } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import type { CustomerPeppol } from "./lib/schemas";
import { verifyCustomer } from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

/**
 * The Peppol rows of a business customer: identifier, whether it can
 * receive Peppol documents (as last checked) and a button to check now.
 */
export function CustomerPeppolRows({
    customerId,
    initial,
    tz,
}: {
    customerId: string;
    initial: CustomerPeppol;
    tz?: string;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [info, setInfo] = React.useState<CustomerPeppol>(initial);
    const [busy, setBusy] = React.useState(false);

    const check = async () => {
        setBusy(true);
        const result = await dispatch(
            verifyCustomer({ customer_id: customerId }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setInfo(data);
                toast.add({ type: "success", title: t("peppol.check_done") });
            },
        });
    };

    const state =
        info.on_peppol === true
            ? t("common.yes")
            : info.on_peppol === false
              ? t("common.no")
              : t("peppol.not_checked");

    return (
        <>
            <TableRow>
                <TableCell>{t("peppol.peppol_id")}</TableCell>
                <TableCell className="font-mono">
                    {info.peppol_id || "N/A"}
                </TableCell>
            </TableRow>
            <TableRow>
                <TableCell>{t("peppol.on_peppol")}</TableCell>
                <TableCell>
                    <span className="flex flex-wrap items-center gap-2">
                        <span data-testid="on-peppol">{state}</span>
                        {info.peppol_checked_at ? (
                            <span className="text-xs text-muted-foreground">
                                {t("peppol.checked_at", {
                                    date: formatDateLocal(
                                        info.peppol_checked_at,
                                        tz,
                                    ),
                                })}
                            </span>
                        ) : null}
                        <Can module="contacts" action="update">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={busy}
                                onClick={() => void check()}
                            >
                                {t("peppol.check")}
                            </Button>
                        </Can>
                    </span>
                </TableCell>
            </TableRow>
        </>
    );
}
