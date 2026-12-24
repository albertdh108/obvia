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

//! The modules of a company (`company_modules` in the company database).

use super::{CATALOGUE, Manifest, dependents, install_of, is_built, manifest, with_dependencies};
use crate::common::error::RepositoryResult;
use serde::Serialize;
use sqlx::{Connection, PgConnection, PgPool};
use std::collections::BTreeMap;
use uuid::Uuid;

/// What the company stored: module id and whether it is active. A module
/// without a row has the default of its manifest.
pub async fn stored(conn: &mut PgConnection) -> RepositoryResult<BTreeMap<String, bool>> {
    let rows: Vec<(String, bool)> = sqlx::query_as("SELECT module, active FROM company_modules")
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows.into_iter().collect())
}

/// The state of one module for a company.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema, PartialEq, Eq)]
pub struct ModuleState {
    pub id: &'static str,
    /// In this server's build.
    pub built: bool,
    /// Switched on by the company (or by default).
    pub active: bool,
    /// The company's country allows it.
    pub available: bool,
    /// Built, active, available and every dependency effective: its
    /// routes, jobs, menus and permissions are on.
    pub effective: bool,
}

/// The state of every module of the catalogue for the company whose pack
/// country is `country`.
pub fn states(stored: &BTreeMap<String, bool>, country: &str) -> Vec<ModuleState> {
    let base = |m: &Manifest| {
        let active = stored.get(m.id).copied().unwrap_or(m.default_active);
        let available = m.country.is_none_or(|c| c == country);
        (is_built(m.id), active, available)
    };
    CATALOGUE
        .iter()
        .map(|m| {
            let (built, active, available) = base(m);
            let effective = with_dependencies(m.id).iter().all(|id| {
                let (b, a, v) = base(manifest(id).expect("catalogue"));
                b && a && v
            });
            ModuleState {
                id: m.id,
                built,
                active,
                available,
                effective,
            }
        })
        .collect()
}

/// The country of the company's pack ("" when unknown).
async fn country(conn: &mut PgConnection) -> RepositoryResult<String> {
    Ok(crate::countries::pack_for(conn)
        .await?
        .country()
        .to_string())
}

/// The state of every module for the company of `conn`.
pub async fn company_states(conn: &mut PgConnection) -> RepositoryResult<Vec<ModuleState>> {
    let stored = stored(conn).await?;
    let country = country(conn).await?;
    Ok(states(&stored, &country))
}

/// The ids of the modules that are not effective for the company.
pub async fn inactive(conn: &mut PgConnection) -> RepositoryResult<Vec<String>> {
    Ok(company_states(conn)
        .await?
        .into_iter()
        .filter(|s| !s.effective)
        .map(|s| s.id.to_string())
        .collect())
}

/// Whether module `id` is effective for the company of `pool`: what a job
/// asks before it works in a company. A database error counts as not
/// active (the job tries again next time).
pub async fn is_active(pool: &PgPool, id: &str) -> bool {
    let Ok(mut conn) = pool.acquire().await else {
        return false;
    };
    match company_states(&mut conn).await {
        Ok(states) => states.iter().any(|s| s.id == id && s.effective),
        Err(e) => {
            tracing::warn!("modules not read: {e}");
            false
        }
    }
}

