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
import { FileText } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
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
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { downloadFile } from "@/components/modules/annual_accounts/lib/slice";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import type { KvkFiling as KvkFilingData, SizeYear } from "./lib/schemas";
import { kvkView } from "./lib/slice";
import { kvkPath, type KvkQuery } from "./lib/service";

const CLASSES = ["micro", "small", "larger"] as const;
const REASONS = [
    "two_years",
    "first_year",
    "first_balance_date",
    "no_previous_year",
    "classes_differ",
    "employees_missing",
] as const;
const isClass = (v: string | null | undefined): v is (typeof CLASSES)[number] =>
    (CLASSES as readonly (string | null | undefined)[]).includes(v);
const isReason = (v: string): v is (typeof REASONS)[number] =>
    (REASONS as readonly string[]).includes(v);

/** Met, not met, or not known (a missing figure decides). */
function Met({ value }: { value: boolean | null | undefined }) {
    const { t } = useTranslation();
    if (value === true) return <>{t("kvk_filing.met")}</>;
    if (value === false) return <>{t("kvk_filing.not_met")}</>;
    return <>{t("kvk_filing.unknown")}</>;
}

function Limits({ year, kind }: { year: SizeYear; kind: "micro" | "small" }) {
    const { t } = useTranslation();
    const limits = kind === "micro" ? year.micro_limits : year.small_limits;
    return (
        <span className="text-muted-foreground block text-xs">
            {t("kvk_filing.limits", {
                assets: formatAmount(limits.assets),
                turnover: formatAmount(limits.turnover),
                employees: limits.employees_below,
            })}
        </span>
    );
}

