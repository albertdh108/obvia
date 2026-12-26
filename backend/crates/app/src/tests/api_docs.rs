/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

//! The API document of the whole application (moved from
//! `obvia::common::api_docs` with the workspace, ADR 0017).

use axum::Router;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use obvia::common::tests::MockAppState;
use obvia::tenant::customers;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

fn assert_local_references_resolve(value: &Value, document: &Value) {
    match value {
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str)
                && let Some(pointer) = reference.strip_prefix('#')
            {
                assert!(
                    document.pointer(pointer).is_some(),
                    "unresolved reference: {reference}"
                );
            }
            for child in object.values() {
                assert_local_references_resolve(child, document);
            }
        }
        Value::Array(array) => {
            for child in array {
                assert_local_references_resolve(child, document);
            }
        }
        _ => {}
    }
}

#[test]
fn operation_ids_are_unique() {
    let document = serde_json::to_value(crate::api_doc()).unwrap();
    let mut operation_ids = std::collections::HashMap::new();
    for (path, path_item) in document["paths"].as_object().unwrap() {
        for (method, operation) in path_item.as_object().unwrap() {
            let operation_id = operation["operationId"].as_str().unwrap();
            let previous = operation_ids.insert(operation_id, (method, path));
            assert!(
                previous.is_none(),
                "duplicate operationId {operation_id}: {previous:?} and {method} {path}"
            );
        }
    }
}

