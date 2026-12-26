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

//! The operations of version 1 a policy can name: every write
//! (`POST`/`PUT`) of `obvia::integrations::v1::PUBLIC_V1`, with the
//! permission its route declares (checked against the routes by the
//! application test `tests::approvals`), whether it needs approval by
//! default, and the document it acts on.
//!
//! Amounts are not generic: an operation's body names a document (`id`)
//! whose amount lives in that document's own lines. So the threshold is
//! per operation, only where the operation acts on a document with lines:
//! the sum of the lines' `net` (excluding VAT, in the document's amounts as
//! stored), read when the request comes in.

use obvia::access::{Action, Module, Permission};

/// The document an operation acts on, read for the summary and the
/// amount. Table and column names are constants of this file, never input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Document {
    /// A short name for the screens (`invoice`, `quote`, ...).
    pub kind: &'static str,
    pub table: &'static str,
    /// The contact column of the table, if any (`customers.id`).
    pub contact: Option<&'static str>,
    /// The lines with `net`, and their column pointing at the document.
    pub lines: Option<(&'static str, &'static str)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operation {
    /// `POST` or `PUT`.
    pub method: &'static str,
    /// The path under `/api/v1`.
    pub path: &'static str,
    pub module: Module,
    pub action: Action,
    /// Needs approval when the company has not set it.
    pub default_required: bool,
    pub document: Option<Document>,
}

impl Operation {
    /// The key of the policy: `POST /invoices/finalize`.
    pub fn key(&self) -> String {
        format!("{} {}", self.method, self.path)
    }

    /// The permission of the operation's route: an approver needs it too.
    pub fn permission(&self) -> Permission {
        Permission::Grant(self.module, self.action)
    }

    /// Whether a threshold can be set: the document has lines with amounts.
    pub fn has_amount(&self) -> bool {
        self.document.is_some_and(|d| d.lines.is_some())
    }

    /// Whether its route is in this build (the module of its access
    /// module, if a crate owns it).
    pub fn built(&self) -> bool {
        match self.path {
            p if p.starts_with("/sales_orders/") || p.starts_with("/delivery_notes/") => {
                obvia::modules::is_built("sales_orders")
            }
            p if p.starts_with("/purchase_orders/") || p.starts_with("/purchase_receipts/") => {
                obvia::modules::is_built("purchase_orders")
            }
            _ => true,
        }
    }
}

const INVOICE: Document = Document {
    kind: "invoice",
    table: "invoices",
    contact: Some("customer_id"),
    lines: Some(("invoice_lines", "invoice_id")),
};
const QUOTE: Document = Document {
    kind: "quote",
    table: "quotes",
    contact: Some("customer_id"),
    lines: Some(("quote_lines", "quote_id")),
};
const SALES_ORDER: Document = Document {
    kind: "sales_order",
    table: "sales_orders",
    contact: Some("customer_id"),
    lines: Some(("sales_order_lines", "sales_order_id")),
};
const DELIVERY_NOTE: Document = Document {
    kind: "delivery_note",
    table: "delivery_notes",
    contact: None,
    lines: None,
};
const PURCHASE_ORDER: Document = Document {
    kind: "purchase_order",
    table: "purchase_orders",
    contact: Some("supplier_id"),
    lines: Some(("purchase_order_lines", "purchase_order_id")),
};
const RECEIPT: Document = Document {
    kind: "receipt",
    table: "purchase_receipts",
    contact: None,
    lines: None,
};
const CONTACT: Document = Document {
    kind: "contact",
    table: "customers",
    contact: Some("id"),
    lines: None,
};

