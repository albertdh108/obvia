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

import React, { useCallback } from "react";
import { Download } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { downloadFile } from "@/components/modules/annual_accounts/lib/slice";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import { xafPath } from "./lib/service";

/** The XML Auditfile Financieel (XAF 4.0) of the Netherlands. */
export default function AuditFile() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
    );
    const [chosen, setChosen] = React.useState("");
    const fiscalYearId = chosen !== "" ? chosen : (fiscalYears[0]?.value ?? "");
    const yearName =
        fiscalYears.find((o) => o.value === fiscalYearId)?.title ?? "";
    const [start, setStart] = React.useState("");
    const [end, setEnd] = React.useState("");
    const [errors, setErrors] = React.useState<string[]>([]);
    const [busy, setBusy] = React.useState(false);

    const handleDownload = async () => {
        setErrors([]);
        setBusy(true);
        const result = await dispatch(
            downloadFile({ path: xafPath(fiscalYearId, start, end) }),
        )
            .unwrap()
            .finally(() => setBusy(false));
        const name =
            start || end
                ? `auditfile-${start || yearName}-${end || yearName}.xaf`
                : `auditfile-${yearName}.xaf`;
        let fieldMessages: string[] = [];
        handleApiResult(result, {
            onSuccess: (blob) => saveBlob(blob, name),
            onFieldErrors: (fields) => {
                fieldMessages = Object.values(fields).map(String);
            },
            onError: (message) =>
                setErrors(fieldMessages.length > 0 ? fieldMessages : [message]),
        });
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("audit_file.title")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <p className="text-muted-foreground text-sm">
                    {t("audit_file.hint")}
                </p>
                <div className="flex flex-wrap items-end gap-3">
                    <div className="grid gap-1">
                        <Label htmlFor="fiscal_year_id">
                            {t("fiscal_years.entity")}
                        </Label>
                        <OptionSelect
                            id="fiscal_year_id"
                            options={fiscalYears}
                            value={fiscalYearId}
                            onChange={setChosen}
                            placeholder={t("reports.choose_fiscal_year")}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="period_start">
                            {t("vat.period_start")}
                        </Label>
                        <Input
                            id="period_start"
                            type="date"
                            value={start}
                            onChange={(e) => setStart(e.target.value)}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="period_end">
                            {t("vat.period_end")}
                        </Label>
                        <Input
                            id="period_end"
                            type="date"
                            value={end}
                            onChange={(e) => setEnd(e.target.value)}
                        />
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        disabled={fiscalYearId === "" || busy}
                        onClick={() => void handleDownload()}
                    >
                        {t("audit_file.download")} <Download />
                    </Button>
                </div>
                <p className="text-muted-foreground text-sm">
                    {t("audit_file.period_hint")}
                </p>
                {errors.length > 0 && (
                    <div role="alert" className="text-destructive text-sm">
                        {errors.map((error) => (
                            <p key={error}>{error}</p>
                        ))}
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