#[test]
fn customer_and_activity_lists_have_distinct_operations() {
    let document = serde_json::to_value(crate::api_doc()).unwrap();
    let customer_list = &document["paths"]["/api/customers/list"]["get"];
    let activity_list = &document["paths"]["/api/activity_feed/list"]["get"];

    assert_ne!(customer_list["operationId"], activity_list["operationId"]);
    assert!(
        customer_list["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .all(|parameter| parameter["name"] != "resource_id")
    );
    assert!(
        activity_list["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|parameter| parameter["name"] == "resource_id" && parameter["required"] == true)
    );
}

#[test]
fn backend_openapi_contract() {
    let document = serde_json::to_value(crate::api_doc()).unwrap();
    assert_local_references_resolve(&document, &document);
    // The counts pin the full build.
    if !cfg!(feature = "full") {
        return;
    }
    let paths = document["paths"].as_object().unwrap();
    assert_eq!(paths.len(), 436);
    for (prefix, expected_count) in [
        ("/api/auth/", 8),
        ("/api/users/", 6),
        ("/api/access", 1),
        ("/api/members/", 5),
        ("/api/invitations/", 7),
        ("/api/roles/", 4),
        ("/api/modules/", 3),
        ("/api/integrations/", 12),
        ("/api/mcp/", 2),
        ("/api/data_import/", 18),
        ("/api/audit_log/", 2),
        ("/api/tenants/", 6),
        ("/api/accounts/", 7),
        ("/api/fiscal_years/", 6),
        ("/api/journals/", 7),
        ("/api/journal_entries/", 7),
        ("/api/invoicing_settings/", 2),
        ("/api/vat_returns/", 9),
        ("/api/vat_listings/", 4),
        ("/api/countries", 3),
        ("/api/onboarding", 2),
        ("/api/quotes/", 11),
        ("/api/sales_orders/", 11),
        ("/api/delivery_notes/", 7),
        ("/api/invoices/", 9),
        ("/api/import_declarations/", 6),
        ("/api/accounting_reports/", 2),
        ("/api/year_end/", 3),
        ("/api/fiches_28150/", 4),
        ("/api/annual_accounts/", 6),
        ("/api/opening_balances/", 6),
        ("/api/payments/", 10),
        ("/api/currencies/", 8),
        ("/api/batch_payments/", 12),
        ("/api/followup/", 14),
        ("/api/stock_valuation/", 14),
        ("/api/landed_costs/", 7),
        ("/api/purchase_orders/", 22),
        ("/api/supplier_prices/", 4),
        ("/api/purchase_receipts/", 8),
        ("/api/assets/", 21),
        ("/api/partner_reports/", 6),
        ("/api/activity_feed/", 1),
        ("/api/address/", 1),
        ("/api/comments/", 2),
        ("/api/customers/", 9),
        ("/api/handover_and_acceptance/", 7),
        ("/api/inventory/", 8),
        ("/api/inventory_movements/", 8),
        ("/api/inventory_reservations/", 8),
        ("/api/owner_profile/", 2),
        ("/api/peppol/", 9),
        ("/api/products/", 8),
        ("/api/services/", 8),
        ("/api/tasks/", 8),
        ("/api/taxes/", 8),
        ("/api/warehouses/", 7),
        ("/api/worksheets/", 8),
    ] {
        assert_eq!(
            paths.keys().filter(|path| path.starts_with(prefix)).count(),
            expected_count,
            "unexpected operation count for {prefix}"
        );
    }
    for (path, path_item) in paths {
        for (method, operation) in path_item.as_object().unwrap() {
            assert!(
                operation["summary"].is_string(),
                "missing summary: {method} {path}"
            );
            assert!(
                operation["responses"]
                    .as_object()
                    .is_some_and(|responses| !responses.is_empty()),
                "missing responses: {method} {path}"
            );
            if path != "/api/auth/t/logout"
                && (operation["responses"].get("200").is_some()
                    || operation["responses"].get("201").is_some())
            {
                let success = operation["responses"]
                    .get("200")
                    .or_else(|| operation["responses"].get("201"))
                    .unwrap();
                assert!(
                    success["content"].as_object().is_some(),
                    "missing response schema: {method} {path}"
                );
            }
            if path.starts_with("/api/auth/")
                || path == "/api/invitations/preview"
                || path == "/api/invitations/register"
            {
                assert!(operation.get("security").is_none(), "public path {path}");
            } else {
                assert_eq!(
                    operation["security"][0]["bearer_auth"],
                    serde_json::json!([]),
                    "{path}"
                );
            }
            if path == "/api/purchase_invoices/attachments/upload"
                || path == "/api/bank_statements/import"
                || path == "/api/opening_balances/import"
                || path == "/api/data_import/upload"
            {
                assert!(
                    operation["requestBody"]["content"]["multipart/form-data"]["schema"]
                        .is_object(),
                    "missing multipart schema: {path}"
                );
            } else if method == "put"
                || (method == "post"
                    && path != "/api/auth/t/refresh"
                    && path != "/api/auth/t/logout")
                || path == "/api/auth/resend_email_verification"
            {
                assert!(
                    operation["requestBody"]["content"]["application/json"]["schema"].is_object(),
                    "missing request schema: {method} {path}"
                );
            }
        }
    }
    let operations = [
        ("get", "get"),
        ("get_resolved", "get"),
        ("get_full", "get"),
        ("list", "get"),
        ("create", "post"),
        ("update", "put"),
        ("delete", "delete"),
        ("print", "get"),
    ];
    for (endpoint, method) in operations {
        let operation = &paths[&format!("/api/customers/{endpoint}")][method];
        assert!(operation.is_object(), "missing {method} {endpoint}");
        assert_eq!(
            operation["security"][0]["bearer_auth"],
            serde_json::json!([])
        );
        assert!(operation["responses"]["400"].is_object());
        assert!(operation["responses"]["401"]["content"]["text/plain"].is_object());
        assert!(operation["responses"]["401"]["content"]["application/json"].is_object());
    }
    assert_eq!(
        document["components"]["securitySchemes"]["bearer_auth"]["scheme"],
        "bearer"
    );
    assert_eq!(
        document["components"]["securitySchemes"]["bearer_auth"]["bearerFormat"],
        "JWT"
    );

    let get = &paths["/api/customers/get"]["get"];
    assert_eq!(get["parameters"][0]["name"], "uuid");
    assert_eq!(get["parameters"][0]["in"], "query");
    assert_eq!(get["parameters"][0]["required"], true);
    let list = &paths["/api/customers/list"]["get"];
    assert_eq!(list["parameters"][0]["name"], "q");
    assert_eq!(list["parameters"][0]["required"], false);

    let create = &paths["/api/customers/create"]["post"];
    assert!(create["requestBody"]["content"]["application/json"]["schema"].is_object());
    assert!(create["responses"]["201"]["content"]["application/json"].is_object());
    assert!(create["responses"]["409"].is_object());
    assert!(create["responses"]["422"].is_object());
    let print = &paths["/api/customers/print"]["get"]["responses"]["200"];
    assert!(print["content"]["application/pdf"].is_object());
    assert!(print["headers"]["Content-Disposition"].is_object());

    let schemas = &document["components"]["schemas"];
    assert!(schemas.get("JsonObjectSchema").is_none());
    for schema in [
        "LoginResponse",
        "Claims",
        "PublicTenantManaged",
        "PublicTenant",
        "NewTokenResponse",
        "ActivityFeedResolved",
        "SelectOption",
        "Comment",
        "HandoverAndAcceptance",
        "HandoverAndAcceptanceFull",
        "Inventory",
        "InventoryResolved",
        "InventoryMovement",
        "InventoryMovementResolved",
        "InventoryReservation",
        "InventoryReservationResolved",
        "OwnerProfileFull",
        "Product",
        "ProductResolved",
        "Service",
        "ServiceResolved",
        "Task",
        "TaskResolved",
        "Tax",
        "TaxResolved",
        "Warehouse",
        "WarehouseResolved",
        "Worksheet",
        "WorksheetResolved",
    ] {
        assert!(
            schemas.get(schema).is_some(),
            "missing response schema {schema}"
        );
    }
    let tax_select_list = &paths["/api/taxes/select_list"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"];
    assert!(
        tax_select_list["$ref"]
            .as_str()
            .unwrap()
            .contains("SelectOption")
    );
    assert!(schemas["SelectOption"]["properties"]["value"].is_object());
    assert!(schemas["SelectOption"]["properties"]["title"].is_object());
    let tax_page = &paths["/api/taxes/list"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"];
    assert!(
        tax_page
            .as_str()
            .unwrap()
            .contains("SuccessResponse_PaginatorMeta_Vec_TaxResolved")
    );
    let login = &paths["/api/auth/login"]["post"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"];
    assert!(login.as_str().unwrap().contains("LoginResponse"));
    assert_eq!(
        get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/SuccessResponse_EmptyType_Customer"
    );
    assert!(
        schemas["SuccessResponse_EmptyType_Customer"]["properties"]["data"]["properties"]["id"]
            .is_object()
    );
    assert!(schemas["SuccessResponse_EmptyType_Customer"]["properties"]["meta"].is_object());
    assert!(
        schemas["SuccessResponse_EmptyType_Customer"]["properties"]
            .get("status_code")
            .is_none()
    );
    assert!(schemas["SuccessResponse_PaginatorMeta_Vec_CustomerFull"]["properties"]["meta"]["properties"]["total"].is_object());
    let error_response_ref =
        create["responses"]["422"]["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .unwrap();
    let error_response_name = error_response_ref.rsplit('/').next().unwrap();
    let error_response = &schemas[error_response_name];
    assert!(error_response["properties"].get("status_code").is_none());
    let error_body = &error_response["properties"]["error"];
    assert!(error_body["properties"]["message"].is_object());
    assert!(error_body["properties"]["fields"].is_object());
    assert!(schemas["CustomerUserInputHelper"]["properties"]["billing_address"].is_object());
    assert!(schemas["AddressUserInputHelper"]["properties"]["type"].is_object());
    assert!(schemas["AddressResolved"]["properties"]["type"].is_object());
    assert!(schemas["CustomerUserInputError"]["properties"]["billing_address"].is_object());
    // The account reference code and the scheme of the pack.
    for (schema, property) in [
        ("Account", "reference_code"),
        ("AccountResolved", "reference_code"),
        ("AccountUserInputHelper", "reference_code"),
        ("AccountUserInputHelper", "fiche_28150_box"),
        ("CompanyPack", "account_reference_scheme"),
    ] {
        assert!(
            schemas[schema]["properties"][property].is_object(),
            "missing {schema}.{property}"
        );
    }
    for (schema, property) in [
        ("AccountUserInputHelper", "reference_code"),
        ("CompanyPack", "account_reference_scheme"),
    ] {
        let required = schemas[schema]["required"].as_array();
        assert!(
            required.is_none_or(|r| !r.iter().any(|p| p == property)),
            "{schema}.{property} is optional"
        );
    }
    assert_eq!(schemas["PdfDocument"]["type"], "string");
    assert_eq!(schemas["PdfDocument"]["format"], "binary");
}

#[tokio::test]
async fn docs_routes_are_public_and_customer_routes_remain_protected() {
    let app = Router::new().merge(crate::docs_routes()).nest(
        "/api",
        customers::routes::routes(Arc::new(MockAppState::new())),
    );

    for path in [
        "/api/swagger-ui/",
        "/api/swagger-ui/swagger-ui-bundle.js",
        "/api/swagger-ui/swagger-initializer.js",
        "/api/api-docs/openapi.json",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(!body.is_empty(), "{path}");
        if path.ends_with("swagger-initializer.js") {
            assert!(String::from_utf8_lossy(&body).contains("/api/api-docs/openapi.json"));
        }
        if path.ends_with("openapi.json") {
            let document: Value = serde_json::from_slice(&body).unwrap();
            assert!(document["paths"]["/api/customers/get"].is_object());
        }
    }

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/swagger-ui")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()["location"], "/api/swagger-ui/");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/customers/get?uuid=00000000-0000-0000-0000-000000000000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
