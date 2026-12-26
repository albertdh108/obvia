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

//! What is read from Odoo per target, as rows of the target's fields: the
//! fetch writes them to the job's CSV file (decimal point, ISO dates), so
//! the test, the report and the execution are the same as for a file.
//!
//! External ids: the record's own external id in Odoo (ir.model.data,
//! `module.name`, as an Odoo CSV export shows it), else
//! `__obvia__.<model>_<id>`; with the record's database id (`odoo_id`),
//! so that the same record fetched again updates, also when it has an
//! XML id by then.

use super::client::{OdooClient, OdooResult, many2one, many2one_name, text};
use crate::targets::Target;
use bigdecimal::{BigDecimal, RoundingMode, Signed, Zero};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

/// The rows of a fetch: the field keys as columns.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Fetched {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Fetched {
    fn new(columns: &[&str]) -> Self {
        Fetched {
            columns: columns.iter().map(|c| c.to_string()).collect(),
            rows: Vec::new(),
        }
    }
}

/// The external ids of records: theirs in Odoo, else made from the id.
pub async fn external_ids(
    odoo: &OdooClient,
    model: &str,
    ids: &[i64],
) -> OdooResult<HashMap<i64, String>> {
    let mut out: HashMap<i64, String> = ids
        .iter()
        .map(|id| (*id, format!("__obvia__.{}_{id}", model.replace('.', "_"))))
        .collect();
    for chunk in ids.chunks(1000) {
        let found = odoo
            .execute(
                "ir.model.data",
                "search_read",
                json!([[["model", "=", model], ["res_id", "in", chunk]]]),
                json!({ "fields": ["module", "name", "res_id"], "order": "id" }),
            )
            .await?;
        for record in found.as_array().into_iter().flatten() {
            if let Some(id) = record.get("res_id").and_then(Value::as_i64) {
                out.insert(
                    id,
                    format!(
                        "{}.{}",
                        text(record.get("module")),
                        text(record.get("name"))
                    ),
                );
            }
        }
    }
    Ok(out)
}

fn id_of(record: &Value) -> i64 {
    record.get("id").and_then(Value::as_i64).unwrap_or_default()
}

fn ids_of(records: &[Value], field: &str) -> Vec<i64> {
    let mut ids: Vec<i64> = records
        .iter()
        .filter_map(|r| r.get(field).and_then(many2one))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Only the fields this Odoo version has.
async fn present<'a>(
    odoo: &OdooClient,
    model: &str,
    wanted: &[&'a str],
) -> OdooResult<Vec<&'a str>> {
    let have = odoo.fields(model).await?;
    Ok(wanted
        .iter()
        .copied()
        .filter(|f| have.iter().any(|h| h == f))
        .collect())
}

/// A number of Odoo's answer, exactly as Odoo wrote it (serde_json keeps
/// the digits with `arbitrary_precision`); 0 when absent or not a number
/// (Odoo writes `false` for an empty field). A number that cannot be read
/// or is too large is an error: the import stops instead of writing 0.
/// Odoo writes floats, so amounts were summed as `f64` before (backlog 9):
/// a sum of many lines could be a cent off.
fn number(value: Option<&Value>) -> OdooResult<BigDecimal> {
    match value {
        Some(Value::Number(n)) => {
            let text = n.to_string();
            decimal(&text)
                .ok_or_else(|| format!("Odoo sent a number Obvia cannot read: {text:.64}"))
        }
        _ => Ok(BigDecimal::zero()),
    }
}

/// A JSON number as a decimal; `None` for one that is too long or has an
/// exponent so large that working with it would cost too much (an Odoo
/// float has at most 17 significant digits and an exponent of about 300).
fn decimal(text: &str) -> Option<BigDecimal> {
    if text.len() > 64 {
        return None;
    }
    if let Some((_, exponent)) = text.split_once(['e', 'E']) {
        let exponent: i64 = exponent.parse().ok()?;
        if exponent.abs() > 40 {
            return None;
        }
    }
    BigDecimal::from_str(text).ok()
}

