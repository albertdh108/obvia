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

//! The approvals of sensitive requests of integrations (`docs/approvals.md`,
//! decision 37 proposed), in the whole application: the operations a
//! policy names carry the permission of their routes, who may approve and
//! set the policy, and the whole flow on a company database with real keys
//! through the key layer of `/api/v1`.

use crate::tests::access::{app, declared};
use crate::tests::enforce::role;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use obvia::access::check::TestChecker;
use obvia::access::roles::STANDARD_ROLES;
use obvia::access::{Action, Module, Permission};
use obvia_approvals::operations::OPERATIONS;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

/// Every operation a policy can name is a write of version 1 with the
/// permission its route declares (an approver needs that permission).
#[tokio::test]
async fn every_operation_has_the_permission_of_its_route() {
    let app = app();
    for op in OPERATIONS.iter().filter(|op| op.built()) {
        let declared = declared(&app, &op.method.to_lowercase(), &format!("/api{}", op.path)).await;
        assert_eq!(declared, Ok(op.permission()), "{}", op.key());
    }
}

/// Decision 37 (proposed): approving needs approvals:approve, held by the
/// bedrijfsbeheerder, the boekhouder and the financieel directeur; the
/// auditor reads; the policy is integrations:administer (the
/// bedrijfsbeheerder alone); a key never holds approvals.
#[test]
fn who_may_approve_and_set_the_policy() {
    let approve = Permission::Grant(Module::Approvals, Action::Approve);
    let view = Permission::Grant(Module::Approvals, Action::View);
    let policy = Permission::Grant(Module::Integrations, Action::Administer);
    let holders = |permission: Permission| -> Vec<&str> {
        STANDARD_ROLES
            .iter()
            .filter(|r| role(r.key).allows(permission))
            .map(|r| r.key)
            .collect()
    };
    assert_eq!(
        holders(approve),
        ["bedrijfsbeheerder", "financieel_directeur", "boekhouder"]
    );
    assert_eq!(
        holders(view),
        [
            "bedrijfsbeheerder",
            "financieel_directeur",
            "boekhouder",
            "auditor"
        ]
    );
    assert_eq!(holders(policy), ["bedrijfsbeheerder"]);
    assert!(obvia::integrations::forbidden_for_keys(
        Module::Approvals,
        Action::Approve
    ));
    assert!(obvia::integrations::forbidden_for_keys(
        Module::Approvals,
        Action::View
    ));
}

/// The decisions are not part of version 1: a key cannot approve.
#[tokio::test]
async fn version_1_has_only_the_status_of_a_request() {
    for (method, path) in obvia::integrations::v1::PUBLIC_V1 {
        assert!(!path.starts_with("/approvals/") || (*method, *path) == ("get", "/approvals/get"));
    }
    let doc = serde_json::to_value(crate::api_doc_v1()).unwrap();
    // The writes of version 1 document the 202 answer.
    let finalize = &doc["paths"]["/api/v1/invoices/finalize"]["post"]["responses"]["202"];
    assert!(
        finalize["description"]
            .as_str()
            .unwrap()
            .contains("approval")
    );
    assert!(doc["components"]["schemas"]["ApprovalStatus"].is_object());
    assert!(doc["paths"]["/api/v1/customers/list"]["get"]["responses"]["202"].is_null());
}

// ---------------------------------------------------------------------------
// On a company database
// ---------------------------------------------------------------------------

const ADMIN: Uuid = Uuid::from_u128(0x1);
const CUSTOMER: Uuid = Uuid::from_u128(0xc0001);

/// The company of `tenant::settlement::db_tests`: settings, accounts,
/// journals, a fiscal year, a customer and the 21 % tax, so an invoice can
/// be made final.
const SEED: &str = r#"
INSERT INTO users (id, email, first_name, last_name) VALUES
 ('00000000-0000-0000-0000-000000000001', 'test@example.com', 'Ann', 'Een');
