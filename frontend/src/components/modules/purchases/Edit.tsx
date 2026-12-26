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
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { useCountries } from "@/components/modules/countries/lib/use_countries";
import { Button, Checkbox, FieldErrorV2, Input } from "@/components/ui";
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
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
} from "@/components/ui/field";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { today } from "@/components/modules/accounting_shared/format";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import {
    get_full as getContact,
    select_list as selectContacts,
} from "@/components/modules/customers/lib/slice";
import { KindBadge } from "@/components/modules/sales/DocumentStatus";
import { taxTitle } from "@/components/modules/sales/document_helpers";
import { centsNumber, parseDecimal } from "@/components/modules/sales/lib/calc";
import { addDays } from "@/components/modules/sales/lib/lines";
import type {
    DocumentTax,
    InvoicingSettings,
} from "@/components/modules/sales/lib/schemas";
import { getSettings, listTaxes } from "@/components/modules/sales/lib/slice";
import { withMissing } from "@/components/modules/sales/use_document_options";
import { calculatePurchase } from "./lib/calc";
import {
    emptyPurchaseLine,
    isBlankPurchaseLine,
    type PurchaseLineForm,
    purchaseLineFromInvoice,
    reverseChargeByDefault,
    toPurchaseInputLines,
} from "./lib/lines";
import type {
    PurchaseInvoice,
    PurchaseInvoiceError,
    PurchaseLine,
} from "./lib/schemas";
import { finalize, get, save } from "./lib/slice";
import { PURCHASE_ROUTE } from "./lib/route";
import { Can } from "@/components/modules/access/Can";
import { DocumentCurrencyFields } from "@/components/modules/currency/DocumentCurrencyFields";
import { withoutTrailingZeros } from "@/components/modules/sales/lib/lines";

interface Header {
    supplier_id: string;
    supplier_number: string;
    invoice_date: string;
    due_date: string;
    reverse_charge: boolean;
    notes: string;
    payment_reference: string;
    /** Empty: the company currency (docs/currency.md). */
    currency_code: string;
    /** A rate agreed with the supplier; empty: the rate of the table. */
    currency_rate: string;
}

/** What the form needs to know of the chosen supplier. */
interface Supplier {
    id: string;
    name: string;
    payment_days: number | null;
    expense_account_id: string;
}

interface Saved {
    id: string;
    updated_at: string | null;
}

type LineErrors = NonNullable<
    NonNullable<PurchaseInvoiceError["line_errors"]>[number]
>;

