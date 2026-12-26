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

//! Role-based access control: the permission catalogue and the permission
//! every route declares. Design in `docs/access-control.md`, decision in
//! ADR 0016.
//!
//! Step R0: the catalogue (which module has which actions) and one declared
//! permission per route. Step R1: the standard roles ([`roles`]), their
//! tables in the company database ([`repository`]) and report mode by role
//! ([`layer`]). Enforcement comes in R2.

pub mod admin;
#[cfg(test)]
mod admin_db_tests;
pub mod admin_handler;
pub mod check;
#[cfg(test)]
mod db_tests;
pub mod handler;
pub mod layer;
pub mod repository;
pub mod roles;
pub mod routes;

pub use layer::{PermissionLayer, permission, requires};

use std::fmt;

/// A functional area of the application. A role holds actions per module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Module {
    Company,
    Users,
    AuditLog,
    Contacts,
    Products,
    Taxes,
    Quotes,
    SalesOrders,
    Deliveries,
    SalesInvoices,
    PurchaseInvoices,
    PurchaseOrders,
    Receipts,
    Peppol,
    Bank,
    Payments,
    Followup,
    JournalEntries,
    Accounts,
    Journals,
    FiscalYears,
    OpeningBalances,
    AccountingReports,
    VatReturns,
    VatListings,
    Fiches28150,
    AnnualAccounts,
    YearEnd,
    Warehouses,
    Stock,
    StockReservations,
    StockValuation,
    Assets,
    Currencies,
    Work,
    Integrations,
    DataExport,
    DataImport,
}

impl Module {
    /// The key stored in `role_permissions.module` and shown in
    /// `module:action` strings.
    pub const fn key(self) -> &'static str {
        match self {
            Module::Company => "company",
            Module::Users => "users",
            Module::AuditLog => "audit_log",
            Module::Contacts => "contacts",
            Module::Products => "products",
            Module::Taxes => "taxes",
            Module::Quotes => "quotes",
            Module::SalesOrders => "sales_orders",
            Module::Deliveries => "deliveries",
            Module::SalesInvoices => "sales_invoices",
            Module::PurchaseInvoices => "purchase_invoices",
            Module::PurchaseOrders => "purchase_orders",
            Module::Receipts => "receipts",
            Module::Peppol => "peppol",
            Module::Bank => "bank",
            Module::Payments => "payments",
            Module::Followup => "followup",
            Module::JournalEntries => "journal_entries",
            Module::Accounts => "accounts",
            Module::Journals => "journals",
            Module::FiscalYears => "fiscal_years",
            Module::OpeningBalances => "opening_balances",
            Module::AccountingReports => "accounting_reports",
            Module::VatReturns => "vat_returns",
            Module::VatListings => "vat_listings",
            Module::Fiches28150 => "fiches_28150",
            Module::AnnualAccounts => "annual_accounts",
            Module::YearEnd => "year_end",
            Module::Warehouses => "warehouses",
            Module::Stock => "stock",
            Module::StockReservations => "stock_reservations",
            Module::StockValuation => "stock_valuation",
            Module::Assets => "assets",
            Module::Currencies => "currencies",
            Module::Work => "work",
            Module::Integrations => "integrations",
            Module::DataExport => "data_export",
            Module::DataImport => "data_import",
        }
    }
}

/// What a user does in a module. The meaning of each is in
/// `docs/access-control.md`, "Actions".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Read records, lists, select lists, a PDF of one record.
    View,
    /// Make a draft or a new record.
    Create,
    /// Change a draft or a record that may still change.
    Update,
    /// Delete a draft or an unused record.
    Delete,
    /// Approve a document before it is final (segregation of duties).
    Approve,
    /// Make final and book: gives a number and an entry.
    Post,
    /// Take data out for reading or audit.
    Export,
    /// Produce or submit the official file of a declaration.
    File,
    /// Close a period or a year.
    Close,
    /// Settings of the module.
    Administer,
}

impl Action {
    pub const fn key(self) -> &'static str {
        match self {
            Action::View => "view",
            Action::Create => "create",
            Action::Update => "update",
            Action::Delete => "delete",
            Action::Approve => "approve",
            Action::Post => "post",
            Action::Export => "export",
            Action::File => "file",
            Action::Close => "close",
            Action::Administer => "administer",
        }
    }
}

