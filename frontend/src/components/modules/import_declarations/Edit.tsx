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
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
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
import { apiToCents, formatAmount, formatAmountInput } from "@/lib/amount";
import { encode_url_encoded_get_query } from "@/lib/get_query";
import type { SelectOptionList } from "@/lib/interface";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import { list as listPurchases } from "@/components/modules/purchases/lib/slice";
import { PURCHASE_ROUTE } from "@/components/modules/purchases/lib/route";
import { getSettings } from "@/components/modules/sales/lib/slice";
import { Can } from "@/components/modules/access/Can";
import type {
    ImportDeclaration,
    ImportDeclarationError,
    LinkedPurchase,
} from "./lib/schemas";
import { amountToApi, defaultBase } from "./lib/form";
import { finalize, get, remove, save } from "./lib/slice";
import { IMPORT_ROUTE } from "./lib/route";

interface FormState {
    document_number: string;
    declaration_date: string;
    supplier_id: string;
    paid_to_id: string;
    /** null: not touched, the company's setting applies. */
    deferred: boolean | null;
    customs_value: string;
    duties: string;
    other_costs: string;
    vat_base: string;
    vat_amount: string;
    notes: string;
}

const EMPTY: FormState = {
    document_number: "",
    declaration_date: today(),
    supplier_id: "",
    paid_to_id: "",
    deferred: null,
    customs_value: "",
    duties: "",
    other_costs: "",
    vat_base: "",
    vat_amount: "",
    notes: "",
};

function toForm(d: ImportDeclaration): FormState {
    const amount = (v: string) => formatAmountInput(apiToCents(v));
    return {
        document_number: d.document_number,
        declaration_date: d.declaration_date,
        supplier_id: d.supplier_id ?? "",
        paid_to_id: d.paid_to_id ?? "",
        deferred: d.deferred,
        customs_value: amount(d.customs_value),
        duties: amount(d.duties),
        other_costs: amount(d.other_costs),
        vat_base: amount(d.vat_base),
        vat_amount: amount(d.vat_amount),
        notes: d.notes ?? "",
    };
}

/** A customs declaration: typed in as a draft, read-only once final. */
export default function EditPage() {
    // A new page per declaration: nothing of the previous one stays.
    const id = useParams()["id"] ?? "new";
    return <Edit key={id} />;
}

