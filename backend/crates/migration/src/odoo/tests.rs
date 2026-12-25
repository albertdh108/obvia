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

//! The Odoo import against a fake Odoo: a JSON-RPC server inside the
//! test that answers `common` and `object` calls as Odoo 17 does, with
//! made-up records. No real Odoo, no container.

use super::client::OdooClient;
use super::fetch::{self, Fetched};
use crate::messages::{ODOO_LOGIN_FAILED, ODOO_URL_REFUSED};
use crate::targets::{Target, fill};
use axum::Json;
use axum::routing::post;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) const KEY: &str = "proef-sleutel-123";

fn records(model: &str, exported: bool) -> Value {
    match model {
        "res.partner" => json!([
            {"id": 7, "name": "Zonnebloem Proef BV", "is_company": true, "email": "info@zonnebloem.example",
             "phone": false, "mobile": "+32470000001", "vat": "BE0000000097", "street": "Stationsstraat 5",
             "zip": "2000", "city": "Antwerpen", "country_id": [21, "Belgium"], "lang": "nl_BE",
             "customer_rank": 2, "supplier_rank": 0, "active": true},
            {"id": 8, "name": "Tulp Proef NV", "is_company": true, "email": false, "phone": false,
             "mobile": false, "vat": false, "street": false, "zip": false, "city": false,
             "country_id": false, "lang": "fr_BE", "customer_rank": 0, "supplier_rank": 1, "active": true}
        ]),
        "res.country" => json!([{"id": 21, "code": "BE"}, {"id": 75, "code": "FR"}]),
        "res.partner.bank" => {
            json!([{"id": 1, "partner_id": [7, "Zonnebloem Proef BV"], "acc_number": "BE71 0961 2345 6769", "bank_id": false}])
        }
        // `exported`: an Odoo CSV export was made since, which gives Tulp
        // an XML id too.
        "ir.model.data" if exported => json!([
            {"id": 1, "module": "__export__", "name": "res_partner_7_abc", "res_id": 7},
            {"id": 2, "module": "__export__", "name": "res_partner_8_def", "res_id": 8}
        ]),
        "ir.model.data" => {
            json!([{"id": 1, "module": "__export__", "name": "res_partner_7_abc", "res_id": 7}])
        }
        "account.account" => json!([
            {"id": 1, "code": "550000", "name": "Bank", "account_type": "asset_cash"},
            {"id": 2, "code": "400000", "name": "Klanten", "account_type": "asset_receivable"},
            {"id": 3, "code": "700000", "name": "Omzet", "account_type": "income"},
            {"id": 4, "code": "999999", "name": "Niet-verdeelde winst", "account_type": "equity_unaffected"},
            {"id": 5, "code": "100000", "name": "Kapitaal", "account_type": "equity"},
            {"id": 6, "code": "440000", "name": "Leveranciers", "account_type": "liability_payable"}
        ]),
        "account.move.line" => json!([
            {"id": 1, "account_id": [1, "550000 Bank"], "balance": 1500.0},
            {"id": 2, "account_id": [2, "400000 Klanten"], "balance": 300.0},
            {"id": 3, "account_id": [3, "700000 Omzet"], "balance": -800.0},
            {"id": 4, "account_id": [5, "100000 Kapitaal"], "balance": -1000.0}
        ]),
        _ => json!([]),
    }
}

/// Open lines of entries that are not invoices: a payment received
/// before its invoice (credit on the receivable), split over two lines,
/// and a miscellaneous entry on the payable.
fn open_entry_lines() -> Value {
    json!([
        {"id": 31, "move_id": [12, "BNK1/2026/0007"], "move_name": "BNK1/2026/0007",
         "partner_id": [7, "Zonnebloem Proef BV"], "account_id": [2, "400000 Klanten"],
         "date": "2026-11-20", "date_maturity": false, "amount_residual": -100.0},
        {"id": 32, "move_id": [12, "BNK1/2026/0007"], "move_name": "BNK1/2026/0007",
         "partner_id": [7, "Zonnebloem Proef BV"], "account_id": [2, "400000 Klanten"],
         "date": "2026-11-20", "date_maturity": false, "amount_residual": -21.0},
        {"id": 33, "move_id": [13, "MISC/2026/0002"], "move_name": "MISC/2026/0002",
         "partner_id": [8, "Tulp Proef NV"], "account_id": [6, "440000 Leveranciers"],
         "date": "2026-11-25", "date_maturity": "2026-12-25", "amount_residual": -55.5}
    ])
}

