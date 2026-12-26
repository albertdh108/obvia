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
import { Link, useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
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
import { DocumentCurrencySummary } from "@/components/modules/currency/DocumentCurrencySummary";
import { formatDateLocal } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import {
    calculate,
    centsNumber,
    formatPrice,
    inclVatCents,
    parseDecimal,
} from "./lib/calc";
import type { DocumentLine } from "./lib/schemas";
import type { Invoice, Quote } from "./lib/schemas";
import type { DocumentKind } from "./lib/service";
import {
    confirmQuote,
    creditInvoice,
    deleteDocument,
    finalizeDocument,
    getCustomer,
    getInvoice,
    getQuote,
    quoteToInvoice,
    setQuoteStatus,
} from "./lib/slice";
import { DOCUMENT_ROUTE } from "./document_helpers";
import { useCan } from "@/components/modules/access/lib/use_access";
import { FinalizeDialog } from "./FinalizeDialog";
import {
    PeppolErrors,
    PeppolStatusBadge,
} from "@/components/modules/peppol/PeppolStatus";
import {
    downloadXml,
    refreshPeppol,
    sendPeppol as sendViaPeppol,
} from "@/components/modules/peppol/lib/slice";
import { DocumentStatus, KindBadge } from "./DocumentStatus";
import {
    PaymentStatusBadge,
    PaymentsTable,
} from "@/components/modules/bank_statements/PaymentStatus";
import { openDocumentPdf } from "./print";
import { SendDialog } from "./SendDialog";
import { Can } from "@/components/modules/access/Can";

type Document = Quote | Invoice;

function isInvoice(document: Document): document is Invoice {
    return "invoice_date" in document;
}

export function DocumentView({
    kind,
}: {
    kind: Exclude<DocumentKind, "order">;
}) {
    const { t } = useTranslation();
    // Links into the accounting only for who may open it (decision 26).
    const seesJournal = useCan("journal_entries", "view");
    const seesOrders = useCan("sales_orders", "view");
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const { claims } = useAuth();
    const id = useParams()["id"];
    const route = DOCUMENT_ROUTE[kind];
    const [data, setData] = React.useState<Document | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [sendOpen, setSendOpen] = React.useState(false);
    const [sendKey, setSendKey] = React.useState(0);
    const [sendTo, setSendTo] = React.useState("");

    const load = useCallback(async (): Promise<Document | null> => {
        if (typeof id !== "string") return null;
        let loaded: Document | null = null;
        const keep = ({ data }: { data: Document }) => {
            loaded = data;
            setData(data);
        };
        if (kind === "quote") {
            const result = await dispatch(getQuote({ uuid: id })).unwrap();
            handleApiResult(result, { onSuccess: keep });
        } else {
            const result = await dispatch(getInvoice({ uuid: id })).unwrap();
            handleApiResult(result, { onSuccess: keep });
        }
        return loaded;
    }, [dispatch, id, kind]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const draft = data.status === "draft";
    const invoice = isInvoice(data) ? data : null;
    const quote = isInvoice(data) ? null : (data as Quote);
    const isPrivate = data.customer_type === "natural";

    // Per-line amounts including VAT for private customers, with the same
    // rules as the server (the totals below are the server's).
    const preview = calculate(
        data.lines.map((line) => ({
            quantity: line.quantity,
            unit_price: line.unit_price,
            discount_type:
                line.discount_type === "percent" ||
                line.discount_type === "amount"
                    ? line.discount_type
                    : "none",
            discount_value: line.discount_value,
            tax_id: line.tax_id,
        })),
        data.lines.map((line) => ({
            id: line.tax_id,
            rate: line.vat_rate ?? null,
        })),
    );

    const handleFinalize = async (sendPeppol?: boolean) => {
        setConfirm(false);
        const result = await dispatch(
            finalizeDocument({
                kind,
                id: data.id,
                updated_at: data.updated_at,
                send_peppol: sendPeppol,
            }),
        ).unwrap();
        if (result.kind === "success") {
            toast.add({
                type: "success",
                title:
                    kind === "quote"
                        ? t("quotes.issued")
                        : "kind" in data && data.kind === "credit_note"
                          ? t("invoices.credit_note_finalized")
                          : t("invoices.finalized"),
            });
        }
        // Errors (409 changed, 422 not possible) are shown by the thunk;
        // reloading shows the current content.
        if (result.kind !== "aborted") void load();
    };

    const handleSendPeppol = async () => {
        const result = await dispatch(
            sendViaPeppol({ invoice_id: data.id }),
        ).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("peppol.sent_toast") });
        if (result.kind !== "aborted") void load();
    };

    const handleRefreshPeppol = async () => {
        const result = await dispatch(refreshPeppol({})).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("peppol.refreshed") });
        if (result.kind !== "aborted") void load();
    };

    // The UBL as sent, saved as a file.
    const handleDownloadUbl = async (documentId: string) => {
        const result = await dispatch(downloadXml({ id: documentId })).unwrap();
        if (result.kind !== "success") return;
        const url = URL.createObjectURL(result.data);
        const link = document.createElement("a");
        link.href = url;
        link.download = `${data.display_number ?? data.id}.xml`.replaceAll(
            "/",
            "-",
        );
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
    };

    const handleStatus = async (status: "accepted" | "rejected") => {
        const result = await dispatch(
            setQuoteStatus({ id: data.id, status }),
        ).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("quotes.status_changed") });
        if (result.kind !== "aborted") void load();
    };

    const handleToInvoice = async () => {
        const result = await dispatch(quoteToInvoice({ id: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({ type: "success", title: t("quotes.converted") });
                navigate(`${DOCUMENT_ROUTE.invoice}/modositas/${created.id}`);
            },
        });
    };

    // Confirming a quote makes the confirmed order (and its delivery note).
    const handleConfirmQuote = async () => {
        const result = await dispatch(confirmQuote({ id: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({ type: "success", title: t("quotes.confirmed") });
                navigate(`${DOCUMENT_ROUTE.order}/reszletek/${created.id}`);
            },
        });
    };

    const handleCredit = async () => {
        const result = await dispatch(creditInvoice({ id: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({ type: "success", title: t("invoices.credited") });
                navigate(`${DOCUMENT_ROUTE.invoice}/modositas/${created.id}`);
            },
        });
    };

    const handleDelete = async () => {
        const result = await dispatch(
            deleteDocument({ kind, uuid: data.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate(`${route}/lista`),
        });
    };

    // The address starts as the customer's current e-mail.
    const openSend = async () => {
        const result = await dispatch(
            getCustomer({ uuid: data.customer_id, silent: true }),
        ).unwrap();
        setSendTo(
            result.kind === "success" ? (result.data.data.email ?? "") : "",
        );
        setSendKey((key) => key + 1);
        setSendOpen(true);
    };

    const info: [string, React.ReactNode][] = [
        [t("sales.number"), data.display_number ?? t("sales.draft_number")],
        [
            t("common.status"),
            <span className="flex gap-2">
                <DocumentStatus status={data.status} />
                {invoice ? <KindBadge kind={invoice.kind} /> : null}
            </span>,
        ],
        [
            t("sales.customer"),
            <Link
                className="underline"
                to={`/vevo/reszletek/${data.customer_id}`}
            >
                {data.customer_name ?? ""}
            </Link>,
        ],
    ];
    if (quote) {
        info.push([t("sales.quote_date"), formatDate(quote.quote_date)]);
        info.push([t("sales.valid_until"), formatDate(quote.valid_until)]);
        if (quote.sales_order_id)
            info.push([
                t("quotes.order"),
                <Link
                    className="underline font-mono"
                    to={`${DOCUMENT_ROUTE.order}/reszletek/${quote.sales_order_id}`}
                >
                    {quote.sales_order_display_number ?? t("common.details")}
                </Link>,
            ]);
    }
    const quoteOpen =
        quote !== null &&
        (quote.status === "issued" || quote.status === "accepted") &&
        !quote.sales_order_id;
    if (invoice) {
        info.push([t("sales.invoice_date"), formatDate(invoice.invoice_date)]);
        info.push([t("sales.due_date"), formatDate(invoice.due_date)]);
        if (invoice.payment_status)
            info.push([
                t("bank.payment_status"),
                <span className="flex gap-2">
                    <PaymentStatusBadge status={invoice.payment_status} />
                    {invoice.open_amount
                        ? `${t("bank.open_amount")}: ${formatAmount(invoice.open_amount)}`
                        : null}
                </span>,
            ]);
        if (invoice.peppol_status)
            info.push([
                t("peppol.status_label"),
                <div className="space-y-1">
                    <PeppolStatusBadge status={invoice.peppol_status} />
                    <PeppolErrors errors={invoice.peppol_errors} />
                </div>,
            ]);
        if (invoice.structured_reference)
            info.push([
                t("sales.structured_reference"),
                <span className="font-mono">
                    {invoice.structured_reference}
                </span>,
            ]);
        if (invoice.journal_entry_id && seesJournal)
            info.push([
                t("sales.journal_entry"),
                <Link
                    className="underline font-mono"
                    to={`/konyveles/reszletek/${invoice.journal_entry_id}`}
                >
                    {invoice.journal_entry_display_number ??
                        t("common.details")}
                </Link>,
            ]);
        if (invoice.credited_invoice_id)
            info.push([
                t("invoices.credited_invoice"),
                <Link
                    className="underline font-mono"
                    to={`${DOCUMENT_ROUTE.invoice}/reszletek/${invoice.credited_invoice_id}`}
                >
                    {invoice.credited_invoice_display_number ??
                        t("common.details")}
                </Link>,
            ]);
        if (invoice.sales_order_id)
            info.push([
                t("invoices.order"),
                seesOrders ? (
                    <Link
                        className="underline font-mono"
                        to={`${DOCUMENT_ROUTE.order}/reszletek/${invoice.sales_order_id}`}
                    >
                        {invoice.sales_order_display_number ??
                            t("common.details")}
                    </Link>
                ) : (
                    <span className="font-mono">
                        {invoice.sales_order_display_number ?? ""}
                    </span>
                ),
            ]);
        if (invoice.quote_id)
            info.push([
                t("invoices.quote"),
                <Link
                    className="underline"
                    to={`${DOCUMENT_ROUTE.quote}/reszletek/${invoice.quote_id}`}
                >
                    {t("common.details")}
                </Link>,
            ]);
    }
    info.push([
        t("sales.language"),
        t(`sales.languages.${languageCode(data.language)}`),
    ]);
    if (data.notes) info.push([t("sales.notes"), data.notes]);
    info.push([t("common.created_by"), data.created_by ?? ""]);
    info.push([
        t("common.created_at"),
        formatDateLocal(data.created_at, claims?.tz),
    ]);

    // Private customers see prices incl. VAT as the server rounds them
    // (cents): its unit_price_incl and net_incl, else the same calculation.
    const priceText = (line: DocumentLine) => {
        const price = parseDecimal(line.unit_price, 4) ?? 0n;
        if (!isPrivate) return formatPrice(price, currentLocale());
        const fromServer = line.unit_price_incl
            ? parseDecimal(line.unit_price_incl, 4)
            : null;
        return formatPrice(
            fromServer ?? inclVatCents(price, line.vat_rate ?? null),
            currentLocale(),
        );
    };
    const discountText = (line: DocumentLine) => {
        if (line.discount_type === "percent")
            return `${Number(line.discount_value).toLocaleString(currentLocale())} %`;
        if (line.discount_type !== "amount") return "";
        const amount = parseDecimal(line.discount_value, 4) ?? 0n;
        return formatPrice(
            isPrivate ? inclVatCents(amount, line.vat_rate ?? null) : amount,
            currentLocale(),
        );
    };
    const amountText = (line: DocumentLine, index: number) =>
        !isPrivate
            ? formatAmount(line.net)
            : line.net_incl
              ? formatAmount(line.net_incl)
              : formatAmount(centsNumber(preview.lines[index]?.incl ?? null));

    const finalizable = draft;
    const showSend = !draft;
    // Final invoices and credit notes of a business customer, not sent yet
    // or after a failure; the server checks the rest.
    const peppolSendable =
        invoice !== null &&
        invoice.status === "final" &&
        !isPrivate &&
        (!invoice.peppol_status || invoice.peppol_status === "failed");
    const peppolPending =
        invoice?.peppol_status === "queued" ||
        invoice?.peppol_status === "sending" ||
        invoice?.peppol_status === "sent";
    const peppolDocumentId = invoice?.peppol_document_id ?? null;

    return (
        <>
            <FinalizeDialog
                kind={kind}
                open={confirm}
                customerId={data.customer_id}
                onCancel={() => setConfirm(false)}
                onConfirm={(sendPeppol) => void handleFinalize(sendPeppol)}
            />
            <SendDialog
                key={sendKey}
                kind={kind}
                id={data.id}
                open={sendOpen}
                defaultTo={sendTo}
                onClose={() => setSendOpen(false)}
            />
            <Card>
                <CardHeader>
                    <CardTitle>
                        {kind === "quote"
                            ? t("breadcrumb.quote.view")
                            : t("breadcrumb.invoice.view")}
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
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

                    <p className="text-sm text-muted-foreground">
                        {isPrivate
                            ? t("sales.private_prices")
                            : t("sales.business_prices")}
                    </p>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead className="text-right">
                                    {t("common.quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {isPrivate
                                        ? t("sales.unit_price_incl")
                                        : t("sales.unit_price_excl")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.discount")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.vat_rate")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {isPrivate
                                        ? t("sales.amount_incl")
                                        : t("sales.amount_excl")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.lines.map((line, index) => (
                                <TableRow key={line.id} data-testid="view-line">
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell className="text-right">
                                        {Number(line.quantity).toLocaleString(
                                            currentLocale(),
                                        )}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {priceText(line)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {discountText(line)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {line.vat_rate
                                            ? `${Number(line.vat_rate).toLocaleString(currentLocale())} %`
                                            : "–"}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {amountText(line, index)}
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
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {(data.vat_breakdown ?? []).map((vat) => (
                                    <TableRow key={vat.tax_id}>
                                        <TableCell>
                                            {vat.description}
                                            {vat.legal_text ? (
                                                <div className="text-xs text-muted-foreground">
                                                    {vat.legal_text}
                                                </div>
                                            ) : null}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(vat.base)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatAmount(vat.vat)}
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
                            </TableBody>
                        </Table>
                        {__OBVIA_CURRENCY__ ? (
                            <DocumentCurrencySummary document={data} />
                        ) : null}
                    </div>

                    {invoice ? (
                        <PaymentsTable payments={invoice.payments} />
                    ) : null}
                    <div className="flex flex-wrap justify-end gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                openDocumentPdf(dispatch, kind, data.id)
                            }
                        >
                            {t("sales.pdf")}
                        </Button>
                        {peppolDocumentId ? (
                            <Button
                                variant="outline"
                                onClick={() =>
                                    void handleDownloadUbl(peppolDocumentId)
                                }
                            >
                                {t("peppol.download_ubl")}
                            </Button>
                        ) : null}
                        {peppolPending ? (
                            <Can module="sales_invoices" action="update">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleRefreshPeppol()}
                                >
                                    {t("peppol.refresh")}
                                </Button>
                            </Can>
                        ) : null}
                        {peppolSendable ? (
                            <Can module="sales_invoices" action="post">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleSendPeppol()}
                                >
                                    {t("peppol.send")}
                                </Button>
                            </Can>
                        ) : null}
                        {showSend ? (
                            <Can
                                module={
                                    kind === "quote"
                                        ? "quotes"
                                        : "sales_invoices"
                                }
                                action="post"
                            >
                                <Button
                                    variant="outline"
                                    onClick={() => {
                                        void openSend();
                                    }}
                                >
                                    {t("sales.send")}
                                </Button>
                            </Can>
                        ) : null}
                        {draft ? (
                            <>
                                <Can
                                    module={
                                        kind === "quote"
                                            ? "quotes"
                                            : "sales_invoices"
                                    }
                                    action="delete"
                                >
                                    <Button
                                        variant="outline"
                                        onClick={handleDelete}
                                    >
                                        {t("common.delete")}
                                    </Button>
                                </Can>
                                <Can
                                    module={
                                        kind === "quote"
                                            ? "quotes"
                                            : "sales_invoices"
                                    }
                                    action="update"
                                >
                                    <Button variant="outline" asChild>
                                        <Link
                                            to={`${route}/modositas/${data.id}`}
                                        >
                                            {t("common.edit")}
                                        </Link>
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                        {quote && quote.status === "issued" ? (
                            <>
                                <Can module="quotes" action="update">
                                    <Button
                                        variant="outline"
                                        onClick={() => handleStatus("rejected")}
                                    >
                                        {t("quotes.reject")}
                                    </Button>
                                </Can>
                                <Can module="quotes" action="update">
                                    <Button
                                        variant="outline"
                                        onClick={() => handleStatus("accepted")}
                                    >
                                        {t("quotes.accept")}
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                        {quoteOpen ? (
                            <Can module="sales_invoices" action="create">
                                <Button
                                    variant="outline"
                                    onClick={handleToInvoice}
                                >
                                    {t("quotes.to_invoice")}
                                </Button>
                            </Can>
                        ) : null}
                        {quoteOpen ? (
                            <Can module="sales_orders" action="post">
                                <Button onClick={handleConfirmQuote}>
                                    {t("quotes.confirm")}
                                </Button>
                            </Can>
                        ) : null}
                        {invoice &&
                        invoice.status === "final" &&
                        invoice.kind === "invoice" ? (
                            <Can module="sales_invoices" action="create">
                                <Button
                                    variant="outline"
                                    onClick={handleCredit}
                                >
                                    {t("invoices.credit")}
                                </Button>
                            </Can>
                        ) : null}
                        {finalizable ? (
                            <Can
                                module={
                                    kind === "quote"
                                        ? "quotes"
                                        : "sales_invoices"
                                }
                                action="post"
                            >
                                <Button onClick={() => setConfirm(true)}>
                                    {kind === "quote"
                                        ? t("quotes.issue")
                                        : t("invoices.finalize")}
                                </Button>
                            </Can>
                        ) : null}
                    </div>
                </CardContent>
            </Card>
        </>
    );
}

function languageCode(value: string): "hu" | "en" | "nl" | "fr" {
    return value === "hu" || value === "en" || value === "fr" ? value : "nl";
}
