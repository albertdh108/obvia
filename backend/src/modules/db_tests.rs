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

//! The apps per company on a real database (ADR 0017). Needs a scratch
//! database with all tenant migrations and nothing else
//! (`backend/testing/db_tests.sh`):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
//!     cargo test modules::db_tests -- --ignored

use super::CATALOGUE;
use super::repository::{self as repo, Refused};
use sqlx::PgPool;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    super::register_built(&CATALOGUE.iter().map(|m| m.id).collect::<Vec<_>>());
    Some(PgPool::connect(&url).await.unwrap())
}

async fn active(pool: &PgPool, id: &str) -> bool {
    repo::is_active(pool, id).await
}

/// A company that existed before the migration keeps every module: the
/// migration marks them all active (only a country module of another
/// country is not effective).
#[tokio::test]
#[ignore]
async fn existing_companies_keep_every_module() {
    let Some(pool) = pool().await else { return };
    let mut conn = pool.acquire().await.unwrap();
    let stored = repo::stored(&mut conn).await.unwrap();
    for m in CATALOGUE {
        assert_eq!(stored.get(m.id), Some(&true), "{}", m.id);
    }
    for s in repo::company_states(&mut conn).await.unwrap() {
        assert!(s.active, "{}", s.id);
        assert_eq!(s.effective, s.available, "{}", s.id);
    }
}

/// Deactivating a module that an active module depends on is refused;
/// deactivating the dependent first works; activating it again activates
/// its dependency too, and the data of both is still there.
#[tokio::test]
#[ignore]
async fn dependencies_block_deactivation_and_reactivation_keeps_data() {
    let Some(pool) = pool().await else { return };
    let mut conn = pool.acquire().await.unwrap();
    let user = Some(Uuid::now_v7());
    let levels = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM followup_levels")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = levels().await;
    assert!(before > 0);

    let refused = repo::deactivate(&mut conn, "partner_reports", user)
        .await
        .unwrap();
    assert_eq!(refused, Err(Refused::RequiredBy(vec!["followup"])));
    assert!(active(&pool, "partner_reports").await);

    assert_eq!(
        repo::deactivate(&mut conn, "followup", user).await.unwrap(),
        Ok(())
    );
    assert_eq!(
        repo::deactivate(&mut conn, "partner_reports", user)
            .await
            .unwrap(),
        Ok(())
    );
    assert!(!active(&pool, "followup").await);
    assert!(!active(&pool, "partner_reports").await);
    let inactive = repo::inactive(&mut conn).await.unwrap();
    assert!(inactive.contains(&"followup".to_string()));
    // Nothing is deleted.
    assert_eq!(levels().await, before);
    let changed_by: Option<Uuid> =
        sqlx::query_scalar("SELECT changed_by_id FROM company_modules WHERE module = 'followup'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(changed_by, user);

    let switched = repo::activate(&mut conn, "followup", user).await.unwrap();
    assert_eq!(switched, Ok(vec!["partner_reports", "followup"]));
    assert!(active(&pool, "followup").await);
    assert!(active(&pool, "partner_reports").await);
    assert_eq!(levels().await, before);

    // Activating again changes nothing: who switched a module on stays.
    let changed = |id: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<Uuid>>(
                "SELECT changed_by_id FROM company_modules WHERE module = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let other = Some(Uuid::now_v7());
    assert_eq!(
        repo::activate(&mut conn, "followup", other).await.unwrap(),
        Ok(vec![])
    );
    assert_eq!(changed("followup").await, user);
    assert_eq!(changed("partner_reports").await, user);

    assert_eq!(
        repo::activate(&mut conn, "nope", user).await.unwrap(),
        Err(Refused::Unknown)
    );
    assert_eq!(
        repo::deactivate(&mut conn, "nope", user).await.unwrap(),
        Err(Refused::Unknown)
    );
}

/// A new company gets the default set of the catalogue: every module.
#[tokio::test]
#[ignore]
async fn a_new_company_gets_the_default_set() {
    let Some(pool) = pool().await else { return };
    let mut conn = pool.acquire().await.unwrap();
    repo::apply_defaults(&mut conn).await.unwrap();
    let stored = repo::stored(&mut conn).await.unwrap();
    for m in CATALOGUE {
        assert_eq!(stored.get(m.id), Some(&m.default_active), "{}", m.id);
    }
    // Every module (owner, 24 Dec 2026).
    for m in CATALOGUE {
        assert_eq!(stored.get(m.id), Some(&true), "{}", m.id);
    }
    assert!(active(&pool, "stock_valuation").await);
    assert!(active(&pool, "payments").await);
}

/// A module of another country's pack cannot be activated.
#[tokio::test]
#[ignore]
async fn a_country_module_needs_its_country() {
    let Some(pool) = pool().await else { return };
    let mut conn = pool.acquire().await.unwrap();
    let country = crate::countries::pack_for(&mut conn)
        .await
        .unwrap()
        .country();
    let outcome = repo::activate(&mut conn, "be_intervat", None)
        .await
        .unwrap();
    if country == "BE" {
        assert!(outcome.is_ok());
    } else {
        assert_eq!(outcome, Err(Refused::WrongCountry("be_intervat")));
        assert!(!active(&pool, "be_intervat").await);
    }
}