/// Rounded to the cent, half away from zero.
fn cents(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

fn money(value: &BigDecimal) -> String {
    cents(value).to_plain_string()
}

/// A number as Odoo's float printed it: no trailing zeros, no exponent
/// (21.0 is "21", 5.50 is "5.5").
fn plain(value: &BigDecimal) -> String {
    let text = value.to_plain_string();
    match text.split_once('.') {
        Some((integer, decimals)) => match decimals.trim_end_matches('0') {
            "" => integer.to_string(),
            decimals => format!("{integer}.{decimals}"),
        },
        None => text,
    }
}

/// `nl_BE` to `nl`.
fn language(lang: &str) -> String {
    lang.split('_').next().unwrap_or_default().to_string()
}

pub async fn fetch(
    odoo: &OdooClient,
    target: Target,
    max: u64,
    opening_date: Option<NaiveDate>,
) -> OdooResult<Fetched> {
    match target {
        Target::Contacts => contacts(odoo, max).await,
        Target::Products => products(odoo, max).await,
        Target::Accounts => accounts(odoo, max).await,
        Target::OpenItems => open_items(odoo, max).await,
        Target::OpeningBalance => opening_balance(odoo, max, opening_date).await,
        Target::Stock => stock(odoo, max).await,
        Target::Ubl => Err(crate::messages::NOT_FROM_ODOO.to_string()),
    }
}

async fn contacts(odoo: &OdooClient, max: u64) -> OdooResult<Fetched> {
    let fields = present(
        odoo,
        "res.partner",
        &[
            "name",
            "is_company",
            "email",
            "phone",
            "mobile",
            "vat",
            "street",
            "zip",
            "city",
            "country_id",
            "lang",
            "customer_rank",
            "supplier_rank",
            "active",
        ],
    )
    .await?;
    let partners = odoo
        .search_read_all(
            "res.partner",
            json!([["parent_id", "=", false], ["active", "=", true]]),
            &fields,
            max,
        )
        .await?;
    let ids: Vec<i64> = partners.iter().map(id_of).collect();
    let xml = external_ids(odoo, "res.partner", &ids).await?;
    let countries: HashMap<i64, String> = odoo
        .search_read_all("res.country", json!([]), &["code"], 10_000)
        .await?
        .iter()
        .map(|c| (id_of(c), text(c.get("code"))))
        .collect();
    let mut banks: HashMap<i64, (String, String)> = HashMap::new();
    for chunk in ids.chunks(1000) {
        let accounts = odoo
            .search_read_all(
                "res.partner.bank",
                json!([["partner_id", "in", chunk]]),
                &["partner_id", "acc_number", "bank_id"],
                max,
            )
            .await
            .unwrap_or_default();
        for a in accounts {
            if let Some(partner) = a.get("partner_id").and_then(many2one) {
                banks
                    .entry(partner)
                    .or_insert_with(|| (text(a.get("acc_number")).replace(' ', ""), String::new()));
            }
        }
    }
    let mut out = Fetched::new(&[
        "external_id",
        "odoo_id",
        "name",
        "company_type",
        "is_customer",
        "is_supplier",
        "email",
        "phone",
        "vat_number",
        "street",
        "postal_code",
        "city",
        "country_code",
        "language",
        "iban",
    ]);
    for p in &partners {
        let id = id_of(p);
        let phone = Some(text(p.get("phone")))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| text(p.get("mobile")));
        let customer = number(p.get("customer_rank"))?.is_positive();
        let supplier = number(p.get("supplier_rank"))?.is_positive();
        out.rows.push(vec![
            xml.get(&id).cloned().unwrap_or_default(),
            id.to_string(),
            text(p.get("name")),
            if p.get("is_company")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                "company".into()
            } else {
                "person".into()
            },
            // Neither rank (older data): a customer, as Odoo's default.
            if customer || !supplier {
                "1".into()
            } else {
                "0".into()
            },
            if supplier { "1".into() } else { "0".into() },
            text(p.get("email")),
            phone,
            text(p.get("vat")),
            text(p.get("street")),
            text(p.get("zip")),
            text(p.get("city")),
            p.get("country_id")
                .and_then(many2one)
                .and_then(|c| countries.get(&c).cloned())
                .unwrap_or_default(),
            language(&text(p.get("lang"))),
            banks.get(&id).map(|b| b.0.clone()).unwrap_or_default(),
        ]);
    }
    Ok(out)
}

