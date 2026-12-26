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
    // The status of the key's own approval requests (docs/approvals.md).
    ("get", "/approvals/get"),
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
/// a removed operation; a new required parameter, request body or request
/// field; a removed parameter; a parameter, request or response field whose
/// type changed; a removed response field; a response field that may now
/// be null, or a request field that no longer accepts null; a removed value
/// of a request enum. Schemas are compared after resolving `$ref`, merging
/// `allOf` and looking into `anyOf`/`oneOf`, `items` and
/// `additionalProperties`. Additive changes (new operations, optional
/// parameters and fields, response fields, enum values in responses) are
/// not breaking: clients must ignore what they do not know.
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
            let mut ctx = Compare {
                old,
                new,
                found: &mut found,
                seen: BTreeSet::new(),
            };
            ctx.parameters(&at, op, new_op);
            let old_required = op["requestBody"]["required"].as_bool().unwrap_or(false)
                && !op["requestBody"].is_null();
            let new_required = new_op["requestBody"]["required"].as_bool().unwrap_or(false);
            if new_required && !old_required {
                ctx.found
                    .push(format!("{at}: request body is now required"));
            }
            let old_body = &op["requestBody"]["content"]["application/json"]["schema"];
            let new_body = &new_op["requestBody"]["content"]["application/json"]["schema"];
            if !old_body.is_null() && !new_body.is_null() {
                ctx.seen.clear();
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
                    ctx.found
                        .push(format!("{at} {status}: response body removed"));
                    continue;
                }
                ctx.seen.clear();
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

/// A schema after resolving references, merging `allOf` and taking `null`
/// out of `type`, `oneOf`/`anyOf` and `enum`.
#[derive(Default, Debug)]
struct Flat {
    /// The names of the referenced schemas, to compare a pair only once.
    name: Option<String>,
    types: BTreeSet<String>,
    nullable: bool,
    properties: Map<String, Value>,
    required: BTreeSet<String>,
    enumeration: Option<Vec<Value>>,
    items: Option<Value>,
    additional: Option<Value>,
    /// The alternatives of `oneOf`/`anyOf` other than `null`, when more
    /// than one is left.
    variants: Vec<Value>,
    missing: bool,
}

fn is_null_schema(schema: &Value) -> bool {
    schema.get("type") == Some(&json!("null"))
}

fn flatten(doc: &Value, schema: &Value, depth: usize) -> Flat {
    let mut flat = Flat::default();
    if depth > 32 {
        return flat;
    }
    let mut current = schema;
    for _ in 0..16 {
        match current.get("$ref").and_then(Value::as_str) {
            Some(r) => {
                let n = r.strip_prefix(SCHEMA_REF).unwrap_or(r);
                flat.name.get_or_insert_with(|| n.to_string());
                current = &doc["components"]["schemas"][n];
            }
            None => break,
        }
    }
    if current.is_null() {
        flat.missing = true;
        return flat;
    }
    match current.get("type") {
        Some(Value::String(t)) if t == "null" => flat.nullable = true,
        Some(Value::String(t)) => {
            flat.types.insert(t.clone());
        }
        Some(Value::Array(ts)) => {
            for t in ts.iter().filter_map(Value::as_str) {
                if t == "null" {
                    flat.nullable = true;
                } else {
                    flat.types.insert(t.to_string());
                }
            }
        }
        _ => {}
    }
    if current.get("nullable") == Some(&json!(true)) {
        flat.nullable = true;
    }
    if let Some(values) = current.get("enum").and_then(Value::as_array) {
        if values.iter().any(Value::is_null) {
            flat.nullable = true;
        }
        flat.enumeration = Some(values.iter().filter(|v| !v.is_null()).cloned().collect());
    }
    if let Some(props) = current.get("properties").and_then(Value::as_object) {
        flat.properties.extend(props.clone());
    }
    if let Some(req) = current.get("required").and_then(Value::as_array) {
        flat.required
            .extend(req.iter().filter_map(Value::as_str).map(str::to_string));
    }
    if let Some(items) = current.get("items") {
        flat.items = Some(items.clone());
    }
    if let Some(extra) = current.get("additionalProperties")
        && extra.is_object()
    {
        flat.additional = Some(extra.clone());
    }
    // allOf: every member applies, so their fields and requirements add up.
    for member in current["allOf"].as_array().into_iter().flatten() {
        let inner = flatten(doc, member, depth + 1);
        flat.merge(inner);
    }
    // oneOf/anyOf: `null` makes the schema nullable; a single alternative
    // left is the schema itself.
    for key in ["oneOf", "anyOf"] {
        let Some(items) = current[key].as_array() else {
            continue;
        };
        if items.iter().any(is_null_schema) {
            flat.nullable = true;
        }
        let rest: Vec<&Value> = items.iter().filter(|s| !is_null_schema(s)).collect();
        if rest.len() == 1 {
            let inner = flatten(doc, rest[0], depth + 1);
            flat.nullable |= inner.nullable;
            flat.merge(inner);
        } else {
            flat.variants.extend(rest.into_iter().cloned());
        }
    }
    flat
}

