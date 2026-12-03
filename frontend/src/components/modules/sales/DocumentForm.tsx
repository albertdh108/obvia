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

import React, { useCallback, useEffect, useMemo } from "react";
import { useNavigate, useParams } from "react-router";
import { Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input } from "@/components/ui";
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
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { Textarea } from "@/components/ui/textarea";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import type { SelectOptionList } from "@/lib/interface";
import { currentLocale } from "@/i18n";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { today } from "@/components/modules/accounting_shared/format";
import {
    calculate,
    centsNumber,
    type DiscountType,
    formatPrice,
    parseDecimal,
} from "./lib/calc";
import {
    addDays,
    apiDecimalToInput,
    emptyLine,
    isBlank,
    lineFromDocument,
    type LineForm,
    type LineSourceKind,
    toInputLines,
} from "./lib/lines";
import type {
    DocumentCustomer,
    DocumentError,
    DocumentLine,
    DocumentTax,
    Invoice,
    Quote,
} from "./lib/schemas";
import { LANGUAGES } from "./lib/schemas";
import type { DocumentKind } from "./lib/service";
import {
    finalizeDocument,
    getCustomer,
    getInvoice,
    getLineSource,
    getQuote,
    saveDocument,
} from "./lib/slice";
import { KindBadge } from "./DocumentStatus";
import { DOCUMENT_ROUTE, taxTitle } from "./document_helpers";
import { useDocumentOptions, withMissing } from "./use_document_options";

interface Header {
    customer_id: string;
    /** quote_date or invoice_date */
    date: string;
    /** valid_until or due_date */
    end_date: string;
    language: string;
    notes: string;
}

interface Saved {
    id: string;
    updated_at: string | null;
}

type LineErrors = NonNullable<
    NonNullable<DocumentError["line_errors"]>[number]
>;

/** The customer as known from a loaded document, before it is fetched. */
/** The VAT rate of a stored line, as the server reported it. */
function taxOfLine(line: DocumentLine): DocumentTax {
    const rate = line.vat_rate ?? null;
    return {
        id: line.tax_id,
        rate,
        description:
            line.tax_label || (rate === null ? "" : `${Number(rate)} %`),
        is_rate_applicable: rate !== null,
        legal_text: null,
        status: "inactive",
    };
}

function withoutDuplicates(list: DocumentTax[]): DocumentTax[] {
    const seen = new Set<string>();
    return list.filter((tax) => {
        if (seen.has(tax.id)) return false;
        seen.add(tax.id);
        return true;
    });
}

function customerOfDocument(document: Quote | Invoice): DocumentCustomer {
    return {
        id: document.customer_id,
        name: document.customer_name ?? "",
        customer_type: document.customer_type ?? "legal",
        language: document.language,
    };
}

