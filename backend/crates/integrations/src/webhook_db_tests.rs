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

//! The outbox and the webhooks on a company database
//! (`backend/testing/db_tests.sh`), with a receiver on a local port inside
//! the test.

use crate::db_tests::{ADMIN, integration, pool};
use crate::delivery::{self, signature};
use crate::repository::Fail;
use crate::webhooks::{self as hooks, WebhookInput};
use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use obvia::access::roles::Granted;
use obvia::common::config::IntegrationsConfig;
use pretty_assertions::assert_eq;
use serde_json::Value;
use sqlx::PgPool;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const TENANT: Uuid = Uuid::from_u128(0x7e);

/// What the receiver got: the headers and the body of each request.
type Received = Arc<Mutex<Vec<(HeaderMap, String)>>>;

/// A webhook receiver on 127.0.0.1 answering with `status`.
async fn receiver(status: Arc<AtomicU16>) -> (String, Received) {
    let received: Received = Arc::default();
    let app = Router::new().route(
        "/hook",
        post({
            let received = received.clone();
            move |headers: HeaderMap, body: String| {
                let received = received.clone();
                let status = status.clone();
                async move {
                    received.lock().unwrap().push((headers, body));
                    StatusCode::from_u16(status.load(Ordering::SeqCst)).unwrap()
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/hook"), received)
}

fn config(max_attempts: u32) -> IntegrationsConfig {
    IntegrationsConfig {
        allow_local_webhooks: true,
        webhook_max_attempts: max_attempts,
        webhook_timeout_secs: 5,
        ..IntegrationsConfig::default()
    }
}

fn input(integration: Uuid, url: &str, events: &[&str]) -> WebhookInput {
    WebhookInput {
        id: None,
        integration_id: Some(integration),
        name: "shop".into(),
        url: url.into(),
        events: events.iter().map(|e| e.to_string()).collect(),
        active: None,
        new_secret: false,
    }
}

async fn subscribe(
    pool: &PgPool,
    integration: Uuid,
    url: &str,
    events: &[&str],
    allow_local: bool,
) -> Result<hooks::SavedWebhook, Fail> {
    let mut tx = pool.begin().await.unwrap();
    let saved = hooks::create(
        &mut tx,
        ADMIN,
        &Granted::everything(),
        &input(integration, url, events),
        allow_local,
    )
    .await?;
    tx.commit().await.unwrap();
    Ok(saved)
}

async fn new_contact(pool: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO customers (id, name, status, customer_type, is_customer, created_by_id)
         VALUES ($1, $2, 'active', 'legal', true, $3) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(name)
    .bind(ADMIN)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn events(pool: &PgPool, event_type: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT data FROM outbox_events WHERE event_type = $1 ORDER BY id")
        .bind(event_type)
        .fetch_all(pool)
        .await
        .unwrap()
}

fn invalid(result: Result<impl std::fmt::Debug, Fail>) -> &'static str {
    match result {
        Err(Fail::Invalid(message, _)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn events_are_written_with_their_change_and_rolled_back_with_it() {
    let Some(pool) = pool().await else { return };
    // Nobody subscribed: no event.
    new_contact(&pool, "Before").await;
    assert!(events(&pool, "contact.created").await.is_empty());

    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    subscribe(
        &pool,
        shop,
        "http://127.0.0.1:9/hook",
        &[
            "contact.created",
            "contact.updated",
            "stock.below_minimum",
            "sales_order.confirmed",
        ],
        true,
    )
    .await
    .unwrap();

    // Rolled back: the contact and its event are gone together.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO customers (id, name, status, customer_type, is_customer, created_by_id)
         VALUES ($1, 'Rolled back', 'active', 'legal', true, $2)",
    )
    .bind(Uuid::now_v7())
    .bind(ADMIN)
    .execute(&mut *tx)
    .await
    .unwrap();
    let inside: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox_events")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(inside, 1);
    tx.rollback().await.unwrap();
    assert!(events(&pool, "contact.created").await.is_empty());

    // Committed: one event with the minimal snapshot.
    let id = new_contact(&pool, "Committed").await;
    let created = events(&pool, "contact.created").await;
    assert_eq!(created.len(), 1);
    assert_eq!(created[0]["id"], id.to_string());
    assert_eq!(created[0]["name"], "Committed");

    // A Peppol check alone is no change; a new name is.
    sqlx::query("UPDATE customers SET peppol_checked_at = now() WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(events(&pool, "contact.updated").await.is_empty());
    sqlx::query("UPDATE customers SET name = 'Renamed' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(events(&pool, "contact.updated").await[0]["name"], "Renamed");

    // A sales order: when it is confirmed, not when it is made.
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO sales_orders (customer_id, order_date, delivery_date, language, created_by_id)
         VALUES ($1, current_date, current_date, 'nl', $2) RETURNING id",
    )
    .bind(id)
    .bind(ADMIN)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(events(&pool, "sales_order.confirmed").await.is_empty());
    sqlx::query(
        "UPDATE sales_orders SET status = 'confirmed', number = 1, year = 2026 WHERE id = $1",
    )
    .bind(order)
    .execute(&pool)
    .await
    .unwrap();
    let confirmed = events(&pool, "sales_order.confirmed").await;
    assert_eq!(confirmed.len(), 1);
    assert_eq!(confirmed[0]["customer_id"], id.to_string());

    // Stock: only crossing a minimum that is set.
    let unit: Uuid = sqlx::query_scalar(
        "INSERT INTO units_of_measure (unit_of_measure, created_by_id) VALUES ('piece', $1)
         RETURNING id",
    )
    .bind(ADMIN)
    .fetch_one(&pool)
    .await
    .unwrap();
    let product: Uuid = sqlx::query_scalar(
        "INSERT INTO products (id, name, unit_of_measure_id, created_by_id)
         VALUES ($1, 'Bolt', $3, $2) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(ADMIN)
    .bind(unit)
    .fetch_one(&pool)
    .await
    .unwrap();
    let warehouse: Uuid = sqlx::query_scalar(
        "INSERT INTO warehouses (id, name, created_by_id) VALUES ($1, 'Main', $2) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(ADMIN)
    .fetch_one(&pool)
    .await
    .unwrap();
    let stock: Uuid = sqlx::query_scalar(
        "INSERT INTO inventory (id, product_id, warehouse_id, quantity_on_hand, minimum_stock,
             currency_code, created_by_id)
         VALUES ($1, $2, $3, 10, 0, 'EUR', $4) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(product)
    .bind(warehouse)
    .bind(ADMIN)
    .fetch_one(&pool)
    .await
    .unwrap();
    let set = |q: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(q).bind(stock).execute(&pool).await.unwrap();
        }
    };
    set("UPDATE inventory SET quantity_on_hand = 2 WHERE id = $1").await;
    assert!(events(&pool, "stock.below_minimum").await.is_empty());
    set("UPDATE inventory SET quantity_on_hand = 10, minimum_stock = 5 WHERE id = $1").await;
    set("UPDATE inventory SET quantity_on_hand = 4 WHERE id = $1").await;
    set("UPDATE inventory SET quantity_on_hand = 3 WHERE id = $1").await;
    let below = events(&pool, "stock.below_minimum").await;
    assert_eq!(below.len(), 1);
    assert_eq!(below[0]["quantity_on_hand"].as_f64(), Some(4.0));
}

#[tokio::test]
#[ignore]
async fn subscriptions_follow_the_roles_of_their_integration() {
    let Some(pool) = pool().await else { return };
    let warehouse = integration(&pool, "Warehouse app", &["magazijnmedewerker"]).await;
    // The warehouse role cannot see contacts.
    assert_eq!(
        invalid(
            subscribe(
                &pool,
                warehouse,
                "https://example.com/h",
                &["contact.created"],
                false
            )
            .await
        ),
        hooks::EVENT_NOT_VISIBLE
    );
    assert_eq!(
        invalid(
            subscribe(
                &pool,
                warehouse,
                "https://example.com/h",
                &["nonsense"],
                false
            )
            .await
        ),
        hooks::EVENT_UNKNOWN
    );
    assert_eq!(
        invalid(subscribe(&pool, warehouse, "https://example.com/h", &[], false).await),
        hooks::EVENT_REQUIRED
    );
    for url in [
        "http://example.com/h",
        "ftp://example.com/h",
        "https://user:pw@example.com/h",
    ] {
        assert_eq!(
            invalid(subscribe(&pool, warehouse, url, &["delivery.done"], false).await),
            hooks::URL_INVALID,
            "{url}"
        );
    }
    for url in [
        "https://localhost/h",
        "https://127.0.0.1/h",
        "https://169.254.169.254/latest/meta-data",
        "https://[::1]/h",
        "https://10.1.2.3/h",
    ] {
        assert_eq!(
            invalid(subscribe(&pool, warehouse, url, &["delivery.done"], false).await),
            hooks::URL_NOT_PUBLIC,
            "{url}"
        );
    }
    let saved = subscribe(
        &pool,
        warehouse,
        "https://example.com/h",
        &["delivery.done", "receipt.done"],
        false,
    )
    .await
    .unwrap();
    let secret = saved.secret.unwrap();
    assert!(secret.starts_with("whsec_") && secret.len() == 70);
    // Never shown again.
    let listed = serde_json::to_string(&hooks::list(&pool).await.unwrap()).unwrap();
    assert!(!listed.contains(&secret));

    // An event the integration may no longer see is not dispatched to it.
    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    subscribe(
        &pool,
        shop,
        "https://example.com/c",
        &["contact.created"],
        false,
    )
    .await
    .unwrap();
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1;")
        .bind(shop)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id, granted_by_id)
         SELECT $1, id, $2 FROM roles WHERE key = 'magazijnmedewerker'",
    )
    .bind(shop)
    .bind(ADMIN)
    .execute(&pool)
    .await
    .unwrap();
    new_contact(&pool, "Hidden").await;
    assert_eq!(events(&pool, "contact.created").await.len(), 1);
    assert_eq!(delivery::dispatch(&pool, TENANT).await.unwrap(), 0);
}

#[tokio::test]
#[ignore]
async fn deliveries_are_signed_retried_and_dead_lettered_in_order() {
    let Some(pool) = pool().await else { return };
    let status = Arc::new(AtomicU16::new(200));
    let (url, received) = receiver(status.clone()).await;
    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    let saved = subscribe(&pool, shop, &url, &["contact.created"], true)
        .await
        .unwrap();
    let secret = saved.secret.unwrap();
    let config = config(2);

    // Delivered and signed.
    let first = new_contact(&pool, "First").await;
    assert_eq!(delivery::dispatch(&pool, TENANT).await.unwrap(), 1);
    assert_eq!(delivery::send_due(&pool, &config).await.unwrap(), 1);
    {
        let got = received.lock().unwrap();
        assert_eq!(got.len(), 1);
        let (headers, body) = &got[0];
        let header = headers["obvia-signature"].to_str().unwrap();
        let t: i64 = header
            .strip_prefix("t=")
            .and_then(|r| r.split(',').next())
            .unwrap()
            .parse()
            .unwrap();
        assert!((chrono::Utc::now().timestamp() - t).abs() < 60);
        assert_eq!(header, signature(&secret, t, body.as_bytes()));
        assert_eq!(headers["obvia-event"], "contact.created");
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["type"], "contact.created");
        assert_eq!(body["company_id"], TENANT.to_string());
        assert_eq!(body["data"]["id"], first.to_string());
        assert!(!body.to_string().contains(&secret));
    }

    // The receiver fails: retried after a wait, the next event waits.
    status.store(500, Ordering::SeqCst);
    new_contact(&pool, "Second").await;
    new_contact(&pool, "Third").await;
    assert_eq!(delivery::dispatch(&pool, TENANT).await.unwrap(), 2);
    assert_eq!(delivery::send_due(&pool, &config).await.unwrap(), 0);
    assert_eq!(received.lock().unwrap().len(), 2);
    let rows: Vec<(String, i32, bool)> = sqlx::query_as(
        "SELECT status, attempts, next_attempt_at > now() FROM webhook_deliveries
         ORDER BY event_seq",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            ("delivered".into(), 1, false),
            ("pending".into(), 1, true),
            ("pending".into(), 0, false),
        ]
    );
    // Not due yet: nothing sent.
    delivery::send_due(&pool, &config).await.unwrap();
    assert_eq!(received.lock().unwrap().len(), 2);

    // Due again and failing for the second time: dead; the next goes on
    // (and fails once).
    sqlx::query("UPDATE webhook_deliveries SET next_attempt_at = now() WHERE status = 'pending'")
        .execute(&pool)
        .await
        .unwrap();
    delivery::send_due(&pool, &config).await.unwrap();
    let rows: Vec<(String, i32, Option<i32>)> = sqlx::query_as(
        "SELECT status, attempts, response_status FROM webhook_deliveries ORDER BY event_seq",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            ("delivered".into(), 1, Some(200)),
            ("dead".into(), 2, Some(500)),
            ("pending".into(), 1, Some(500)),
        ]
    );

    // Resent by hand once the receiver works again, in order.
    status.store(204, Ordering::SeqCst);
    let dead: Uuid = sqlx::query_scalar("SELECT id FROM webhook_deliveries WHERE status = 'dead'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let again = hooks::resend(&mut tx, ADMIN, dead).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!((again.status.as_str(), again.attempts), ("pending", 0));
    let mut tx = pool.begin().await.unwrap();
    assert!(matches!(
        hooks::resend(&mut tx, ADMIN, dead).await,
        Err(Fail::Conflict(_))
    ));
    drop(tx);
    sqlx::query("UPDATE webhook_deliveries SET next_attempt_at = now() WHERE status = 'pending'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(delivery::send_due(&pool, &config).await.unwrap(), 2);
    let names: Vec<String> = received.lock().unwrap()[4..]
        .iter()
        .map(|(_, body)| {
            serde_json::from_str::<Value>(body).unwrap()["data"]["name"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(names, vec!["Second", "Third"]);
    let log = hooks::deliveries(&pool, saved.webhook.id).await.unwrap();
    assert!(log.iter().all(|d| d.status == "delivered"));
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM access_audit WHERE event IN ('webhook_created', 'webhook_changed')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit, 2);
    // The audit log names the integration.
    let (entries, _) = obvia::access::admin::audit_log(&pool, Some("webhook_created"), None, 10, 0)
        .await
        .unwrap();
    assert_eq!(entries[0].subject_integration.as_deref(), Some("Shop"));
}

#[tokio::test]
#[ignore]
async fn the_job_refuses_internal_targets_without_the_development_setting() {
    let Some(pool) = pool().await else { return };
    let status = Arc::new(AtomicU16::new(200));
    let (url, received) = receiver(status).await;
    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    subscribe(&pool, shop, &url, &["contact.created"], true)
        .await
        .unwrap();
    new_contact(&pool, "Somebody").await;
    delivery::dispatch(&pool, TENANT).await.unwrap();
    // The setting was switched off after the webhook was saved.
    let strict = IntegrationsConfig {
        allow_local_webhooks: false,
        ..config(8)
    };
    assert_eq!(delivery::send_due(&pool, &strict).await.unwrap(), 0);
    assert!(received.lock().unwrap().is_empty());
    let error: String = sqlx::query_scalar("SELECT last_error FROM webhook_deliveries")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(error.contains("URL refused"), "{error}");
    // https to a loopback address: refused after resolving.
    let attempt = delivery::send(
        &strict,
        "https://localhost:1/hook",
        "s",
        "contact.created",
        Uuid::now_v7(),
        b"{}",
    )
    .await;
    assert!(attempt.error.unwrap().contains("non-public"));
}

/// Review of 25 Dec 2026: nothing is written while the module is off for
/// the company; invoice.paid is sent once per invoice, also after the
/// outbox was purged.
#[tokio::test]
#[ignore]
async fn no_event_while_the_module_is_off_and_invoice_paid_only_once() {
    let Some(pool) = pool().await else { return };
    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    subscribe(
        &pool,
        shop,
        "http://127.0.0.1:9/hook",
        &["contact.created", "invoice.paid", "credit_note.finalized"],
        true,
    )
    .await
    .unwrap();
    let switch = |on: bool| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO company_modules (module, active) VALUES ('integrations', $1)
                 ON CONFLICT (module) DO UPDATE SET active = $1",
            )
            .bind(on)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    switch(false).await;
    new_contact(&pool, "While off").await;
    assert!(events(&pool, "contact.created").await.is_empty());
    switch(true).await;
    let customer = new_contact(&pool, "While on").await;
    assert_eq!(events(&pool, "contact.created").await.len(), 1);

    // A final invoice of 100 and a final credit note of 100 that settles
    // it. The guards of finalizing are switched off to write them directly;
    // the outbox trigger stays on.
    let (invoice, credit) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO accounting_fiscal_years (id, name, start_date, end_date, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000f2026', '2026', '2026-01-01', '2026-12-31', '{ADMIN}');
         INSERT INTO accounting_journals (id, code, name, journal_type, created_by_id)
         VALUES ('00000000-0000-0000-0000-00000000000a', 'VERX', 'Sales', 'sale', '{ADMIN}');
         INSERT INTO accounting_entries (id, journal_id, fiscal_year_id, entry_date, created_by_id)
         VALUES ('00000000-0000-0000-0000-0000000e0001', '00000000-0000-0000-0000-00000000000a',
                 '00000000-0000-0000-0000-0000000f2026', '2026-06-01', '{ADMIN}'),
                ('00000000-0000-0000-0000-0000000e0002', '00000000-0000-0000-0000-00000000000a',
                 '00000000-0000-0000-0000-0000000f2026', '2026-06-02', '{ADMIN}');
         ALTER TABLE invoices DISABLE TRIGGER USER;
         ALTER TABLE invoices ENABLE TRIGGER outbox_invoices;
         INSERT INTO invoices (id, kind, number, year, customer_id, invoice_date, due_date, language,
                               status, structured_reference, seller, customer, total_net, total_vat,
                               total, journal_entry_id, finalized_at, credited_invoice_id, created_by_id)
         VALUES ('{invoice}', 'invoice', 1, 2026, '{customer}', '2026-06-01', '2026-07-01', 'nl', 'final',
                 'r1', '{{}}', '{{}}', 100, 0, 100, '00000000-0000-0000-0000-0000000e0001', now(), NULL,
                 '{ADMIN}'),
                ('{credit}', 'credit_note', NULL, NULL, '{customer}', '2026-06-02', '2026-06-02', 'nl',
                 'draft', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, '{invoice}', '{ADMIN}');
         UPDATE invoices SET status = 'final', number = 2, year = 2026, structured_reference = 'r2',
                seller = '{{}}', customer = '{{}}', total_net = 100, total_vat = 0, total = 100,
                journal_entry_id = '00000000-0000-0000-0000-0000000e0002', finalized_at = now()
          WHERE id = '{credit}';
         ALTER TABLE invoices ENABLE TRIGGER USER;"
    )))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(events(&pool, "credit_note.finalized").await.len(), 1);
    let paid = events(&pool, "invoice.paid").await;
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0]["id"], invoice.to_string());

    // The outbox purged (the job's clean-up): still once.
    sqlx::query("DELETE FROM outbox_events")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("SELECT outbox_invoice_paid($1)")
        .bind(invoice)
        .execute(&pool)
        .await
        .unwrap();
    assert!(events(&pool, "invoice.paid").await.is_empty());
}

/// Backlog 20: two job runners on one company (two pools, as two server
/// processes), many rounds at once, against a slow receiver: every
/// delivery is sent exactly once. Without the job lock both runners sent
/// every pending delivery.
#[tokio::test]
#[ignore]
async fn two_job_runners_send_every_delivery_once() {
    let Some(pool) = pool().await else { return };
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").unwrap();
    let other = PgPool::connect(&url).await.unwrap();
    let received: Received = Arc::default();
    let app = Router::new().route(
        "/hook",
        post({
            let received = received.clone();
            move |headers: HeaderMap, body: String| {
                let received = received.clone();
                async move {
                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                    received.lock().unwrap().push((headers, body));
                    StatusCode::OK
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let shop = integration(&pool, "Shop", &["verkoper"]).await;
    subscribe(
        &pool,
        shop,
        &format!("http://{addr}/hook"),
        &["contact.created"],
        true,
    )
    .await
    .unwrap();
    for i in 0..6 {
        new_contact(&pool, &format!("Contact {i}")).await;
    }
    let config = config(5);
    let mut skipped = 0;
    for _ in 0..4 {
        let (a, b) = tokio::join!(
            delivery::run_company(&pool, TENANT, &config),
            delivery::run_company(&other, TENANT, &config),
        );
        skipped += usize::from(!a) + usize::from(!b);
    }
    let (count, mut ids) = {
        let got = received.lock().unwrap();
        let ids: Vec<String> = got
            .iter()
            .map(|(h, _)| h["obvia-delivery"].to_str().unwrap().to_string())
            .collect();
        (got.len(), ids)
    };
    ids.sort();
    ids.dedup();
    assert_eq!(count, 6, "every delivery once");
    assert_eq!(ids.len(), 6);
    assert!(skipped > 0, "the runners overlapped at least once");
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM webhook_deliveries WHERE status <> 'delivered'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pending, 0);
}