function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const [searchParams] = useSearchParams();
    const [form, setForm] = React.useState<FormState>(EMPTY);
    const [loaded, setLoaded] = React.useState<ImportDeclaration | null>(null);
    const [links, setLinks] = React.useState<LinkedPurchase[]>([]);
    const [errors, setErrors] = React.useState<ImportDeclarationError | null>(
        null,
    );
    const [deferralDefault, setDeferralDefault] = React.useState(false);
    const [purchaseOptions, setPurchaseOptions] = React.useState<
        LinkedPurchase[]
    >([]);
    const [choice, setChoice] = React.useState("");
    const [busy, setBusy] = React.useState(false);
    const [confirm, setConfirm] = React.useState(false);
    const final = loaded?.status === "final";
    const contacts = useSelectOptions(
        useCallback(
            () => dispatch(selectContacts({ role: "supplier" })).unwrap(),
            [dispatch],
        ),
    );

    const set = <K extends keyof FormState>(key: K, value: FormState[K]) => {
        setForm((previous) => ({ ...previous, [key]: value }));
        setErrors((previous) =>
            previous ? { ...previous, [key]: null } : null,
        );
    };

    const load = useCallback(
        async (uuid: string) => {
            const result = await dispatch(get({ uuid })).unwrap();
            handleApiResult(result, {
                onSuccess: ({ data }) => {
                    setLoaded(data);
                    setForm(toForm(data));
                    setLinks(data.purchase_invoices);
                },
            });
        },
        [dispatch],
    );

    useEffect(() => {
        if (id) void load(id);
    }, [id, load]);

    useEffect(() => {
        dispatch(getSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setDeferralDefault(data.import_vat_deferral === true),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    // The purchase invoices to link: of the chosen supplier, newest first.
    useEffect(() => {
        const query = encode_url_encoded_get_query({
            ordering: { order_by: "invoice_date", order: "desc" },
            paging: { page: 1, limit: 100 },
            filtering: form.supplier_id
                ? { filter_by: "supplier_id", value: form.supplier_id }
                : { filter_by: null, value: null },
        });
        dispatch(listPurchases({ query }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        const options = data
                            // Final invoices of the declaration's supplier
                            // (the server checks the same).
                            .filter(
                                (p) =>
                                    p.kind === "invoice" &&
                                    p.status === "final" &&
                                    p.supplier_id === form.supplier_id,
                            )
                            .map((p) => ({
                                id: p.id,
                                display_number: p.display_number ?? null,
                                supplier_name: p.supplier_name ?? null,
                                supplier_number: p.supplier_number,
                                invoice_date: p.invoice_date,
                                total_net: p.total_net,
                            }));
                        setPurchaseOptions(options);
                        // Opened from a purchase invoice: linked at once.
                        const from = searchParams.get("purchase_invoice_id");
                        const found = options.find((o) => o.id === from);
                        if (!id && found) {
                            setLinks((previous) =>
                                previous.some((l) => l.id === found.id)
                                    ? previous
                                    : [...previous, found],
                            );
                        }
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, form.supplier_id, id, searchParams]);

    const purchaseLabel = (p: LinkedPurchase) =>
        [
            p.display_number ?? t("imports.draft_invoice"),
            p.supplier_name ?? "",
            p.supplier_number ?? "",
            p.invoice_date ? formatDate(p.invoice_date) : "",
        ]
            .filter((part) => part !== "")
            .join(" · ");

    const options: SelectOptionList = useMemo(
        () =>
            purchaseOptions
                .filter((p) => !links.some((l) => l.id === p.id))
                .map((p) => ({ value: p.id, title: purchaseLabel(p) })),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [purchaseOptions, links],
    );

    const deferred = form.deferred ?? deferralDefault;
    const base = defaultBase(form);

    const saveDraft = async (): Promise<ImportDeclaration | null> => {
        const result = await dispatch(
            save({
                input: {
                    id: loaded?.id ?? null,
                    updated_at: loaded?.updated_at ?? null,
                    document_number: form.document_number,
                    declaration_date: form.declaration_date,
                    supplier_id: form.supplier_id,
                    paid_to_id: deferred ? "" : form.paid_to_id,
                    deferred: form.deferred,
                    customs_value: amountToApi(form.customs_value),
                    duties: amountToApi(form.duties),
                    other_costs: amountToApi(form.other_costs),
                    vat_base: amountToApi(form.vat_base),
                    vat_amount: amountToApi(form.vat_amount),
                    notes: form.notes,
                    purchase_invoice_ids: links.map((l) => l.id),
                },
            }),
        ).unwrap();
        let saved: ImportDeclaration | null = null;
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                saved = data;
            },
            onFieldErrors: setErrors,
        });
        return saved;
    };

    const handleSave = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setBusy(true);
        const saved = await saveDraft();
        setBusy(false);
        if (saved === null) return;
        toast.add({ type: "success", title: t("common.saved") });
        const target = saved as ImportDeclaration;
        setLoaded(target);
        navigate(`${IMPORT_ROUTE}/reszletek/${target.id}`);
    };

    // Makes final exactly the version that was just saved.
    const handleFinalize = async () => {
        setConfirm(false);
        setBusy(true);
        const saved = await saveDraft();
        if (saved === null) {
            setBusy(false);
            return;
        }
        const draft = saved as ImportDeclaration;
        const result = await dispatch(
            finalize({ id: draft.id, updated_at: draft.updated_at }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({ type: "success", title: t("imports.finalized") });
                setLoaded(data);
                setForm(toForm(data));
                setLinks(data.purchase_invoices);
                navigate(`${IMPORT_ROUTE}/reszletek/${data.id}`);
            },
            onFieldErrors: setErrors,
        });
    };

    const handleDelete = async () => {
        if (!loaded) return;
        const result = await dispatch(remove({ uuid: loaded.id })).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("imports.deleted") });
                navigate(`${IMPORT_ROUTE}/lista`);
            },
        });
    };

    const amountField = (
        key:
            | "customs_value"
            | "duties"
            | "other_costs"
            | "vat_base"
            | "vat_amount",
        label: string,
        hint?: string,
        placeholder?: string,
    ) => (
        <Field data-invalid={!!errors?.[key]}>
            <FieldLabel htmlFor={key}>{label}</FieldLabel>
            <Input
                id={key}
                inputMode="decimal"
                className="text-right"
                value={form[key]}
                placeholder={placeholder}
                disabled={final}
                onChange={(e) => set(key, e.target.value)}
                aria-invalid={!!errors?.[key]}
            />
            {hint ? <FieldDescription>{hint}</FieldDescription> : null}
            <FieldErrorV2 error={errors?.[key]} />
        </Field>
    );

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {loaded
                        ? `${t("imports.title")} ${loaded.document_number}`
                        : t("imports.new")}
                </CardTitle>
            </CardHeader>
            <CardContent>
                <form onSubmit={(e) => void handleSave(e)}>
                    <p className="text-muted-foreground mb-4 text-sm">
                        {t("imports.intro")}
                    </p>
                    {final ? (
                        <p className="mb-4 text-sm" data-testid="import-final">
                            {t("imports.status_final")}
                            {loaded?.journal_entry_display_number
                                ? ` · ${t("imports.entry")} ${loaded.journal_entry_display_number}`
                                : ""}
                            {loaded?.booking_date &&
                            loaded.booking_date !== loaded.declaration_date
                                ? ` · ${t("purchases.booked_on")} ${formatDate(loaded.booking_date)}`
                                : ""}
                        </p>
                    ) : null}
                    <FieldGroup className="grid gap-4 md:grid-cols-2">
                        <Field data-invalid={!!errors?.document_number}>
                            <FieldLabel htmlFor="document_number">
                                {t("imports.document_number")}
                            </FieldLabel>
                            <Input
                                id="document_number"
                                value={form.document_number}
                                disabled={final}
                                onChange={(e) =>
                                    set("document_number", e.target.value)
                                }
                                aria-invalid={!!errors?.document_number}
                            />
                            <FieldDescription>
                                {t("imports.document_number_hint")}
                            </FieldDescription>
                            <FieldErrorV2 error={errors?.document_number} />
                        </Field>
                        <Field data-invalid={!!errors?.declaration_date}>
                            <FieldLabel htmlFor="declaration_date">
                                {t("imports.declaration_date")}
                            </FieldLabel>
                            <Input
                                id="declaration_date"
                                type="date"
                                value={form.declaration_date}
                                disabled={final}
                                onChange={(e) =>
                                    set("declaration_date", e.target.value)
                                }
                                aria-invalid={!!errors?.declaration_date}
                            />
                            <FieldErrorV2 error={errors?.declaration_date} />
                        </Field>
                        <Field data-invalid={!!errors?.supplier_id}>
                            <FieldLabel htmlFor="supplier_id">
                                {t("imports.supplier")}
                            </FieldLabel>
                            <OptionCombobox
                                id="supplier_id"
                                options={contacts}
                                value={form.supplier_id}
                                onChange={(value) => set("supplier_id", value)}
                                placeholder={t("purchases.choose_supplier")}
                                disabled={final}
                            />
                            <FieldErrorV2 error={errors?.supplier_id} />
                        </Field>
                        <Field orientation="horizontal">
                            <Checkbox
                                id="deferred"
                                checked={deferred}
                                disabled={final}
                                onCheckedChange={(checked) =>
                                    set("deferred", checked === true)
                                }
                            />
                            <FieldLabel htmlFor="deferred">
                                {t("imports.deferred")}
                            </FieldLabel>
                        </Field>
                        <FieldDescription className="md:col-span-2">
                            {deferred
                                ? t("imports.deferred_hint")
                                : t("imports.paid_hint")}
                        </FieldDescription>
                        {deferred ? null : (
                            <Field data-invalid={!!errors?.paid_to_id}>
                                <FieldLabel htmlFor="paid_to_id">
                                    {t("imports.paid_to")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="paid_to_id"
                                    options={contacts}
                                    value={form.paid_to_id}
                                    onChange={(value) =>
                                        set("paid_to_id", value)
                                    }
                                    placeholder={t("imports.choose_paid_to")}
                                    disabled={final}
                                />
                                <FieldErrorV2 error={errors?.paid_to_id} />
                            </Field>
                        )}
                    </FieldGroup>
                    <FieldGroup className="mt-6 grid gap-4 md:grid-cols-3">
                        {amountField(
                            "customs_value",
                            t("imports.customs_value"),
                        )}
                        {amountField("duties", t("imports.duties"))}
                        {amountField(
                            "other_costs",
                            t("imports.other_costs"),
                            t("imports.other_costs_hint"),
                        )}
                        {amountField(
                            "vat_base",
                            t("imports.vat_base"),
                            t("imports.vat_base_hint"),
                            base === null ? undefined : formatAmount(base),
                        )}
                        {amountField(
                            "vat_amount",
                            t("imports.vat_amount"),
                            t("imports.vat_amount_hint"),
                        )}
                    </FieldGroup>
                    <div className="mt-6">
                        <h3 className="mb-2 font-medium">
                            {t("imports.purchase_invoices")}
                        </h3>
                        <FieldDescription className="mb-2">
                            {t("imports.purchase_invoices_hint")}
                        </FieldDescription>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("nav.purchase_invoices")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("imports.total_net")}
                                    </TableHead>
                                    <TableHead />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {links.map((link) => (
                                    <TableRow
                                        key={link.id}
                                        data-testid="import-link"
                                    >
                                        <TableCell>
                                            <Link
                                                className="underline"
                                                to={`${PURCHASE_ROUTE}/reszletek/${link.id}`}
                                            >
                                                {purchaseLabel(link)}
                                            </Link>
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(link.total_net)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {final ? null : (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    aria-label={t(
                                                        "common.delete",
                                                    )}
                                                    onClick={() =>
                                                        setLinks((previous) =>
                                                            previous.filter(
                                                                (l) =>
                                                                    l.id !==
                                                                    link.id,
                                                            ),
                                                        )
                                                    }
                                                >
                                                    <Trash />
                                                </Button>
                                            )}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                        {final ? null : (
                            <div className="mt-2 flex gap-2">
                                <div className="grow">
                                    <OptionCombobox
                                        id="purchase_invoice_choice"
                                        aria-label={t("imports.add_invoice")}
                                        options={options}
                                        value={choice}
                                        onChange={setChoice}
                                        placeholder={t(
                                            "imports.choose_invoice",
                                        )}
                                    />
                                </div>
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={choice === ""}
                                    onClick={() => {
                                        const found = purchaseOptions.find(
                                            (p) => p.id === choice,
                                        );
                                        if (found) setLinks([...links, found]);
                                        setChoice("");
                                    }}
                                >
                                    {t("imports.add_invoice")}
                                </Button>
                            </div>
                        )}
                        <FieldErrorV2 error={errors?.purchase_invoice_ids} />
                    </div>
                    <Field className="mt-6">
                        <FieldLabel htmlFor="notes">
                            {t("imports.notes")}
                        </FieldLabel>
                        <Textarea
                            id="notes"
                            value={form.notes}
                            disabled={final}
                            onChange={(e) => set("notes", e.target.value)}
                        />
                    </Field>
                    {final ? null : (
                        <div className="mt-6 flex flex-wrap gap-2">
                            <Can module="purchase_invoices" action="update">
                                <Button type="submit" disabled={busy}>
                                    {t("common.save")}
                                </Button>
                            </Can>
                            <Can module="purchase_invoices" action="post">
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => setConfirm(true)}
                                >
                                    {t("imports.finalize")}
                                </Button>
                            </Can>
                            {loaded ? (
                                <Can module="purchase_invoices" action="delete">
                                    <Button
                                        type="button"
                                        variant="destructive"
                                        disabled={busy}
                                        onClick={() => void handleDelete()}
                                    >
                                        {t("common.delete")}
                                    </Button>
                                </Can>
                            ) : null}
                        </div>
                    )}
                </form>
                <AlertDialog open={confirm} onOpenChange={setConfirm}>
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                {t("imports.finalize")}
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {deferred
                                    ? t("imports.finalize_deferred")
                                    : t("imports.finalize_paid")}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>
                                {t("common.cancel")}
                            </AlertDialogCancel>
                            <AlertDialogAction
                                onClick={() => void handleFinalize()}
                            >
                                {t("imports.finalize")}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                </AlertDialog>
            </CardContent>
        </Card>
    );
}
