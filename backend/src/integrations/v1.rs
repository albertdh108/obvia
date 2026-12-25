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

//! The public, versioned API: `/api/v1/...` (ADR 0018,
//! `docs/integrations.md`, "Versioning").
//!
//! Version 1 is an explicit subset of the routes, [`PUBLIC_V1`]: the same
//! handlers, permissions and layers as under `/api/...`, which the screens
//! keep using. A route outside the list answers 404 under `/api/v1`. The
//! OpenAPI document of version 1 ([`document`]) holds only these
//! operations and the schemas they use; a committed snapshot
//! (`backend/testing/openapi-v1.json`) and [`breaking_changes`] make a
//! breaking change to version 1 fail the tests and CI.

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The prefix of version 1, after `/api`.
pub const PREFIX: &str = "/v1";

pub const NOT_IN_V1: &str = "Ez az útvonal nem része a nyilvános API első verziójának";

/// The operations of version 1: method and path as under `/api`. Adding
/// one is an additive change; removing or changing one is breaking (a new
/// version, `docs/integrations.md`, "Deprecation").
pub const PUBLIC_V1: &[(&str, &str)] = &[
    // Contacts (customers and suppliers).
    ("get", "/customers/list"),
    ("get", "/customers/get"),
    ("post", "/customers/create"),
    ("put", "/customers/update"),
    // Products, taxes, warehouses, stock.
    ("get", "/products/list"),
    ("get", "/products/get"),
    ("get", "/taxes/list"),
    ("get", "/warehouses/list"),
    ("get", "/inventory/list"),
    ("get", "/inventory/get"),
    // Quotes.
    ("get", "/quotes/list"),
    ("get", "/quotes/get"),
    ("post", "/quotes/create"),
    ("post", "/quotes/issue"),
    ("get", "/quotes/print"),
    // Sales orders and deliveries.
    ("get", "/sales_orders/list"),
    ("get", "/sales_orders/get"),
    ("post", "/sales_orders/create"),
    ("post", "/sales_orders/confirm"),
    ("get", "/delivery_notes/list"),
    ("get", "/delivery_notes/get"),
    ("post", "/delivery_notes/validate"),
    // Sales invoices and credit notes.
    ("get", "/invoices/list"),
    ("get", "/invoices/get"),
    ("post", "/invoices/create"),
    ("post", "/invoices/finalize"),
    ("post", "/invoices/credit"),
    ("get", "/invoices/print"),
    // Purchases.
    ("get", "/purchase_invoices/list"),
    ("get", "/purchase_invoices/get"),
    ("post", "/purchase_invoices/create"),
    ("get", "/purchase_orders/list"),
    ("get", "/purchase_orders/get"),
    ("post", "/purchase_orders/create"),
    ("post", "/purchase_orders/confirm"),
    ("get", "/purchase_receipts/list"),
    ("get", "/purchase_receipts/get"),
    ("post", "/purchase_receipts/validate"),
    // Supplier payments.
    ("get", "/payments/list"),
    ("get", "/payments/get"),
];

/// Whether the request (method and path under `/api/v1`) is in version 1.
pub fn is_public(method: &str, path: &str) -> bool {
    PUBLIC_V1
        .iter()
        .any(|(m, p)| m.eq_ignore_ascii_case(method) && *p == path)
}

async fn only_public(request: Request, next: Next) -> Response {
    if is_public(request.method().as_str(), request.uri().path()) {
        return next.run(request).await;
    }
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({ "error": { "message": NOT_IN_V1, "code": "not_in_v1" } })),
    )
        .into_response()
}

/// The routes of version 1: `routes` (all routes, without layers) limited
/// to [`PUBLIC_V1`]; the caller adds the same layers as to `/api`.
pub fn only_v1(routes: Router) -> Router {
    routes.layer(axum::middleware::from_fn(only_public))
}

