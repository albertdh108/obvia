/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use clap::ValueEnum;
use std::fmt::Display;

pub mod accounting_error;
#[cfg(test)]
mod accounting_proptests;
pub mod accounting_reports;
pub mod accounts;
pub mod activity_feed;
pub mod address;
#[cfg(feature = "be")]
pub mod annual_accounts;
pub mod bank_statements;
pub mod comments;
pub mod currencies;
pub mod customers;
pub mod document_currency;
#[cfg(feature = "be")]
pub mod fiches_28150;
pub mod fiscal_years;
#[cfg(all(test, feature = "full"))]
mod golden_tests;
pub mod handover_and_acceptance;
pub mod inventory;
#[cfg(test)]
mod inventory_db_tests;
pub mod inventory_movements;
pub mod inventory_reservations;
pub mod invoices;
pub mod invoicing_settings;
pub mod journal_entries;
pub mod journals;
pub mod opening_balances;
pub mod owner_profile;
#[cfg(feature = "peppol")]
pub mod peppol;
pub mod products;
pub mod purchase_invoices;
pub mod quotes;
pub mod sales;
pub mod services;
pub mod settlement;
pub mod tasks;
pub mod taxes;
pub mod users;
pub mod vat_listings;
pub mod vat_return;
pub mod vat_returns;
pub mod warehouses;
pub mod worksheets;
pub mod year_end;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Debug)]
pub enum Modules {
    Customers,
    Warehouses,
    Taxes,
    Products,
    Inventory,
    InventoryMovements,
    InventoryReservations,
    Services,
    Tasks,
    Worksheets,
    HandoverAndAcceptance,
    Quotes,
    Invoices,
}

impl Display for Modules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Modules::Customers => write!(f, "customers"),
            Modules::Warehouses => write!(f, "warehouses"),
            Modules::Taxes => write!(f, "taxes"),
            Modules::Products => write!(f, "products"),
            Modules::Inventory => write!(f, "inventory"),
            Modules::InventoryMovements => write!(f, "inventory_movements"),
            Modules::InventoryReservations => write!(f, "inventory_reservations"),
            Modules::Services => write!(f, "services"),
            Modules::Tasks => write!(f, "tasks"),
            Modules::Worksheets => write!(f, "worksheets"),
            Modules::HandoverAndAcceptance => write!(f, "handover_and_acceptance"),
            Modules::Quotes => write!(f, "quotes"),
            Modules::Invoices => write!(f, "invoices"),
        }
    }
}
