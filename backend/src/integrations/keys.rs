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

//! API keys: the token, its hash, and the layer that turns
//! `Authorization: Bearer obv_...` into the [`Claims`] of the key's
//! integration (decision 32, `docs/integrations.md`).
//!
//! A key reads `obv_<company>_<prefix>_<secret>`: the company id (32 hex
//! digits) says which database holds the key, the prefix (12 hex digits)
//! finds its row, and the secret (64 hex digits, 256 random bits) is
//! stored only as its SHA-256 hash. The secret is random, not chosen by a
//! person, so a fast hash is enough (as for GitHub tokens); the hashes
//! are compared in constant time.
//!
//! The layer runs in front of every route. A request without such a key
//! passes untouched (user tokens are checked by `require_auth`); a key
//! that is unknown, revoked, expired, of an inactive integration, used
//! from an address outside its allowlist, or of a company whose
//! integrations module is off gets 401. Then the key's per-minute limit
//! applies (429). `require_auth` accepts the claims the layer put in the
//! request: no client can put them there.

use super::{KeyGrant, MODULE_ID};
use crate::common::AppStateInterface;
use crate::common::error::RepositoryResult;
use crate::common::security::{WindowCounter, client_ip};
use crate::manager::auth::dto::claims::Claims;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use rand::RngExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use subtle::ConstantTimeEq;
use uuid::Uuid;

/// Every API key starts with this.
pub const PREFIX: &str = "obv_";
const PREFIX_HEX: usize = 12;
const SECRET_HEX: usize = 64;

/// The answer to a key that does not pass, whatever the reason: the
/// reason is only in the server log, so a guesser learns nothing.
pub const INVALID_KEY: &str = "Hozzáférés megtagadva!";
pub const TOO_MANY: &str = "Túl sok kérés; próbálja újra később";
/// The answer to a key on a route outside `/api/v1`.
pub const ONLY_ON_V1: &str = "API-kulccsal csak az /api/v1 útvonalai érhetők el";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A new key: the token shown once, its prefix and the hash to store.
#[derive(Debug, Clone)]
pub struct NewKey {
    pub token: String,
    pub prefix: String,
    pub hash: Vec<u8>,
}

/// A new random key of the company.
pub fn generate(tenant: Uuid) -> NewKey {
    let prefix: [u8; PREFIX_HEX / 2] = rand::rng().random();
    let secret: [u8; SECRET_HEX / 2] = rand::rng().random();
    let (prefix, secret) = (hex(&prefix), hex(&secret));
    NewKey {
        token: format!("{PREFIX}{}_{prefix}_{secret}", tenant.simple()),
        hash: hash(&secret),
        prefix,
    }
}

/// The SHA-256 of the secret part.
pub fn hash(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}

/// The parts of a well-formed key: company, prefix, secret.
pub fn parse(token: &str) -> Option<(Uuid, &str, &str)> {
    let rest = token.strip_prefix(PREFIX)?;
    let mut parts = rest.split('_');
    let (tenant, prefix, secret) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !is_hex(tenant, 32) || !is_hex(prefix, PREFIX_HEX) {
        return None;
    }
    if !is_hex(secret, SECRET_HEX) {
        return None;
    }
    Some((Uuid::parse_str(tenant).ok()?, prefix, secret))
}

/// How a key is shown after its creation: enough to recognise it.
pub fn shown(prefix: &str) -> String {
    format!("{PREFIX}…_{prefix}_…")
}

/// A key's row with what the check needs.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct KeyRow {
    pub id: Uuid,
    pub integration_id: Uuid,
    pub integration_name: String,
    pub secret_hash: Vec<u8>,
    pub scopes: Vec<String>,
    pub ip_allowlist: Vec<ipnetwork::IpNetwork>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub integration_active: bool,
    pub module_active: bool,
}

/// The key with this prefix in the company database.
pub async fn lookup(pool: &PgPool, prefix: &str) -> RepositoryResult<Option<KeyRow>> {
    Ok(sqlx::query_as::<_, KeyRow>(
        "SELECT k.id, k.integration_id, i.name AS integration_name, k.secret_hash, k.scopes,
                k.ip_allowlist, k.expires_at, k.revoked_at, i.active AS integration_active,
                NOT EXISTS (SELECT 1 FROM company_modules m
                            WHERE m.module = $2 AND NOT m.active) AS module_active
         FROM api_keys k JOIN integrations i ON i.id = k.integration_id
         WHERE k.prefix = $1",
    )
    .bind(prefix)
    .bind(MODULE_ID)
    .fetch_optional(pool)
    .await?)
}

/// Why a key does not pass (for the server log only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    Malformed,
    UnknownCompany,
    Unknown,
    WrongSecret,
    Revoked,
    Expired,
    IntegrationInactive,
    ModuleInactive,
    AddressNotAllowed,
    Unavailable,
}

