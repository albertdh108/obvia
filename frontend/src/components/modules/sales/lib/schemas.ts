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

import { z } from "zod";
import {
    anySuccessResponseSchema,
    paginatedSuccessResponseSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";
import { paymentSchema } from "@/components/modules/bank_statements/lib/schemas";
import { peppolErrorSchema } from "@/components/modules/peppol/lib/schemas";

const nullableString = z.string().nullish();

export const DISCOUNT_TYPES = ["none", "percent", "amount"] as const;
export const VAT_PERIODS = ["month", "quarter"] as const;

export const LANGUAGES = ["hu", "en", "nl", "fr"] as const;

export const documentLineInputSchema = z.looseObject({
    product_id: z.string().nullable(),
    service_id: z.string().nullable(),
    description: z.string(),
    quantity: z.string(),
    unit_price: z.string(),
    discount_type: z.enum(DISCOUNT_TYPES),
    discount_value: z.string(),
    tax_id: z.string(),
    /** The order line an invoice line invoices; kept when saved again. */
    sales_order_line_id: z.string().nullable().optional(),
    /** The margin scheme: the purchase price per unit. */
    purchase_price: z.string().optional(),
});

export const quoteUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    customer_id: z.string(),
    quote_date: z.string(),
    valid_until: z.string(),
    language: z.string(),
    notes: z.string(),
    lines: z.array(documentLineInputSchema),
});

export const invoiceUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    customer_id: z.string(),
    invoice_date: z.string(),
    due_date: z.string(),
    language: z.string(),
    notes: z.string(),
    lines: z.array(documentLineInputSchema),
});

export const orderUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    customer_id: z.string(),
    order_date: z.string(),
    delivery_date: z.string(),
    language: z.string(),
    notes: z.string(),
    lines: z.array(documentLineInputSchema),
});

const lineErrorSchema = z.looseObject({
    product_id: nullableString,
    service_id: nullableString,
    description: nullableString,
    quantity: nullableString,
    unit_price: nullableString,
    discount_type: nullableString,
    discount_value: nullableString,
    tax_id: nullableString,
    purchase_price: nullableString,
});

export const documentErrorSchema = z.looseObject({
    id: nullableString,
    customer_id: nullableString,
    quote_date: nullableString,
    valid_until: nullableString,
    invoice_date: nullableString,
    due_date: nullableString,
    order_date: nullableString,
    delivery_date: nullableString,
    language: nullableString,
    notes: nullableString,
    currency_code: nullableString.optional(),
    currency_rate: nullableString.optional(),
    lines: nullableString,
    line_errors: z.array(lineErrorSchema.nullable()).nullish(),
});

export const documentLineSchema = z.looseObject({
    id: z.string(),
    line_no: z.number(),
    product_id: nullableString,
    service_id: nullableString,
    description: z.string(),
    quantity: z.string(),
    unit_price: z.string(),
    discount_type: z.string(),
    discount_value: z.string(),
    tax_id: z.string(),
    net: z.string(),
    vat_rate: nullableString,
    tax_label: nullableString.optional(),
    unit_price_incl: nullableString.optional(),
    net_incl: nullableString.optional(),
    sales_order_line_id: nullableString.optional(),
    purchase_price: nullableString.optional(),
});

export const vatBreakdownSchema = z.looseObject({
    tax_id: z.string(),
    description: z.string(),
    rate: nullableString,
    base: z.string(),
    vat: z.string(),
    legal_text: nullableString,
});

const documentCommon = {
    id: z.string(),
    number: z.number().nullish(),
    year: z.number().nullish(),
    display_number: nullableString,
    customer_id: z.string(),
    customer_name: nullableString,
    customer_type: nullableString,
    language: z.string(),
    status: z.string(),
    notes: nullableString,
    total_net: z.string(),
    total_vat: z.string(),
    total: z.string(),
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
    /** The document currency (docs/currency.md); absent on older servers. */
    currency_code: z.string().optional(),
    /** Units of the document currency for one unit of the company currency. */
    currency_rate: nullableString.optional(),
    currency_rate_date: nullableString.optional(),
    currency_rate_manual: z.boolean().optional(),
    company_currency: z.string().optional(),
    total_net_company: nullableString.optional(),
    total_vat_company: nullableString.optional(),
    total_company: nullableString.optional(),
    open_amount_company: nullableString.optional(),
};

export const quoteSummarySchema = z.looseObject({
    ...documentCommon,
    quote_date: z.string(),
    valid_until: z.string(),
    sales_order_id: nullableString.optional(),
    sales_order_display_number: nullableString.optional(),
});

export const quoteSchema = quoteSummarySchema.extend({
    lines: z.array(documentLineSchema),
    vat_breakdown: z.array(vatBreakdownSchema).nullish(),
});