impl Flat {
    fn merge(&mut self, other: Flat) {
        if self.name.is_none() {
            self.name = other.name;
        }
        self.types.extend(other.types);
        for (k, v) in other.properties {
            self.properties.entry(k).or_insert(v);
        }
        self.required.extend(other.required);
        if self.enumeration.is_none() {
            self.enumeration = other.enumeration;
        }
        if self.items.is_none() {
            self.items = other.items;
        }
        if self.additional.is_none() {
            self.additional = other.additional;
        }
        self.variants.extend(other.variants);
    }
}

impl Compare<'_> {
    fn parameters(&mut self, at: &str, old: &Value, new: &Value) {
        let empty = Vec::new();
        let before = old["parameters"].as_array().unwrap_or(&empty);
        let after = new["parameters"].as_array().unwrap_or(&empty);
        let key = |p: &Value| {
            (
                p["name"].as_str().unwrap_or_default().to_string(),
                p["in"].as_str().unwrap_or_default().to_string(),
            )
        };
        for p in before {
            let (name, place) = key(p);
            let Some(q) = after
                .iter()
                .find(|q| key(q) == (name.clone(), place.clone()))
            else {
                self.found
                    .push(format!("{at}: parameter {name} ({place}) removed"));
                continue;
            };
            if !p["schema"].is_null() && !q["schema"].is_null() {
                self.seen.clear();
                self.schema(
                    &format!("{at}: parameter {name} ({place})"),
                    &p["schema"],
                    &q["schema"],
                    Side::Request,
                );
            }
        }
        for q in after {
            let (name, place) = key(q);
            let required = q["required"].as_bool().unwrap_or(false);
            let was = before
                .iter()
                .find(|p| key(p) == (name.clone(), place.clone()));
            if required && was.is_none_or(|p| !p["required"].as_bool().unwrap_or(false)) {
                self.found
                    .push(format!("{at}: parameter {name} ({place}) is now required"));
            }
        }
    }

    fn schema(&mut self, at: &str, old: &Value, new: &Value, side: Side) {
        let o = flatten(self.old, old, 0);
        let n = flatten(self.new, new, 0);
        if n.missing && !o.missing {
            self.found.push(format!("{at}: schema removed"));
            return;
        }
        match side {
            Side::Response if n.nullable && !o.nullable => {
                self.found.push(format!("{at}: may now be null"));
            }
            Side::Request if o.nullable && !n.nullable => {
                self.found.push(format!("{at}: no longer accepts null"));
            }
            _ => {}
        }
        // A pair of named schemas is compared once below this point (recursive schemas).
        if let (Some(on), Some(nn)) = (&o.name, &n.name)
            && !self.seen.insert((on.clone(), nn.clone()))
        {
            return;
        }
        if !o.types.is_empty() && !n.types.is_empty() && o.types != n.types {
            // A response may only narrow, a request only widen.
            let ok = match side {
                Side::Response => n.types.is_subset(&o.types),
                Side::Request => o.types.is_subset(&n.types),
            };
            if !ok {
                self.found.push(format!(
                    "{at}: type changed from {:?} to {:?}",
                    o.types, n.types
                ));
                return;
            }
        }
        if side == Side::Request
            && let (Some(old_e), Some(new_e)) = (&o.enumeration, &n.enumeration)
        {
            for v in old_e {
                if !new_e.contains(v) {
                    self.found
                        .push(format!("{at}: value {v} no longer accepted"));
                }
            }
        }
        match side {
            Side::Request => {
                for field in n.required.difference(&o.required) {
                    self.found
                        .push(format!("{at}: field {field} is now required"));
                }
            }
            Side::Response => {
                for field in o.properties.keys() {
                    if !n.properties.contains_key(field) {
                        self.found.push(format!("{at}: field {field} removed"));
                    }
                }
                for field in o.required.difference(&n.required) {
                    if n.properties.contains_key(field) {
                        self.found
                            .push(format!("{at}: field {field} is no longer always present"));
                    }
                }
            }
        }
        for (field, old_p) in &o.properties {
            if let Some(new_p) = n.properties.get(field) {
                self.schema(&format!("{at}.{field}"), old_p, new_p, side);
            }
        }
        if let (Some(oi), Some(ni)) = (&o.items, &n.items) {
            self.schema(&format!("{at}[]"), oi, ni, side);
        }
        if let (Some(oa), Some(na)) = (&o.additional, &n.additional) {
            self.schema(&format!("{at}{{*}}"), oa, na, side);
        }
        // Alternatives are compared in order; a response may not gain one,
        // a request may not lose one.
        for (i, (ov, nv)) in o.variants.iter().zip(n.variants.iter()).enumerate() {
            self.schema(&format!("{at}|{i}"), ov, nv, side);
        }
        let (before, after) = (o.variants.len(), n.variants.len());
        match side {
            Side::Response if after > before && before > 0 => {
                self.found
                    .push(format!("{at}: {} more alternatives", after - before));
            }
            Side::Request if after < before => {
                self.found
                    .push(format!("{at}: {} alternatives removed", before - after));
            }
            _ => {}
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

    /// Issue 10, part 2: a `get` whose data is an `allOf`, a query
    /// parameter and an optional body, as the snapshot has them.
    fn nested() -> Value {
        doc(
            json!({
                "/api/v1/invoices/get": { "get": {
                    "parameters": [{"name": "uuid", "in": "query", "required": true,
                                    "schema": {"type": "string"}}],
                    "responses": { "200": { "content": { "application/json": { "schema":
                        {"$ref": "#/components/schemas/Envelope"} } } } }
                } },
                "/api/v1/invoices/finalize": { "post": {
                    "requestBody": { "required": false, "content": { "application/json": {
                        "schema": {"$ref": "#/components/schemas/Finalize"} } } },
                    "responses": {}
                } }
            }),
            json!({
                "Envelope": { "type": "object", "properties": { "data": { "allOf": [
                    {"$ref": "#/components/schemas/Invoice"},
                    {"type": "object", "required": ["lines"], "properties": {
                        "lines": {"type": "array", "items": {"type": "object", "properties": {
                            "amount": {"type": "string"}}}}}}
                ] } } },
                "Invoice": { "type": "object", "required": ["id", "number"], "properties": {
                    "id": {"type": "string"}, "number": {"type": "integer"},
                    "note": {"oneOf": [{"type": "null"}, {"$ref": "#/components/schemas/Note"}]} } },
                "Note": { "type": "object", "properties": { "text": {"type": "string"} } },
                "Finalize": { "type": "object", "properties": { "peppol": {"type": "boolean"} } }
            }),
        )
    }

    #[test]
    fn nested_parameter_body_and_null_changes_are_breaking() {
        let at = "GET /api/v1/invoices/get";
        // A field removed inside allOf, in the referenced member and in the
        // inline one (an array item).
        let mut new = nested();
        new["components"]["schemas"]["Invoice"]["properties"]
            .as_object_mut()
            .unwrap()
            .remove("number");
        new["components"]["schemas"]["Envelope"]["properties"]["data"]["allOf"][1]["properties"]
            ["lines"]["items"]["properties"] = json!({});
        assert_eq!(
            breaking_changes(&nested(), &new),
            vec![
                format!("{at} 200.data: field number removed"),
                format!("{at} 200.data.lines[]: field amount removed"),
            ]
        );
        // A query parameter from string to integer.
        let mut new = nested();
        new["paths"]["/api/v1/invoices/get"]["get"]["parameters"][0]["schema"] =
            json!({"type": "integer"});
        assert_eq!(
            breaking_changes(&nested(), &new),
            vec![format!(
                "{at}: parameter uuid (query): type changed from {{\"string\"}} to {{\"integer\"}}"
            )]
        );
        // An optional body made mandatory.
        let mut new = nested();
        new["paths"]["/api/v1/invoices/finalize"]["post"]["requestBody"]["required"] = json!(true);
        assert_eq!(
            breaking_changes(&nested(), &new),
            vec!["POST /api/v1/invoices/finalize: request body is now required"]
        );
        // A response field that may now be null, directly and through allOf.
        let mut new = nested();
        new["components"]["schemas"]["Invoice"]["properties"]["id"] =
            json!({"type": ["string", "null"]});
        new["components"]["schemas"]["Note"]["properties"]["text"] =
            json!({"oneOf": [{"type": "string"}, {"type": "null"}]});
        assert_eq!(
            breaking_changes(&nested(), &new),
            vec![
                format!("{at} 200.data.id: may now be null"),
                format!("{at} 200.data.note.text: may now be null"),
            ]
        );
        // A request field that no longer accepts null.
        let mut old = nested();
        old["components"]["schemas"]["Finalize"]["properties"]["peppol"] =
            json!({"type": ["boolean", "null"]});
        assert_eq!(
            breaking_changes(&old, &nested()),
            vec!["POST /api/v1/invoices/finalize request.peppol: no longer accepts null"]
        );
    }

    #[test]
    fn an_optional_request_field_or_a_nullable_one_already_null_passes() {
        let mut new = nested();
        new["components"]["schemas"]["Finalize"]["properties"]["note"] =
            json!({"type": ["string", "null"]});
        new["components"]["schemas"]["Invoice"]["properties"]["total"] = json!({"type": "string"});
        // Already nullable stays nullable; a query parameter widened to a
        // union of types is accepted.
        new["paths"]["/api/v1/invoices/get"]["get"]["parameters"][0]["schema"] =
            json!({"type": ["string", "integer"]});
        assert_eq!(breaking_changes(&nested(), &new), Vec::<String>::new());
    }

    /// The committed snapshot holds `allOf`: the checker must see inside
    /// it (a nested field removed from the real document is found).
    #[test]
    fn the_snapshot_is_checked_inside_allof() {
        let snapshot: Value =
            serde_json::from_str(include_str!("../../testing/openapi-v1.json")).unwrap();
        assert_eq!(breaking_changes(&snapshot, &snapshot), Vec::<String>::new());
        let mut new = snapshot.clone();
        let schemas = new["components"]["schemas"].as_object_mut().unwrap();
        let (name, field) = schemas
            .iter()
            .find_map(|(name, s)| {
                s["properties"]["data"]["allOf"][1]["properties"]
                    .as_object()
                    .and_then(|p| p.keys().next().cloned())
                    .map(|f| (name.clone(), f))
            })
            .expect("a schema with allOf data");
        schemas[&name]["properties"]["data"]["allOf"][1]["properties"]
            .as_object_mut()
            .unwrap()
            .remove(&field);
        let found = breaking_changes(&snapshot, &new);
        assert!(
            found
                .iter()
                .any(|f| f.ends_with(&format!("data: field {field} removed"))),
            "{found:?}"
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
