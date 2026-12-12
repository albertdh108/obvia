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

//! The company's country, for the services and the middleware that need its
//! pack.

use crate::common::error::RepositoryResult;
use async_trait::async_trait;
#[cfg(test)]
use mockall::automock;
use sqlx::PgPool;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait CountriesRepository: Send + Sync {
    /// The company's country: stored, else derived; `None` when unknown.
    async fn company_country(&self) -> RepositoryResult<Option<String>>;
}

#[async_trait]
impl CountriesRepository for PgPool {
    async fn company_country(&self) -> RepositoryResult<Option<String>> {
        let mut conn = self.acquire().await?;
        super::company_country(&mut conn).await
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::tests::MockAppState;
    use std::sync::Arc;

    /// The company of the mocked tenant is in `country`.
    pub fn with_country(state: &mut MockAppState, country: Option<&str>) {
        let country = country.map(str::to_string);
        let mut repo = MockCountriesRepository::new();
        repo.expect_company_country()
            .returning(move || Ok(country.clone()));
        let repo = Arc::new(repo);
        state
            .expect_countries_repo()
            .returning(move |_| Ok(repo.clone()));
    }
}
