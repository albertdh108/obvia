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

import type { PurchaseOrdersTranslation } from "./hu";

/** English texts of purchase orders (see `./hu.ts`). */
export const purchaseOrdersEn: PurchaseOrdersTranslation = {
    add_line: "Add a line",
    approval_amount: "Approve above (excl. VAT)",
    approval_enabled: "Purchase order approval",
    approval_hint:
        "This amount is above the approval limit: after confirming, the order waits for approval.",
    approve: "Approve",
    backorder: "Create a backorder for what is not received now",
    bill_control: "Bill control",
    bill_control_hint:
        "Ordered: the vendor bills the ordered quantity. Received: only what is received (services always as ordered).",
    billed: "Billed",
    cancel: "Cancel",
    choose_order: "Choose a purchase order",
    confirm: "Confirm order",
    create_bill: "Create bill",
    currency: "Currency",
    date_end: "Valid until",
    date_start: "Valid from",
    delay_days: "Delivery lead time (days)",
    description: "Description",
    discount: "Discount %",
    done_date: "Received on",
    draft_number: "Draft",
    edit: "Edit request for quotation",
    email: "E-mail address",
    expense_account: "Expense account of bills from orders",
    link_bill: "Link to the order",
    lock: "Lock",
    lock_confirmed: "Lock confirmed orders",
    match_title: "Three-way match",
    min_qty: "Minimum quantity",
    net: "Net",
    new: "New request for quotation",
    no_receipts: "No receipts.",
    notes: "Notes",
    nothing: "No orders.",
    not_linked: "Not linked",
    number: "Number",
    open: "open: {{value}}",
    order: "Purchase order",
    order_date: "Order date",
    ordered: "Ordered",
    order_line: "Order line",
    order_price: "Order price",
    origin: "Receipt of",
    over_received: "More billed than received",
    pdf: "PDF",
    planned_date: "Expected arrival",
    price_off: "Price outside the tolerance",
    difference_failed: "Price difference not booked",
    unlink_bill: "Unlink from the order",
    approval_only_approvers:
        "Only who may approve orders can change the approval.",
    price_tolerance: "Price tolerance (%)",
    price_tolerance_block: "Refuse a bill with a price outside the tolerance",
    print: "Print",
    product: "Product",
    quantity: "Quantity",
    receive: "Receive products",
    received: "Received",
    remove_line: "Remove line",
    return: "Return",
    send: "Send",
    send_title: "Send by e-mail",
    sent: "Sent.",
    set_draft: "Set to draft",
    supplier: "Vendor",
    supplier_required: "Choose a vendor",
    to_receive: "To receive",
    to_return: "To return",
    total: "Total",
    total_net: "Total (excl. VAT)",
    unit_price: "Unit price",
    unlock: "Unlock",
    validate: "Validate",
    validated: "Validated; the stock is updated.",
    validity: "Validity",
    vat_rate: "VAT rate",
    vendor_code: "Vendor code",
    vendor_reference: "Vendor reference",
    warehouse: "Warehouse",
    view: "Purchase order",
    receipt_view: "Receipt",
    status: {
        draft: "RFQ",
        sent: "RFQ sent",
        to_approve: "To approve",
        purchase: "Purchase order",
        done: "Locked",
        cancel: "Cancelled",
    },
    billing: {
        no: "Nothing to bill",
        to_bill: "Waiting bills",
        billed: "Fully billed",
    },
    receipt: {
        pending: "Not received",
        partial: "Partially received",
        full: "Fully received",
    },
    receipt_state: {
        ready: "Ready",
        done: "Done",
    },
    policy: {
        received: "On received quantities",
        ordered: "On ordered quantities",
    },
    document: {
        receipt: "Receipt",
        return: "Return",
        invoice: "Bill",
        credit_note: "Credit note",
    },
};