/// The checks of a found key against the request.
pub fn verify(row: &KeyRow, secret: &str, ip: IpAddr, now: DateTime<Utc>) -> Result<(), Rejected> {
    if !bool::from(hash(secret).ct_eq(&row.secret_hash)) {
        return Err(Rejected::WrongSecret);
    }
    if row.revoked_at.is_some() {
        return Err(Rejected::Revoked);
    }
    if row.expires_at.is_some_and(|at| at <= now) {
        return Err(Rejected::Expired);
    }
    if !row.integration_active {
        return Err(Rejected::IntegrationInactive);
    }
    if !row.module_active || !crate::modules::is_built(MODULE_ID) {
        return Err(Rejected::ModuleInactive);
    }
    let ip = ip.to_canonical();
    if !row.ip_allowlist.is_empty() && !row.ip_allowlist.iter().any(|net| net.contains(ip)) {
        return Err(Rejected::AddressNotAllowed);
    }
    Ok(())
}

/// The grant of a key that passed.
pub fn grant(row: &KeyRow) -> KeyGrant {
    KeyGrant {
        key_id: row.id,
        integration_id: row.integration_id,
        name: row.integration_name.clone(),
        scopes: row
            .scopes
            .iter()
            .filter_map(|s| super::parse_pair(s))
            .collect::<BTreeSet<_>>(),
        channel: super::Channel::Api,
    }
}

/// The claims of a key's request: the integration as the subject, the
/// key's company as the active one, valid for this request only.
pub fn claims_for<A: AppStateInterface>(app: &A, tenant: Uuid, grant: KeyGrant) -> Claims {
    let auth = app.config().auth();
    let now = Utc::now().timestamp().max(0) as usize;
    Claims::new(
        grant.integration_id,
        now + 300,
        now,
        now,
        auth.jwt_issuer().to_string(),
        format!("{}-api", auth.jwt_audience()),
        Uuid::now_v7(),
        "en".into(),
        chrono_tz::Europe::Brussels,
        None,
        Some(tenant),
    )
    .with_key(grant)
}

static REQUESTS: LazyLock<WindowCounter> = LazyLock::new(WindowCounter::new);
static LAST_USED: LazyLock<crate::access::check::Throttle> =
    LazyLock::new(|| crate::access::check::Throttle::new(Duration::from_secs(60)));

fn refused(status: StatusCode, message: &str) -> Response {
    (
        status,
        axum::Json(json!({ "error": { "message": message, "code": "invalid_api_key" } })),
    )
        .into_response()
}

fn bearer(request: &Request) -> Option<&str> {
    let value = request
        .headers()
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|t| t.starts_with(PREFIX))
}

/// The layer of the internal routes (`/api`, the screens): a request with
/// an API key is refused with 403 `api_key_only_v1`, before the key is
/// even looked up. The internal routes change with every screen; keys
/// use the frozen operations of `/api/v1` (ADR 0018, review of 25 Dec
/// 2026).
pub async fn only_on_v1(request: Request, next: Next) -> Response {
    if bearer(&request).is_some() {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({ "error": { "message": ONLY_ON_V1, "code": "api_key_only_v1" } })),
        )
            .into_response();
    }
    next.run(request).await
}

/// Finds and checks the key of a request.
pub async fn authenticate<A: AppStateInterface>(
    app: &A,
    token: &str,
    ip: IpAddr,
) -> Result<(Uuid, KeyRow), Rejected> {
    let (tenant, prefix, secret) = parse(token).ok_or(Rejected::Malformed)?;
    let pool = app
        .get_tenant_pool(tenant)
        .map_err(|_| Rejected::UnknownCompany)?;
    let row = lookup(&pool, prefix)
        .await
        .map_err(|e| {
            tracing::error!(%tenant, "API key not read: {e}");
            Rejected::Unavailable
        })?
        .ok_or(Rejected::Unknown)?;
    verify(&row, secret, ip, Utc::now())?;
    if LAST_USED.pass(row.id.to_string()).is_some()
        && let Err(e) = sqlx::query("UPDATE api_keys SET last_used_at = now() WHERE id = $1")
            .bind(row.id)
            .execute(&*pool)
            .await
    {
        tracing::warn!(%tenant, "last use of an API key not written: {e}");
    }
    Ok((tenant, row))
}