/// Every write of version 1. By default (owner's brief, P4): making
/// invoices and credit notes final (which may also send them over Peppol)
/// and confirming purchase orders. Version 1 has no operation that posts a
/// payment or a bank allocation or sends an e-mail; Peppol sending is part
/// of `invoices/finalize` (`send_peppol`).
pub const OPERATIONS: &[Operation] = {
    use Action::*;
    use Module::*;
    const fn op(
        method: &'static str,
        path: &'static str,
        module: Module,
        action: Action,
        default_required: bool,
        document: Option<Document>,
    ) -> Operation {
        Operation {
            method,
            path,
            module,
            action,
            default_required,
            document,
        }
    }
    &[
        op("POST", "/customers/create", Contacts, Create, false, None),
        op(
            "PUT",
            "/customers/update",
            Contacts,
            Update,
            false,
            Some(CONTACT),
        ),
        op("POST", "/quotes/create", Quotes, Create, false, None),
        op("POST", "/quotes/issue", Quotes, Post, false, Some(QUOTE)),
        op(
            "POST",
            "/sales_orders/create",
            SalesOrders,
            Create,
            false,
            None,
        ),
        op(
            "POST",
            "/sales_orders/confirm",
            SalesOrders,
            Post,
            false,
            Some(SALES_ORDER),
        ),
        op(
            "POST",
            "/delivery_notes/validate",
            Deliveries,
            Post,
            false,
            Some(DELIVERY_NOTE),
        ),
        op(
            "POST",
            "/invoices/create",
            SalesInvoices,
            Create,
            false,
            None,
        ),
        op(
            "POST",
            "/invoices/finalize",
            SalesInvoices,
            Post,
            true,
            Some(INVOICE),
        ),
        op(
            "POST",
            "/invoices/credit",
            SalesInvoices,
            Create,
            false,
            Some(INVOICE),
        ),
        op(
            "POST",
            "/purchase_invoices/create",
            PurchaseInvoices,
            Create,
            false,
            None,
        ),
        op(
            "POST",
            "/purchase_orders/create",
            PurchaseOrders,
            Create,
            false,
            None,
        ),
        op(
            "POST",
            "/purchase_orders/confirm",
            PurchaseOrders,
            Post,
            true,
            Some(PURCHASE_ORDER),
        ),
        op(
            "POST",
            "/purchase_receipts/validate",
            Receipts,
            Post,
            false,
            Some(RECEIPT),
        ),
    ]
};

/// The operation of a request under `/api/v1` (method and path without the
/// prefix).
pub fn find(method: &str, path: &str) -> Option<&'static Operation> {
    OPERATIONS
        .iter()
        .find(|o| o.method.eq_ignore_ascii_case(method) && o.path == path)
}

/// The operation of a policy key (`POST /invoices/finalize`).
pub fn by_key(key: &str) -> Option<&'static Operation> {
    let (method, path) = key.split_once(' ')?;
    find(method, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_write_of_version_1_is_listed_once() {
        let writes: Vec<_> = obvia::integrations::v1::PUBLIC_V1
            .iter()
            .filter(|(m, _)| matches!(*m, "post" | "put"))
            .collect();
        assert_eq!(writes.len(), OPERATIONS.len());
        for (method, path) in writes {
            assert!(find(method, path).is_some(), "{method} {path}");
        }
        let keys: std::collections::BTreeSet<_> = OPERATIONS.iter().map(Operation::key).collect();
        assert_eq!(keys.len(), OPERATIONS.len());
    }

    #[test]
    fn the_defaults_are_finalize_and_purchase_order_confirm() {
        let defaults: Vec<_> = OPERATIONS
            .iter()
            .filter(|o| o.default_required)
            .map(Operation::key)
            .collect();
        assert_eq!(
            defaults,
            ["POST /invoices/finalize", "POST /purchase_orders/confirm"]
        );
        assert_eq!(
            by_key("POST /invoices/finalize"),
            find("post", "/invoices/finalize")
        );
        assert!(by_key("GET /invoices/list").is_none());
        assert!(find("post", "/invoices/finalize").unwrap().has_amount());
        assert!(
            !find("post", "/delivery_notes/validate")
                .unwrap()
                .has_amount()
        );
    }
}