export const invoiceSummarySchema = z.looseObject({
    ...documentCommon,
    kind: z.string(),
    invoice_date: z.string(),
    due_date: z.string(),
    credited_invoice_id: nullableString,
    credited_invoice_display_number: nullableString,
    quote_id: nullableString,
    sales_order_id: nullableString.optional(),
    sales_order_display_number: nullableString.optional(),
    structured_reference: nullableString,
    journal_entry_id: nullableString,
    journal_entry_display_number: nullableString,
    finalized_at: nullableString,
    finalized_by: nullableString,
    open_amount: nullableString,
    payment_status: nullableString,
    peppol_status: nullableString,
    peppol_errors: z.array(peppolErrorSchema).nullish(),
    peppol_document_id: nullableString,
});

export const invoiceSchema = invoiceSummarySchema.extend({
    lines: z.array(documentLineSchema),
    vat_breakdown: z.array(vatBreakdownSchema).nullish(),
    payments: z.array(paymentSchema).nullish(),
});

export const orderSummarySchema = z.looseObject({
    ...documentCommon,
    order_date: z.string(),
    delivery_date: z.string(),
    /** none (no goods), to_deliver, partial or delivered */
    delivery_status: z.string(),
    /** nothing, to_invoice, partial or invoiced */
    invoice_status: z.string(),
    customer_email: nullableString,
    quote_id: nullableString,
    quote_display_number: nullableString,
    confirmed_at: nullableString,
});

export const orderLineSchema = documentLineSchema.extend({
    is_goods: z.boolean(),
    delivered: z.string(),
    invoiced: z.string(),
    to_deliver: z.string(),
    to_invoice: z.string(),
});

/** A delivery note or invoice of an order. */
export const linkedDocumentSchema = z.looseObject({
    id: z.string(),
    kind: z.string(),
    display_number: nullableString,
    status: z.string(),
    date: z.string(),
});

export const orderSchema = orderSummarySchema.extend({
    lines: z.array(orderLineSchema),
    vat_breakdown: z.array(vatBreakdownSchema).nullish(),
    delivery_notes: z.array(linkedDocumentSchema),
    invoices: z.array(linkedDocumentSchema),
});

export const invoicingSettingsSchema = z.looseObject({
    payment_days: z.number(),
    quote_validity_days: z.number(),
    language: z.string(),
    sales_journal_id: nullableString,
    receivable_account_id: nullableString,
    revenue_account_id: nullableString,
    vat_account_id: nullableString,
    iban: nullableString.optional(),
    bic: nullableString.optional(),
    purchase_journal_id: nullableString.optional(),
    payable_account_id: nullableString.optional(),
    deductible_vat_account_id: nullableString.optional(),
    suspense_account_id: nullableString.optional(),
    peppol_enabled: z.boolean().nullish(),
    default_expense_account_id: nullableString.optional(),
    vat_period: nullableString,
    vat_settlement_payable_account_id: nullableString,
    vat_settlement_recoverable_account_id: nullableString,
    closing_journal_id: nullableString,
    opening_journal_id: nullableString,
    carried_forward_account_id: nullableString,
    legal_reserve_account_id: nullableString,
    other_reserves_account_id: nullableString,
    dividend_account_id: nullableString,
    directors_account_id: nullableString,
    employees_account_id: nullableString,
    other_beneficiaries_account_id: nullableString,
    /** Read-only: the end of the last closed VAT return. */
    vat_locked_until: nullableString,
    /** Import VAT reverse-charged on the return (licence ET 14.000). */
    import_vat_deferral: z.boolean().nullish(),
    updated_at: nullableString,
});

export const invoicingSettingsInputSchema = z.looseObject({
    payment_days: z.number(),
    quote_validity_days: z.number(),
    language: z.string(),
    sales_journal_id: z.string().nullable(),
    receivable_account_id: z.string().nullable(),
    revenue_account_id: z.string().nullable(),
    vat_account_id: z.string().nullable(),
    iban: z.string().optional(),
    bic: z.string().optional(),
    purchase_journal_id: z.string().nullable().optional(),
    payable_account_id: z.string().nullable().optional(),
    deductible_vat_account_id: z.string().nullable().optional(),
    suspense_account_id: z.string().nullable().optional(),
    peppol_enabled: z.boolean().optional(),
    default_expense_account_id: z.string().nullable().optional(),
    vat_period: z.string().optional(),
    vat_settlement_payable_account_id: z.string().nullable().optional(),
    vat_settlement_recoverable_account_id: z.string().nullable().optional(),
    closing_journal_id: z.string().nullable().optional(),
    opening_journal_id: z.string().nullable().optional(),
    carried_forward_account_id: z.string().nullable().optional(),
    legal_reserve_account_id: z.string().nullable().optional(),
    other_reserves_account_id: z.string().nullable().optional(),
    dividend_account_id: z.string().nullable().optional(),
    directors_account_id: z.string().nullable().optional(),
    employees_account_id: z.string().nullable().optional(),
    other_beneficiaries_account_id: z.string().nullable().optional(),
    import_vat_deferral: z.boolean().optional(),
});