/// The answer of the fake Odoo to one call.
fn answer(params: &Value, exported: bool) -> Value {
    let service = params["service"].as_str().unwrap_or_default();
    let method = params["method"].as_str().unwrap_or_default();
    let args = &params["args"];
    match (service, method) {
        ("common", "version") => json!({"result": {"server_version": "17.0"}}),
        ("common", "authenticate") => {
            if args[2] == KEY {
                json!({"result": 2})
            } else {
                json!({"result": false})
            }
        }
        ("object", "execute_kw") => {
            if args[2] != KEY {
                return json!({"error": {"message": "Odoo Server Error", "data": {"message": "Access Denied"}}});
            }
            let model = args[3].as_str().unwrap_or_default();
            match args[4].as_str().unwrap_or_default() {
                "fields_get" => {
                    let mut fields = serde_json::Map::new();
                    let samples = [
                        records(model, exported),
                        if model == "account.move.line" {
                            open_entry_lines()
                        } else {
                            json!([])
                        },
                    ];
                    for sample in &samples {
                        if let Some(o) = sample
                            .as_array()
                            .and_then(|r| r.first())
                            .and_then(Value::as_object)
                        {
                            for k in o.keys() {
                                fields.insert(k.clone(), json!({"type": "char"}));
                            }
                        }
                    }
                    json!({"result": fields})
                }
                // As an Odoo that refuses it: the fetch falls back to the lines.
                "read_group" => {
                    json!({"error": {"message": "Odoo Server Error", "data": {"message": "read_group is deprecated"}}})
                }
                "search_read" => {
                    let offset = args[6]["offset"].as_u64().unwrap_or(0) as usize;
                    // The open lines of payments and entries (the domain
                    // asks for the unreconciled ones).
                    let open_lines = args[5][0].to_string().contains("reconciled");
                    let all = if model == "account.move.line" && open_lines {
                        open_entry_lines()
                    } else {
                        records(model, exported)
                    };
                    let all = all.as_array().cloned().unwrap_or_default();
                    json!({"result": all.into_iter().skip(offset).collect::<Vec<_>>()})
                }
                _ => json!({"result": []}),
            }
        }
        _ => json!({"error": {"message": "unknown"}}),
    }
}

pub(crate) async fn fake_odoo() -> String {
    fake_odoo_switch().await.0
}