use Action::{Administer, Approve, Close, Create, Delete, Export, File, Post, Update, View};

/// The pairs that exist; a role can hold no other. A new module adds its
/// enum value, its line here and its routes.
pub const CATALOGUE: &[(Module, &[Action])] = &[
    (Module::Company, &[View, Administer]),
    (Module::Users, &[View, Administer]),
    (Module::AuditLog, &[View, Export]),
    // Approve: mark a vendor's bank account trusted (decision 27).
    (
        Module::Contacts,
        &[View, Create, Update, Delete, Approve, Export],
    ),
    (Module::Products, &[View, Create, Update, Delete, Export]),
    (Module::Taxes, &[View, Create, Update, Delete, Export]),
    (
        Module::Quotes,
        &[View, Create, Update, Delete, Post, Export],
    ),
    // Post: confirm or cancel an order; validate or cancel a delivery note
    // (decision 26).
    (
        Module::SalesOrders,
        &[View, Create, Update, Delete, Post, Export],
    ),
    (
        Module::Deliveries,
        &[View, Create, Update, Delete, Post, Export],
    ),
    (
        Module::SalesInvoices,
        &[View, Create, Update, Delete, Approve, Post, Export],
    ),
    (
        Module::PurchaseInvoices,
        &[View, Create, Update, Delete, Approve, Post, Export],
    ),
    // Purchase orders (decision 31): create, update and delete
    // requests for quotation and vendor prices; approve: confirm an order
    // above the approval amount; post: confirm, send, lock, unlock and
    // cancel; administer: the purchase settings.
    (
        Module::PurchaseOrders,
        &[
            View, Create, Update, Delete, Approve, Post, Export, Administer,
        ],
    ),
    // Receipts and returns of purchase orders (decision 31):
    // create a receipt or a return, update its quantities, delete a ready
    // one, post: validate.
    (
        Module::Receipts,
        &[View, Create, Update, Delete, Post, Export],
    ),
    (Module::Peppol, &[View, Administer]),
    (
        Module::Bank,
        &[View, Create, Update, Delete, Approve, Post, Export],
    ),
    // Supplier payments and batch payments (decision 27): create and update
    // prepare, approve authorises a batch, post validates it (the SEPA
    // file is made), export downloads the file, delete cancels.
    (
        Module::Payments,
        &[View, Create, Update, Delete, Approve, Post, Export],
    ),
    // Payment follow-up (decision 28, proposed): update sends reminders,
    // postpones, excludes and blocks; administer sets the levels and the
    // automatic follow-up.
    (Module::Followup, &[View, Update, Export, Administer]),
    (
        Module::JournalEntries,
        &[View, Create, Update, Delete, Post, Export],
    ),
    (
        Module::Accounts,
        &[View, Create, Update, Delete, Export, Administer],
    ),
    (
        Module::Journals,
        &[View, Create, Update, Delete, Export, Administer],
    ),
    (Module::FiscalYears, &[View, Create, Update, Delete]),
    (
        Module::OpeningBalances,
        &[View, Create, Update, Delete, Post, Export],
    ),
    (Module::AccountingReports, &[View, Export]),
    (
        Module::VatReturns,
        &[
            View, Create, Update, Delete, Close, File, Export, Administer,
        ],
    ),
    (Module::VatListings, &[View, File, Export]),
    (Module::Fiches28150, &[View, Update, File]),
    (
        Module::AnnualAccounts,
        &[View, Update, Delete, File, Export],
    ),
    (Module::YearEnd, &[View, Close]),
    (Module::Warehouses, &[View, Create, Update, Delete]),
    (Module::Stock, &[View, Create, Update, Delete, Export]),
    (
        Module::StockReservations,
        &[View, Create, Update, Delete, Export],
    ),
    // Stock valuation and landed costs (decision 29, proposed): create,
    // update and delete draft landed costs and product data; post the
    // opening stock, a price difference, a landed cost; close: the closing
    // entry of a manual valuation; administer: settings and categories.
    (
        Module::StockValuation,
        &[
            View, Create, Update, Delete, Post, Close, Export, Administer,
        ],
    ),
    // Fixed assets (decision 29, proposed): create (and change) and
    // delete draft assets; post: confirm, pause, resume, post
    // depreciation, modify, sell or dispose; administer: asset models and
    // settings.
    (
        Module::Assets,
        &[View, Create, Delete, Post, Export, Administer],
    ),
    // Currencies and rates (decision 36, proposed): view the currencies of
    // the company and their rates; administer: activate a currency, enter,
    // fetch or delete rates, the exchange accounts and the rate source.
    // Choosing a currency on a document is part of that document.
    (Module::Currencies, &[View, Administer]),
    (Module::Work, &[View, Create, Update, Delete]),
    // Integrations (decision 32, approved by the owner on 25 Dec 2026): view the integrations, their
    // API keys and webhooks and the delivery log; administer: create,
    // change and revoke them. Never held by an API key.
    (Module::Integrations, &[View, Administer]),
    // The full data export of a company (decision 32, approved by the owner on 25 Dec 2026): view the
    // exports, export (start one and download it).
    (Module::DataExport, &[View, Export]),
    // The data import (decision 33, approved by the owner, 25 Dec 2026): view the import jobs and
    // their reports; create: upload, map, test (dry run), fetch from Odoo,
    // mapping templates; post: execute an import; delete: an import that
    // was not executed, a template; administer: the Odoo connections. Each
    // target needs the permissions of its records as well (docs/migration.md).
    (
        Module::DataImport,
        &[View, Create, Delete, Post, Administer],
    ),
];

