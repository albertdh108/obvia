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
import { Input, Label } from "@/components/ui";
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
import { toast } from "@/components/ui/toast-lib";
import { useAppDispatch } from "@/store/hooks.ts";
import { sendDocument } from "./lib/slice";
import type { DocumentKind } from "./lib/service";

interface SendDialogProps {
    kind: DocumentKind;
    id: string;
    open: boolean;
    /** The customer's e-mail address, prefilled. */
    defaultTo: string;
    onClose: () => void;
}

/**
 * Asks the address and e-mails the document's PDF. When the server cannot
 * send (no mail settings), its message is shown by the thunk. Render it with
 * a key that changes when it opens, so the address starts from `defaultTo`.
 */
export function SendDialog({
    kind,
    id,
    open,
    defaultTo,
    onClose,
}: SendDialogProps) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [to, setTo] = React.useState(defaultTo);

    const handleSend = async () => {
        onClose();
        const result = await dispatch(sendDocument({ kind, id, to })).unwrap();
        if (result.kind === "success") {
            toast.add({ type: "success", title: t("sales.sent") });
        }
    };

    return (
        <AlertDialog open={open}>
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>{t("sales.send_title")}</AlertDialogTitle>
                    <AlertDialogDescription>
                        {t("sales.send_text")}
                    </AlertDialogDescription>
                </AlertDialogHeader>
                <div className="grid gap-2">
                    <Label htmlFor="send_to">{t("sales.send_to")}</Label>
                    <Input
                        id="send_to"
                        type="email"
                        value={to}
                        onChange={(e) => setTo(e.target.value)}
                    />
                </div>
                <AlertDialogFooter>
                    <AlertDialogCancel onClick={onClose}>
                        {t("common.cancel")}
                    </AlertDialogCancel>
                    <AlertDialogAction
                        onClick={handleSend}
                        disabled={to.trim() === ""}
                    >
                        {t("sales.send")}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
}
