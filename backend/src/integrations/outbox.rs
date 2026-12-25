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

//! The transactional outbox (`docs/webhooks.md`): the business events
//! that triggers of the company database write to `outbox_events` in the
//! transaction of the change (migration `20261228110000_outbox_webhooks`).
//! An event exists exactly when its change is committed; the webhook job
//! of the module `integrations` delivers it.

use crate::access::{Action, Module, Permission};

/// Every event type, with the module whose `view` permission a
/// subscription's integration needs to receive it.
pub const EVENTS: &[(&str, Module)] = &[
    ("invoice.finalized", Module::SalesInvoices),
    ("invoice.paid", Module::SalesInvoices),
    ("credit_note.finalized", Module::SalesInvoices),
    ("sales_order.confirmed", Module::SalesOrders),
    ("delivery.done", Module::Deliveries),
    ("purchase_order.confirmed", Module::PurchaseOrders),
    ("receipt.done", Module::Receipts),
    ("purchase_invoice.finalized", Module::PurchaseInvoices),
    ("payment.sent", Module::Payments),
    ("contact.created", Module::Contacts),
    ("contact.updated", Module::Contacts),
    ("stock.below_minimum", Module::Stock),
];

/// The permission that lets an integration receive the event; `None`: no
/// such event.
pub fn permission_for(event_type: &str) -> Option<Permission> {
    EVENTS
        .iter()
        .find(|(name, _)| *name == event_type)
        .map(|(_, module)| Permission::Grant(*module, Action::View))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_is_written_by_the_migration() {
        let sql = include_str!("../../migrations/tenant/20261228110000_outbox_webhooks.up.sql");
        for (name, _) in EVENTS {
            assert!(sql.contains(&format!("'{name}'")), "{name}");
        }
        assert_eq!(
            permission_for("delivery.done"),
            Some(Permission::Grant(Module::Deliveries, Action::View))
        );
        assert_eq!(permission_for("nonsense"), None);
    }
}
