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

//! Country data for the screens.

use crate::common::AppStateInterface;
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::countries::be::LegalMention;
use crate::countries::dated::Source;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_returns::dto::DATE_INVALID;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;

/// `?country=BE&date=YYYY-MM-DD` (date default: today).
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct LegalMentionsQuery {
    /// ISO code of the country, e.g. BE.
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub date: String,
}

/// A legal mention with where it comes from.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LegalMentionView {
    #[serde(flatten)]
    pub mention: LegalMention,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub law: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LegalMentions {
    pub country: String,
    pub date: NaiveDate,
    pub legal_mentions: Vec<LegalMentionView>,
}

/// The legal mentions of `country` on `date`; none for a country without
/// a pack.
pub fn legal_mentions(country: &str, date: NaiveDate) -> LegalMentions {
    let pack = crate::countries::pack(&country.trim().to_uppercase());
    LegalMentions {
        country: country.trim().to_uppercase(),
        date,
        legal_mentions: pack
            .legal_mentions(date)
            .into_iter()
            .map(|d| {
                let Source { law, url, .. } = d.source.clone();
                LegalMentionView {
                    mention: d.value.clone(),
                    valid_from: d.valid_from,
                    valid_to: d.valid_to,
                    law,
                    url,
                }
            })
            .collect(),
    }
}

#[utoipa::path(
    get, path = "/api/countries/legal_mentions", tag = "Accounting",
    summary = "Legal mentions per VAT category of a country",
    params(LegalMentionsQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The mentions valid on the date", body = LegalMentions),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid date")
    )
)]
#[instrument(name = "obvia::countries::handler::legal_mentions", skip(app_state))]
pub async fn get_legal_mentions<A: AppStateInterface>(
    AuthenticatedUser(_claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<LegalMentionsQuery>,
) -> HandlerResult {
    let date = if query.date.trim().is_empty() {
        Ok(crate::countries::eu::today())
    } else {
        query
            .date
            .trim()
            .parse::<NaiveDate>()
            .map_err(|_| AccountingServiceError::Fields(json!({ "date": DATE_INVALID })))
    };
    let date = map_handler_err(date, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        legal_mentions(&query.country, date),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn belgian_mentions_with_their_source() {
        let date = "2027-01-15".parse().unwrap();
        let found = legal_mentions(" be ", date);
        assert_eq!(found.country, "BE");
        assert_eq!(found.legal_mentions.len(), 5);
        let k = found
            .legal_mentions
            .iter()
            .find(|m| m.mention.category == "K")
            .unwrap();
        assert_eq!(
            k.mention.text["nl"],
            "Vrijgestelde intracommunautaire levering – art. 39bis W.btw"
        );
        assert!(k.law.contains("39bis"));
        let json = serde_json::to_value(&found).unwrap();
        assert_eq!(json["legal_mentions"][0]["category"], "AE");
        assert!(json["legal_mentions"][0]["text"]["fr"].is_string());
    }

    #[test]
    fn no_mentions_without_a_pack_or_before_they_apply() {
        let date: NaiveDate = "2027-01-15".parse().unwrap();
        assert!(legal_mentions("HU", date).legal_mentions.is_empty());
        assert!(legal_mentions("NL", date).legal_mentions.is_empty());
        let before = "2025-12-31".parse().unwrap();
        assert!(legal_mentions("BE", before).legal_mentions.is_empty());
    }
}