/// Why a module cannot be switched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Unknown,
    /// This module or a dependency is not in the build.
    NotInBuild(&'static str),
    /// This module or a dependency needs another country's pack.
    WrongCountry(&'static str),
    /// Active modules that depend on it.
    RequiredBy(Vec<&'static str>),
}

/// Serialises the changes of one company: without it, deactivating a
/// dependency and activating a module that needs it at the same time
/// could both pass their checks (SHARE ROW EXCLUSIVE conflicts with
/// itself; reading the state stays possible meanwhile).
async fn lock(conn: &mut PgConnection) -> RepositoryResult<()> {
    sqlx::query("LOCK TABLE company_modules IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn set(
    conn: &mut PgConnection,
    id: &str,
    active: bool,
    user: Option<Uuid>,
) -> RepositoryResult<()> {
    sqlx::query(
        "INSERT INTO company_modules (module, active, changed_at, changed_by_id)
         VALUES ($1, $2, now(), $3)
         ON CONFLICT (module) DO UPDATE
         SET active = EXCLUDED.active, changed_at = now(), changed_by_id = EXCLUDED.changed_by_id",
    )
    .bind(id)
    .bind(active)
    .bind(user)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Activates `id` and the modules it needs (dependencies first) and runs
/// their activation steps, in one transaction. Returns the modules that
/// were switched on.
pub async fn activate(
    conn: &mut PgConnection,
    id: &str,
    user: Option<Uuid>,
) -> RepositoryResult<Result<Vec<&'static str>, Refused>> {
    let Some(m) = manifest(id) else {
        return Ok(Err(Refused::Unknown));
    };
    let mut tx = conn.begin().await?;
    lock(&mut tx).await?;
    let stored = stored(&mut tx).await?;
    let country = country(&mut tx).await?;
    let states = states(&stored, &country);
    let state = |id: &str| states.iter().find(|s| s.id == id).expect("catalogue");
    let needed = with_dependencies(m.id);
    for dep in &needed {
        let s = state(dep);
        if !s.built {
            return Ok(Err(Refused::NotInBuild(dep)));
        }
        if !s.available {
            return Ok(Err(Refused::WrongCountry(dep)));
        }
    }
    let mut switched = Vec::new();
    for dep in needed {
        // The activation step runs every time (it is idempotent), so a
        // module activated before its data existed gets it now.
        // A module that is already on keeps who switched it on and when.
        if !state(dep).active || !stored.contains_key(dep) {
            switched.push(dep);
            set(&mut tx, dep, true, user).await?;
        }
        if let Some(install) = install_of(dep) {
            install(&mut tx).await?;
        }
    }
    tx.commit().await?;
    Ok(Ok(switched))
}

/// Deactivates `id`, unless an active module needs it. Nothing is
/// deleted: the module's data stays for when it is activated again.
pub async fn deactivate(
    conn: &mut PgConnection,
    id: &str,
    user: Option<Uuid>,
) -> RepositoryResult<Result<(), Refused>> {
    let Some(m) = manifest(id) else {
        return Ok(Err(Refused::Unknown));
    };
    let mut tx = conn.begin().await?;
    lock(&mut tx).await?;
    let stored = stored(&mut tx).await?;
    let country = country(&mut tx).await?;
    let states = states(&stored, &country);
    let blocking: Vec<&'static str> = dependents(m.id)
        .into_iter()
        .filter(|d| states.iter().any(|s| s.id == *d && s.built && s.active))
        .collect();
    if !blocking.is_empty() {
        return Ok(Err(Refused::RequiredBy(blocking)));
    }
    set(&mut tx, m.id, false, user).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

/// A new company: every module gets the default of its manifest (the
/// migration marked them all active, as for the companies that existed).
pub async fn apply_defaults(conn: &mut PgConnection) -> RepositoryResult<()> {
    let mut tx = conn.begin().await?;
    for m in CATALOGUE {
        set(&mut tx, m.id, m.default_active, None).await?;
        if m.default_active
            && let Some(install) = install_of(m.id)
        {
            install(&mut tx).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_built() {
        super::super::register_built(&CATALOGUE.iter().map(|m| m.id).collect::<Vec<_>>());
    }

    #[test]
    fn a_module_without_a_row_has_its_default() {
        all_built();
        let states = states(&BTreeMap::new(), "BE");
        let followup = states.iter().find(|s| s.id == "followup").unwrap();
        assert!(followup.active && followup.effective);
        let stock = states.iter().find(|s| s.id == "stock_valuation").unwrap();
        assert!(stock.active && stock.effective);
    }

    /// Decision of the owner (24 Dec 2026): a new company gets every module
    /// active, as the companies that existed; a module of a country pack
    /// only takes effect in its country.
    #[test]
    fn every_module_is_active_by_default_and_country_modules_stay_in_their_country() {
        all_built();
        assert!(CATALOGUE.iter().all(|m| m.default_active));
        let be = states(&BTreeMap::new(), "BE");
        assert!(be.iter().all(|s| s.active && s.effective), "{be:?}");
        let hu = states(&BTreeMap::new(), "HU");
        for s in &hu {
            let own_country = CATALOGUE
                .iter()
                .find(|m| m.id == s.id)
                .is_some_and(|m| m.country.is_none_or(|c| c == "HU"));
            assert_eq!(s.effective, own_country, "{}", s.id);
        }
    }

    #[test]
    fn a_dependency_that_is_off_turns_the_module_off() {
        all_built();
        let stored = BTreeMap::from([
            ("partner_reports".to_string(), false),
            ("followup".to_string(), true),
        ]);
        let states = states(&stored, "BE");
        let followup = states.iter().find(|s| s.id == "followup").unwrap();
        assert!(followup.active && !followup.effective);
    }

    #[test]
    fn a_module_of_another_country_is_not_available() {
        all_built();
        let stored = BTreeMap::from([("be_intervat".to_string(), true)]);
        let hu = states(&stored, "HU");
        let intervat = hu.iter().find(|s| s.id == "be_intervat").unwrap();
        assert!(!intervat.available && !intervat.effective);
        let be = states(&stored, "BE");
        assert!(be.iter().find(|s| s.id == "be_intervat").unwrap().effective);
    }
}