INSERT INTO address (id, country_code, postal_code, settlement, name_of_public_space, house_number, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000ad001', 'BE', '9000', 'Gent', 'Kerkstraat', '1', '00000000-0000-0000-0000-000000000001');
UPDATE owner_profile SET name = 'Test BV', email = 'info@example.com', vat_number = 'BE0123456749',
    billing_address = '00000000-0000-0000-0000-0000000ad001', owner_profile_type = 'company';
INSERT INTO accounting_accounts (id, code, name, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000a400', '400000', 'Klanten', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a451', '451000', 'Te betalen btw', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-00000000a700', '700000', 'Verkopen', '00000000-0000-0000-0000-000000000001');
INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id) VALUES
 ('00000000-0000-0000-0000-00000000000a', 'VER', 'Verkopen', 'sale', '00000000-0000-0000-0000-000000000001');
UPDATE invoicing_settings SET
 sales_journal_id = '00000000-0000-0000-0000-00000000000a',
 receivable_account_id = '00000000-0000-0000-0000-00000000a400',
 revenue_account_id = '00000000-0000-0000-0000-00000000a700',
 vat_account_id = '00000000-0000-0000-0000-00000000a451',
 iban = 'BE71096123456769';
INSERT INTO customers (id, name, status, customer_type, contact_name, vat_number, email, language, is_customer, is_supplier, created_by_id) VALUES
 ('00000000-0000-0000-0000-0000000c0001', 'Klant BV', 'active', 'legal', 'Jan', 'BE0987654394', 'klant@example.com', 'nl', true, false, '00000000-0000-0000-0000-000000000001');
INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id) VALUES
 ('00000000-0000-0000-0000-000000000021', 21, 'Btw 21%', 'BE', 'S', '00000000-0000-0000-0000-000000000001');
"#;

struct AllMembers;

#[async_trait::async_trait]
impl obvia::access::repository::MembershipRepository for AllMembers {
    async fn is_active_member(
        &self,
        _user_id: Uuid,
        _tenant_id: Uuid,
    ) -> obvia::common::error::RepositoryResult<bool> {
        Ok(true)
    }
    async fn company_members(
        &self,
        _tenant_id: Uuid,
    ) -> obvia::common::error::RepositoryResult<obvia::access::repository::CompanyMembers> {
        Ok(obvia::access::repository::CompanyMembers {
            created_by: ADMIN,
            members: Vec::new(),
        })
    }
}

async fn scalar(pool: &sqlx::PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn new_key(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    integration: Uuid,
    scopes: &str,
) -> (Uuid, String) {
    let key = obvia::integrations::keys::generate(tenant);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO api_keys (integration_id, name, prefix, secret_hash, scopes, created_by_id)
         VALUES ($1, 'shop', $2, $3, $4::text[], $5) RETURNING id",
    )
    .bind(integration)
    .bind(&key.prefix)
    .bind(&key.hash)
    .bind(scopes)
    .bind(ADMIN)
    .fetch_one(pool)
    .await
    .unwrap();
    (id, key.token)
}

/// A draft invoice of `net` plus 21 % VAT, and its version.
async fn draft(pool: &sqlx::PgPool, net: &str) -> (Uuid, String) {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO invoices (kind, customer_id, invoice_date, due_date, language, created_by_id)
         VALUES ('invoice', $1, current_date, current_date + 30, 'nl', $2) RETURNING id",
    )
    .bind(CUSTOMER)
    .bind(ADMIN)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invoice_lines (invoice_id, line_no, description, quantity, unit_price, tax_id,
             net, vat_rate)
         VALUES ($1, 1, 'Line', 1, $2::numeric, '00000000-0000-0000-0000-000000000021',
             $2::numeric, 21)",
    )
    .bind(id)
    .bind(net)
    .execute(pool)
    .await
    .unwrap();
    let at: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT updated_at FROM invoices WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
    (id, at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
}

