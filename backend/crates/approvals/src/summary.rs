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

//! The summary of a request, for the person who decides: the operation,
//! the document it acts on (kind, number, contact), its amount excluding
//! VAT where the document has lines, and the options of the body that
//! matter (`send_peppol` of a finalize). Read when the request comes in;
//! the approver also sees the body itself.

use crate::operations::Operation;
use bigdecimal::BigDecimal;
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub value: Value,
    /// The amount excluding VAT; `None` when the operation has none or
    /// the document was not found (then a threshold asks for approval).
    pub amount: Option<BigDecimal>,
}

/// The parts of the summary the body gives, without the database.
pub fn from_body(op: &Operation, body: &Value) -> Map<String, Value> {
    let mut summary = Map::new();
    summary.insert("operation".into(), json!(op.key()));
    if let Some(document) = op.document {
        summary.insert("document".into(), json!(document.kind));
    }
    if let Some(id) = body.get("id").and_then(Value::as_str) {
        summary.insert("document_id".into(), json!(id));
    }
    if op.path == "/invoices/finalize" {
        let peppol = body
            .get("send_peppol")
            .and_then(Value::as_str)
            .is_some_and(|v| v.trim() == "true");
        summary.insert("send_peppol".into(), json!(peppol));
    }
    for field in ["name", "customer_id", "supplier_id"] {
        if let Some(v) = body.get(field).filter(|v| v.is_string()) {
            summary.insert(field.into(), v.clone());
        }
    }
    summary
}

/// The summary of a request to `op` with `body`.
pub async fn of(pool: &PgPool, op: &Operation, body: &[u8]) -> Summary {
    let parsed: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let mut summary = from_body(op, &parsed);
    let mut amount = None;
    let id = parsed
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok());
    if let (Some(document), Some(id)) = (op.document, id) {
        match read(pool, document, id).await {
            Ok(Some((number, year, contact, net))) => {
                summary.insert("document_found".into(), json!(true));
                if let Some(number) = number {
                    summary.insert("number".into(), json!(number));
                }
                if let Some(year) = year {
                    summary.insert("year".into(), json!(year));
                }
                if let Some(contact) = contact {
                    summary.insert("contact".into(), json!(contact));
                }
                if let Some(net) = net {
                    summary.insert("amount_net".into(), json!(net.with_scale(2).to_string()));
                    amount = Some(net);
                }
            }
            Ok(None) => {
                summary.insert("document_found".into(), json!(false));
            }
            Err(e) => {
                tracing::warn!("approval summary not read: {e}");
            }
        }
    }
    Summary {
        value: Value::Object(summary),
        amount,
    }
}

type Read = (Option<i32>, Option<i32>, Option<String>, Option<BigDecimal>);

async fn read(
    pool: &PgPool,
    document: crate::operations::Document,
    id: Uuid,
) -> sqlx::Result<Option<Read>> {
    // Names come from the constants of `operations`, never from input.
    let table = document.table;
    let numbered = table != "customers";
    let number = if numbered {
        "d.number, d.year"
    } else {
        "NULL::integer, NULL::integer"
    };
    let (contact, join) = match document.contact {
        Some("id") => ("d.name", String::new()),
        Some(column) => (
            "c.name",
            format!("LEFT JOIN customers c ON c.id = d.{column}"),
        ),
        None => ("NULL::varchar", String::new()),
    };
    let net = match document.lines {
        Some((lines, fk)) => {
            format!("(SELECT COALESCE(sum(l.net), 0) FROM {lines} l WHERE l.{fk} = d.id)")
        }
        None => "NULL::numeric".into(),
    };
    sqlx::query_as::<_, Read>(sqlx::AssertSqlSafe(format!(
        "SELECT {number}, {contact}::varchar, {net} FROM {table} d {join} WHERE d.id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::find;

    #[test]
    fn the_body_gives_the_operation_the_document_and_peppol() {
        let op = find("post", "/invoices/finalize").unwrap();
        let s = from_body(
            op,
            &json!({"id": "0192", "updated_at": "x", "send_peppol": "true"}),
        );
        assert_eq!(s["operation"], "POST /invoices/finalize");
        assert_eq!(s["document"], "invoice");
        assert_eq!(s["document_id"], "0192");
        assert_eq!(s["send_peppol"], true);
        let op = find("post", "/customers/create").unwrap();
        let s = from_body(op, &json!({"name": "Roos", "email": "r@example.com"}));
        assert_eq!(s["name"], "Roos");
        assert!(s.get("email").is_none());
        assert!(s.get("send_peppol").is_none());
    }
}