/// The OpenAPI document of version 1, from the document of the whole API:
/// only the operations of [`PUBLIC_V1`] that this build has, under
/// `/api/v1`, and the schemas they use.
pub fn document(full: &utoipa::openapi::OpenApi) -> utoipa::openapi::OpenApi {
    let mut doc = full.clone();
    doc.paths.paths.clear();
    for (method, path) in PUBLIC_V1 {
        let Some(item) = full.paths.paths.get(&format!("/api{path}")) else {
            continue;
        };
        let operation = match *method {
            "get" => item.get.clone(),
            "post" => item.post.clone(),
            "put" => item.put.clone(),
            "delete" => item.delete.clone(),
            _ => None,
        };
        let Some(mut operation) = operation else {
            continue;
        };
        if matches!(*method, "post" | "put") {
            operation
                .parameters
                .get_or_insert_with(Vec::new)
                .push(utoipa::openapi::RefOr::T(idempotency_parameter()));
        }
        let entry = doc
            .paths
            .paths
            .entry(format!("/api{PREFIX}{path}"))
            .or_default();
        match *method {
            "get" => entry.get = Some(operation),
            "post" => entry.post = Some(operation),
            "put" => entry.put = Some(operation),
            _ => entry.delete = Some(operation),
        }
    }
    doc.info.title = "Obvia public API".into();
    doc.info.version = "1".into();
    doc.info.description = Some(
        "Version 1 of the integration API of Obvia (docs/integrations.md). Authenticate \
         with an API key (Authorization: Bearer obv_...) or a user token."
            .into(),
    );
    doc.tags = None;
    // The schemas the operations reach, and nothing else.
    let full_json = serde_json::to_value(full).unwrap_or_default();
    let paths_json = serde_json::to_value(&doc.paths).unwrap_or_default();
    let mut wanted = BTreeSet::new();
    collect_refs(&paths_json, &full_json, &mut wanted);
    if let Some(components) = doc.components.as_mut() {
        components.schemas.retain(|name, _| wanted.contains(name));
        components.responses.clear();
    }
    doc
}

/// The optional `Idempotency-Key` header of a `POST` or `PUT`
/// (`super::idempotency`).
fn idempotency_parameter() -> utoipa::openapi::path::Parameter {
    use utoipa::openapi::path::{ParameterBuilder, ParameterIn};
    use utoipa::openapi::{ObjectBuilder, Required, Type};
    ParameterBuilder::new()
        .name("Idempotency-Key")
        .parameter_in(ParameterIn::Header)
        .required(Required::False)
        .description(Some(
            "Sent again with a retried request, the server does the work once and replays \
             the stored response for 24 hours (docs/integrations.md, \"Idempotency\").",
        ))
        .schema(Some(
            ObjectBuilder::new()
                .schema_type(Type::String)
                .min_length(Some(1))
                .max_length(Some(255)),
        ))
        .build()
}

const SCHEMA_REF: &str = "#/components/schemas/";

fn collect_refs(value: &Value, full: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(r)) = map.get("$ref")
                && let Some(name) = r.strip_prefix(SCHEMA_REF)
                && found.insert(name.to_string())
                && let Some(schema) = full["components"]["schemas"].get(name)
            {
                collect_refs(schema, full, found);
            }
            for v in map.values() {
                collect_refs(v, full, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_refs(v, full, found)),
        _ => {}
    }
}

/// The breaking changes from `old` to `new` (two documents of version 1):
/// a removed operation; a new required parameter or request field; a
/// removed parameter; a request or response field whose type changed; a
/// removed response field; a removed value of a request enum. Additive
/// changes (new operations, optional parameters and fields, response
/// fields, enum values in responses) are not breaking: clients must
/// ignore what they do not know.
pub fn breaking_changes(old: &Value, new: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let empty = Map::new();
    for (path, item) in old["paths"].as_object().unwrap_or(&empty) {
        for (method, op) in item.as_object().unwrap_or(&empty) {
            let at = format!("{} {path}", method.to_uppercase());
            let Some(new_op) = new["paths"].get(path).and_then(|i| i.get(method)) else {
                found.push(format!("{at}: operation removed"));
                continue;
            };
            parameters(&at, op, new_op, &mut found);
            let old_body = &op["requestBody"]["content"]["application/json"]["schema"];
            let new_body = &new_op["requestBody"]["content"]["application/json"]["schema"];
            if !old_body.is_null() || !new_body.is_null() {
                let mut ctx = Compare {
                    old,
                    new,
                    found: &mut found,
                    seen: BTreeSet::new(),
                };
                ctx.schema(&format!("{at} request"), old_body, new_body, Side::Request);
            }
            for (status, response) in op["responses"].as_object().unwrap_or(&empty) {
                let old_schema = &response["content"]["application/json"]["schema"];
                if old_schema.is_null() {
                    continue;
                }
                let new_schema =
                    &new_op["responses"][status]["content"]["application/json"]["schema"];
                if new_schema.is_null() {
                    found.push(format!("{at} {status}: response body removed"));
                    continue;
                }
                let mut ctx = Compare {
                    old,
                    new,
                    found: &mut found,
                    seen: BTreeSet::new(),
                };
                ctx.schema(
                    &format!("{at} {status}"),
                    old_schema,
                    new_schema,
                    Side::Response,
                );
            }
        }
    }
    found
}