/// The fake Odoo, and a switch that makes it give Tulp an XML id.
pub(crate) async fn fake_odoo_switch() -> (String, Arc<AtomicBool>) {
    let exported = Arc::new(AtomicBool::new(false));
    let flag = exported.clone();
    let app = axum::Router::new().route(
        "/jsonrpc",
        post(move |Json(body): Json<Value>| {
            let exported = flag.load(Ordering::SeqCst);
            async move {
                let mut out = answer(&body["params"], exported);
                out["jsonrpc"] = json!("2.0");
                out["id"] = body["id"].clone();
                Json(out)
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), exported)
}

async fn connect(url: &str, key: &str) -> Result<OdooClient, String> {
    OdooClient::connect(url, "proef", "admin@example.com", key, 10, true).await
}

fn column(fetched: &Fetched, row: usize, name: &str) -> String {
    let i = fetched.columns.iter().position(|c| c == name).unwrap();
    fetched.rows[row][i].clone()
}

#[tokio::test]
async fn logs_in_and_refuses_a_wrong_key() {
    let url = fake_odoo().await;
    let client = connect(&url, KEY).await.unwrap();
    assert_eq!(client.version, "17.0");
    assert_eq!(
        connect(&url, "fout").await.err().as_deref(),
        Some(ODOO_LOGIN_FAILED)
    );
}

#[tokio::test]
async fn the_ssrf_guard_refuses_private_addresses() {
    let url = fake_odoo().await;
    let refused = OdooClient::connect(&url, "proef", "admin@example.com", KEY, 10, false).await;
    assert_eq!(refused.err(), Some(fill(ODOO_URL_REFUSED, &[&url])));
    let refused = OdooClient::connect("https://10.0.0.1", "proef", "a", KEY, 10, false).await;
    assert_eq!(
        refused.err(),
        Some(fill(ODOO_URL_REFUSED, &["https://10.0.0.1"]))
    );
}

#[tokio::test]
async fn contacts_come_with_their_external_ids_countries_and_banks() {
    let url = fake_odoo().await;
    let client = connect(&url, KEY).await.unwrap();
    let fetched = fetch::fetch(&client, Target::Contacts, 1000, None)
        .await
        .unwrap();
    assert_eq!(fetched.rows.len(), 2);
    assert_eq!(
        column(&fetched, 0, "external_id"),
        "__export__.res_partner_7_abc"
    );
    assert_eq!(
        column(&fetched, 1, "external_id"),
        "__obvia__.res_partner_8"
    );
    assert_eq!(column(&fetched, 0, "country_code"), "BE");
    assert_eq!(column(&fetched, 0, "phone"), "+32470000001");
    assert_eq!(column(&fetched, 0, "iban"), "BE71096123456769");
    assert_eq!(column(&fetched, 0, "language"), "nl");
    assert_eq!(
        (
            column(&fetched, 1, "is_customer"),
            column(&fetched, 1, "is_supplier")
        ),
        ("0".into(), "1".into())
    );
    // Every column is a field of the target: the job maps them one to one.
    for c in &fetched.columns {
        assert!(Target::Contacts.fields().iter().any(|f| f.key == c), "{c}");
    }
}

#[tokio::test]
async fn the_opening_balance_leaves_out_receivables_and_moves_the_result() {
    let url = fake_odoo().await;
    let client = connect(&url, KEY).await.unwrap();
    let fetched = fetch::fetch(&client, Target::OpeningBalance, 1000, None)
        .await
        .unwrap();
    assert_eq!(fetched.columns, ["account", "debit", "credit"]);
    assert_eq!(
        fetched.rows,
        [
            vec!["100000".to_string(), String::new(), "1000.00".into()],
            vec!["550000".into(), "1500.00".into(), String::new()],
            vec!["999999".into(), String::new(), "800.00".into()],
        ]
    );
    assert!(fetch::fetch(&client, Target::Ubl, 10, None).await.is_err());
}

#[tokio::test]
async fn open_items_bring_unreconciled_payments_and_entries() {
    let url = fake_odoo().await;
    let client = connect(&url, KEY).await.unwrap();
    let fetched = fetch::fetch(&client, Target::OpenItems, 1000, None)
        .await
        .unwrap();
    let rows: Vec<(String, String, String, String, String)> = (0..fetched.rows.len())
        .map(|i| {
            (
                column(&fetched, i, "kind"),
                column(&fetched, i, "contact"),
                column(&fetched, i, "document_number"),
                column(&fetched, i, "amount"),
                column(&fetched, i, "account"),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "out_refund".to_string(),
                "__export__.res_partner_7_abc".to_string(),
                "BNK1/2026/0007".to_string(),
                "121.00".to_string(),
                "400000".to_string()
            ),
            (
                "in_invoice".into(),
                "__obvia__.res_partner_8".into(),
                "MISC/2026/0002".into(),
                "55.50".into(),
                "440000".into()
            ),
        ]
    );
    for c in &fetched.columns {
        assert!(Target::OpenItems.fields().iter().any(|f| f.key == c), "{c}");
    }
}

#[tokio::test]
async fn a_too_large_answer_is_refused() {
    let app = axum::Router::new().route(
        "/jsonrpc",
        post(|| async { " ".repeat(super::client::MAX_RESPONSE + 1) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    assert_eq!(
        connect(&format!("http://{address}"), KEY)
            .await
            .err()
            .as_deref(),
        Some(crate::messages::ODOO_TOO_LARGE)
    );
}
