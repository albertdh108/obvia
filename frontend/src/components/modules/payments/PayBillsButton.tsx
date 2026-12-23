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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import type { Payable } from "./lib/schemas";
import { payables } from "./lib/slice";
import { PayDialog } from "./PayDialog";

/**
 * "Betalen" for the bills ticked in a list, as in Odoo: the bills still
 * open (credit notes deducted when grouped) go to the Pay dialog.
 */
export function PayBillsButton({
    ids,
    onPaid,
}: {
    ids: string[];
    onPaid: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [rows, setRows] = React.useState<Payable[] | null>(null);

    const open = async () => {
        const result = await dispatch(payables({ all: true })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                const chosen = data.filter(
                    (row) =>
                        ids.includes(row.id) && Number(row.available) !== 0,
                );
                if (chosen.length === 0)
                    toast.add({
                        type: "error",
                        title: t("payments.nothing_to_pay"),
                    });
                else setRows(chosen);
            },
        });
    };

    return (
        <>
            <Button
                disabled={ids.length === 0}
                onClick={() => {
                    void open();
                }}
            >
                {t("payments.pay")}
            </Button>
            {rows ? (
                <PayDialog
                    rows={rows}
                    onClose={() => setRows(null)}
                    onDone={() => {
                        setRows(null);
                        onPaid();
                    }}
                />
            ) : null}
        </>
    );
}
