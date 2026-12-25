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
import { Alert, AlertDescription } from "@/components/ui/alert";
import { PeppolReceivedBadge } from "@/components/modules/peppol/PeppolStatus";
import React, { useCallback, useEffect } from "react";
import ImportsOfPurchase from "@/components/modules/import_declarations/OfPurchase";
import { Link, useNavigate, useParams } from "react-router";
import { FileText, Trash, Upload } from "lucide-react";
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
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useAuth } from "@/hooks/use_auth";
import { currentLocale } from "@/i18n";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { formatDateLocal, openPopup } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import {
    DocumentStatus,
    KindBadge,
} from "@/components/modules/sales/DocumentStatus";
import { formatPrice, parseDecimal } from "@/components/modules/sales/lib/calc";
import {
    PaymentStatusBadge,
    PaymentsTable,
} from "@/components/modules/bank_statements/PaymentStatus";
import type { Attachment, PurchaseInvoice } from "./lib/schemas";
import { PURCHASE_ROUTE } from "./lib/route";
import {
    credit,
    finalize,
    get,
    getAttachment,
    remove,
    removeAttachment,
    uploadAttachment,
} from "./lib/slice";
import { AppOn, Can } from "@/components/modules/access/Can";
import { PayButton } from "@/components/modules/payments/PayButton";
import { useCan } from "@/components/modules/access/lib/use_access";
import { BillMatch } from "@/components/modules/purchase_orders/BillMatch";

/** The largest attachment the server accepts. */
export const MAX_ATTACHMENT_BYTES = 10 * 1024 * 1024;
const ACCEPTED_FILES = "application/pdf,image/*";

function numberText(value: string | null | undefined): string {
    return value ? Number(value).toLocaleString(currentLocale()) : "";
}

