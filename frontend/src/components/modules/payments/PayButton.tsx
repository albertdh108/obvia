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
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import type { Payable } from "./lib/schemas";
import { payables } from "./lib/slice";
import { PayDialog } from "./PayDialog";

/**
 * On a bill: "In betaling" while a payment waits for the bank, and the
 * Betalen button while something is left to pay.
 */
export function PayButton({
    supplierId,
    documentId,
    onPaid,
}: {
    supplierId: string;
    documentId: string;
    onPaid: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canView = useCan("payments", "view");
    const canPay = useCan("payments", "create");
    const [row, setRow] = React.useState<Payable | null>(null);
    const [open, setOpen] = React.useState(false);

    const load = useCallback(() => {
        if (!canView) return;
        dispatch(payables({ supplier_id: supplierId, all: true, silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setRow(data.find((p) => p.id === documentId) ?? null),
                }),
            )
            .catch(() => undefined);
    }, [canView, dispatch, documentId, supplierId]);

    useEffect(() => {
        load();
    }, [load]);

    if (row === null) return null;
    return (
        <>
            {Number(row.in_payment) !== 0 ? (
                <Badge variant="outline" data-testid="in-payment">
                    {t("payments.status_in_process")}:{" "}
                    {formatAmount(row.in_payment)}
                </Badge>
            ) : null}
            {canPay && Number(row.available) > 0 ? (
                <Button onClick={() => setOpen(true)}>
                    {t("payments.pay")}
                </Button>
            ) : null}
            {open ? (
                <PayDialog
                    rows={[row]}
                    onClose={() => setOpen(false)}
                    onDone={() => {
                        setOpen(false);
                        load();
                        onPaid();
                    }}
                />
            ) : null}
        </>
    );
}