/** The VAT rate of a stored line, as the server reported it. */
function taxOfLine(line: PurchaseLine): DocumentTax {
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

/** Active VAT rates and the invoicing settings. */
function useTaxesAndSettings() {
    const dispatch = useAppDispatch();
    const [taxes, setTaxes] = React.useState<DocumentTax[]>([]);
    const [settings, setSettings] = React.useState<InvoicingSettings | null>(
        null,
    );
    useEffect(() => {
        let active = true;
        dispatch(listTaxes({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active)
                            setTaxes(
                                (data ?? []).filter(
                                    (tax) => tax.status === "active",
                                ),
                            );
                    },
                }),
            )
            .catch(() => undefined);
        dispatch(getSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setSettings(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);
    return { taxes, settings };
}

/** Entering or changing a draft purchase invoice or purchase credit note. */
export default function Edit() {
    const { t } = useTranslation();
    const companyPack = useCompanyPack();
    const countries = useCountries();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const { taxes: activeTaxes, settings } = useTaxesAndSettings();
    const suppliers = useSelectOptions(
        useCallback(
            () => dispatch(selectContacts({ role: "supplier" })).unwrap(),
            [dispatch],
        ),
    );
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    // VAT rates of the loaded lines: one that is no longer active stays on
    // its line until it is changed.
    const [lineTaxes, setLineTaxes] = React.useState<DocumentTax[]>([]);
    const taxes = useMemo(() => {
        const seen = new Set(activeTaxes.map((tax) => tax.id));
        return [
            ...activeTaxes,
            ...lineTaxes.filter((tax) => {
                if (seen.has(tax.id)) return false;
                seen.add(tax.id);
                return true;
            }),
        ];
    }, [activeTaxes, lineTaxes]);
    const defaultTaxId = activeTaxes.find((tax) => tax.is_default)?.id ?? "";

    const [header, setHeader] = React.useState<Header>({
        supplier_id: "",
        supplier_number: "",
        invoice_date: today(),
        due_date: "",
        reverse_charge: false,
        notes: "",
        payment_reference: "",
        currency_code: "",
        currency_rate: "",
    });
    const [lines, setLines] = React.useState<PurchaseLineForm[]>(() => [
        emptyPurchaseLine(),
    ]);
    const [supplier, setSupplier] = React.useState<Supplier | null>(null);
    // Reverse charge follows the chosen supplier until the user sets it:
    // the country of the supplier, the server decides on save (by the
    // invoice date); the box shows the same rule once the EU list is there.
    const [reverseChargeAuto, setReverseChargeAuto] = React.useState<{
        country: string | null;
    } | null>(null);
    const [isCreditNote, setIsCreditNote] = React.useState(false);
    const [errors, setErrors] = React.useState<PurchaseInvoiceError | null>(
        null,
    );
    const [submittedKeys, setSubmittedKeys] = React.useState<string[]>([]);
    const [confirm, setConfirm] = React.useState(false);
    const [busy, setBusy] = React.useState(false);
    // A new invoice gets an id at its first save; later saves update it.
    const [draftId, setDraftId] = React.useState<string | null>(null);
    const invoiceId = id ?? draftId;

    const dueDateFor = useCallback(
        (date: string, of: Supplier | null) =>
            addDays(date, of?.payment_days ?? settings?.payment_days ?? 30),
        [settings],
    );

    const fetchSupplier = useCallback(
        async (
            uuid: string,
        ): Promise<{ supplier: Supplier; country: string | null } | null> => {
            const result = await dispatch(getContact({ uuid })).unwrap();
            if (result.kind !== "success") return null;
            const contact = result.data.data;
            return {
                supplier: {
                    id: contact.id,
                    name: contact.name,
                    payment_days: contact.payment_days ?? null,
                    expense_account_id: contact.expense_account_id ?? "",
                },
                country: contact.billing_address?.country_code ?? null,
            };
        },
        [dispatch],
    );

    /** Puts a loaded draft in the form; a final invoice opens read-only. */
    const applyInvoice = useCallback(
        (invoice: PurchaseInvoice): boolean => {
            if (invoice.status !== "draft") {
                navigate(`${PURCHASE_ROUTE}/reszletek/${invoice.id}`, {
                    replace: true,
                });
                return false;
            }
            setIsCreditNote(invoice.kind === "credit_note");
            // The saved value stands, as the server decided or the user set.
            setReverseChargeAuto(null);
            setHeader({
                supplier_id: invoice.supplier_id,
                supplier_number: invoice.supplier_number,
                invoice_date: invoice.invoice_date,
                due_date: invoice.due_date,
                reverse_charge: invoice.reverse_charge,
                notes: invoice.notes ?? "",
                payment_reference: invoice.payment_reference ?? "",
                currency_code: invoice.currency_code ?? "",
                currency_rate:
                    invoice.currency_rate_manual && invoice.currency_rate
                        ? withoutTrailingZeros(invoice.currency_rate)
                        : "",
            });
            setLineTaxes(invoice.lines.map(taxOfLine));
            setLines(
                invoice.lines.length > 0
                    ? invoice.lines.map(purchaseLineFromInvoice)
                    : [emptyPurchaseLine()],
            );
            setSupplier((previous) =>
                previous?.id === invoice.supplier_id
                    ? previous
                    : {
                          id: invoice.supplier_id,
                          name: invoice.supplier_name ?? "",
                          payment_days: null,
                          expense_account_id: "",
                      },
            );
            return true;
        },
        [navigate],
    );

    const loadInvoice = useCallback(
        async (uuid: string): Promise<PurchaseInvoice | null> => {
            const result = await dispatch(get({ uuid })).unwrap();
            if (result.kind !== "success") return null;
            const invoice = result.data.data;
            return applyInvoice(invoice) ? invoice : null;
        },
        [dispatch, applyInvoice],
    );

    useEffect(() => {
        if (id === null) return;
        let active = true;
        dispatch(get({ uuid: id }))
            .unwrap()
            .then(async (result) => {
                if (result.kind !== "success" || !active) return;
                const invoice = result.data.data;
                if (!applyInvoice(invoice)) return;
                const fetched = await fetchSupplier(invoice.supplier_id);
                if (fetched && active) setSupplier(fetched.supplier);
            })
            .catch(() => undefined);
        return () => {
            active = false;
        };
        // Load once per invoice.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [id]);

    const supplierOptions = useMemo(
        () =>
            withMissing(
                suppliers,
                supplier ? [{ value: supplier.id, title: supplier.name }] : [],
            ),
        [suppliers, supplier],
    );
    const taxOptions: SelectOptionList = useMemo(
        () => taxes.map((tax) => ({ value: tax.id, title: taxTitle(tax) })),
        [taxes],
    );
    const taxById = new Map(taxes.map((tax) => [tax.id, tax]));

    const clearErrors = (field?: keyof PurchaseInvoiceError) =>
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

    const setField = <Key extends keyof Header>(
        field: Key,
        value: Header[Key],
    ) => {
        clearErrors(field);
        setHeader((previous) => ({ ...previous, [field]: value }));
    };

    /** Takes the supplier's term, expense account and reverse charge. */
    const chooseSupplier = async (value: string) => {
        setField("supplier_id", value);
        if (value === "") return;
        const fetched = await fetchSupplier(value);
        if (!fetched) return;
        const previousAccount = supplier?.expense_account_id ?? "";
        setSupplier(fetched.supplier);
        setReverseChargeAuto({ country: fetched.country });
        setHeader((previous) => ({
            ...previous,
            due_date: dueDateFor(previous.invoice_date, fetched.supplier),
        }));
        // Lines still on the previous supplier's account follow the new one.
        setLines((previous) =>
            previous.map((line) =>
                line.expense_account_id === "" ||
                line.expense_account_id === previousAccount
                    ? {
                          ...line,
                          expense_account_id:
                              fetched.supplier.expense_account_id,
                      }
                    : line,
            ),
        );
    };

    // The box follows the rule once the EU list and the company are known.
    const shownReverseCharge =
        reverseChargeAuto !== null && countries !== null && companyPack !== null
            ? reverseChargeByDefault(
                  reverseChargeAuto.country,
                  companyPack.country,
                  countries.eu_member_states,
              )
            : null;
    const reverseCharge = shownReverseCharge ?? header.reverse_charge;
    const reverseChargePending =
        reverseChargeAuto !== null && shownReverseCharge === null;

    const changeDate = (value: string) => {
        clearErrors("invoice_date");
        setHeader((previous) => ({
            ...previous,
            invoice_date: value,
            due_date: dueDateFor(value, supplier),
        }));
    };

    const setLineField = <Key extends keyof Omit<PurchaseLineForm, "key">>(
        key: string,
        field: Key,
        value: PurchaseLineForm[Key],
    ) => {
        clearErrors();
        setLines((previous) =>
            previous.map((line) =>
                line.key === key ? { ...line, [field]: value } : line,
            ),
        );
    };

    const addLine = () =>
        setLines((previous) => [
            ...previous,
            emptyPurchaseLine(defaultTaxId, supplier?.expense_account_id ?? ""),
        ]);
    const removeLine = (key: string) =>
        setLines((previous) =>
            previous.length > 1
                ? previous.filter((line) => line.key !== key)
                : previous,
        );

    // Defaults that follow the supplier and the settings until the user
    // fills in a value: due date, VAT rate and expense account.
    const dueDate =
        header.due_date || dueDateFor(header.invoice_date, supplier);
    const effectiveLines = lines.map((line) => ({
        ...line,
        tax_id: line.tax_id || defaultTaxId,
        expense_account_id:
            line.expense_account_id || (supplier?.expense_account_id ?? ""),
    }));
    const filled = effectiveLines.filter((line) => !isBlankPurchaseLine(line));
    const preview = calculatePurchase(
        filled,
        taxes.map((tax) => ({
            id: tax.id,
            rate: tax.is_rate_applicable ? (tax.rate ?? null) : null,
        })),
        reverseCharge,
    );
    const netByKey = new Map(
        filled.map((line, index) => [line.key, preview.lines[index]?.net]),
    );

    const lineError = (key: string): LineErrors | null => {
        const index = submittedKeys.indexOf(key);
        return index >= 0 ? (errors?.line_errors?.[index] ?? null) : null;
    };

    /** Saves the draft; returns its id and version, or null when it failed. */
    const saveDraft = async (): Promise<Saved | null> => {
        setSubmittedKeys(filled.map((line) => line.key));
        const result = await dispatch(
            save({
                input: {
                    id: invoiceId,
                    supplier_id: header.supplier_id,
                    supplier_number: header.supplier_number,
                    invoice_date: header.invoice_date,
                    due_date: dueDate,
                    // Left to the server (by the invoice date) while the
                    // user has not set it.
                    reverse_charge:
                        reverseChargeAuto !== null
                            ? null
                            : header.reverse_charge,
                    notes: header.notes,
                    payment_reference: header.payment_reference,
                    currency_code: header.currency_code,
                    currency_rate: header.currency_rate,
                    lines: toPurchaseInputLines(effectiveLines),
                },
            }),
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
            navigate(`${PURCHASE_ROUTE}/reszletek/${saved.id}`);
        }
    };

    // Makes final exactly the version that was just saved: the server
    // refuses (409) when the draft changed in the meantime.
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
            (await loadInvoice(saved.id))?.updated_at ??
            null;
        if (updatedAt === null) {
            setBusy(false);
            return;
        }
        const result = await dispatch(
            finalize({ id: saved.id, updated_at: updatedAt }),
        ).unwrap();
        setBusy(false);
        // Errors are shown by the thunk with the server's message.
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title: isCreditNote
                        ? t("invoices.credit_note_finalized")
                        : t("purchases.finalized"),
                });
                navigate(`${PURCHASE_ROUTE}/reszletek/${saved.id}`);
            },
            onFieldErrors: setErrors,
        });
        if (result.kind === "http_error" && result.status === 409) {
            // Someone changed the draft: show its current content.
            await loadInvoice(saved.id);
        }
    };

    const numberCell = (
        line: PurchaseLineForm,
        field: "quantity" | "unit_price" | "deductible_percent",
        decimals: number,
        label: string,
    ) => {
        const invalid =
            parseDecimal(line[field], decimals) === null ||
            (field === "deductible_percent" &&
                (parseDecimal(line[field], decimals) ?? 0n) > 10000n);
        const serverError = lineError(line.key)?.[field];
        return (
            <TableCell className="align-top">
                <Input
                    aria-label={label}
                    inputMode="decimal"
                    className="text-right"
                    value={line[field]}
                    onChange={(e) =>
                        setLineField(line.key, field, e.target.value)
                    }
                    aria-invalid={invalid || !!serverError}
                />
                <FieldErrorV2
                    error={invalid ? t("sales.invalid_number") : serverError}
                />
            </TableCell>
        );
    };

    const linesValid = filled.every(
        (line) =>
            line.tax_id !== "" &&
            line.expense_account_id !== "" &&
            (parseDecimal(line.deductible_percent || "100", 2) ?? 10001n) <=
                10000n,
    );
    const canFinalize =
        !busy &&
        preview.valid &&
        filled.length > 0 &&
        header.supplier_id !== "" &&
        header.supplier_number.trim() !== "" &&
        linesValid;

    const totalRow = (label: string, cents: bigint, testId: string) => (
        <TableRow>
            <TableCell>{label}</TableCell>
            <TableCell className="text-right" data-testid={testId}>
                {formatAmount(centsNumber(cents))}
            </TableCell>
        </TableRow>
    );

    return (
        <>
            <AlertDialog open={confirm}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("purchases.finalize_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("purchases.finalize_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handleFinalize}>
                            {t("invoices.finalize")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2">
                        {id
                            ? t("breadcrumb.purchase_invoice.edit")
                            : t("breadcrumb.purchase_invoice.create")}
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
                                data-invalid={!!errors?.supplier_id}
                                className="md:col-span-2"
                            >
                                <FieldLabel htmlFor="supplier_id">
                                    {t("purchases.supplier")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="supplier_id"
                                    options={supplierOptions}
                                    value={header.supplier_id}
                                    onChange={(value) => {
                                        void chooseSupplier(value);
                                    }}
                                    placeholder={t("purchases.choose_supplier")}
                                    invalid={!!errors?.supplier_id}
                                    disabled={isCreditNote}
                                />
                                <FieldErrorV2 error={errors?.supplier_id} />
                            </Field>
                            <Field
                                data-invalid={!!errors?.supplier_number}
                                className="md:col-span-2"
                            >
                                <FieldLabel htmlFor="supplier_number">
                                    {t("purchases.supplier_number")}
                                </FieldLabel>
                                <Input
                                    id="supplier_number"
                                    value={header.supplier_number}
                                    onChange={(e) =>
                                        setField(
                                            "supplier_number",
                                            e.target.value,
                                        )
                                    }
                                    aria-invalid={!!errors?.supplier_number}
                                />
                                <FieldErrorV2 error={errors?.supplier_number} />
                            </Field>
                            <Field data-invalid={!!errors?.invoice_date}>
                                <FieldLabel htmlFor="invoice_date">
                                    {t("sales.invoice_date")}
                                </FieldLabel>
                                <Input
                                    id="invoice_date"
                                    type="date"
                                    value={header.invoice_date}
                                    onChange={(e) => changeDate(e.target.value)}
                                    aria-invalid={!!errors?.invoice_date}
                                />
                                <FieldErrorV2 error={errors?.invoice_date} />
                            </Field>
                            <Field data-invalid={!!errors?.due_date}>
                                <FieldLabel htmlFor="due_date">
                                    {t("sales.due_date")}
                                </FieldLabel>
                                <Input
                                    id="due_date"
                                    type="date"
                                    value={dueDate}
                                    onChange={(e) =>
                                        setField("due_date", e.target.value)
                                    }
                                    aria-invalid={!!errors?.due_date}
                                />
                                <FieldErrorV2 error={errors?.due_date} />
                            </Field>
                            {__OBVIA_CURRENCY__ ? (
                                <DocumentCurrencyFields
                                    date={header.invoice_date}
                                    value={header}
                                    errors={errors ?? undefined}
                                    onChange={(next) => {
                                        clearErrors("currency_code");
                                        clearErrors("currency_rate");
                                        setHeader((previous) => ({
                                            ...previous,
                                            ...next,
                                        }));
                                    }}
                                />
                            ) : null}
                            <Field
                                className="md:col-span-2"
                                data-invalid={!!errors?.reverse_charge}
                            >
                                <div className="flex items-center gap-2">
                                    <Checkbox
                                        id="reverse_charge"
                                        checked={reverseCharge}
                                        disabled={reverseChargePending}
                                        onCheckedChange={(checked) => {
                                            setReverseChargeAuto(null);
                                            setField(
                                                "reverse_charge",
                                                checked === true,
                                            );
                                        }}
                                    />
                                    <FieldLabel htmlFor="reverse_charge">
                                        {t("purchases.reverse_charge")}
                                    </FieldLabel>
                                </div>
                                <FieldDescription>
                                    {t("purchases.reverse_charge_hint")}
                                </FieldDescription>
                                <FieldErrorV2 error={errors?.reverse_charge} />
                            </Field>
                            <Field
                                data-invalid={!!errors?.payment_reference}
                                className="md:col-span-2"
                            >
                                <FieldLabel htmlFor="payment_reference">
                                    {t("purchases.payment_reference")}
                                </FieldLabel>
                                <Input
                                    id="payment_reference"
                                    maxLength={35}
                                    placeholder="+++000/0000/00000+++"
                                    value={header.payment_reference}
                                    onChange={(e) =>
                                        setField(
                                            "payment_reference",
                                            e.target.value,
                                        )
                                    }
                                />
                                <FieldDescription>
                                    {t("purchases.payment_reference_hint")}
                                </FieldDescription>
                                <FieldErrorV2
                                    error={errors?.payment_reference}
                                />
                            </Field>
                            <Field
                                data-invalid={!!errors?.notes}
                                className="md:col-span-4"
                            >
                                <FieldLabel htmlFor="notes">
                                    {t("sales.notes")}
                                </FieldLabel>
                                <Textarea
                                    id="notes"
                                    rows={2}
                                    value={header.notes}
                                    onChange={(e) =>
                                        setField("notes", e.target.value)
                                    }
                                />
                                <FieldErrorV2 error={errors?.notes} />
                            </Field>
                        </FieldGroup>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="min-w-48">
                                        {t("common.description")}
                                    </TableHead>
                                    <TableHead className="w-24 text-right">
                                        {t("common.quantity")}
                                    </TableHead>
                                    <TableHead className="w-32 text-right">
                                        {t("sales.unit_price_excl")}
                                    </TableHead>
                                    <TableHead className="min-w-40">
                                        {t("sales.vat_rate")}
                                    </TableHead>
                                    <TableHead className="w-24 text-right">
                                        {t("purchases.deductible_percent")}
                                    </TableHead>
                                    <TableHead className="min-w-56">
                                        {t("purchases.expense_account")}
                                    </TableHead>
                                    <TableHead className="w-32 text-right">
                                        {t("sales.amount_excl")}
                                    </TableHead>
                                    <TableHead className="w-10" />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {effectiveLines.map((line, index) => {
                                    const net = netByKey.get(line.key);
                                    const errorsOfLine = lineError(line.key);
                                    return (
                                        <TableRow
                                            key={line.key}
                                            data-testid="purchase-line"
                                        >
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
                                            {numberCell(
                                                line,
                                                "quantity",
                                                3,
                                                t("common.quantity"),
                                            )}
                                            {numberCell(
                                                line,
                                                "unit_price",
                                                4,
                                                t("sales.unit_price_excl"),
                                            )}
                                            <TableCell className="align-top">
                                                <OptionSelect
                                                    id={`tax_${index}`}
                                                    aria-label={t(
                                                        "sales.vat_rate",
                                                    )}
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
                                                <FieldErrorV2
                                                    error={errorsOfLine?.tax_id}
                                                />
                                            </TableCell>
                                            {numberCell(
                                                line,
                                                "deductible_percent",
                                                2,
                                                t(
                                                    "purchases.deductible_percent",
                                                ),
                                            )}
                                            <TableCell className="align-top">
                                                <OptionCombobox
                                                    id={`expense_account_${index}`}
                                                    aria-label={t(
                                                        "purchases.expense_account",
                                                    )}
                                                    options={accounts}
                                                    value={
                                                        line.expense_account_id
                                                    }
                                                    onChange={(value) =>
                                                        setLineField(
                                                            line.key,
                                                            "expense_account_id",
                                                            value,
                                                        )
                                                    }
                                                    placeholder={t(
                                                        "purchases.choose_expense_account",
                                                    )}
                                                    invalid={
                                                        !!errorsOfLine?.expense_account_id
                                                    }
                                                />
                                                <FieldErrorV2
                                                    error={
                                                        errorsOfLine?.expense_account_id
                                                    }
                                                />
                                            </TableCell>
                                            <TableCell
                                                className="align-top text-right"
                                                data-testid="line-amount"
                                            >
                                                {net === null ||
                                                net === undefined
                                                    ? ""
                                                    : formatAmount(
                                                          centsNumber(net),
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
                                    {totalRow(
                                        t("sales.total_excl"),
                                        preview.totalNet,
                                        "total-net",
                                    )}
                                    {preview.vat.map((vat) => {
                                        const tax = taxById.get(vat.tax_id);
                                        return (
                                            <TableRow key={vat.tax_id}>
                                                <TableCell className="text-muted-foreground">
                                                    {tax ? taxTitle(tax) : ""}
                                                </TableCell>
                                                <TableCell className="text-right">
                                                    {formatAmount(
                                                        centsNumber(vat.vat),
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        );
                                    })}
                                    {totalRow(
                                        t("purchases.deductible_vat"),
                                        preview.totalDeductible,
                                        "total-deductible",
                                    )}
                                    {totalRow(
                                        t("sales.total_incl"),
                                        preview.total,
                                        "total",
                                    )}
                                    {reverseCharge
                                        ? totalRow(
                                              t("purchases.total_payable"),
                                              preview.payable,
                                              "total-payable",
                                          )
                                        : null}
                                </TableBody>
                            </Table>
                        </div>
                        {reverseCharge ? (
                            <p className="text-sm text-muted-foreground">
                                {t("purchases.reverse_charge_note")}
                            </p>
                        ) : null}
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
                            <Can module="purchase_invoices" action="post">
                                <Button
                                    type="button"
                                    disabled={!canFinalize}
                                    onClick={() => setConfirm(true)}
                                >
                                    {t("sales.save_and_finalize")}
                                </Button>
                            </Can>
                        </div>
                    </form>
                </CardContent>
            </Card>
        </>
    );
}