/// Modules in the catalogue whose routes come in a later step; none since
/// R4a (users and audit_log got theirs). Every other module has at least
/// one route.
pub const MODULES_WITHOUT_ROUTES_YET: &[Module] = &[];

/// Whether the pair is in [`CATALOGUE`].
pub fn in_catalogue(module: Module, action: Action) -> bool {
    CATALOGUE
        .iter()
        .any(|(m, actions)| *m == module && actions.contains(&action))
}

/// What a route needs. Every route of the API declares exactly one, except
/// the [`PUBLIC_ROUTES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// An action in a module of the active company, granted through roles.
    Grant(Module, Action),
    /// Any member of the active company: country data the screens need.
    Member,
    /// The user's own account and the companies he belongs to.
    SelfService,
    /// The user's own account, open also when his role requires the second
    /// factor and he has not passed it: its setup and what its screen needs
    /// (decision 17).
    TwoFactorSetup,
    /// An instance action (creating a company): the systeembeheerder, or any
    /// user while the instance allows self-service companies (decision 16).
    Instance,
    /// Comments and the activity feed: decided by the module of the record
    /// they belong to, in the handler (R2). Needs an active company.
    Derived,
    /// An action in a module of the company the request names (company
    /// delete, decision 18), checked by the handler in that company; the
    /// route itself needs a login only.
    InNamedCompany(Module, Action),
}

impl Permission {
    /// Whether the permission is about the active company.
    pub const fn needs_company(self) -> bool {
        matches!(
            self,
            Permission::Grant(..) | Permission::Member | Permission::Derived
        )
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Permission::Grant(module, action) => {
                write!(f, "{}:{}", module.key(), action.key())
            }
            Permission::Member => f.write_str("member"),
            Permission::SelfService => f.write_str("self"),
            Permission::TwoFactorSetup => f.write_str("self before two-factor"),
            Permission::Instance => f.write_str("instance"),
            Permission::Derived => f.write_str("derived"),
            Permission::InNamedCompany(module, action) => {
                write!(f, "{}:{} in the named company", module.key(), action.key())
            }
        }
    }
}

/// Routes without a permission and without `require_auth`: register, log
/// in, e-mail verification, new password, token refresh and log out. The
/// API docs (`/api/swagger-ui`, `/api/api-docs`) are outside the API
/// router. Method and path as in the OpenAPI document.
pub const PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("post", "/api/auth/register"),
    ("post", "/api/auth/login"),
    ("get", "/api/auth/verify_email"),
    ("post", "/api/auth/resend_email_verification"),
    ("post", "/api/auth/forgotten_password"),
    ("post", "/api/auth/new_password"),
    ("post", "/api/auth/t/refresh"),
    ("post", "/api/auth/t/logout"),
    // The invitation link (R4a): the token is the credential.
    ("post", "/api/invitations/preview"),
    ("post", "/api/invitations/register"),
];