/// The rate of the first percentage tax of each tax id.
async fn tax_rates(odoo: &OdooClient, ids: &[i64]) -> OdooResult<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let taxes = odoo
        .execute(
            "account.tax",
            "read",
            json!([ids]),
            json!({ "fields": ["amount", "amount_type"] }),
        )
        .await?;
    taxes
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| text(t.get("amount_type")) == "percent")
        .map(|t| Ok((id_of(t), plain(&number(t.get("amount"))?))))
        .collect()
}

/// Account codes by id.
async fn account_codes(
    odoo: &OdooClient,
    max: u64,
) -> OdooResult<HashMap<i64, (String, String, String)>> {
    let fields = present(odoo, "account.account", &["code", "name", "account_type"]).await?;
    Ok(odoo
        .search_read_all("account.account", json!([]), &fields, max)
        .await?
        .iter()
        .map(|a| {
            (
                id_of(a),
                (
                    text(a.get("code")),
                    text(a.get("name")),
                    text(a.get("account_type")),
                ),
            )
        })
        .collect())
}

async fn products(odoo: &OdooClient, max: u64) -> OdooResult<Fetched> {
    let fields = present(
        odoo,
        "product.product",
        &[
            "default_code",
            "name",
            "description_sale",
            "uom_id",
            "lst_price",
            "taxes_id",
            "property_account_income_id",
            "active",
        ],
    )
    .await?;
    let products = odoo
        .search_read_all(
            "product.product",
            json!([["active", "=", true]]),
            &fields,
            max,
        )
        .await?;
    let ids: Vec<i64> = products.iter().map(id_of).collect();
    let xml = external_ids(odoo, "product.product", &ids).await?;
    let mut tax_ids: Vec<i64> = products
        .iter()
        .filter_map(|p| {
            p.get("taxes_id")
                .and_then(Value::as_array)
                .and_then(|t| t.first())
                .and_then(Value::as_i64)
        })
        .collect();
    tax_ids.sort_unstable();
    tax_ids.dedup();
    let rates = tax_rates(odoo, &tax_ids).await?;
    let accounts = if fields.contains(&"property_account_income_id") {
        account_codes(odoo, max).await?
    } else {
        HashMap::new()
    };
    let mut out = Fetched::new(&[
        "external_id",
        "odoo_id",
        "default_code",
        "name",
        "description",
        "unit",
        "sale_price",
        "vat_rate",
        "revenue_account",
    ]);
    for p in &products {
        let id = id_of(p);
        let tax = p
            .get("taxes_id")
            .and_then(Value::as_array)
            .and_then(|t| t.first())
            .and_then(Value::as_i64);
        out.rows.push(vec![
            xml.get(&id).cloned().unwrap_or_default(),
            id.to_string(),
            text(p.get("default_code")),
            text(p.get("name")),
            text(p.get("description_sale")),
            p.get("uom_id").and_then(many2one_name).unwrap_or_default(),
            plain(&number(p.get("lst_price"))?),
            tax.and_then(|t| rates.get(&t).cloned()).unwrap_or_default(),
            p.get("property_account_income_id")
                .and_then(many2one)
                .and_then(|a| accounts.get(&a))
                .map(|a| a.0.clone())
                .unwrap_or_default(),
        ]);
    }
    Ok(out)
}

async fn accounts(odoo: &OdooClient, max: u64) -> OdooResult<Fetched> {
    let codes = account_codes(odoo, max).await?;
    let mut sorted: Vec<&(String, String, String)> =
        codes.values().filter(|a| !a.0.is_empty()).collect();
    sorted.sort();
    let mut out = Fetched::new(&["code", "name"]);
    for (code, name, _) in sorted {
        out.rows.push(vec![code.clone(), name.clone()]);
    }
    Ok(out)
}

/// A payment reference only when it is a Belgian structured one (the
/// opening balance takes no other).
fn structured(reference: &str) -> String {
    let digits: String = reference.chars().filter(char::is_ascii_digit).collect();
    if digits.len() == 12 && reference.contains('+') {
        reference.to_string()
    } else {
        String::new()
    }
}

