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

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Download } from "lucide-react";
import { Button } from "@/components/ui";
import { Checkbox } from "@/components/ui/checkbox.tsx";
import { downloadRecoveryCodes, recoveryCodesText } from "./lib/codes";

/**
 * The recovery codes, shown once: to download or write down; the user
 * confirms he saved them before going on.
 */
export function RecoveryCodes({
    codes,
    doneLabel,
    onDone,
}: {
    codes: string[];
    doneLabel: string;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const [saved, setSaved] = useState(false);
    const download = () =>
        downloadRecoveryCodes(
            recoveryCodesText(
                codes,
                t("two_factor.file_title"),
                t("two_factor.file_note"),
            ),
            "obvia-recovery-codes.txt",
        );
    return (
        <div className="space-y-4" data-testid="recovery-codes">
            <h3 className="font-semibold">{t("two_factor.codes_title")}</h3>
            <p className="text-sm">{t("two_factor.codes_text")}</p>
            <ul className="grid grid-cols-2 gap-2 font-mono text-sm">
                {codes.map((code) => (
                    <li key={code} className="rounded border px-2 py-1">
                        {code}
                    </li>
                ))}
            </ul>
            <Button variant="outline" onClick={download}>
                <Download /> {t("two_factor.download")}
            </Button>
            <label className="flex items-center gap-2 text-sm">
                <Checkbox
                    checked={saved}
                    onCheckedChange={(value) => setSaved(value === true)}
                    aria-label={t("two_factor.saved")}
                />
                {t("two_factor.saved")}
            </label>
            <Button disabled={!saved} onClick={onDone}>
                {doneLabel}
            </Button>
        </div>
    );
}