async fn status_of_invoice(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM invoices WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn approval_status(pool: &sqlx::PgPool, id: &str) -> String {
    sqlx::query_scalar("SELECT status FROM approval_requests WHERE id = $1::uuid")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Sends a request and reads the answer.
async fn send(
    router: &Router,
    checker: &obvia::access::check::Checker,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
    idempotency_key: Option<&str>,
) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if let Some(key) = idempotency_key {
        request = request.header("idempotency-key", key);
    }
    let body = match body {
        Some(body) => {
            request = request.header("content-type", "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let mut request = request.body(body).unwrap();
    request
        .extensions_mut()
        .insert(TestChecker(checker.clone()));
    let response = tokio::spawn(router.clone().oneshot(request))
        .await
        .unwrap()
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        headers,
    )
}

/// The whole flow on a real company database with real keys: a key's
/// finalize waits for approval (202), its replay with the same idempotency
/// key (also after the idempotency store forgot it) is the same approval,
/// the key reads its status; the integration cannot approve its own
/// request; a person approves and the invoice is final, once (a second
/// approval and a concurrent one are refused); a rejected request changes
/// nothing; an expired one cannot be approved; an integration that lost
/// its right gets the route's 403 as the outcome; a revoked key cancels
/// its request; a threshold lets a small invoice through; an integration
/// in mode "always" waits for every write; the event approval.decided goes
/// to the integration's own webhook only; the app off leaves the requests
/// stored and refuses their routes, and the gate is off.
#[tokio::test]
#[ignore = "needs a company database: backend/testing/db_tests.sh"]
async fn approvals_on_a_company_database() {
    use obvia::access::repository::AccessRepository;
    use obvia::common::config::tests::test_app_config_builder;
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    crate::register_hooks();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
    let tenant = Uuid::now_v7();
    let shop = Uuid::now_v7();
    let other = Uuid::now_v7();
    pool.prepare(&obvia::access::repository::CompanyMembers {
        created_by: ADMIN,
        members: Vec::new(),
    })
    .await
    .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO accounting_fiscal_years (name, start_date, end_date, created_by_id)
           VALUES ('this year', date_trunc('year', current_date)::date,
                   (date_trunc('year', current_date) + interval '1 year - 1 day')::date, '{ADMIN}');
         INSERT INTO user_roles (user_id, role_id)
           SELECT '{ADMIN}', id FROM roles WHERE key = 'bedrijfsbeheerder' ON CONFLICT DO NOTHING;
         INSERT INTO users (id, email, first_name, last_name, status, kind) VALUES
           ('{shop}', 'shop@integrations.invalid', 'Integration', 'Shop', 'active', 'integration'),
           ('{other}', 'other@integrations.invalid', 'Integration', 'Other', 'active', 'integration');
         INSERT INTO integrations (id, name, created_by_id) VALUES
           ('{shop}', 'Shop', '{ADMIN}'), ('{other}', 'Other', '{ADMIN}');
         INSERT INTO user_roles (user_id, role_id)
           SELECT i, id FROM roles, unnest(ARRAY['{shop}'::uuid, '{other}'::uuid]) i
           WHERE key = 'verkoper';
         INSERT INTO webhook_subscriptions (integration_id, name, url, events, secret, created_by_id)
           VALUES ('{shop}', 'shop', 'https://shop.example/hook', '{{approval.decided}}', 'x', '{ADMIN}'),
                  ('{other}', 'other', 'https://other.example/hook', '{{approval.decided}}', 'x', '{ADMIN}');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let scopes = "{sales_invoices:view,sales_invoices:post,contacts:view,contacts:create}";
    let (_, key) = new_key(&pool, tenant, shop, scopes).await;
    let (_, revoked_key) = new_key(&pool, tenant, shop, scopes).await;

    let mut state = obvia::common::tests::MockAppState::new();
    state
        .expect_config()
        .return_const(test_app_config_builder().build().unwrap());
    let found = pool.clone();
    state
        .expect_get_tenant_pool()
        .returning(move |_| Ok(Arc::new(found.clone())));
    let found = pool.clone();
    state.expect_invoices_repo().returning(move |_| {
        Ok(Arc::new(found.clone())
            as Arc<
                dyn obvia::tenant::invoices::repository::InvoicesRepository + Send + Sync,
            >)
    });
    let found = pool.clone();
    state.expect_customers_repo().returning(move |_| {
        Ok(Arc::new(found.clone())
            as Arc<
                dyn obvia::tenant::customers::repository::CustomersRepository + Send + Sync,
            >)
    });
    let found = pool.clone();
    state.expect_address_repo().returning(move |_| {
        Ok(Arc::new(found.clone())
            as Arc<
                dyn obvia::tenant::address::repository::AddressRepository + Send + Sync,
            >)
    });
    state.expect_send().returning(|_| Ok(None));
    let state = Arc::new(state);
    let v1 = Router::new().nest("/api/v1", crate::v1_routes(state.clone()));
    let api = Router::new().nest("/api", crate::api_routes(state.clone()));
    let real = pool.clone();
    let checker = obvia::access::check::Checker {
        members: Arc::new(AllMembers),
        company: Arc::new(move |_| {
            Ok(Arc::new(real.clone())
                as Arc<
                    dyn obvia::access::repository::AccessRepository + Send + Sync,
                >)
        }),
        self_service_companies: true,
        two_factor: obvia::access::check::TwoFactorPolicy::off(),
    };
    let admin = obvia::common::handler::tests::generate_valid_jwt(Some(ADMIN), Some(tenant));
    let finalize = |id: Uuid, at: &str| json!({"id": id, "updated_at": at});

    // 1. A key's finalize waits for approval.
    let (invoice, at) = draft(&pool, "100.00").await;
    let (status, body, headers) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(invoice, &at)),
        Some("finalize-1"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["data"]["code"], "approval_required");
    let approval = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    assert_eq!(body["data"]["approval"]["status"], "pending");
    assert_eq!(body["data"]["approval"]["summary"]["amount_net"], "100.00");
    assert_eq!(body["data"]["approval"]["summary"]["contact"], "Klant BV");
    assert_eq!(
        headers["location"],
        format!("/api/v1/approvals/get?uuid={approval}").as_str()
    );
    assert_eq!(status_of_invoice(&pool, invoice).await, "draft");

    // 2. The same idempotency key: the same approval, also when the
    // idempotency store no longer has it; another body with it is refused.
    let (status, body, headers) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(invoice, &at)),
        Some("finalize-1"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(headers["idempotent-replayed"], "true");
    assert_eq!(body["data"]["approval"]["id"], approval.as_str());
    sqlx::query("DELETE FROM idempotency_keys")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(invoice, &at)),
        Some("finalize-1"),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["data"]["approval"]["id"], approval.as_str());
    sqlx::query("DELETE FROM idempotency_keys")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(json!({"id": invoice, "updated_at": at, "send_peppol": "true"})),
        Some("finalize-1"),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "idempotency_key_reused");
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM approval_requests").await,
        1
    );

    // 3. The key reads its status; another integration's key does not.
    let uri = format!("/api/v1/approvals/get?uuid={approval}");
    let (status, body, _) = send(&v1, &checker, "GET", &uri, &key, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "pending");
    assert!(body["data"].get("body").is_none());
    let (_, other_key) = new_key(&pool, tenant, other, scopes).await;
    let (status, _, _) = send(&v1, &checker, "GET", &uri, &other_key, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A key never reaches the decisions.
    let (status, _, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/approvals/approve",
        &key,
        Some(json!({"id": approval})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 4. Four eyes: the integration never approves its own request.
    let own =
        obvia_approvals::repository::approve(&pool, approval.parse().unwrap(), shop, "").await;
    assert!(matches!(
        own,
        Err(obvia_approvals::repository::Fail::Forbidden(_))
    ));

    // 5. A person sees what will run and approves: the invoice is final.
    let (status, body, _) = send(
        &api,
        &checker,
        "GET",
        &format!("/api/approvals/get?uuid={approval}"),
        &admin,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(body["data"]["body"].as_str().unwrap()).unwrap(),
        finalize(invoice, &at)
    );
    let (status, body, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": approval, "note": "ok"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "executed", "{body}");
    assert_eq!(body["data"]["result_status"], 200);
    assert_eq!(body["data"]["decided_by_id"], ADMIN.to_string());
    assert_eq!(status_of_invoice(&pool, invoice).await, "final");
    let (status, _, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": approval})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, body, _) = send(&v1, &checker, "GET", &uri, &key, None, None).await;
    assert_eq!(body["data"]["status"], "executed");
    assert_eq!(body["data"]["result_body"]["data"]["status"], "final");
    for event in [
        "approval_requested",
        "approval_approved",
        "approval_executed",
    ] {
        assert_eq!(
            scalar(
                &pool,
                &format!(
                    "SELECT count(*) FROM access_audit WHERE event = '{event}'
                   AND detail->>'approval_id' = '{approval}'"
                )
            )
            .await,
            1,
            "{event}"
        );
    }

    // 6. A rejected request changes nothing.
    let (rejected, at) = draft(&pool, "50.00").await;
    let (_, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(rejected, &at)),
        Some("finalize-2"),
    )
    .await;
    let id = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    let (status, body, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/reject",
        &admin,
        Some(json!({"id": id, "note": "not this one"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "rejected");
    assert_eq!(status_of_invoice(&pool, rejected).await, "draft");
    let (status, _, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": id})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 7. An expired request cannot be approved.
    let (late, at) = draft(&pool, "60.00").await;
    let (_, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(late, &at)),
        Some("finalize-3"),
    )
    .await;
    let id = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE approval_requests DISABLE TRIGGER approval_requests_guard;
         UPDATE approval_requests SET requested_at = now() - interval '8 days',
             expires_at = now() - interval '1 day' WHERE id = '{id}';
         ALTER TABLE approval_requests ENABLE TRIGGER approval_requests_guard;"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let (_, body, _) = send(
        &api,
        &checker,
        "GET",
        "/api/approvals/list?status=expired",
        &admin,
        None,
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
    let (status, _, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": id})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(approval_status(&pool, &id).await, "expired");
    assert_eq!(status_of_invoice(&pool, late).await, "draft");

    // 8. The integration lost its right before the approval: the route
    // refuses it as the integration, stored as the outcome.
    let (lost, at) = draft(&pool, "70.00").await;
    let (_, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(lost, &at)),
        Some("finalize-4"),
    )
    .await;
    let id = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(shop)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": id})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "failed");
    assert_eq!(body["data"]["result_status"], 403);
    assert_eq!(status_of_invoice(&pool, lost).await, "draft");
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id) SELECT $1, id FROM roles WHERE key = 'verkoper'",
    )
    .bind(shop)
    .execute(&pool)
    .await
    .unwrap();

    // 9. Revoking the key cancels its waiting request.
    let (cancelled, at) = draft(&pool, "80.00").await;
    let (_, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &revoked_key,
        Some(finalize(cancelled, &at)),
        None,
    )
    .await;
    let id = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    sqlx::query(
        "UPDATE api_keys SET revoked_at = now(), revoked_by_id = $1
         WHERE integration_id = $2 AND id <> (SELECT key_id FROM approval_requests ORDER BY requested_at LIMIT 1)",
    )
    .bind(ADMIN)
    .bind(shop)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(approval_status(&pool, &id).await, "cancelled");
    let (status, _, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": id})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(status_of_invoice(&pool, cancelled).await, "draft");

    // 10. Two approvers at once: one execution.
    let (twice, at) = draft(&pool, "90.00").await;
    let (_, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(twice, &at)),
        Some("finalize-5"),
    )
    .await;
    let id = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    let decision = json!({"id": id});
    let (a, b) = tokio::join!(
        send(
            &api,
            &checker,
            "POST",
            "/api/approvals/approve",
            &admin,
            Some(decision.clone()),
            None
        ),
        send(
            &api,
            &checker,
            "POST",
            "/api/approvals/approve",
            &admin,
            Some(decision.clone()),
            None
        ),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(status_of_invoice(&pool, twice).await, "final");
    assert_eq!(
        scalar(
            &pool,
            &format!(
                "SELECT count(*) FROM access_audit WHERE event = 'approval_executed'
               AND detail->>'approval_id' = '{id}'"
            )
        )
        .await,
        1
    );

    // 11. A threshold: below it the key's finalize runs at once.
    let (status, body, _) = send(
        &api,
        &checker,
        "PUT",
        "/api/approvals/policy/update",
        &admin,
        Some(json!({"expiry_days": 7, "operations": [
            {"operation": "POST /invoices/finalize", "required": true, "min_amount": "1000"}
        ]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (small, at) = draft(&pool, "100.00").await;
    let (status, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(small, &at)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(status_of_invoice(&pool, small).await, "final");
    let (large, at) = draft(&pool, "2000.00").await;
    let (status, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(large, &at)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let large_approval = body["data"]["approval"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT reason FROM approval_requests WHERE id = $1::uuid")
            .bind(&large_approval)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "amount"
    );
    assert_eq!(
        scalar(
            &pool,
            "SELECT count(*) FROM access_audit WHERE event = 'approval_policy_changed'"
        )
        .await,
        1
    );

    // 12. An integration in mode "always": every write waits.
    let (status, _, _) = send(
        &api,
        &checker,
        "PUT",
        "/api/approvals/policy/update",
        &admin,
        Some(json!({"expiry_days": 7, "integrations": [
            {"integration_id": shop, "mode": "always"}
        ]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/customers/create",
        &key,
        Some(json!({"name": "Nieuw"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["data"]["approval"]["summary"]["name"], "Nieuw");
    // A key without the scope gets the route's 403, not an approval.
    let (_, readonly) = new_key(&pool, tenant, shop, "{sales_invoices:view}").await;
    let (status, _, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &readonly,
        Some(finalize(large, &at)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 13. The event approval.decided goes to the integration's own webhook.
    obvia_integrations::delivery::dispatch(&pool, tenant)
        .await
        .unwrap();
    let to = |name: &str| {
        format!(
            "SELECT count(*) FROM webhook_deliveries d JOIN webhook_subscriptions s
               ON s.id = d.subscription_id WHERE s.name = '{name}' AND d.event_type = 'approval.decided'"
        )
    };
    assert!(scalar(&pool, &to("shop")).await >= 5);
    assert_eq!(scalar(&pool, &to("other")).await, 0);

    // 14. The app off: the requests stay, nothing can be approved, the
    // routes answer module_inactive, and the gate is off.
    sqlx::query("UPDATE company_modules SET active = false WHERE module = 'approvals'")
        .execute(&pool)
        .await
        .unwrap();
    let stored = scalar(&pool, "SELECT count(*) FROM approval_requests").await;
    let (status, body, _) = send(
        &api,
        &checker,
        "POST",
        "/api/approvals/approve",
        &admin,
        Some(json!({"id": large_approval})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "module_inactive");
    let (status, body, _) = send(
        &v1,
        &checker,
        "GET",
        &format!("/api/v1/approvals/get?uuid={large_approval}"),
        &key,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "module_inactive");
    assert_eq!(approval_status(&pool, &large_approval).await, "pending");
    assert_eq!(
        scalar(&pool, "SELECT count(*) FROM approval_requests").await,
        stored
    );
    let (status, _, _) = send(
        &v1,
        &checker,
        "POST",
        "/api/v1/invoices/finalize",
        &key,
        Some(finalize(large, &at)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The expiry job closes the large request once the app is on again.
    sqlx::query("UPDATE company_modules SET active = true WHERE module = 'approvals'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        obvia_approvals::repository::expire_due(&pool)
            .await
            .unwrap(),
        0
    );
}