async fn open_items(odoo: &OdooClient, max: u64) -> OdooResult<Fetched> {
    let fields = present(
        odoo,
        "account.move",
        &[
            "name",
            "ref",
            "move_type",
            "commercial_partner_id",
            "invoice_date",
            "invoice_date_due",
            "amount_residual_signed",
            "payment_reference",
        ],
    )
    .await?;
    let moves = odoo
        .search_read_all(
            "account.move",
            json!([
                ["state", "=", "posted"],
                [
                    "move_type",
                    "in",
                    ["out_invoice", "out_refund", "in_invoice", "in_refund"]
                ],
                ["payment_state", "in", ["not_paid", "partial"]]
            ]),
            &fields,
            max,
        )
        .await?;
    let ids: Vec<i64> = moves.iter().map(id_of).collect();
    let xml = external_ids(odoo, "account.move", &ids).await?;
    let partners = external_ids(
        odoo,
        "res.partner",
        &ids_of(&moves, "commercial_partner_id"),
    )
    .await?;
    let mut out = Fetched::new(&[
        "external_id",
        "odoo_id",
        "kind",
        "contact",
        "document_number",
        "document_date",
        "due_date",
        "amount",
        "payment_reference",
        "account",
    ]);
    for m in &moves {
        let id = id_of(m);
        let kind = text(m.get("move_type"));
        // A vendor bill is known by the supplier's own number.
        let number = if kind.starts_with("in_") {
            Some(text(m.get("ref")))
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| text(m.get("name")))
        } else {
            text(m.get("name"))
        };
        let partner = m
            .get("commercial_partner_id")
            .and_then(many2one)
            .and_then(|p| partners.get(&p).cloned());
        let date = text(m.get("invoice_date"));
        out.rows.push(vec![
            xml.get(&id).cloned().unwrap_or_default(),
            id.to_string(),
            kind,
            partner.unwrap_or_default(),
            number,
            date.clone(),
            Some(text(m.get("invoice_date_due")))
                .filter(|d| !d.is_empty() && *d >= date)
                .unwrap_or_default(),
            money(&number_abs(m.get("amount_residual_signed"))?),
            structured(&text(m.get("payment_reference"))),
            String::new(),
        ]);
    }
    open_entries(odoo, max, &mut out).await?;
    Ok(out)
}

/// An open entry: residual, name, date, due date.
type OpenEntry = (BigDecimal, String, String, String);

/// The open receivable and payable lines that are not of an invoice: a
/// payment or a miscellaneous entry not (fully) reconciled. Without them
/// the receivables and payables would not add up to their balance in
/// Odoo, and the opening balance would not close. One item per entry,
/// contact and account, on that account, with the open amount; its kind
/// from the side (a debit on a receivable is a customer's invoice, a
/// credit a credit note; the mirror on a payable).
async fn open_entries(odoo: &OdooClient, max: u64, out: &mut Fetched) -> OdooResult<()> {
    let fields = present(
        odoo,
        "account.move.line",
        &[
            "move_id",
            "move_name",
            "partner_id",
            "account_id",
            "date",
            "date_maturity",
            "amount_residual",
        ],
    )
    .await?;
    if !fields.contains(&"amount_residual") {
        return Ok(());
    }
    let lines = odoo
        .search_read_all(
            "account.move.line",
            json!([
                ["parent_state", "=", "posted"],
                ["move_id.move_type", "=", "entry"],
                [
                    "account_id.account_type",
                    "in",
                    ["asset_receivable", "liability_payable"]
                ],
                ["reconciled", "=", false],
                ["amount_residual", "!=", 0]
            ]),
            &fields,
            max,
        )
        .await?;
    if lines.is_empty() {
        return Ok(());
    }
    let accounts = account_codes(odoo, max).await?;
    let partners = external_ids(odoo, "res.partner", &ids_of(&lines, "partner_id")).await?;
    // Per entry, contact and account.
    let mut items: BTreeMap<(i64, i64, i64), OpenEntry> = BTreeMap::new();
    for l in &lines {
        let (Some(account), Some(entry)) = (
            l.get("account_id").and_then(many2one),
            l.get("move_id").and_then(many2one),
        ) else {
            continue;
        };
        let partner = l.get("partner_id").and_then(many2one).unwrap_or(0);
        let name = Some(text(l.get("move_name")))
            .filter(|n| !n.is_empty())
            .or_else(|| l.get("move_id").and_then(many2one_name))
            .unwrap_or_default();
        let item = items.entry((entry, partner, account)).or_insert((
            BigDecimal::zero(),
            name,
            text(l.get("date")),
            text(l.get("date_maturity")),
        ));
        item.0 += number(l.get("amount_residual"))?;
    }
    for ((entry, partner, account), (residual, name, date, due)) in items {
        let residual = cents(&residual);
        let Some((code, _, kind)) = accounts.get(&account) else {
            continue;
        };
        if residual.is_zero() {
            continue;
        }
        let receivable = kind == "asset_receivable";
        let kind = match (receivable, residual.is_positive()) {
            (true, true) => "out_invoice",
            (true, false) => "out_refund",
            (false, false) => "in_invoice",
            (false, true) => "in_refund",
        };
        out.rows.push(vec![
            format!("__obvia__.account_move_{entry}_{partner}_{account}"),
            String::new(),
            kind.into(),
            partners.get(&partner).cloned().unwrap_or_default(),
            name,
            date.clone(),
            Some(due)
                .filter(|d| !d.is_empty() && *d >= date)
                .unwrap_or_default(),
            money(&residual.abs()),
            String::new(),
            code.clone(),
        ]);
    }
    Ok(())
}