/** The balance sheet for the KvK filing (micro or small, the Netherlands). */
export default function KvkFiling() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
    );
    const [chosenYear, setChosenYear] = React.useState("");
    const fiscalYearId =
        chosenYear !== "" ? chosenYear : (fiscalYears[0]?.value ?? "");
    const [model, setModel] = React.useState("");
    const [employees, setEmployees] = React.useState("");
    const [previousEmployees, setPreviousEmployees] = React.useState("");
    const [shown, setShown] = React.useState({
        employees: "",
        previous_employees: "",
    });
    const [view, setView] = React.useState<KvkFilingData | null>(null);
    const [errors, setErrors] = React.useState<string[]>([]);

    const query: KvkQuery = React.useMemo(
        () => ({ fiscal_year_id: fiscalYearId, model, ...shown }),
        [fiscalYearId, model, shown],
    );

    useEffect(() => {
        if (query.fiscal_year_id === "") return;
        let fieldMessages: string[] = [];
        dispatch(kvkView(query))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setView(data);
                        setErrors([]);
                    },
                    onFieldErrors: (fields) => {
                        fieldMessages = Object.values(fields).map(String);
                    },
                    onError: (message) => {
                        setView(null);
                        setErrors(
                            fieldMessages.length > 0
                                ? fieldMessages
                                : [message],
                        );
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, query]);

    const handlePdf = async () => {
        const result = await dispatch(
            downloadFile({ path: kvkPath.pdf(query) }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: (blob) =>
                saveBlob(
                    blob,
                    `kvk-balans-${view?.fiscal_year ?? ""}-${view?.model ?? ""}.pdf`,
                ),
            onError: (message) => setErrors([message]),
        });
    };

    const hasPrevious = Boolean(view?.previous_date);
    const sizeClass = view?.size.class;

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("kvk_filing.title")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <p className="text-muted-foreground text-sm">
                    {t("kvk_filing.hint")}
                </p>
                <form
                    className="flex flex-wrap items-end gap-3"
                    onSubmit={(e) => {
                        e.preventDefault();
                        setShown({
                            employees,
                            previous_employees: previousEmployees,
                        });
                    }}
                >
                    <div className="grid gap-1">
                        <Label htmlFor="fiscal_year_id">
                            {t("fiscal_years.entity")}
                        </Label>
                        <OptionSelect
                            id="fiscal_year_id"
                            options={fiscalYears}
                            value={fiscalYearId}
                            onChange={setChosenYear}
                            placeholder={t("reports.choose_fiscal_year")}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="model">{t("kvk_filing.model")}</Label>
                        <OptionSelect
                            id="model"
                            options={[
                                {
                                    value: "micro",
                                    title: t("kvk_filing.models.micro"),
                                },
                                {
                                    value: "small",
                                    title: t("kvk_filing.models.small"),
                                },
                            ]}
                            value={model !== "" ? model : (view?.model ?? "")}
                            onChange={setModel}
                            placeholder={t("kvk_filing.model")}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="employees">
                            {t("kvk_filing.employees")}
                        </Label>
                        <Input
                            id="employees"
                            inputMode="numeric"
                            className="w-28"
                            value={employees}
                            onChange={(e) => setEmployees(e.target.value)}
                        />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="previous_employees">
                            {t("kvk_filing.previous_employees")}
                        </Label>
                        <Input
                            id="previous_employees"
                            inputMode="numeric"
                            className="w-28"
                            value={previousEmployees}
                            onChange={(e) =>
                                setPreviousEmployees(e.target.value)
                            }
                        />
                    </div>
                    <Button type="submit" variant="outline">
                        {t("vat.show")}
                    </Button>
                    <Button
                        type="button"
                        variant="outline"
                        className="ml-auto"
                        disabled={view === null}
                        onClick={() => void handlePdf()}
                    >
                        {t("vat.download_pdf")} <FileText />
                    </Button>
                </form>
                {errors.length > 0 && (
                    <div role="alert" className="text-destructive text-sm">
                        {errors.map((error) => (
                            <p key={error}>{error}</p>
                        ))}
                    </div>
                )}
                {view !== null && (
                    <>
                        <section
                            className="space-y-2"
                            data-testid="kvk-size-class"
                        >
                            <h3 className="font-semibold">
                                {t("kvk_filing.class_title")}:{" "}
                                {isClass(sizeClass)
                                    ? t(`kvk_filing.classes.${sizeClass}`)
                                    : t("kvk_filing.classes.unknown")}
                            </h3>
                            <p
                                className={
                                    view.size.confirm
                                        ? "text-destructive text-sm"
                                        : "text-sm"
                                }
                                data-testid="kvk-reason"
                            >
                                {isReason(view.size.reason)
                                    ? t(
                                          `kvk_filing.reasons.${view.size.reason}`,
                                      )
                                    : ""}
                            </p>
                            <Table className="max-w-3xl">
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("kvk_filing.balance_date")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("kvk_filing.assets")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("kvk_filing.turnover")}
                                        </TableHead>
                                        <TableHead className="text-right">
                                            {t("kvk_filing.employees")}
                                        </TableHead>
                                        <TableHead>
                                            {t("kvk_filing.models.micro")}
                                        </TableHead>
                                        <TableHead>
                                            {t("kvk_filing.models.small")}
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {view.size.years.map((year) => (
                                        <TableRow
                                            key={year.balance_date}
                                            data-testid="kvk-size-year"
                                        >
                                            <TableCell>
                                                {formatDate(year.balance_date)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatAmount(year.assets)}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {year.turnover == null
                                                    ? t(
                                                          "kvk_filing.not_in_obvia",
                                                      )
                                                    : formatAmount(
                                                          year.turnover,
                                                      )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {year.employees ?? "–"}
                                            </TableCell>
                                            <TableCell>
                                                <Met value={year.micro} />
                                                <Limits
                                                    year={year}
                                                    kind="micro"
                                                />
                                            </TableCell>
                                            <TableCell>
                                                <Met value={year.small} />
                                                <Limits
                                                    year={year}
                                                    kind="small"
                                                />
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                            <ul className="text-muted-foreground list-disc pl-5 text-xs">
                                {view.size.sources.map((source) => (
                                    <li key={source.law}>{source.law}</li>
                                ))}
                            </ul>
                        </section>
                        <section className="space-y-2">
                            <h3 className="font-semibold">
                                {t(
                                    `kvk_filing.models.${view.model === "micro" ? "micro" : "small"}`,
                                )}{" "}
                                · {view.company}
                                {view.kvk_number
                                    ? ` · ${t("kvk_filing.kvk_number")} ${view.kvk_number}`
                                    : ""}
                            </h3>
                            {view.provisional && (
                                <p className="text-destructive text-sm font-semibold">
                                    {t("kvk_filing.provisional")}
                                </p>
                            )}
                            <p className="text-muted-foreground text-xs">
                                {t("kvk_filing.result_not_processed")}
                            </p>
                            <Table className="max-w-3xl">
                                <TableHeader>
                                    <TableRow>
                                        <TableHead />
                                        <TableHead className="text-right">
                                            {formatDate(view.balance_date)}
                                        </TableHead>
                                        {hasPrevious && (
                                            <TableHead className="text-right">
                                                {formatDate(
                                                    view.previous_date ?? "",
                                                )}
                                            </TableHead>
                                        )}
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {view.lines.map((line) => {
                                        const strong =
                                            line.kind !== "item"
                                                ? "font-semibold"
                                                : "";
                                        return (
                                            <TableRow
                                                key={line.id}
                                                data-testid="kvk-line"
                                            >
                                                <TableCell
                                                    className={strong}
                                                    style={{
                                                        paddingLeft: `${0.5 + line.level * 1.25}rem`,
                                                    }}
                                                >
                                                    {line.label}
                                                    {line.official !==
                                                        line.label && (
                                                        <span className="text-muted-foreground block text-xs italic">
                                                            {line.official}
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell
                                                    className={`text-right ${strong}`}
                                                >
                                                    {line.current == null
                                                        ? ""
                                                        : formatAmount(
                                                              line.current,
                                                          )}
                                                </TableCell>
                                                {hasPrevious && (
                                                    <TableCell
                                                        className={`text-right ${strong}`}
                                                    >
                                                        {line.previous == null
                                                            ? ""
                                                            : formatAmount(
                                                                  line.previous,
                                                              )}
                                                    </TableCell>
                                                )}
                                            </TableRow>
                                        );
                                    })}
                                </TableBody>
                            </Table>
                            <p
                                data-testid="kvk-check"
                                className={
                                    view.balanced
                                        ? "text-sm"
                                        : "text-destructive text-sm font-semibold"
                                }
                            >
                                {view.balanced
                                    ? t("kvk_filing.balanced")
                                    : t("kvk_filing.difference", {
                                          amount: formatAmount(view.difference),
                                      })}
                            </p>
                            {view.unmapped.length > 0 && (
                                <div className="text-destructive text-sm">
                                    <p>{t("kvk_filing.unmapped")}</p>
                                    <ul className="list-disc pl-5">
                                        {view.unmapped.map((a) => (
                                            <li key={a.code}>
                                                {a.code} {a.name}:{" "}
                                                {formatAmount(a.amount)}
                                            </li>
                                        ))}
                                    </ul>
                                </div>
                            )}
                        </section>
                        {view.model === "small" && (
                            <section
                                className="space-y-1 text-sm"
                                data-testid="kvk-notes"
                            >
                                <h3 className="font-semibold">
                                    {t("kvk_filing.notes_title")}
                                </h3>
                                <p>
                                    {t("kvk_filing.notes_employees", {
                                        number:
                                            view.size.years[0]?.employees ??
                                            "–",
                                    })}
                                </p>
                                <p>{t("kvk_filing.notes_policies")}</p>
                            </section>
                        )}
                        <p className="text-muted-foreground text-xs">
                            {view.law} ({view.source.law})
                        </p>
                    </>
                )}
            </CardContent>
        </Card>
    );
}
