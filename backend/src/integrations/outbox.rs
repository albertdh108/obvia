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

/// Events about the integration's own requests (the decision on an
/// approval request, `docs/approvals.md`): their data carry
/// `integration_id`, and only that integration's webhooks receive them;
/// no module permission is needed to hear about one's own request.
pub const OWN_EVENTS: &[&str] = &["approval.decided"];

/// The permission that lets an integration receive the event; `None`: no
/// such event. An event of [`OWN_EVENTS`] needs none ([`Permission::Member`]);
/// its audience is [`audience`].
pub fn permission_for(event_type: &str) -> Option<Permission> {
    if OWN_EVENTS.contains(&event_type) {
        return Some(Permission::Member);
    }
    EVENTS
        .iter()
        .find(|(name, _)| *name == event_type)
        .map(|(_, module)| Permission::Grant(*module, Action::View))
}

/// The only integration an event goes to, for the events of
/// [`OWN_EVENTS`]; `None` for the others (every subscriber that may see
/// it). An own event without a readable `integration_id` goes to nobody.
pub fn audience(event_type: &str, data: &serde_json::Value) -> Option<Option<uuid::Uuid>> {
    if !OWN_EVENTS.contains(&event_type) {
        return None;
    }
    Some(
        data.get("integration_id")
            .and_then(|v| v.as_str())
            .and_then(|v| uuid::Uuid::parse_str(v).ok()),
    )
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
        let sql = include_str!("../../migrations/tenant/20270103090000_approvals.up.sql");
        for name in OWN_EVENTS {
            assert!(sql.contains(&format!("'{name}'")), "{name}");
            assert_eq!(permission_for(name), Some(Permission::Member));
        }
    }

    #[test]
    fn own_events_go_to_their_integration_only() {
        let id = uuid::Uuid::now_v7();
        let data = serde_json::json!({"integration_id": id.to_string()});
        assert_eq!(audience("approval.decided", &data), Some(Some(id)));
        assert_eq!(
            audience("approval.decided", &serde_json::json!({})),
            Some(None)
        );
        assert_eq!(audience("invoice.finalized", &data), None);
    }
}