fn number_abs(value: Option<&Value>) -> OdooResult<BigDecimal> {
    Ok(number(value)?.abs())
}

/// The P&L accounts of Odoo 16+ (`account_type`).
fn profit_and_loss(account_type: &str) -> bool {
    account_type.starts_with("income") || account_type.starts_with("expense")
}

/// The balance per account before `date` (the start of the first Obvia
/// fiscal year): balance-sheet accounts, without receivables and payables
/// (the open items), and the result of the P&L accounts on the account of
/// undistributed profit (Odoo: `equity_unaffected`, 999999).
async fn opening_balance(
    odoo: &OdooClient,
    max: u64,
    date: Option<NaiveDate>,
) -> OdooResult<Fetched> {
    let mut domain = vec![json!(["parent_state", "=", "posted"])];
    if let Some(date) = date {
        domain.push(json!(["date", "<", date.format("%Y-%m-%d").to_string()]));
    }
    let domain = Value::Array(domain);
    let mut balances: BTreeMap<i64, BigDecimal> = BTreeMap::new();
    match odoo
        .execute(
            "account.move.line",
            "read_group",
            json!([domain.clone(), ["balance:sum"], ["account_id"]]),
            json!({ "lazy": false }),
        )
        .await
    {
        Ok(groups) => {
            for g in groups.as_array().into_iter().flatten() {
                if let Some(account) = g.get("account_id").and_then(many2one) {
                    *balances.entry(account).or_default() += number(g.get("balance"))?;
                }
            }
        }
        // read_group is gone or refused: the lines one by one.
        Err(_) => {
            for line in odoo
                .search_read_all(
                    "account.move.line",
                    domain,
                    &["account_id", "balance"],
                    max.saturating_mul(50),
                )
                .await?
            {
                if let Some(account) = line.get("account_id").and_then(many2one) {
                    *balances.entry(account).or_default() += number(line.get("balance"))?;
                }
            }
        }
    }
    let accounts = account_codes(odoo, max).await?;
    let unaffected = accounts
        .values()
        .find(|a| a.2 == "equity_unaffected")
        .map(|a| a.0.clone())
        .unwrap_or_else(|| "999999".into());
    let mut lines: BTreeMap<String, BigDecimal> = BTreeMap::new();
    for (account, balance) in balances {
        let Some((code, _, kind)) = accounts.get(&account) else {
            continue;
        };
        if kind == "asset_receivable" || kind == "liability_payable" {
            continue;
        }
        let code = if profit_and_loss(kind) {
            unaffected.clone()
        } else {
            code.clone()
        };
        *lines.entry(code).or_default() += balance;
    }
    let mut out = Fetched::new(&["account", "debit", "credit"]);
    for (code, balance) in lines {
        let rounded = cents(&balance);
        if rounded.is_zero() {
            continue;
        }
        let (debit, credit) = if rounded.is_positive() {
            (money(&rounded), String::new())
        } else {
            (String::new(), money(&-rounded))
        };
        out.rows.push(vec![code, debit, credit]);
    }
    Ok(out)
}