export const invoicingSettingsErrorSchema = z.looseObject({
    payment_days: nullableString,
    quote_validity_days: nullableString,
    language: nullableString,
    sales_journal_id: nullableString,
    receivable_account_id: nullableString,
    revenue_account_id: nullableString,
    vat_account_id: nullableString,
    iban: nullableString.optional(),
    bic: nullableString.optional(),
    purchase_journal_id: nullableString.optional(),
    payable_account_id: nullableString.optional(),
    deductible_vat_account_id: nullableString.optional(),
    suspense_account_id: nullableString.optional(),
    peppol_enabled: nullableString.optional(),
    default_expense_account_id: nullableString.optional(),
    vat_period: nullableString,
    vat_settlement_payable_account_id: nullableString,
    vat_settlement_recoverable_account_id: nullableString,
    closing_journal_id: nullableString,
    opening_journal_id: nullableString,
    carried_forward_account_id: nullableString,
    legal_reserve_account_id: nullableString,
    other_reserves_account_id: nullableString,
    dividend_account_id: nullableString,
    directors_account_id: nullableString,
    employees_account_id: nullableString,
    other_beneficiaries_account_id: nullableString,
    import_vat_deferral: nullableString.optional(),
});

/** The customer fields a document needs when the customer is chosen. */
export const documentCustomerSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    email: nullableString,
    customer_type: z.string(),
    language: nullableString,
    payment_days: z.number().nullish(),
    on_peppol: z.boolean().nullish(),
    peppol_id: nullableString,
});

/** A product or service as a line source: its price and VAT rate. */
export const lineSourceSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    sale_price: nullableString,
    default_price: nullableString,
    default_tax_id: nullableString,
});

/** A VAT rate with what the preview needs. */
export const documentTaxSchema = z.looseObject({
    id: z.string(),
    rate: nullableString,
    description: z.string(),
    is_rate_applicable: z.boolean(),
    legal_text: nullableString,
    status: z.string(),
    supply_kind: nullableString.optional(),
});

export const savedDocumentResponseSchema = successResponseSchema(
    z.looseObject({ id: z.string(), updated_at: z.string().nullish() }),
);

export const isDocumentError = schemaGuard(documentErrorSchema);
export const isQuoteResponse = schemaGuard(successResponseSchema(quoteSchema));
export const isInvoiceResponse = schemaGuard(
    successResponseSchema(invoiceSchema),
);
export const isOrderResponse = schemaGuard(successResponseSchema(orderSchema));
export const isOrderListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(orderSummarySchema)),
);
export const isQuoteListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(quoteSummarySchema)),
);
export const isInvoiceListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(invoiceSummarySchema)),
);
export const isSavedDocumentResponse = schemaGuard(savedDocumentResponseSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);
export const isInvoicingSettingsResponse = schemaGuard(
    successResponseSchema(invoicingSettingsSchema),
);
export const isInvoicingSettingsError = schemaGuard(
    invoicingSettingsErrorSchema,
);
export const isDocumentCustomerResponse = schemaGuard(
    successResponseSchema(documentCustomerSchema),
);
export const isLineSourceResponse = schemaGuard(
    successResponseSchema(lineSourceSchema),
);
export const isDocumentTaxListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(documentTaxSchema)),
);

export type DocumentLineInput = z.infer<typeof documentLineInputSchema>;
export type QuoteUserInput = z.infer<typeof quoteUserInputSchema>;
export type InvoiceUserInput = z.infer<typeof invoiceUserInputSchema>;
export type OrderUserInput = z.infer<typeof orderUserInputSchema>;
export type OrderSummary = z.infer<typeof orderSummarySchema>;
export type OrderLine = z.infer<typeof orderLineSchema>;
export type Order = z.infer<typeof orderSchema>;
export type LinkedDocument = z.infer<typeof linkedDocumentSchema>;
export type DocumentError = z.infer<typeof documentErrorSchema>;
export type DocumentLine = z.infer<typeof documentLineSchema>;
export type VatBreakdown = z.infer<typeof vatBreakdownSchema>;
export type QuoteSummary = z.infer<typeof quoteSummarySchema>;
export type Quote = z.infer<typeof quoteSchema>;
export type InvoiceSummary = z.infer<typeof invoiceSummarySchema>;
export type Invoice = z.infer<typeof invoiceSchema>;
export type InvoicingSettings = z.infer<typeof invoicingSettingsSchema>;
export type InvoicingSettingsInput = z.infer<
    typeof invoicingSettingsInputSchema
>;
export type InvoicingSettingsError = z.infer<
    typeof invoicingSettingsErrorSchema
>;
export type DocumentCustomer = z.infer<typeof documentCustomerSchema>;
export type LineSource = z.infer<typeof lineSourceSchema>;
export type DocumentTax = z.infer<typeof documentTaxSchema>;