/// The layer in front of every route; see the module documentation.
pub async fn resolve<A: AppStateInterface>(
    State(app): State<Arc<A>>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(token) = bearer(&request).map(str::to_string) else {
        return next.run(request).await;
    };
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    let ip = client_ip(request.headers(), peer);
    let (tenant, row) = match authenticate(&*app, &token, ip).await {
        Ok(found) => found,
        Err(Rejected::Unavailable) => {
            return refused(
                StatusCode::SERVICE_UNAVAILABLE,
                crate::access::check::UNAVAILABLE,
            );
        }
        Err(reason) => {
            tracing::info!(?reason, %ip, "API key refused");
            return refused(StatusCode::UNAUTHORIZED, INVALID_KEY);
        }
    };
    let limit = app.config().integrations().key_requests_per_minute;
    if let Err(secs) = REQUESTS.hit(limit, Duration::from_secs(60), &row.id.to_string()) {
        tracing::warn!(key = %row.id, "API key throttled");
        let mut response = (
            StatusCode::TOO_MANY_REQUESTS,
            axum::Json(json!({ "error": { "message": TOO_MANY, "code": "rate_limited" } })),
        )
            .into_response();
        if let Ok(value) = HeaderValue::from_str(&secs.to_string()) {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        return response;
    }
    let claims = claims_for(&*app, tenant, grant(&row));
    request.extensions_mut().insert(claims);
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(secret: &str) -> KeyRow {
        KeyRow {
            id: Uuid::now_v7(),
            integration_id: Uuid::now_v7(),
            integration_name: "shop".into(),
            secret_hash: hash(secret),
            scopes: vec!["contacts:view".into(), "nonsense".into()],
            ip_allowlist: Vec::new(),
            expires_at: None,
            revoked_at: None,
            integration_active: true,
            module_active: true,
        }
    }

    #[test]
    fn a_new_key_parses_back_to_its_company_and_prefix() {
        let tenant = Uuid::now_v7();
        let key = generate(tenant);
        assert!(key.token.starts_with("obv_"));
        assert_eq!(key.token.len(), 4 + 32 + 1 + 12 + 1 + 64);
        let (t, prefix, secret) = parse(&key.token).unwrap();
        assert_eq!(t, tenant);
        assert_eq!(prefix, key.prefix);
        assert_eq!(hash(secret), key.hash);
        assert_ne!(generate(tenant).token, key.token);
    }

    #[test]
    fn malformed_keys_do_not_parse() {
        let key = generate(Uuid::now_v7()).token;
        assert!(parse(&key.replace("obv_", "obx_")).is_none());
        assert!(parse(&format!("{key}_x")).is_none());
        assert!(parse(&key[..key.len() - 1]).is_none());
        assert!(parse(&key.to_uppercase()).is_none());
        assert!(parse("obv_").is_none());
    }

    #[test]
    fn revoked_expired_inactive_and_foreign_addresses_are_refused() {
        modules_built();
        let now = Utc::now();
        let ip: IpAddr = "203.0.113.7".parse().unwrap();
        let ok = row("s3cret");
        assert_eq!(verify(&ok, "s3cret", ip, now), Ok(()));
        assert_eq!(verify(&ok, "other", ip, now), Err(Rejected::WrongSecret));
        let mut r = ok.clone();
        r.revoked_at = Some(now);
        assert_eq!(verify(&r, "s3cret", ip, now), Err(Rejected::Revoked));
        let mut r = ok.clone();
        r.expires_at = Some(now - chrono::Duration::seconds(1));
        assert_eq!(verify(&r, "s3cret", ip, now), Err(Rejected::Expired));
        r.expires_at = Some(now + chrono::Duration::days(1));
        assert_eq!(verify(&r, "s3cret", ip, now), Ok(()));
        let mut r = ok.clone();
        r.integration_active = false;
        assert_eq!(
            verify(&r, "s3cret", ip, now),
            Err(Rejected::IntegrationInactive)
        );
        let mut r = ok.clone();
        r.module_active = false;
        assert_eq!(verify(&r, "s3cret", ip, now), Err(Rejected::ModuleInactive));
        let mut r = ok.clone();
        r.ip_allowlist = vec!["198.51.100.0/24".parse().unwrap()];
        assert_eq!(
            verify(&r, "s3cret", ip, now),
            Err(Rejected::AddressNotAllowed)
        );
        r.ip_allowlist.push("203.0.113.0/28".parse().unwrap());
        assert_eq!(verify(&r, "s3cret", ip, now), Ok(()));
        // An IPv4 address mapped into IPv6 counts as the IPv4 address.
        let mapped: IpAddr = "::ffff:203.0.113.7".parse().unwrap();
        assert_eq!(verify(&r, "s3cret", mapped, now), Ok(()));
    }

    #[test]
    fn the_grant_keeps_only_catalogue_scopes() {
        let g = grant(&row("x"));
        assert_eq!(g.scopes.len(), 1);
        assert!(g.scopes.contains(&("contacts".into(), "view".into())));
    }

    fn modules_built() {
        crate::modules::register_built(&[MODULE_ID]);
    }
}