async fn stock(odoo: &OdooClient, max: u64) -> OdooResult<Fetched> {
    let fields = present(
        odoo,
        "stock.quant",
        &[
            "product_id",
            "warehouse_id",
            "location_id",
            "quantity",
            "value",
        ],
    )
    .await?;
    let quants = odoo
        .search_read_all(
            "stock.quant",
            json!([["location_id.usage", "=", "internal"], ["quantity", ">", 0]]),
            &fields,
            max,
        )
        .await?;
    let products = ids_of(&quants, "product_id");
    let xml = external_ids(odoo, "product.product", &products).await?;
    let costs: HashMap<i64, BigDecimal> = if products.is_empty() {
        HashMap::new()
    } else {
        odoo.execute(
            "product.product",
            "read",
            json!([products]),
            json!({ "fields": ["standard_price"] }),
        )
        .await?
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Ok((id_of(p), number(p.get("standard_price"))?)))
        .collect::<OdooResult<_>>()?
    };
    // Per product and warehouse: quantity and value.
    let mut totals: BTreeMap<(i64, String), (BigDecimal, BigDecimal)> = BTreeMap::new();
    for q in &quants {
        let Some(product) = q.get("product_id").and_then(many2one) else {
            continue;
        };
        let warehouse = q
            .get("warehouse_id")
            .and_then(many2one_name)
            .unwrap_or_default();
        let quantity = number(q.get("quantity"))?;
        let value = Some(number(q.get("value"))?)
            .filter(|v| v.is_positive())
            .unwrap_or_else(|| &quantity * costs.get(&product).cloned().unwrap_or_default());
        let entry = totals.entry((product, warehouse)).or_default();
        entry.0 += quantity;
        entry.1 += value;
    }
    let mut out = Fetched::new(&["product", "warehouse", "quantity", "unit_cost"]);
    for ((product, warehouse), (quantity, value)) in totals {
        if !quantity.is_positive() {
            continue;
        }
        let unit_cost = (&value / &quantity).with_scale_round(4, RoundingMode::HalfUp);
        out.rows.push(vec![
            xml.get(&product).cloned().unwrap_or_default(),
            warehouse,
            plain(&cents(&quantity)),
            unit_cost.to_plain_string(),
        ]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Backlog 9: Odoo's numbers are read and summed exactly; 0.1 + 0.2
    /// is 0.30, and a half cent rounds away from zero.
    #[test]
    fn numbers_are_exact() {
        let n = |text: &str| number(Some(&serde_json::from_str::<Value>(text).unwrap())).unwrap();
        let sum = n("0.1") + n("0.2");
        assert_eq!(money(&sum), "0.30");
        assert_eq!(money(&n("2.675")), "2.68");
        assert_eq!(money(&n("-2.675")), "-2.68");
        assert_eq!(plain(&n("21.0")), "21");
        assert_eq!(plain(&n("5.50")), "5.5");
        assert_eq!(plain(&n("1e3")), "1000");
        // Too large to read: refused, never 0.
        let huge = serde_json::from_str::<Value>("1e999999999").unwrap();
        assert!(number(Some(&huge)).is_err());
        let long = serde_json::from_str::<Value>(&format!("1{}", "0".repeat(80))).unwrap();
        assert!(number(Some(&long)).is_err());
        // Absent or not a number (Odoo's false): 0.
        assert_eq!(number(Some(&json!(false))).unwrap(), BigDecimal::zero());
        assert_eq!(number(Some(&json!("12"))).unwrap(), BigDecimal::zero());
        assert_eq!(number(None).unwrap(), BigDecimal::zero());
    }

    #[test]
    fn helpers() {
        assert_eq!(language("nl_BE"), "nl");
        assert_eq!(structured("+++090/9337/55493+++"), "+++090/9337/55493+++");
        assert_eq!(structured("INV/2026/0001"), "");
        assert!(profit_and_loss("income_other"));
        assert!(!profit_and_loss("asset_current"));
    }
}