fn parameters(at: &str, old: &Value, new: &Value, found: &mut Vec<String>) {
    let list = |op: &Value| -> Vec<(String, String, bool)> {
        op["parameters"]
            .as_array()
            .map(|ps| {
                ps.iter()
                    .map(|p| {
                        (
                            p["name"].as_str().unwrap_or_default().to_string(),
                            p["in"].as_str().unwrap_or_default().to_string(),
                            p["required"].as_bool().unwrap_or(false),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let (before, after) = (list(old), list(new));
    for (name, place, _) in &before {
        if !after.iter().any(|(n, p, _)| n == name && p == place) {
            found.push(format!("{at}: parameter {name} ({place}) removed"));
        }
    }
    for (name, place, required) in &after {
        let was = before.iter().find(|(n, p, _)| n == name && p == place);
        if *required && was.is_none_or(|(_, _, r)| !r) {
            found.push(format!("{at}: parameter {name} ({place}) is now required"));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Request,
    Response,
}

struct Compare<'a> {
    old: &'a Value,
    new: &'a Value,
    found: &'a mut Vec<String>,
    seen: BTreeSet<(String, String)>,
}

fn resolve<'v>(doc: &'v Value, schema: &'v Value) -> (&'v Value, Option<String>) {
    let mut current = schema;
    let mut name = None;
    for _ in 0..16 {
        match current.get("$ref").and_then(Value::as_str) {
            Some(r) => {
                let n = r.strip_prefix(SCHEMA_REF).unwrap_or(r);
                name = Some(n.to_string());
                current = &doc["components"]["schemas"][n];
            }
            None => break,
        }
    }
    // A nullable wrapper (`oneOf: [null, X]`) compares as X.
    if let Some(items) = current.get("oneOf").and_then(Value::as_array)
        && items.len() == 2
        && let Some(other) = items.iter().find(|s| s.get("type") != Some(&json!("null")))
        && items.iter().any(|s| s.get("type") == Some(&json!("null")))
    {
        let (inner, inner_name) = resolve(doc, other);
        return (inner, inner_name.or(name));
    }
    (current, name)
}

/// The types of a schema, without `null`.
fn types(schema: &Value) -> BTreeSet<String> {
    match schema.get("type") {
        Some(Value::String(t)) => [t.clone()].into_iter().collect(),
        Some(Value::Array(ts)) => ts
            .iter()
            .filter_map(Value::as_str)
            .filter(|t| *t != "null")
            .map(str::to_string)
            .collect(),
        _ => BTreeSet::new(),
    }
}

impl Compare<'_> {
    fn schema(&mut self, at: &str, old: &Value, new: &Value, side: Side) {
        let (old_s, old_name) = resolve(self.old, old);
        let (new_s, new_name) = resolve(self.new, new);
        // A pair of named schemas is compared once (recursive schemas).
        if let (Some(o), Some(n)) = (&old_name, &new_name)
            && !self.seen.insert((o.clone(), n.clone()))
        {
            return;
        }
        if new_s.is_null() && !old_s.is_null() {
            self.found.push(format!("{at}: schema removed"));
            return;
        }
        let (old_t, new_t) = (types(old_s), types(new_s));
        if !old_t.is_empty() && !new_t.is_empty() && old_t != new_t {
            // A response may only narrow, a request only widen.
            let ok = match side {
                Side::Response => new_t.is_subset(&old_t),
                Side::Request => old_t.is_subset(&new_t),
            };
            if !ok {
                self.found
                    .push(format!("{at}: type changed from {old_t:?} to {new_t:?}"));
                return;
            }
        }
        if side == Side::Request
            && let (Some(old_e), Some(new_e)) = (old_s["enum"].as_array(), new_s["enum"].as_array())
        {
            for v in old_e {
                if !new_e.contains(v) {
                    self.found
                        .push(format!("{at}: value {v} no longer accepted"));
                }
            }
        }
        let empty = Map::new();
        let old_props = old_s["properties"].as_object().unwrap_or(&empty);
        let new_props = new_s["properties"].as_object().unwrap_or(&empty);
        let required = |s: &Value| -> BTreeSet<String> {
            s["required"]
                .as_array()
                .map(|r| {
                    r.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        let (old_req, new_req) = (required(old_s), required(new_s));
        match side {
            Side::Request => {
                for field in new_req.difference(&old_req) {
                    self.found
                        .push(format!("{at}: field {field} is now required"));
                }
            }
            Side::Response => {
                for field in old_props.keys() {
                    if !new_props.contains_key(field) {
                        self.found.push(format!("{at}: field {field} removed"));
                    }
                }
                for field in old_req.difference(&new_req) {
                    if new_props.contains_key(field) {
                        self.found
                            .push(format!("{at}: field {field} is no longer always present"));
                    }
                }
            }
        }
        for (field, old_p) in old_props {
            if let Some(new_p) = new_props.get(field) {
                self.schema(&format!("{at}.{field}"), old_p, new_p, side);
            }
        }
        if !old_s["items"].is_null() {
            let (o, n) = (old_s["items"].clone(), new_s["items"].clone());
            self.schema(&format!("{at}[]"), &o, &n, side);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn doc(paths: Value, schemas: Value) -> Value {
        json!({ "openapi": "3.1.0", "info": {"title": "t", "version": "x"}, "paths": paths,
                "components": { "schemas": schemas } })
    }

    fn base() -> Value {
        doc(
            json!({
                "/api/v1/customers/create": { "post": {
                    "parameters": [{"name": "dry", "in": "query", "required": false}],
                    "requestBody": { "content": { "application/json": { "schema":
                        {"$ref": "#/components/schemas/Input"} } } },
                    "responses": { "201": { "content": { "application/json": { "schema":
                        {"$ref": "#/components/schemas/Customer"} } } } }
                } }
            }),
            json!({
                "Input": { "type": "object", "required": ["name"], "properties": {
                    "name": {"type": "string"}, "kind": {"type": "string", "enum": ["a", "b"]} } },
                "Customer": { "type": "object", "required": ["id"], "properties": {
                    "id": {"type": "string"}, "name": {"type": ["string", "null"]},
                    "parent": {"$ref": "#/components/schemas/Customer"} } }
            }),
        )
    }

    #[test]
    fn the_same_document_or_additions_are_not_breaking() {
        assert_eq!(breaking_changes(&base(), &base()), Vec::<String>::new());
        let mut new = base();
        new["paths"]["/api/v1/products/list"] = json!({"get": {"responses": {}}});
        new["components"]["schemas"]["Customer"]["properties"]["email"] = json!({"type": "string"});
        new["components"]["schemas"]["Input"]["properties"]["note"] = json!({"type": "string"});
        new["paths"]["/api/v1/customers/create"]["post"]["parameters"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "page", "in": "query", "required": false}));
        assert_eq!(breaking_changes(&base(), &new), Vec::<String>::new());
    }

    #[test]
    fn removals_new_requirements_and_type_changes_are_breaking() {
        let mut new = base();
        new["paths"]["/api/v1/customers/create"]["post"]["parameters"] =
            json!([{"name": "tenant", "in": "query", "required": true}]);
        new["components"]["schemas"]["Input"]["required"] = json!(["name", "kind"]);
        new["components"]["schemas"]["Input"]["properties"]["kind"]["enum"] = json!(["a"]);
        new["components"]["schemas"]["Customer"]["properties"]
            .as_object_mut()
            .unwrap()
            .remove("name");
        new["components"]["schemas"]["Customer"]["properties"]["id"] = json!({"type": "integer"});
        let found = breaking_changes(&base(), &new);
        assert_eq!(
            found,
            vec![
                "POST /api/v1/customers/create: parameter dry (query) removed",
                "POST /api/v1/customers/create: parameter tenant (query) is now required",
                "POST /api/v1/customers/create request: field kind is now required",
                "POST /api/v1/customers/create request.kind: value \"b\" no longer accepted",
                "POST /api/v1/customers/create 201: field name removed",
                "POST /api/v1/customers/create 201.id: type changed from {\"string\"} to {\"integer\"}",
            ]
        );
        let mut gone = base();
        gone["paths"] = json!({});
        assert_eq!(
            breaking_changes(&base(), &gone),
            vec!["POST /api/v1/customers/create: operation removed"]
        );
    }

    #[test]
    fn the_v1_document_holds_only_public_operations_and_their_schemas() {
        let full = crate::common::api_docs::document();
        let v1 = serde_json::to_value(document(&full)).unwrap();
        let paths: Vec<&String> = v1["paths"].as_object().unwrap().keys().collect();
        assert!(paths.contains(&&"/api/v1/customers/list".to_string()));
        assert!(paths.iter().all(|p| p.starts_with("/api/v1/")));
        assert!(v1["paths"].get("/api/v1/roles/list").is_none());
        assert!(
            v1["paths"]["/api/v1/customers/list"]
                .get("delete")
                .is_none()
        );
        let full_json = serde_json::to_value(&full).unwrap();
        let schemas = v1["components"]["schemas"].as_object().unwrap();
        assert!(!schemas.is_empty());
        assert!(
            schemas.len()
                < full_json["components"]["schemas"]
                    .as_object()
                    .unwrap()
                    .len()
        );
        // Every reference resolves inside the document.
        let mut refs = BTreeSet::new();
        collect_refs(&v1["paths"], &v1, &mut refs);
        assert!(refs.iter().all(|r| schemas.contains_key(r)), "{refs:?}");
        assert_eq!(v1["info"]["version"], "1");
    }

    #[test]
    fn public_routes_are_listed_once() {
        let unique: BTreeSet<_> = PUBLIC_V1.iter().collect();
        assert_eq!(unique.len(), PUBLIC_V1.len());
        assert!(is_public("GET", "/customers/list"));
        assert!(!is_public("DELETE", "/customers/delete"));
        assert!(!is_public("GET", "/roles/list"));
    }
}
