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
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Checkbox } from "@/components/ui";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { useAppDispatch } from "@/store/hooks.ts";
import { peppolStatus } from "@/components/modules/peppol/lib/slice";
import { lookUpQuietly } from "@/components/modules/peppol/lib/lookup";
import { useAccess } from "@/components/modules/access/lib/use_access";
import { moduleActive } from "@/components/modules/access/lib/modules";
import { getCustomer } from "./lib/slice";
import type { DocumentKind } from "./lib/service";

/** The texts of the dialog per kind of document. */
const DIALOG_TEXTS = {
    quote: {
        title: "quotes.issue_confirm_title",
        text: "quotes.issue_confirm_text",
        action: "quotes.issue",
    },
    invoice: {
        title: "invoices.finalize_confirm_title",
        text: "invoices.finalize_confirm_text",
        action: "invoices.finalize",
    },
    order: {
        title: "orders.confirm_title",
        text: "orders.confirm_text",
        action: "orders.confirm",
    },
} as const;

interface PeppolChoice {
    /** Peppol is on and the customer is a business: the box is shown. */
    available: boolean;
    onPeppol: boolean | null;
}

/**
 * Confirmation before issuing a quote or making an invoice or credit note
 * final. For a business customer, when Peppol is on, it also asks whether
 * to send the document via Peppol: checked when the customer is on Peppol.
 */
export function FinalizeDialog({
    kind,
    open,
    customerId,
    onCancel,
    onConfirm,
}: {
    kind: DocumentKind;
    open: boolean;
    customerId: string;
    onCancel: () => void;
    onConfirm: (sendPeppol: boolean | undefined) => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [choice, setChoice] = React.useState<PeppolChoice | null>(null);
    const [send, setSend] = React.useState(false);
    // ADR 0017: Peppol not active for the company: no box, nothing sent.
    const peppolOn = moduleActive(useAccess(), "peppol");

    useEffect(() => {
        if (!open || kind !== "invoice" || customerId === "" || !peppolOn) {
            return;
        }
        let active = true;
        void (async () => {
            const setup = await dispatch(peppolStatus({ silent: true }))
                .unwrap()
                .catch(() => null);
            const enabled =
                setup?.kind === "success" && setup.data.data.enabled === true;
            if (!enabled) {
                if (active) setChoice({ available: false, onPeppol: null });
                return;
            }
            const customer = await dispatch(
                getCustomer({ uuid: customerId, silent: true }),
            )
                .unwrap()
                .catch(() => null);
            if (!active) return;
            const data =
                customer?.kind === "success" ? customer.data.data : null;
            const business = data?.customer_type === "legal";
            let onPeppol = data?.on_peppol ?? null;
            // Never checked: look it up now (no answer leaves it unknown).
            if (business && onPeppol === null && data !== null) {
                setChoice({ available: true, onPeppol: null });
                const found = await lookUpQuietly(dispatch, data.id);
                if (!active) return;
                onPeppol = found?.on_peppol ?? null;
            }
            setChoice({ available: business, onPeppol });
            setSend(business && onPeppol === true);
        })();
        return () => {
            active = false;
        };
    }, [dispatch, open, kind, customerId, peppolOn]);

    const showPeppol =
        peppolOn && kind === "invoice" && choice?.available === true;
    const texts = DIALOG_TEXTS[kind];

    return (
        <AlertDialog open={open}>
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>{t(texts.title)}</AlertDialogTitle>
                    <AlertDialogDescription>
                        {t(texts.text)}
                    </AlertDialogDescription>
                </AlertDialogHeader>
                {showPeppol ? (
                    <Field orientation="horizontal">
                        <Checkbox
                            id="send_peppol"
                            checked={send}
                            onCheckedChange={(checked) =>
                                setSend(checked === true)
                            }
                        />
                        <FieldLabel htmlFor="send_peppol">
                            {t("peppol.send")}
                        </FieldLabel>
                        {choice?.onPeppol === false ? (
                            <FieldDescription>
                                {t("peppol.customer_not_on_peppol")}
                            </FieldDescription>
                        ) : null}
                    </Field>
                ) : null}
                <AlertDialogFooter>
                    <AlertDialogCancel onClick={onCancel}>
                        {t("common.cancel")}
                    </AlertDialogCancel>
                    <AlertDialogAction
                        onClick={() => onConfirm(showPeppol ? send : undefined)}
                    >
                        {t(texts.action)}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
}
