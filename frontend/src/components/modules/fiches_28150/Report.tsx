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
import { AlertTriangle, Download } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import type {
    JsonlErrors,
    Report as ReportData,
    ReportRow,
} from "./lib/schemas";
import { jsonlPath } from "./lib/service";
import { downloadJsonl, report } from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

const BOXES = ["2060", "2061", "2062", "2063"] as const;

const boxOf = (row: ReportRow, code: (typeof BOXES)[number]) =>
    row[`box_${code}`];

function Messages({
    items,
    className,
    testId,
}: {
    items: string[] | null | undefined;
    className: string;
    testId: string;
}) {
    if (!items || items.length === 0) return null;
    return (
        <ul className={`text-xs ${className}`} data-testid={testId}>
            {items.map((message) => (
                <li key={message}>{message}</li>
            ))}
        </ul>
    );
}

/** The fiches 281.50 of a calendar year and their Belcotax-on-web file. */
export default function Report({ today = new Date() }: { today?: Date }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [year, setYear] = React.useState(String(today.getFullYear() - 1));
    const [shown, setShown] = React.useState(year);
    const [loaded, setData] = React.useState<ReportData | null>(null);
    const [email, setEmail] = React.useState("");
    const [phone, setPhone] = React.useState("");
    const [errors, setErrors] = React.useState<JsonlErrors | null>(null);

    const load = useCallback(() => {
        const request = dispatch(report({ year: shown }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setData(data);
                        setEmail(data.contact.email ?? "");
                        setPhone(data.contact.phone ?? "");
                    },
                    onError: (message) =>
                        toast.add({ type: "error", title: message }),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, shown]);

    useEffect(() => load(), [load]);

    const handleDownload = async () => {
        setErrors(null);
        const result = await dispatch(
            downloadJsonl({ path: jsonlPath(shown, email, phone) }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: (blob) => saveBlob(blob, `fiches-28150-${shown}.jsonl`),
            onFieldErrors: setErrors,
            onError: (message) => toast.add({ type: "error", title: message }),
        });
    };

    // Never show the figures of another year under the one asked for.
    const data =
        loaded !== null && String(loaded.year) === shown ? loaded : null;

    const contactName = [data?.contact.first_name, data?.contact.last_name]
        .filter(Boolean)
        .join(" ");

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("fiches_28150.title")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <p className="text-sm text-muted-foreground">
                    {t("fiches_28150.report_hint")}
                </p>
                <form
                    className="flex flex-wrap items-end gap-3"
                    onSubmit={(e) => {
                        e.preventDefault();
                        setErrors(null);
                        setShown(year.trim());
                    }}
                >
                    <div className="grid gap-1">
                        <Label htmlFor="fiche_year">{t("vat.year")}</Label>
                        <Input
                            id="fiche_year"
                            className="w-28"
                            inputMode="numeric"
                            value={year}
                            onChange={(e) => setYear(e.target.value)}
                        />
                    </div>
                    <Button type="submit" variant="outline">
                        {t("vat.show")}
                    </Button>
                </form>
                {data === null ? null : (
                    <>
                        {data.problems && data.problems.length > 0 ? (
                            <Alert variant="destructive" data-testid="problems">
                                <AlertTriangle />
                                <AlertDescription>
                                    <ul>
                                        {data.problems.map((message) => (
                                            <li key={message}>{message}</li>
                                        ))}
                                    </ul>
                                </AlertDescription>
                            </Alert>
                        ) : null}
                        <div
                            className="grid gap-1 text-sm"
                            data-testid="debtor"
                        >
                            <span className="font-semibold">
                                {t("fiches_28150.debtor")}
                            </span>
                            <span>
                                {data.debtor.name}
                                {data.debtor.enterprise_number
                                    ? ` (${data.debtor.enterprise_number})`
                                    : ""}
                            </span>
                            <span>{data.debtor.address}</span>
                        </div>
                        {data.rows.length === 0 ? (
                            <p className="text-sm">
                                {t("fiches_28150.no_rows")}
                            </p>
                        ) : (
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("fiches_28150.beneficiary")}
                                        </TableHead>
                                        <TableHead>
                                            {t("fiches_28150.identification")}
                                        </TableHead>
                                        {BOXES.map((code) => (
                                            <TableHead
                                                key={code}
                                                className="text-right"
                                                title={t(
                                                    `fiches_28150.box_${code}`,
                                                )}
                                            >
                                                {code}
                                            </TableHead>
                                        ))}
                                        <TableHead
                                            className="text-right"
                                            title={t("fiches_28150.box_2064")}
                                        >
                                            2064
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("fiches_28150.excluded")}
                                        </TableHead>
                                        <TableHead>
                                            {t("fiches_28150.status")}
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {data.rows.map((row) => (
                                        <TableRow
                                            key={row.customer_id}
                                            data-testid="fiche-row"
                                        >
                                            <TableCell>
                                                {row.name ?? ""}
                                                <Messages
                                                    items={row.problems}
                                                    className="text-destructive"
                                                    testId="row-problems"
                                                />
                                                <Messages
                                                    items={row.warnings}
                                                    className="text-amber-600"
                                                    testId="row-warnings"
                                                />
                                            </TableCell>
                                            <TableCell className="font-mono">
                                                {row.identification ?? ""}
                                            </TableCell>
                                            {BOXES.map((code) => (
                                                <TableCell
                                                    key={code}
                                                    className="text-right"
                                                >
                                                    {formatAmount(
                                                        boxOf(row, code),
                                                    )}
                                                </TableCell>
                                            ))}
                                            <TableCell className="text-right font-semibold">
                                                {formatAmount(row.total)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatAmount(row.excluded)}
                                            </TableCell>
                                            <TableCell>
                                                {row.status === "fiche"
                                                    ? t(
                                                          "fiches_28150.fiche_number",
                                                          {
                                                              number:
                                                                  row.sequence ??
                                                                  "",
                                                          },
                                                      )
                                                    : row.status === "excluded"
                                                      ? t(
                                                            "fiches_28150.excluded_status",
                                                        )
                                                      : t(
                                                            "fiches_28150.below_threshold",
                                                        )}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        )}
                        <div className="space-y-3">
                            <p className="text-sm font-semibold">
                                {t("fiches_28150.contact")}
                                {contactName ? `: ${contactName}` : ""}
                            </p>
                            <div className="flex flex-wrap items-start gap-3">
                                <div className="grid gap-1">
                                    <Label htmlFor="fiche_email">
                                        {t("common.email_address")}
                                    </Label>
                                    <Input
                                        id="fiche_email"
                                        className="w-72"
                                        value={email}
                                        onChange={(e) =>
                                            setEmail(e.target.value)
                                        }
                                        aria-invalid={!!errors?.email}
                                    />
                                    <FieldErrorV2 error={errors?.email} />
                                </div>
                                <div className="grid gap-1">
                                    <Label htmlFor="fiche_phone">
                                        {t("common.phone")}
                                    </Label>
                                    <Input
                                        id="fiche_phone"
                                        className="w-56"
                                        value={phone}
                                        onChange={(e) =>
                                            setPhone(e.target.value)
                                        }
                                        aria-invalid={!!errors?.phone}
                                    />
                                    <FieldErrorV2 error={errors?.phone} />
                                </div>
                                <Can module="fiches_28150" action="file">
                                    <Button
                                        type="button"
                                        className="ml-auto self-end"
                                        disabled={!data.can_download}
                                        onClick={() => void handleDownload()}
                                    >
                                        {t("fiches_28150.download")}{" "}
                                        <Download />
                                    </Button>
                                </Can>
                            </div>
                            <p className="text-xs text-muted-foreground">
                                {t("fiches_28150.download_hint")}
                            </p>
                        </div>
                    </>
                )}
            </CardContent>
        </Card>
    );
}
