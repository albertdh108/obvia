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
    Alert,
    AlertDescription,
    Button,
    Checkbox,
    FieldErrorV2,
    Input,
} from "@/components/ui";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
} from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks";
import { Can } from "@/components/modules/access/Can";
import { saveSmallBusiness, smallBusiness } from "./lib/slice";
import type { SmallBusiness, SmallBusinessErrors } from "./lib/schemas";
import { beforeBooksYearToAsk, previousYearToAsk } from "./lib/previousYear";

/**
 * The small business exemption of the company's country (NL: the KOR): on
 * or off from a start date, with this year's turnover against the limit.
 * While it is on, invoices carry no VAT and the exemption's mention.
 */
export default function SmallBusinessPanel() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [status, setStatus] = React.useState<SmallBusiness | null>(null);
    const [enabled, setEnabled] = React.useState(false);
    const [startDate, setStartDate] = React.useState("");
    const [endDate, setEndDate] = React.useState("");
    const [previousTurnover, setPreviousTurnover] = React.useState("");
    const [beforeBooks, setBeforeBooks] = React.useState("");
    const [limitCrossed, setLimitCrossed] = React.useState(false);
    const [errors, setErrors] = React.useState<SmallBusinessErrors | null>(
        null,
    );
    const [busy, setBusy] = React.useState(false);

    const show = (data: SmallBusiness) => {
        setStatus(data);
        setEnabled(data.enabled);
        setStartDate(data.start_date ?? "");
        setEndDate("");
        setPreviousTurnover("");
        setBeforeBooks("");
        setLimitCrossed(false);
    };

    const askYear =
        status && enabled ? previousYearToAsk(startDate, status.books) : null;
    const lastFigure = (year: number | null, part: string) =>
        year === null
            ? undefined
            : status?.books?.entered?.find(
                  (e) => e.year === year && e.part === part,
              )?.amount;
    const enteredBefore = lastFigure(askYear, "year");
    const beforeYear =
        status && enabled
            ? beforeBooksYearToAsk(startDate, status.books)
            : null;
    const enteredBeforeBooks = lastFigure(beforeYear, "before_books");

    useEffect(() => {
        let active = true;
        dispatch(smallBusiness({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) show(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setBusy(true);
        const result = await dispatch(
            saveSmallBusiness({
                setting: {
                    enabled,
                    start_date: startDate || null,
                    end_date: endDate || null,
                    previous_year_turnover:
                        askYear === null
                            ? null
                            : previousTurnover || enteredBefore || null,
                    before_books_turnover:
                        beforeYear === null
                            ? null
                            : beforeBooks || enteredBeforeBooks || null,
                    limit_crossed: !enabled && limitCrossed,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setErrors(null);
                show(data);
                toast.add({ type: "success", title: t("common.saved") });
            },
            onFieldErrors: setErrors,
        });
    };

    if (status === null || !status.available) return null;

    return (
        <form onSubmit={handleSubmit} className="space-y-4" autoComplete="off">
            <FieldDescription>{t("small_business.intro")}</FieldDescription>
            <FieldGroup className="grid gap-4">
                <Field orientation="horizontal">
                    <Checkbox
                        id="small_business_enabled"
                        checked={enabled}
                        onCheckedChange={(checked) =>
                            setEnabled(checked === true)
                        }
                    />
                    <FieldLabel htmlFor="small_business_enabled">
                        {t("small_business.enabled")}
                    </FieldLabel>
                </Field>
                <Field data-invalid={!!errors?.start_date}>
                    <FieldLabel htmlFor="small_business_start_date">
                        {t("small_business.start_date")}
                    </FieldLabel>
                    <Input
                        id="small_business_start_date"
                        type="date"
                        value={startDate}
                        onChange={(e) => {
                            setStartDate(e.target.value);
                            setErrors(null);
                        }}
                        aria-invalid={!!errors?.start_date}
                    />
                    <FieldErrorV2 error={errors?.start_date} />
                    <FieldDescription>
                        {t("small_business.notice")}
                    </FieldDescription>
                </Field>
                {askYear !== null && (
                    <Field data-invalid={!!errors?.previous_year_turnover}>
                        <FieldLabel htmlFor="small_business_previous_turnover">
                            {t("small_business.previous_year_turnover", {
                                year: askYear,
                            })}
                        </FieldLabel>
                        <Input
                            id="small_business_previous_turnover"
                            inputMode="decimal"
                            value={previousTurnover}
                            placeholder={enteredBefore ?? ""}
                            onChange={(e) => {
                                setPreviousTurnover(e.target.value);
                                setErrors(null);
                            }}
                            aria-invalid={!!errors?.previous_year_turnover}
                        />
                        <FieldErrorV2 error={errors?.previous_year_turnover} />
                        <FieldDescription>
                            {t("small_business.previous_year_turnover_hint", {
                                year: askYear,
                            })}
                        </FieldDescription>
                    </Field>
                )}
                {beforeYear !== null && (
                    <Field data-invalid={!!errors?.before_books_turnover}>
                        <FieldLabel htmlFor="small_business_before_books">
                            {t("small_business.before_books_turnover", {
                                year: beforeYear,
                                from: status.books?.from ?? "",
                            })}
                        </FieldLabel>
                        <Input
                            id="small_business_before_books"
                            inputMode="decimal"
                            value={beforeBooks}
                            placeholder={enteredBeforeBooks ?? ""}
                            onChange={(e) => {
                                setBeforeBooks(e.target.value);
                                setErrors(null);
                            }}
                            aria-invalid={!!errors?.before_books_turnover}
                        />
                        <FieldErrorV2 error={errors?.before_books_turnover} />
                        <FieldDescription>
                            {t("small_business.before_books_turnover_hint", {
                                year: beforeYear,
                            })}
                        </FieldDescription>
                    </Field>
                )}
                {status.enabled && !enabled && (
                    <Field data-invalid={!!errors?.end_date}>
                        <FieldLabel htmlFor="small_business_end_date">
                            {t("small_business.end_date")}
                        </FieldLabel>
                        <Input
                            id="small_business_end_date"
                            type="date"
                            value={endDate}
                            onChange={(e) => {
                                setEndDate(e.target.value);
                                setErrors(null);
                            }}
                            aria-invalid={!!errors?.end_date}
                        />
                        <FieldErrorV2 error={errors?.end_date} />
                        <FieldDescription>
                            {t("small_business.end_date_hint")}
                        </FieldDescription>
                    </Field>
                )}
                {status.enabled && !enabled && (
                    <Field orientation="horizontal">
                        <Checkbox
                            id="small_business_limit_crossed"
                            checked={limitCrossed}
                            onCheckedChange={(checked) => {
                                setLimitCrossed(checked === true);
                                setErrors(null);
                            }}
                        />
                        <FieldLabel htmlFor="small_business_limit_crossed">
                            {t("small_business.limit_crossed")}
                        </FieldLabel>
                        <FieldDescription>
                            {t("small_business.limit_crossed_hint")}
                        </FieldDescription>
                    </Field>
                )}
            </FieldGroup>
            {(status.periods ?? []).length > 0 && (
                <div className="space-y-1 text-sm">
                    <div className="font-medium">
                        {t("small_business.periods")}
                    </div>
                    <ul data-testid="small-business-periods">
                        {(status.periods ?? []).map((p) => (
                            <li key={p.start_date}>
                                {p.end_date
                                    ? t("small_business.period_closed", {
                                          start: p.start_date,
                                          end: p.end_date,
                                      })
                                    : t("small_business.period_open", {
                                          start: p.start_date,
                                      })}
                            </li>
                        ))}
                    </ul>
                </div>
            )}
            <dl
                className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 text-sm"
                data-testid="small-business-turnover"
            >
                <dt>{t("small_business.turnover", { year: status.year })}</dt>
                <dd className="text-right tabular-nums">
                    {formatAmount(status.turnover)}
                </dd>
                <dt>{t("small_business.limit")}</dt>
                <dd className="text-right tabular-nums">
                    {formatAmount(status.limit)}
                </dd>
                <dt>{t("small_business.remaining")}</dt>
                <dd className="text-right tabular-nums">
                    {formatAmount(status.remaining)}
                </dd>
            </dl>
            <FieldDescription>
                {t("small_business.turnover_hint")}
            </FieldDescription>
            {status.limit_reached && (
                <Alert variant="destructive" data-testid="small-business-limit">
                    <AlertDescription>
                        {t("small_business.limit_reached")}
                    </AlertDescription>
                </Alert>
            )}
            <FieldDescription>
                {t("small_business.mention_to_verify")}
            </FieldDescription>
            {/* The switch asks vat_returns.administer (access control R2). */}
            <Can module="vat_returns" action="administer">
                <Button type="submit" disabled={busy}>
                    {t("common.save")}
                </Button>
            </Can>
        </form>
    );
}