export function DocumentForm({ kind }: { kind: DocumentKind }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const route = DOCUMENT_ROUTE[kind];
    const options = useDocumentOptions();
    const { settings } = options;
    // VAT rates of the loaded lines: one that is no longer active is not in
    // the options, but the line keeps it (with its rate) until it is changed.
    const [lineTaxes, setLineTaxes] = React.useState<DocumentTax[]>([]);
    const activeTaxIds = useMemo(
        () => new Set(options.taxes.map((tax) => tax.id)),
        [options.taxes],
    );
    const inactiveTaxes = useMemo(
        () =>
            withoutDuplicates(
                lineTaxes.filter((tax) => !activeTaxIds.has(tax.id)),
            ),
        [lineTaxes, activeTaxIds],
    );
    const taxes = useMemo(
        () => [...options.taxes, ...inactiveTaxes],
        [options.taxes, inactiveTaxes],
    );
    const inactiveTaxIds = new Set(inactiveTaxes.map((tax) => tax.id));
    const [header, setHeader] = React.useState<Header>({
        customer_id: "",
        date: today(),
        end_date: "",
        language: "",
        notes: "",
    });
    const [lines, setLines] = React.useState<LineForm[]>(() => [emptyLine()]);
    const [customer, setCustomer] = React.useState<DocumentCustomer | null>(
        null,
    );
    const [isCreditNote, setIsCreditNote] = React.useState(false);
    const [errors, setErrors] = React.useState<DocumentError | null>(null);
    const [submittedKeys, setSubmittedKeys] = React.useState<string[]>([]);
    const [confirm, setConfirm] = React.useState(false);
    const [busy, setBusy] = React.useState(false);
    // A new document gets an id at its first save; later saves update it.
    const [draftId, setDraftId] = React.useState<string | null>(null);
    const documentId = id ?? draftId;

    const defaultTaxId = taxes.find((tax) => tax.is_default)?.id ?? "";

    const endDateFor = useCallback(
        (date: string, of: DocumentCustomer | null) =>
            kind === "quote"
                ? addDays(date, settings?.quote_validity_days ?? 30)
                : addDays(
                      date,
                      of?.payment_days ?? settings?.payment_days ?? 30,
                  ),
        [kind, settings],
    );

    const fetchCustomer = useCallback(
        async (uuid: string): Promise<DocumentCustomer | null> => {
            const result = await dispatch(getCustomer({ uuid })).unwrap();
            return result.kind === "success" ? result.data.data : null;
        },
        [dispatch],
    );

    /** Puts a loaded draft in the form; a final document opens read-only. */
    const applyDocument = useCallback(
        (document: Quote | Invoice): boolean => {
            if (document.status !== "draft") {
                navigate(`${route}/reszletek/${document.id}`, {
                    replace: true,
                });
                return false;
            }
            const invoice = "invoice_date" in document;
            setIsCreditNote(
                invoice && (document as Invoice).kind === "credit_note",
            );
            setHeader({
                customer_id: document.customer_id,
                date: invoice
                    ? (document as Invoice).invoice_date
                    : (document as Quote).quote_date,
                end_date: invoice
                    ? (document as Invoice).due_date
                    : (document as Quote).valid_until,
                language: document.language,
                notes: document.notes ?? "",
            });
            setLineTaxes(document.lines.map(taxOfLine));
            setLines(
                document.lines.length > 0
                    ? document.lines.map(lineFromDocument)
                    : [emptyLine(defaultTaxId)],
            );
            setCustomer((previous) =>
                previous?.id === document.customer_id
                    ? previous
                    : customerOfDocument(document),
            );
            return true;
        },
        [navigate, route, defaultTaxId],
    );

    const loadDocument = useCallback(
        async (uuid: string): Promise<Quote | Invoice | null> => {
            const result =
                kind === "quote"
                    ? await dispatch(getQuote({ uuid })).unwrap()
                    : await dispatch(getInvoice({ uuid })).unwrap();
            if (result.kind !== "success") return null;
            const document = result.data.data;
            return applyDocument(document) ? document : null;
        },
        [dispatch, kind, applyDocument],
    );

    useEffect(() => {
        if (id === null) return;
        let active = true;
        const request =
            kind === "quote"
                ? dispatch(getQuote({ uuid: id })).unwrap()
                : dispatch(getInvoice({ uuid: id })).unwrap();
        request
            .then(async (result) => {
                if (result.kind !== "success" || !active) return;
                const document = result.data.data;
                if (!applyDocument(document)) return;
                const fetched = await fetchCustomer(document.customer_id);
                if (fetched && active) setCustomer(fetched);
            })
            .catch(() => undefined);
        return () => {
            active = false;
        };
        // Load once per document.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [id]);

    const customerOptions = useMemo(
        () =>
            withMissing(
                options.customers,
                customer ? [{ value: customer.id, title: customer.name }] : [],
            ),
        [options.customers, customer],
    );
    const taxOptions: SelectOptionList = useMemo(
        () => taxes.map((tax) => ({ value: tax.id, title: taxTitle(tax) })),
        [taxes],
    );
    const languageOptions: SelectOptionList = LANGUAGES.map((code) => ({
        value: code,
        title: t(`sales.languages.${code}`),
    }));

    const clearErrors = (field?: keyof DocumentError) =>
        setErrors((previous) =>
            previous
                ? {
                      ...previous,
                      ...(field ? { [field]: null } : {}),
                      lines: null,
                      line_errors: null,
                  }
                : null,
        );

    const chooseCustomer = async (value: string) => {
        clearErrors("customer_id");
        setHeader((previous) => ({ ...previous, customer_id: value }));
        if (value === "") return;
        const fetched = await fetchCustomer(value);
        if (!fetched) return;
        setCustomer(fetched);
        setHeader((previous) => ({
            ...previous,
            language: fetched.language ?? settings?.language ?? "nl",
            end_date: endDateFor(previous.date, fetched),
        }));
    };

    const changeDate = (value: string) => {
        clearErrors(kind === "quote" ? "quote_date" : "invoice_date");
        setHeader((previous) => ({
            ...previous,
            date: value,
            end_date: endDateFor(value, customer),
        }));
    };

    const setLineField = <Field extends keyof Omit<LineForm, "key">>(
        key: string,
        field: Field,
        value: LineForm[Field],
    ) => {
        clearErrors();
        setLines((previous) =>
            previous.map((line) =>
                line.key === key ? { ...line, [field]: value } : line,
            ),
        );
    };

    const changeSource = (key: string, source: LineSourceKind) => {
        clearErrors();
        setLines((previous) =>
            previous.map((line) =>
                line.key === key
                    ? { ...line, source, product_id: "", service_id: "" }
                    : line,
            ),
        );
    };

    /** Takes the name, price and VAT rate of the chosen product or service. */
    const chooseSource = async (
        key: string,
        source: "product" | "service",
        uuid: string,
    ) => {
        setLineField(
            key,
            source === "product" ? "product_id" : "service_id",
            uuid,
        );
        if (uuid === "") return;
        const result = await dispatch(getLineSource({ source, uuid })).unwrap();
        if (result.kind !== "success") return;
        const item = result.data.data;
        const price =
            source === "product" ? item.sale_price : item.default_price;
        setLines((previous) =>
            previous.map((line) =>
                line.key === key
                    ? {
                          ...line,
                          description: line.description || item.name,
                          unit_price: price
                              ? apiDecimalToInput(price)
                              : line.unit_price,
                          tax_id: item.default_tax_id ?? line.tax_id,
                      }
                    : line,
            ),
        );
    };

    const addLine = () =>
        setLines((previous) => [...previous, emptyLine(defaultTaxId)]);
    const removeLine = (key: string) =>
        setLines((previous) =>
            previous.length > 1
                ? previous.filter((line) => line.key !== key)
                : previous,
        );

    // Defaults that follow the customer and the settings until the user
    // fills in a value: language, end date and the default VAT rate.
    const language =
        header.language || (customer?.language ?? settings?.language ?? "nl");
    const endDate = header.end_date || endDateFor(header.date, customer);
    const effectiveLines = lines.map((line) =>
        line.tax_id === "" ? { ...line, tax_id: defaultTaxId } : line,
    );
    const filled = effectiveLines.filter((line) => !isBlank(line));
    const preview = calculate(
        filled,
        taxes.map((tax) => ({
            id: tax.id,
            rate: tax.is_rate_applicable ? (tax.rate ?? null) : null,
        })),
    );
    const previewByKey = new Map(
        filled.map((line, index) => [line.key, preview.lines[index]]),
    );
    const isPrivate = customer?.customer_type === "natural";
    const taxById = new Map(taxes.map((tax) => [tax.id, tax]));

    const lineError = (key: string): LineErrors | null => {
        const index = submittedKeys.indexOf(key);
        return index >= 0 ? (errors?.line_errors?.[index] ?? null) : null;
    };

    const input = () => {
        const common = {
            id: documentId,
            customer_id: header.customer_id,
            language,
            notes: header.notes,
            lines: toInputLines(effectiveLines),
        };
        return kind === "quote"
            ? {
                  ...common,
                  quote_date: header.date,
                  valid_until: endDate,
              }
            : {
                  ...common,
                  invoice_date: header.date,
                  due_date: endDate,
              };
    };

    /** Saves the draft; returns its id and version, or null when it failed. */
    const saveDraft = async (): Promise<Saved | null> => {
        setSubmittedKeys(filled.map((line) => line.key));
        const result = await dispatch(
            saveDocument({ kind, input: input() }),
        ).unwrap();
        let saved: Saved | null = null;
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                saved = { id: data.id, updated_at: data.updated_at ?? null };
            },
            onFieldErrors: setErrors,
        });
        if (saved !== null) setDraftId((saved as Saved).id);
        return saved;
    };

    const handleSave = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setBusy(true);
        const saved = await saveDraft();
        setBusy(false);
        if (saved !== null) {
            toast.add({ type: "success", title: t("common.saved") });
            navigate(`${route}/reszletek/${saved.id}`);
        }
    };

    // Issues or makes final exactly the version that was just saved: the
    // server refuses (409) when the draft changed in the meantime.
    const handleFinalize = async () => {
        setConfirm(false);
        setBusy(true);
        const saved = await saveDraft();
        if (saved === null) {
            setBusy(false);
            return;
        }
        const updatedAt =
            saved.updated_at ??
            (await loadDocument(saved.id))?.updated_at ??
            null;
        if (updatedAt === null) {
            setBusy(false);
            return;
        }
        const result = await dispatch(
            finalizeDocument({ kind, id: saved.id, updated_at: updatedAt }),
        ).unwrap();
        setBusy(false);
        // Errors are shown by the thunk with the server's message.
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title:
                        kind === "quote"
                            ? t("quotes.issued")
                            : isCreditNote
                              ? t("invoices.credit_note_finalized")
                              : t("invoices.finalized"),
                });
                navigate(`${route}/reszletek/${saved.id}`);
            },
            onFieldErrors: setErrors,
        });
        if (result.kind === "http_error" && result.status === 409) {
            // Someone changed the draft: show its current content.
            await loadDocument(saved.id);
        }
    };

    // Private customers see what the unit price and an amount discount are
    // incl. VAT, so that they add up to the amount incl. VAT.
    const inclHint = (value: bigint | null | undefined, testId: string) =>
        isPrivate && value !== null && value !== undefined ? (
            <p
                className="text-xs text-muted-foreground text-right"
                data-testid={testId}
            >
                {t("sales.incl_vat", {
                    value: formatPrice(value, currentLocale()),
                })}
            </p>
        ) : null;

    const numberCell = (
        line: LineForm,
        field: "quantity" | "unit_price",
        decimals: number,
    ) => {
        const invalid = parseDecimal(line[field], decimals) === null;
        const serverError = lineError(line.key)?.[field];
        return (
            <TableCell className="align-top">
                <Input
                    aria-label={
                        field === "quantity"
                            ? t("common.quantity")
                            : t("sales.unit_price_excl")
                    }
                    inputMode="decimal"
                    className="text-right"
                    value={line[field]}
                    onChange={(e) =>
                        setLineField(line.key, field, e.target.value)
                    }
                    aria-invalid={invalid || !!serverError}
                />
                {field === "unit_price"
                    ? inclHint(
                          previewByKey.get(line.key)?.unitPriceIncl,
                          "unit-price-incl",
                      )
                    : null}
                <FieldErrorV2
                    error={invalid ? t("sales.invalid_number") : serverError}
                />
            </TableCell>
        );
    };

    const canFinalize =
        !busy &&
        preview.valid &&
        filled.length > 0 &&
        header.customer_id !== "" &&
        filled.every((line) => line.tax_id !== "");

    const dateField = kind === "quote" ? "quote_date" : "invoice_date";
    const endField = kind === "quote" ? "valid_until" : "due_date";

    return (
        <>
            <AlertDialog open={confirm}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {kind === "quote"
                                ? t("quotes.issue_confirm_title")
                                : t("invoices.finalize_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {kind === "quote"
                                ? t("quotes.issue_confirm_text")
                                : t("invoices.finalize_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handleFinalize}>
                            {kind === "quote"
                                ? t("quotes.issue")
                                : t("invoices.finalize")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2">
                        {kind === "quote"
                            ? id
                                ? t("breadcrumb.quote.edit")
                                : t("breadcrumb.quote.create")
                            : id
                              ? t("breadcrumb.invoice.edit")
                              : t("breadcrumb.invoice.create")}
                        {isCreditNote ? <KindBadge kind="credit_note" /> : null}
                    </CardTitle>
                </CardHeader>
                <CardContent>
                    <form
                        onSubmit={handleSave}
                        className="space-y-6"
                        autoComplete="off"
                    >
                        <FieldGroup className="grid gap-4 md:grid-cols-4">
                            <Field
                                data-invalid={!!errors?.customer_id}
                                className="md:col-span-2"
                            >
                                <FieldLabel htmlFor="customer_id">
                                    {t("sales.customer")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="customer_id"
                                    options={customerOptions}
                                    value={header.customer_id}
                                    onChange={(value) => {
                                        void chooseCustomer(value);
                                    }}
                                    placeholder={t("sales.choose_customer")}
                                    invalid={!!errors?.customer_id}
                                />
                                <FieldErrorV2 error={errors?.customer_id} />
                            </Field>
                            <Field data-invalid={!!errors?.[dateField]}>
                                <FieldLabel htmlFor="document_date">
                                    {kind === "quote"
                                        ? t("sales.quote_date")
                                        : t("sales.invoice_date")}
                                </FieldLabel>
                                <Input
                                    id="document_date"
                                    type="date"
                                    value={header.date}
                                    onChange={(e) => changeDate(e.target.value)}
                                    aria-invalid={!!errors?.[dateField]}
                                />
                                <FieldErrorV2 error={errors?.[dateField]} />
                            </Field>
                            <Field data-invalid={!!errors?.[endField]}>
                                <FieldLabel htmlFor="end_date">
                                    {kind === "quote"
                                        ? t("sales.valid_until")
                                        : t("sales.due_date")}
                                </FieldLabel>
                                <Input
                                    id="end_date"
                                    type="date"
                                    value={endDate}
                                    onChange={(e) => {
                                        clearErrors(endField);
                                        setHeader((previous) => ({
                                            ...previous,
                                            end_date: e.target.value,
                                        }));
                                    }}
                                    aria-invalid={!!errors?.[endField]}
                                />
                                <FieldErrorV2 error={errors?.[endField]} />
                            </Field>
                            <Field data-invalid={!!errors?.language}>
                                <FieldLabel htmlFor="language">
                                    {t("sales.language")}
                                </FieldLabel>
                                <OptionSelect
                                    id="language"
                                    options={languageOptions}
                                    value={language}
                                    onChange={(value) => {
                                        clearErrors("language");
                                        setHeader((previous) => ({
                                            ...previous,
                                            language: value,
                                        }));
                                    }}
                                />
                                <FieldErrorV2 error={errors?.language} />
                            </Field>
                            <Field
                                data-invalid={!!errors?.notes}
                                className="md:col-span-3"
                            >
                                <FieldLabel htmlFor="notes">
                                    {t("sales.notes")}
                                </FieldLabel>
                                <Textarea
                                    id="notes"
                                    rows={2}
                                    value={header.notes}
                                    onChange={(e) =>
                                        setHeader((previous) => ({
                                            ...previous,
                                            notes: e.target.value,
                                        }))
                                    }
                                />
                                <FieldErrorV2 error={errors?.notes} />
                            </Field>
                        </FieldGroup>

                        {customer ? (
                            <p
                                className="text-sm text-muted-foreground"
                                data-testid="price-hint"
                            >
                                {isPrivate
                                    ? t("sales.private_prices")
                                    : t("sales.business_prices")}
                            </p>
                        ) : null}

                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="min-w-56">
                                        {t("sales.source.product")} /{" "}
                                        {t("sales.source.service")}
                                    </TableHead>
                                    <TableHead className="min-w-48">
                                        {t("common.description")}
                                    </TableHead>
                                    <TableHead className="w-24 text-right">
                                        {t("common.quantity")}
                                    </TableHead>
                                    <TableHead className="w-32 text-right">
                                        {t("sales.unit_price_excl")}
                                    </TableHead>
                                    <TableHead className="min-w-44">
                                        {t("sales.discount")}
                                    </TableHead>
                                    <TableHead className="min-w-40">
                                        {t("sales.vat_rate")}
                                    </TableHead>
                                    <TableHead className="w-32 text-right">
                                        {isPrivate
                                            ? t("sales.amount_incl")
                                            : t("sales.amount_excl")}
                                    </TableHead>
                                    <TableHead className="w-10" />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {effectiveLines.map((line, index) => {
                                    const result = previewByKey.get(line.key);
                                    const amount = isPrivate
                                        ? result?.incl
                                        : result?.net;
                                    const errorsOfLine = lineError(line.key);
                                    return (
                                        <TableRow
                                            key={line.key}
                                            data-testid="document-line"
                                        >
                                            <TableCell className="align-top space-y-2">
                                                <OptionSelect
                                                    id={`source_${index}`}
                                                    options={(
                                                        [
                                                            "free",
                                                            "product",
                                                            "service",
                                                        ] as const
                                                    ).map((source) => ({
                                                        value: source,
                                                        title: t(
                                                            `sales.source.${source}`,
                                                        ),
                                                    }))}
                                                    value={line.source}
                                                    onChange={(value) => {
                                                        if (
                                                            value === "free" ||
                                                            value ===
                                                                "product" ||
                                                            value === "service"
                                                        )
                                                            changeSource(
                                                                line.key,
                                                                value,
                                                            );
                                                    }}
                                                />
                                                {line.source === "product" ? (
                                                    <OptionCombobox
                                                        id={`product_${index}`}
                                                        aria-label={t(
                                                            "sales.source.product",
                                                        )}
                                                        options={
                                                            options.products
                                                        }
                                                        value={line.product_id}
                                                        onChange={(value) => {
                                                            void chooseSource(
                                                                line.key,
                                                                "product",
                                                                value,
                                                            );
                                                        }}
                                                        placeholder={t(
                                                            "sales.choose_product",
                                                        )}
                                                    />
                                                ) : null}
                                                {line.source === "service" ? (
                                                    <OptionCombobox
                                                        id={`service_${index}`}
                                                        aria-label={t(
                                                            "sales.source.service",
                                                        )}
                                                        options={
                                                            options.services
                                                        }
                                                        value={line.service_id}
                                                        onChange={(value) => {
                                                            void chooseSource(
                                                                line.key,
                                                                "service",
                                                                value,
                                                            );
                                                        }}
                                                        placeholder={t(
                                                            "sales.choose_service",
                                                        )}
                                                    />
                                                ) : null}
                                            </TableCell>
                                            <TableCell className="align-top">
                                                <Input
                                                    aria-label={t(
                                                        "common.description",
                                                    )}
                                                    value={line.description}
                                                    onChange={(e) =>
                                                        setLineField(
                                                            line.key,
                                                            "description",
                                                            e.target.value,
                                                        )
                                                    }
                                                />
                                                <FieldErrorV2
                                                    error={
                                                        errorsOfLine?.description
                                                    }
                                                />
                                            </TableCell>
                                            {numberCell(line, "quantity", 3)}
                                            {numberCell(line, "unit_price", 4)}
                                            <TableCell className="align-top">
                                                <div className="flex gap-2">
                                                    <OptionSelect
                                                        id={`discount_type_${index}`}
                                                        options={(
                                                            [
                                                                "none",
                                                                "percent",
                                                                "amount",
                                                            ] as const
                                                        ).map((type) => ({
                                                            value: type,
                                                            title: t(
                                                                `sales.discount_type.${type}`,
                                                            ),
                                                        }))}
                                                        value={
                                                            line.discount_type
                                                        }
                                                        onChange={(value) =>
                                                            setLineField(
                                                                line.key,
                                                                "discount_type",
                                                                value as DiscountType,
                                                            )
                                                        }
                                                    />
                                                    {line.discount_type !==
                                                    "none" ? (
                                                        <Input
                                                            aria-label={t(
                                                                "sales.discount",
                                                            )}
                                                            inputMode="decimal"
                                                            className="w-24 text-right"
                                                            value={
                                                                line.discount_value
                                                            }
                                                            onChange={(e) =>
                                                                setLineField(
                                                                    line.key,
                                                                    "discount_value",
                                                                    e.target
                                                                        .value,
                                                                )
                                                            }
                                                            aria-invalid={
                                                                !!errorsOfLine?.discount_value
                                                            }
                                                        />
                                                    ) : null}
                                                </div>
                                                {inclHint(
                                                    result?.discountIncl,
                                                    "discount-incl",
                                                )}
                                                <FieldErrorV2
                                                    error={
                                                        errorsOfLine?.discount_value ??
                                                        errorsOfLine?.discount_type
                                                    }
                                                />
                                            </TableCell>
                                            <TableCell className="align-top">
                                                <OptionSelect
                                                    id={`tax_${index}`}
                                                    options={taxOptions}
                                                    value={line.tax_id}
                                                    onChange={(value) =>
                                                        setLineField(
                                                            line.key,
                                                            "tax_id",
                                                            value,
                                                        )
                                                    }
                                                    placeholder={t(
                                                        "sales.choose_vat_rate",
                                                    )}
                                                />
                                                {inactiveTaxIds.has(
                                                    line.tax_id,
                                                ) ? (
                                                    <p
                                                        className="text-sm text-destructive"
                                                        role="alert"
                                                        data-testid="inactive-tax"
                                                    >
                                                        {t(
                                                            "sales.inactive_tax",
                                                        )}
                                                    </p>
                                                ) : null}
                                                <FieldErrorV2
                                                    error={errorsOfLine?.tax_id}
                                                />
                                            </TableCell>
                                            <TableCell
                                                className="align-top text-right"
                                                data-testid="line-amount"
                                            >
                                                {amount === null ||
                                                amount === undefined
                                                    ? ""
                                                    : formatAmount(
                                                          centsNumber(amount),
                                                      )}
                                            </TableCell>
                                            <TableCell className="align-top">
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    onClick={() =>
                                                        removeLine(line.key)
                                                    }
                                                    disabled={lines.length <= 1}
                                                >
                                                    <Trash />
                                                    <span className="sr-only">
                                                        {t("sales.remove_line")}
                                                    </span>
                                                </Button>
                                            </TableCell>
                                        </TableRow>
                                    );
                                })}
                            </TableBody>
                        </Table>
                        <div className="flex flex-wrap items-start justify-between gap-6">
                            <Button
                                type="button"
                                variant="outline"
                                onClick={addLine}
                            >
                                <Plus /> {t("sales.add_line")}
                            </Button>
                            <Table className="w-auto min-w-72">
                                <TableBody>
                                    <TableRow>
                                        <TableCell>
                                            {t("sales.total_excl")}
                                        </TableCell>
                                        <TableCell
                                            className="text-right"
                                            data-testid="total-net"
                                        >
                                            {formatAmount(
                                                centsNumber(preview.totalNet),
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    {preview.vat.map((vat) => (
                                        <TableRow key={vat.tax_id}>
                                            <TableCell className="text-muted-foreground">
                                                {taxById.get(vat.tax_id)
                                                    ? taxTitle(
                                                          taxById.get(
                                                              vat.tax_id,
                                                          ) as DocumentTax,
                                                      )
                                                    : ""}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {formatAmount(
                                                    centsNumber(vat.vat),
                                                )}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                    <TableRow className="font-semibold">
                                        <TableCell>
                                            {t("sales.total_incl")}
                                        </TableCell>
                                        <TableCell
                                            className="text-right"
                                            data-testid="total"
                                        >
                                            {formatAmount(
                                                centsNumber(preview.total),
                                            )}
                                        </TableCell>
                                    </TableRow>
                                </TableBody>
                            </Table>
                        </div>
                        <FieldErrorV2 error={errors?.lines} />

                        <div className="flex justify-end gap-3">
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => navigate(-1)}
                            >
                                {t("common.cancel")}
                            </Button>
                            <Button
                                type="submit"
                                variant="outline"
                                disabled={busy}
                            >
                                {t("common.save")}
                            </Button>
                            <Button
                                type="button"
                                disabled={!canFinalize}
                                onClick={() => setConfirm(true)}
                            >
                                {kind === "quote"
                                    ? t("quotes.issue")
                                    : t("sales.save_and_finalize")}
                            </Button>
                        </div>
                    </form>
                </CardContent>
            </Card>
        </>
    );
}