/** The supplier's files of a purchase invoice: open, and while draft add or remove. */
function Attachments({
    invoice,
    onChange,
}: {
    invoice: PurchaseInvoice;
    onChange: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const input = React.useRef<HTMLInputElement>(null);
    const [busy, setBusy] = React.useState(false);
    // Attachments change only on a draft, with update on purchase invoices.
    const canUpdate = useCan("purchase_invoices", "update");
    const draft = invoice.status === "draft" && canUpdate;
    const attachments = invoice.attachments ?? [];

    const open = async (attachment: Attachment) => {
        const handler = openPopup();
        if (!handler) return;
        const result = await dispatch(
            getAttachment({ uuid: attachment.id }),
        ).unwrap();
        if (result.kind !== "success") {
            handler.close();
            return;
        }
        const url = URL.createObjectURL(result.data);
        handler.location.href = url;
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
    };

    const upload = async (files: FileList | null) => {
        const chosen = Array.from(files ?? []);
        if (input.current) input.current.value = "";
        if (chosen.length === 0) return;
        setBusy(true);
        let uploaded = false;
        for (const file of chosen) {
            if (file.size > MAX_ATTACHMENT_BYTES) {
                toast.add({
                    type: "error",
                    title: `${file.name}: ${t("purchases.attachment_too_large")}`,
                });
                continue;
            }
            const result = await dispatch(
                uploadAttachment({ purchaseInvoiceId: invoice.id, file }),
            ).unwrap();
            if (result.kind === "success") uploaded = true;
        }
        setBusy(false);
        if (uploaded) {
            toast.add({
                type: "success",
                title: t("purchases.attachment_uploaded"),
            });
            onChange();
        }
    };

    const handleRemove = async (attachment: Attachment) => {
        const result = await dispatch(
            removeAttachment({ uuid: attachment.id }),
        ).unwrap();
        if (result.kind === "success") onChange();
    };

    return (
        <section className="space-y-2" data-testid="attachments">
            <h3 className="font-medium">{t("purchases.attachments")}</h3>
            {attachments.length === 0 ? (
                <p className="text-sm text-muted-foreground">
                    {t("purchases.no_attachments")}
                </p>
            ) : (
                <ul className="space-y-1">
                    {attachments.map((attachment) => (
                        <li
                            key={attachment.id}
                            className="flex items-center gap-2"
                        >
                            <Button
                                variant="link"
                                className="h-auto p-0"
                                onClick={() => {
                                    void open(attachment);
                                }}
                            >
                                <FileText /> {attachment.file_name}
                            </Button>
                            {draft ? (
                                <Can module="purchase_invoices" action="update">
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        onClick={() => {
                                            void handleRemove(attachment);
                                        }}
                                    >
                                        <Trash />
                                        <span className="sr-only">
                                            {t("purchases.attachment_remove")}
                                        </span>
                                    </Button>
                                </Can>
                            ) : null}
                        </li>
                    ))}
                </ul>
            )}
            {draft ? (
                <div className="flex items-center gap-3">
                    <input
                        ref={input}
                        type="file"
                        multiple
                        accept={ACCEPTED_FILES}
                        className="hidden"
                        data-testid="attachment-input"
                        onChange={(e) => {
                            void upload(e.target.files);
                        }}
                    />
                    <Can module="purchase_invoices" action="update">
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={() => input.current?.click()}
                        >
                            <Upload /> {t("purchases.attachment_upload")}
                        </Button>
                    </Can>
                    <span className="text-sm text-muted-foreground">
                        {t("purchases.attachment_hint")}
                    </span>
                </div>
            ) : null}
        </section>
    );
}

/** A purchase invoice or purchase credit note as entered. */
export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const { claims } = useAuth();
    const id = useParams()["id"];
    const [data, setData] = React.useState<PurchaseInvoice | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [creditOpen, setCreditOpen] = React.useState(false);
    const [creditNumber, setCreditNumber] = React.useState("");
    const [creditError, setCreditError] = React.useState<string | null>(null);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(get({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setData(data) });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const draft = data.status === "draft";

    const handleFinalize = async () => {
        setConfirm(false);
        const result = await dispatch(
            finalize({ id: data.id, updated_at: data.updated_at ?? "" }),
        ).unwrap();
        if (result.kind === "success") {
            toast.add({
                type: "success",
                title:
                    data.kind === "credit_note"
                        ? t("invoices.credit_note_finalized")
                        : t("purchases.finalized"),
            });
        }
        // Errors (409 changed, 422 not possible) are shown by the thunk;
        // reloading shows the current content.
        if (result.kind !== "aborted") void load();
    };

    const handleCredit = async () => {
        const result = await dispatch(
            credit({ id: data.id, supplier_number: creditNumber }),
        ).unwrap();
        handleApiResult(result, {
            onFieldErrors: (fields) =>
                setCreditError(fields.supplier_number ?? null),
            onSuccess: ({ data: created }) => {
                setCreditOpen(false);
                toast.add({ type: "success", title: t("purchases.credited") });
                navigate(`${PURCHASE_ROUTE}/modositas/${created.id}`);
            },
        });
    };

    const handleDelete = async () => {
        const result = await dispatch(remove({ uuid: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate(`${PURCHASE_ROUTE}/lista`),
        });
    };

    const info: [string, React.ReactNode][] = [
        [
            t("purchases.own_number"),
            data.display_number ?? t("sales.draft_number"),
        ],
        [
            t("common.status"),
            <span className="flex gap-2">
                <DocumentStatus status={data.status} />
                <KindBadge kind={data.kind} />
                <PeppolReceivedBadge received={data.peppol_received} />
            </span>,
        ],
        [
            t("purchases.supplier"),
            <Link
                className="underline"
                to={`/vevo/reszletek/${data.supplier_id}`}
            >
                {data.supplier_name ?? ""}
            </Link>,
        ],
        [t("purchases.supplier_number"), data.supplier_number],
        [t("sales.invoice_date"), formatDate(data.invoice_date)],
        [t("sales.due_date"), formatDate(data.due_date)],
    ];
    // Dated in a closed VAT period: booked on the first open day.
    if (data.booking_date && data.booking_date !== data.invoice_date)
        info.push([
            t("purchases.booked_on"),
            <span data-testid="booked-on">
                {formatDate(data.booking_date)}{" "}
                <span className="text-sm text-muted-foreground">
                    {t("purchases.booked_on_note")}
                </span>
            </span>,
        ]);
    if (data.payment_status)
        info.push([
            t("bank.payment_status"),
            <span className="flex gap-2">
                <PaymentStatusBadge status={data.payment_status} />
                {data.open_amount
                    ? `${t("bank.open_amount")}: ${formatAmount(data.open_amount)}`
                    : null}
            </span>,
        ]);
    if (data.reverse_charge)
        info.push([
            t("purchases.reverse_charge"),
            t("purchases.reverse_charge_note"),
        ]);
    if (data.journal_entry_id)
        info.push([
            t("sales.journal_entry"),
            <Link
                className="underline font-mono"
                to={`/konyveles/reszletek/${data.journal_entry_id}`}
            >
                {data.journal_entry_display_number ?? t("common.details")}
            </Link>,
        ]);
    if (data.credited_invoice_id)
        info.push([
            t("purchases.credited_invoice"),
            <Link
                className="underline font-mono"
                to={`${PURCHASE_ROUTE}/reszletek/${data.credited_invoice_id}`}
            >
                {data.credited_invoice_display_number ?? t("common.details")}
            </Link>,
        ]);
    if (data.payment_reference)
        info.push([t("purchases.payment_reference"), data.payment_reference]);
    if (data.notes) info.push([t("sales.notes"), data.notes]);
    info.push([t("common.created_by"), data.created_by ?? ""]);
    info.push([
        t("common.created_at"),
        formatDateLocal(data.created_at ?? "", claims?.tz),
    ]);

    return (
        <>
            <AlertDialog open={creditOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("purchases.credit_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("purchases.credit_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <Input
                        aria-label={t("purchases.credit_supplier_number")}
                        placeholder={t("purchases.credit_supplier_number")}
                        value={creditNumber}
                        onChange={(e) => {
                            setCreditNumber(e.target.value);
                            setCreditError(null);
                        }}
                        aria-invalid={creditError !== null}
                    />
                    <FieldErrorV2 error={creditError} />
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setCreditOpen(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <Button
                            onClick={() => void handleCredit()}
                            disabled={creditNumber.trim() === ""}
                        >
                            {t("purchases.credit_create")}
                        </Button>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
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
                    <CardTitle>
                        {t("breadcrumb.purchase_invoice.view")}
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    {data.peppol_total_difference ? (
                        <Alert
                            variant="destructive"
                            data-testid="peppol-difference"
                        >
                            <AlertDescription>
                                {t("peppol.total_difference", {
                                    amount: formatAmount(
                                        data.peppol_total_difference,
                                    ),
                                })}
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    <Table>
                        <TableBody>
                            {info.map(([label, value]) => (
                                <TableRow key={label}>
                                    <TableCell className="w-56">
                                        {label}
                                    </TableCell>
                                    <TableCell>{value}</TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead className="text-right">
                                    {t("common.quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.unit_price_excl")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.vat_rate")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("purchases.deductible_percent")}
                                </TableHead>
                                <TableHead>
                                    {t("purchases.expense_account")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.amount_excl")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.lines.map((line) => (
                                <TableRow key={line.id} data-testid="view-line">
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell className="text-right">
                                        {numberText(line.quantity)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatPrice(
                                            parseDecimal(line.unit_price, 4) ??
                                                0n,
                                            currentLocale(),
                                        )}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {line.vat_rate
                                            ? `${numberText(line.vat_rate)} %`
                                            : "–"}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {`${numberText(line.deductible_percent)} %`}
                                    </TableCell>
                                    <TableCell>
                                        {line.expense_account ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(line.net)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    <div className="flex flex-wrap justify-between gap-6">
                        <Table className="w-auto">
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("sales.vat_breakdown")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("sales.base")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("sales.total_vat")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("purchases.deductible_vat")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {(data.vat_breakdown ?? []).map((vat) => (
                                    <TableRow key={vat.tax_id}>
                                        <TableCell>
                                            {vat.description ??
                                                `${numberText(vat.rate)} %`}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(vat.base)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(vat.vat)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(vat.deductible_vat)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                        <Table className="w-auto min-w-72">
                            <TableBody>
                                <TableRow>
                                    <TableCell>
                                        {t("sales.total_excl")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(data.total_net)}
                                    </TableCell>
                                </TableRow>
                                <TableRow>
                                    <TableCell>
                                        {t("sales.total_vat")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(data.total_vat)}
                                    </TableCell>
                                </TableRow>
                                <TableRow>
                                    <TableCell>
                                        {t("purchases.deductible_vat")}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(
                                            data.total_deductible_vat,
                                        )}
                                    </TableCell>
                                </TableRow>
                                <TableRow className="font-semibold">
                                    <TableCell>
                                        {t("sales.total_incl")}
                                    </TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="view-total"
                                    >
                                        {formatAmount(data.total)}
                                    </TableCell>
                                </TableRow>
                                {data.reverse_charge ? (
                                    <TableRow className="font-semibold">
                                        <TableCell>
                                            {t("purchases.total_payable")}
                                        </TableCell>
                                        <TableCell
                                            className="text-right"
                                            data-testid="view-payable"
                                        >
                                            {formatAmount(data.total_net)}
                                        </TableCell>
                                    </TableRow>
                                ) : null}
                            </TableBody>
                        </Table>
                    </div>
                    <Attachments
                        invoice={data}
                        onChange={() => {
                            void load();
                        }}
                    />
                    <PaymentsTable payments={data.payments} />
                    <div className="flex flex-wrap justify-end gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        {draft ? (
                            <>
                                <Can module="purchase_invoices" action="delete">
                                    <Button
                                        variant="outline"
                                        onClick={handleDelete}
                                    >
                                        {t("common.delete")}
                                    </Button>
                                </Can>
                                <Can module="purchase_invoices" action="update">
                                    <Button variant="outline" asChild>
                                        <Link
                                            to={`${PURCHASE_ROUTE}/modositas/${data.id}`}
                                        >
                                            {t("common.edit")}
                                        </Link>
                                    </Button>
                                </Can>
                                <Can module="purchase_invoices" action="post">
                                    <Button onClick={() => setConfirm(true)}>
                                        {t("invoices.finalize")}
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                        {data.status === "final" && data.kind === "invoice" ? (
                            <PayButton
                                supplierId={data.supplier_id}
                                documentId={data.id}
                                onPaid={() => {
                                    void load();
                                }}
                            />
                        ) : null}
                        {data.status === "final" && data.kind === "invoice" ? (
                            <Can module="purchase_invoices" action="create">
                                <Button
                                    variant="outline"
                                    onClick={() => setCreditOpen(true)}
                                >
                                    {t("invoices.credit")}
                                </Button>
                            </Can>
                        ) : null}
                    </div>
                    {__OBVIA_PURCHASE_ORDERS__ ? (
                        <AppOn app="purchase_orders">
                            <BillMatch
                                invoiceId={data.id}
                                supplierId={data.supplier_id}
                                draft={data.status === "draft"}
                                isInvoice={data.kind === "invoice"}
                            />
                        </AppOn>
                    ) : null}
                    {data.kind === "invoice" ? (
                        <AppOn app="vat_regimes">
                            <ImportsOfPurchase
                                purchaseInvoiceId={data.id}
                                deductibleVat={[
                                    data.total_deductible_vat,
                                    ...(data.vat_breakdown ?? []).map(
                                        (v) => v.deductible_vat,
                                    ),
                                ]}
                            />
                        </AppOn>
                    ) : null}
                </CardContent>
            </Card>
        </>
    );
}
