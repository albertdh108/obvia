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

//! A client of Odoo's external API (JSON-RPC on `/jsonrpc`: the services
//! `common` and `object`), as documented for Odoo 16, 17 and 18. Only
//! reads (`search_read`, `read_group`, `fields_get`); the API key is the
//! password. The URL passes the SSRF guard of the webhooks: https only, no
//! private address (unless `allow_local_odoo`), the address pinned after
//! the check, no redirects.

use crate::messages::{
    ODOO_ERROR, ODOO_LOGIN_FAILED, ODOO_TOO_LARGE, ODOO_UNREACHABLE, ODOO_URL_REFUSED,
};
use crate::targets::fill;
use obvia::common::net_guard::{check_url, resolve_target};
use serde_json::{Value, json};
use std::time::Duration;

/// Records per `search_read` call.
pub const PAGE: i64 = 500;
/// The most bytes of one answer of Odoo (a page of 500 records is far
/// below this).
pub const MAX_RESPONSE: usize = 50 * 1024 * 1024;

pub struct OdooClient {
    http: reqwest::Client,
    endpoint: reqwest::Url,
    database: String,
    uid: i64,
    key: String,
    /// The server version, e.g. `17.0`.
    pub version: String,
}

/// A failure as the user reads it (a catalog text, filled in).
pub type OdooResult<T> = Result<T, String>;

async fn call(
    http: &reqwest::Client,
    endpoint: &reqwest::Url,
    service: &str,
    method: &str,
    args: Value,
) -> OdooResult<Value> {
    let body = json!({
        "jsonrpc": "2.0",
        "method": "call",
        "params": { "service": service, "method": method, "args": args },
        "id": 1,
    });
    let response = http
        .post(endpoint.clone())
        .json(&body)
        .send()
        .await
        .map_err(|e| fill(ODOO_UNREACHABLE, &[&e.without_url().to_string()]))?;
    if !response.status().is_success() {
        return Err(fill(ODOO_UNREACHABLE, &[response.status().as_str()]));
    }
    // Read as it comes, within a limit: a server that sends without end
    // is cut off, not kept in memory.
    let mut response = response;
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| fill(ODOO_UNREACHABLE, &[&e.without_url().to_string()]))?
    {
        if bytes.len() + chunk.len() > MAX_RESPONSE {
            return Err(ODOO_TOO_LARGE.to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    let answer: Value =
        serde_json::from_slice(&bytes).map_err(|e| fill(ODOO_UNREACHABLE, &[&e.to_string()]))?;
    if let Some(error) = answer.get("error") {
        let message = error
            .pointer("/data/message")
            .or_else(|| error.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("?");
        return Err(fill(
            ODOO_ERROR,
            &[&message.chars().take(300).collect::<String>()],
        ));
    }
    Ok(answer.get("result").cloned().unwrap_or(Value::Null))
}

impl OdooClient {
    /// Checks the URL, asks the version and logs in.
    pub async fn connect(
        url: &str,
        database: &str,
        login: &str,
        key: &str,
        timeout_secs: u64,
        allow_local: bool,
    ) -> OdooResult<Self> {
        let base = url.trim().trim_end_matches('/');
        let (parsed, host, port) =
            check_url(base, allow_local).map_err(|_| fill(ODOO_URL_REFUSED, &[base]))?;
        let addr = resolve_target(&host, port, allow_local)
            .await
            .map_err(|_| fill(ODOO_URL_REFUSED, &[base]))?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .connect_timeout(Duration::from_secs(timeout_secs.clamp(1, 10)))
            .resolve(&host, addr)
            .user_agent("Obvia-Import/1")
            .build()
            .map_err(|e| fill(ODOO_UNREACHABLE, &[&e.to_string()]))?;
        let mut endpoint = parsed;
        let path = format!("{}/jsonrpc", endpoint.path().trim_end_matches('/'));
        endpoint.set_path(&path);
        let version = call(&http, &endpoint, "common", "version", json!([])).await?;
        let version = version
            .get("server_version")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let uid = call(
            &http,
            &endpoint,
            "common",
            "authenticate",
            json!([database, login, key, {}]),
        )
        .await?;
        let Some(uid) = uid.as_i64().filter(|u| *u > 0) else {
            return Err(ODOO_LOGIN_FAILED.to_string());
        };
        Ok(OdooClient {
            http,
            endpoint,
            database: database.to_string(),
            uid,
            key: key.to_string(),
            version,
        })
    }

    pub async fn execute(
        &self,
        model: &str,
        method: &str,
        args: Value,
        kwargs: Value,
    ) -> OdooResult<Value> {
        call(
            &self.http,
            &self.endpoint,
            "object",
            "execute_kw",
            json!([
                self.database,
                self.uid,
                self.key,
                model,
                method,
                args,
                kwargs
            ]),
        )
        .await
    }

    /// The names of the model's fields (to leave out the fields a version
    /// does not have).
    pub async fn fields(&self, model: &str) -> OdooResult<Vec<String>> {
        let answer = self
            .execute(
                model,
                "fields_get",
                json!([]),
                json!({ "attributes": ["type"] }),
            )
            .await?;
        Ok(answer
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default())
    }

    /// One page of records.
    pub async fn search_read(
        &self,
        model: &str,
        domain: Value,
        fields: &[&str],
        offset: i64,
    ) -> OdooResult<Vec<Value>> {
        let answer = self
            .execute(
                model,
                "search_read",
                json!([domain]),
                json!({ "fields": fields, "offset": offset, "limit": PAGE, "order": "id", "context": { "active_test": false } }),
            )
            .await?;
        Ok(answer.as_array().cloned().unwrap_or_default())
    }

    /// All records, page by page, up to `max` (more is an error).
    pub async fn search_read_all(
        &self,
        model: &str,
        domain: Value,
        fields: &[&str],
        max: u64,
    ) -> OdooResult<Vec<Value>> {
        let mut out = Vec::new();
        loop {
            let page = self
                .search_read(model, domain.clone(), fields, out.len() as i64)
                .await?;
            let last = (page.len() as i64) < PAGE;
            out.extend(page);
            if out.len() as u64 > max {
                return Err(crate::messages::TOO_MANY_ROWS.to_string());
            }
            if last {
                return Ok(out);
            }
        }
    }
}

/// The id of a many2one value (`[id, "name"]`), or of a plain id.
pub fn many2one(value: &Value) -> Option<i64> {
    match value {
        Value::Array(pair) => pair.first().and_then(Value::as_i64),
        Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

/// The name of a many2one value.
pub fn many2one_name(value: &Value) -> Option<String> {
    value
        .as_array()
        .and_then(|p| p.get(1))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// A text field (Odoo sends `false` for empty).
pub fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odoo_values() {
        assert_eq!(many2one(&json!([7, "Belgium"])), Some(7));
        assert_eq!(many2one(&json!(false)), None);
        assert_eq!(
            many2one_name(&json!([7, "Belgium"])).as_deref(),
            Some("Belgium")
        );
        assert_eq!(text(Some(&json!(false))), "");
        assert_eq!(text(Some(&json!(" a "))), "a");
        assert_eq!(text(Some(&json!(12.5))), "12.5");
    }
}
