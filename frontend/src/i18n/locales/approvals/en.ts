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

import type { ApprovalsTranslation } from "./hu";

/** English texts of approvals (see `./hu.ts`). */
export const approvalsEn: ApprovalsTranslation = {
    title: "Approvals",
    intro: "Requests of integrations that the company's policy has a person approve before they run. On approval the request runs with the integration's current rights, exactly as it was sent.",
    filter: {
        pending: "Waiting",
        approved: "Approved",
        rejected: "Rejected",
        expired: "Expired",
        all: "All",
    },
    status: {
        pending: "Waiting",
        executing: "Running",
        executed: "Carried out",
        failed: "Failed",
        rejected: "Rejected",
        expired: "Expired",
        cancelled: "Cancelled",
        unknown: "Outcome unknown",
    },
    reason: {
        policy: "Company policy",
        amount: "Above the amount",
        integration: "Always for this integration",
    },
    requested_at: "Requested",
    integration: "Integration",
    operation: "Operation",
    what: "Content",
    expires_at: "Expires",
    empty: "No such requests.",
    open: "Open",
    back: "Back to the list",
    detail: "Approval request",
    reason_label: "Reason",
    channel: "Channel",
    channel_api: "API",
    channel_mcp: "MCP (AI assistant)",
    idempotency_key: "Idempotency key",
    raw_body: "The request exactly as sent",
    raw_hint: "This is what runs on approval; it cannot be changed.",
    hash: "SHA-256",
    decided_by: "Decided by",
    decided_at: "Decided at",
    note: "Note",
    note_placeholder: "Optional; the integration sees it too",
    result: "Result",
    result_status: "HTTP status",
    approve: "Approve and carry out",
    reject: "Reject",
    confirm_approve:
        "The request now runs on behalf of the integration. Continue?",
    approved: "Approved: {{status}}",
    rejected_done: "You rejected the request.",
    runs_as:
        "On approval the request runs with the integration's current rights, not yours. You cannot approve it without the right to the operation itself.",
    not_found: "The request was not found.",
    summary: {
        document: "Document",
        number: "Number",
        year: "Year",
        contact: "Contact",
        name: "Name",
        amount_net: "Net amount",
        send_peppol: "Sent via Peppol",
    },
    documents: {
        invoice: "Invoice",
        quote: "Quote",
        sales_order: "Sales order",
        delivery_note: "Delivery",
        purchase_order: "Purchase order",
        receipt: "Receipt",
        contact: "Contact",
    },
    operations: {
        customers_create: "Create a contact",
        customers_update: "Change a contact",
        quotes_create: "Create a quote",
        quotes_issue: "Issue a quote",
        sales_orders_create: "Create a sales order",
        sales_orders_confirm: "Confirm a sales order",
        delivery_notes_validate: "Validate a delivery",
        invoices_create: "Create an invoice",
        invoices_finalize: "Finalize an invoice",
        invoices_credit: "Make a credit note",
        purchase_invoices_create: "Create a purchase invoice",
        purchase_orders_create: "Create a purchase order",
        purchase_orders_confirm: "Confirm a purchase order",
        purchase_receipts_validate: "Validate a receipt",
    },
    todo_pending: "Requests waiting for approval: {{count}}",
    policy: {
        title: "Approval",
        intro: "Which requests a person must approve before they run with an integration's API key (API or MCP). A person approves who has the right to approvals and to the operation itself; never the integration.",
        expiry_days: "Expiry (days)",
        expiry_hint:
            "A request expires after this many days without a decision (1-30).",
        required: "Needs approval",
        min_amount: "Only above (excl. VAT)",
        min_amount_hint: "Empty: always. A document without an amount: always.",
        default_on: "default: yes",
        integrations: "Per integration",
        mode: "Mode",
        mode_company: "Company policy",
        mode_always: "Every write needs approval",
        save: "Save",
        saved: "The approval policy was saved.",
        inactive: "inactive",
    },
};
