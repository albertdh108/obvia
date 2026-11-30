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

use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use crate::common::extractors::{ClientContext, UserInput, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryUserInput, JournalEntryUserInputHelper, PostInput, ReverseInput, ReverseInputHelper,
};
use crate::tenant::journal_entries::service::JournalEntriesService;
use crate::tenant::journal_entries::types::journal_entry::{
    JournalEntryFilterBy, JournalEntryOrderBy,
};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;
use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;

async fn respond<A: AppStateInterface, D: Serialize + Send + Sync>(
    app_state: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    get, path = "/api/journal_entries/get", tag = "Accounting",
    summary = "Get a journal entry with its lines",
    params(("uuid" = uuid::Uuid, Query, description = "Journal entry ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Journal entry", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntryFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found")
    )
)]
#[instrument(name = "obvia::tenant::journal_entries::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.get_full(payload.uuid).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    get, path = "/api/journal_entries/list", tag = "Accounting",
    summary = "List journal entries",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of journal entries", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::journal_entries::model::JournalEntryResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::list",
    skip(app_state)
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<CommonRawQuery>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let query = map_handler_err(
        ResourceQuery::<JournalEntryOrderBy, JournalEntryFilterBy>::from_str(payload.q()),
        app_state.clone(),
    )
    .await?;
    let (meta, data) = map_handler_err(service.get_paged(&query).await, app_state.clone()).await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::new()
            .status_code(StatusCode::OK)
            .meta(meta)
            .data(data)
            .build(),
        app_state,
    )
    .await
    .into_response())
}

#[utoipa::path(
    post, path = "/api/journal_entries/create", tag = "Accounting",
    summary = "Create a draft journal entry",
    request_body = JournalEntryUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::create",
    skip(app_state)
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalEntryUserInput, JournalEntryUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.insert(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/journal_entries/update", tag = "Accounting",
    summary = "Update a draft journal entry; its lines are replaced",
    request_body = JournalEntryUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "Invalid input or a posted entry")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(user_input, _): UserInput<JournalEntryUserInput, JournalEntryUserInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&user_input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/journal_entries/delete", tag = "Accounting",
    summary = "Delete a draft journal entry",
    params(("uuid" = uuid::Uuid, Query, description = "Journal entry ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "The entry is posted")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::delete",
    skip(app_state)
)]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(service.delete(payload.uuid).await, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new("A könyvelés törlése sikeresen megtörtént"),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/journal_entries/post", tag = "Accounting",
    summary = "Post a draft journal entry; it can no longer change afterwards",
    description = "Posts the draft only if its updated_at still equals the one sent (the value from get or list).",
    request_body = PostInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Entry posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Already posted, not balanced, fewer than two lines, unusable account or closed fiscal year")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::post",
    skip(app_state)
)]
pub async fn post<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<PostInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.post(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/journal_entries/reverse", tag = "Accounting",
    summary = "Create and post the reversal of a posted journal entry",
    request_body = ReverseInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Reversal posted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::journal_entries::model::JournalEntry>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Journal entry not found"),
        (status = 422, description = "Not posted, already reversed, dated before the original or no open fiscal year for the date")
    )
)]
#[instrument(
    name = "obvia::tenant::journal_entries::handler::reverse",
    skip(app_state)
)]
pub async fn reverse<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(payload, _): UserInput<ReverseInput, ReverseInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.reverse(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::TEST_TIME;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::accounts::model::tests::test_account;
    use crate::tenant::accounts::repository::MockAccountsRepository;
    use crate::tenant::fiscal_years::model::tests::test_fiscal_year;
    use crate::tenant::fiscal_years::repository::MockFiscalYearsRepository;
    use crate::tenant::journal_entries::dto::user_input::JournalEntryLineHelper;
    use crate::tenant::journal_entries::model::{
        JournalEntry, JournalEntryBuilder, JournalEntryFull, JournalEntryLineResolved,
        JournalEntryResolvedBuilder,
    };
    use crate::tenant::journal_entries::repository::{MockJournalEntriesRepository, PostOutcome};
    use crate::tenant::journals::model::tests::test_journal;
    use crate::tenant::journals::repository::MockJournalsRepository;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use bigdecimal::BigDecimal;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::str::FromStr;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn app_state() -> MockAppState {
        let mut app_state = MockAppState::new();
        app_state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        app_state
    }

    fn request(tenant: Uuid, method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_valid_jwt(None, Some(tenant))),
            )
            .header("Content-Type", "application/json")
            .method(method)
            .uri(uri)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn app(app_state: MockAppState) -> Router {
        Router::new().nest(
            "/api",
            crate::tenant::journal_entries::routes::routes(Arc::new(app_state)),
        )
    }

    fn entry(status: &str) -> JournalEntry {
        JournalEntryBuilder::default()
            .id(Uuid::now_v7())
            .journal_id(Uuid::now_v7())
            .fiscal_year_id(Uuid::now_v7())
            .number(if status == "posted" { Some(1) } else { None })
            .entry_date("2027-01-15".parse().unwrap())
            .description("Invoice".to_string())
            .status(status.to_string())
            .reversal_of_id(None)
            .posted_at(None)
            .posted_by_id(None)
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .build()
            .unwrap()
    }

    fn full(status: &str, amounts: &[(&str, &str)]) -> JournalEntryFull {
        let lines = amounts
            .iter()
            .enumerate()
            .map(|(i, (debit, credit))| JournalEntryLineResolved {
                id: Uuid::now_v7(),
                line_no: i32::try_from(i).unwrap() + 1,
                account_id: Uuid::now_v7(),
                account_code: "400000".to_string(),
                account_name: "Customers".to_string(),
                description: String::new(),
                debit: BigDecimal::from_str(debit).unwrap(),
                credit: BigDecimal::from_str(credit).unwrap(),
                customer_id: None,
                customer_name: None,
            })
            .collect();
        let entry = JournalEntryResolvedBuilder::default()
            .id(Uuid::now_v7())
            .journal_id(Uuid::now_v7())
            .journal_code("VER".to_string())
            .journal_name("Sales".to_string())
            .fiscal_year_id(Uuid::now_v7())
            .fiscal_year_name("2027".to_string())
            .number(None)
            .display_number(None)
            .entry_date("2027-01-15".parse().unwrap())
            .description("Invoice".to_string())
            .status(status.to_string())
            .reversal_of_id(None)
            .reversed_by_id(None)
            .posted_at(None)
            .posted_by(None)
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .total_debit(BigDecimal::from(0))
            .total_credit(BigDecimal::from(0))
            .build()
            .unwrap();
        JournalEntryFull { entry, lines }
    }

    fn line(account_id: Uuid, debit: &str, credit: &str) -> JournalEntryLineHelper {
        JournalEntryLineHelper {
            account_id: account_id.to_string(),
            description: String::new(),
            debit: debit.to_string(),
            credit: credit.to_string(),
            customer_id: None,
        }
    }

    #[tokio::test]
    async fn test_create_draft() {
        let tenant = Uuid::now_v7();
        let journal = test_journal("VER", "sale");
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let (customers, sales) = (test_account("400000"), test_account("700000"));
        let created = entry("draft");

        let mut journals = MockJournalsRepository::new();
        journals
            .expect_get_by_id()
            .returning(move |_| Ok(journal.clone()));
        let mut years = MockFiscalYearsRepository::new();
        let year_id = year.id;
        years
            .expect_find_containing()
            .returning(move |_| Ok(Some(year.clone())));
        let mut accounts = MockAccountsRepository::new();
        let found = vec![customers.clone(), sales.clone()];
        accounts
            .expect_get_by_ids()
            .returning(move |_| Ok(found.clone()));
        let mut entries = MockJournalEntriesRepository::new();
        let returned = created.clone();
        entries
            .expect_insert_draft()
            .withf(move |input, fiscal_year_id, _| {
                *fiscal_year_id == year_id && input.lines.len() == 2
            })
            .times(1)
            .returning(move |_, _, _| Ok(returned.clone()));

        let mut state = app_state();
        let (journals, years, accounts, entries) = (
            Arc::new(journals),
            Arc::new(years),
            Arc::new(accounts),
            Arc::new(entries),
        );
        state
            .expect_journals_repo()
            .returning(move |_| Ok(journals.clone()));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(accounts.clone()));
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));

        let body = json!({
            "journal_id": Uuid::now_v7(),
            "entry_date": "2027-01-15",
            "description": "Invoice",
            "lines": [line(customers.id, "121", ""), line(sales.id, "", "121")],
        });
        let response = app(state)
            .oneshot(request(tenant, "POST", "/api/journal_entries/create", body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(
            extract_json_response(response).await,
            json!({"meta": null, "data": created})
        );
    }

    #[tokio::test]
    async fn test_create_reports_line_errors() {
        let body = json!({
            "journal_id": Uuid::now_v7(),
            "entry_date": "2027-01-15",
            "lines": [line(Uuid::now_v7(), "5", "5")],
        });
        let response = app(app_state())
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/create",
                body,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = extract_json_response(response).await;
        assert_eq!(
            body["error"]["fields"]["line_errors"][0]["debit"],
            json!(crate::tenant::journal_entries::dto::user_input::BOTH_AMOUNTS)
        );
    }

    #[tokio::test]
    async fn test_create_without_fiscal_year() {
        let journal = test_journal("VER", "sale");
        let account = test_account("400000");
        let mut journals = MockJournalsRepository::new();
        journals
            .expect_get_by_id()
            .returning(move |_| Ok(journal.clone()));
        let mut years = MockFiscalYearsRepository::new();
        years.expect_find_containing().returning(|_| Ok(None));
        let mut accounts = MockAccountsRepository::new();
        let found = vec![account.clone()];
        accounts
            .expect_get_by_ids()
            .returning(move |_| Ok(found.clone()));
        let mut state = app_state();
        let (journals, years, accounts) = (Arc::new(journals), Arc::new(years), Arc::new(accounts));
        state
            .expect_journals_repo()
            .returning(move |_| Ok(journals.clone()));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(accounts.clone()));
        let body = json!({
            "journal_id": Uuid::now_v7(),
            "entry_date": "2020-01-15",
            "lines": [line(account.id, "1", ""), line(account.id, "", "1")],
        });
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/create",
                body,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["entry_date"],
            json!(crate::tenant::journal_entries::service::NO_FISCAL_YEAR)
        );
    }

    #[tokio::test]
    async fn test_post_refuses_an_unbalanced_entry() {
        let draft = full("draft", &[("121.00", "0"), ("0", "100.00")]);
        let id = draft.entry.id;
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_full()
            .returning(move |_| Ok(draft.clone()));
        entries.expect_post().never();
        let mut state = app_state();
        let entries = Arc::new(entries);
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/post",
                json!({"id": id, "updated_at": *TEST_TIME}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["fields"]["lines"],
            json!(crate::tenant::journal_entries::rules::NOT_BALANCED)
        );
    }

    /// Posts a balanced draft whose checks pass; the repository answers
    /// `outcome`. Returns the status and the body.
    async fn post_balanced_draft(outcome: PostOutcome) -> (StatusCode, serde_json::Value) {
        let draft = full("draft", &[("121.00", "0"), ("0", "121.00")]);
        let (id, year_id) = (draft.entry.id, draft.entry.fiscal_year_id);
        let mut year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        year.id = year_id;
        let account_ids: Vec<Uuid> = draft.lines.iter().map(|l| l.account_id).collect();
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_full()
            .returning(move |_| Ok(draft.clone()));
        entries
            .expect_post()
            .withf(move |posted_id, updated_at, _| *posted_id == id && *updated_at == *TEST_TIME)
            .times(1)
            .returning(move |_, _, _| Ok(outcome.clone()));
        let mut accounts = MockAccountsRepository::new();
        accounts.expect_get_by_ids().returning(move |_| {
            Ok(account_ids
                .iter()
                .map(|id| {
                    let mut account = test_account("400000");
                    account.id = *id;
                    account
                })
                .collect())
        });
        let mut years = MockFiscalYearsRepository::new();
        years
            .expect_get_by_id()
            .returning(move |_| Ok(year.clone()));
        let mut state = app_state();
        let (entries, accounts, years) = (Arc::new(entries), Arc::new(accounts), Arc::new(years));
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(accounts.clone()));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/post",
                json!({"id": id, "updated_at": *TEST_TIME}),
            ))
            .await
            .unwrap();
        (response.status(), extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_post_a_balanced_entry() {
        let posted = entry("posted");
        let (status, body) = post_balanced_draft(PostOutcome::Posted(posted.clone())).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"meta": null, "data": posted}));
    }

    /// What the repository finds with the rows locked overrides the checks
    /// made before: a concurrent change, posting, or account change.
    #[tokio::test]
    async fn test_post_reports_what_changed_while_posting() {
        use crate::tenant::journal_entries::service::{
            ALREADY_POSTED, CHANGED_MEANWHILE, CLOSED_FISCAL_YEAR, UNUSABLE_ACCOUNT_ON_LINE,
        };
        let (status, body) = post_balanced_draft(PostOutcome::Changed).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["message"], json!(CHANGED_MEANWHILE));

        let (status, body) = post_balanced_draft(PostOutcome::AlreadyPosted).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(ALREADY_POSTED));

        let (status, body) = post_balanced_draft(PostOutcome::UnusableAccount).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"]["fields"]["lines"],
            json!(UNUSABLE_ACCOUNT_ON_LINE)
        );

        let (status, body) = post_balanced_draft(PostOutcome::ClosedFiscalYear).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["message"], json!(CLOSED_FISCAL_YEAR));
    }

    /// Only mocks the entries repository: the outcome is decided before any
    /// other check.
    async fn post_with(
        found: JournalEntryFull,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_full()
            .returning(move |_| Ok(found.clone()));
        entries.expect_post().never();
        let mut state = app_state();
        let entries = Arc::new(entries);
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/post",
                body,
            ))
            .await
            .unwrap();
        (response.status(), extract_json_response(response).await)
    }

    #[tokio::test]
    async fn test_post_a_draft_changed_since_it_was_read() {
        let draft = full("draft", &[("121.00", "0"), ("0", "121.00")]);
        let read_earlier = *TEST_TIME - chrono::Duration::seconds(5);
        let body = json!({"id": draft.entry.id, "updated_at": read_earlier});
        let (status, body) = post_with(draft, body).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            body["error"]["message"],
            json!(crate::tenant::journal_entries::service::CHANGED_MEANWHILE)
        );
    }

    #[tokio::test]
    async fn test_post_an_already_posted_entry() {
        let posted = full("posted", &[("121.00", "0"), ("0", "121.00")]);
        let body = json!({"id": posted.entry.id, "updated_at": *TEST_TIME});
        let (status, body) = post_with(posted, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"]["message"],
            json!(crate::tenant::journal_entries::service::ALREADY_POSTED)
        );
    }

    #[tokio::test]
    async fn test_post_requires_updated_at() {
        let response = app(app_state())
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/post",
                json!({"id": Uuid::now_v7()}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn test_create_with_an_unknown_customer() {
        let journal = test_journal("VER", "sale");
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let (customers, sales) = (test_account("400000"), test_account("700000"));
        let (known, unknown) = (Uuid::now_v7(), Uuid::now_v7());

        let mut journals = MockJournalsRepository::new();
        journals
            .expect_get_by_id()
            .returning(move |_| Ok(journal.clone()));
        let mut years = MockFiscalYearsRepository::new();
        years
            .expect_find_containing()
            .returning(move |_| Ok(Some(year.clone())));
        let mut accounts = MockAccountsRepository::new();
        let found = vec![customers.clone(), sales.clone()];
        accounts
            .expect_get_by_ids()
            .returning(move |_| Ok(found.clone()));
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_existing_customers()
            .withf(move |ids| ids.len() == 2 && ids.contains(&known) && ids.contains(&unknown))
            .times(1)
            .returning(move |_| Ok(vec![known]));
        entries.expect_insert_draft().never();
        let mut state = app_state();
        let (journals, years, accounts, entries) = (
            Arc::new(journals),
            Arc::new(years),
            Arc::new(accounts),
            Arc::new(entries),
        );
        state
            .expect_journals_repo()
            .returning(move |_| Ok(journals.clone()));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(accounts.clone()));
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));

        let mut first = line(customers.id, "121", "");
        first.customer_id = Some(known.to_string());
        let mut second = line(sales.id, "", "121");
        second.customer_id = Some(unknown.to_string());
        let body = json!({
            "journal_id": Uuid::now_v7(),
            "entry_date": "2027-01-15",
            "lines": [first, second],
        });
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/create",
                body,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let line_errors = &extract_json_response(response).await["error"]["fields"]["line_errors"];
        assert_eq!(line_errors[0], json!(null));
        assert_eq!(
            line_errors[1]["customer_id"],
            json!(crate::tenant::journal_entries::service::CUSTOMER_NOT_FOUND)
        );
        assert_eq!(line_errors[1]["account_id"], json!(null));
    }

    #[tokio::test]
    async fn test_posted_entry_cannot_be_deleted() {
        let posted = entry("posted");
        let id = posted.id;
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_by_id()
            .returning(move |_| Ok(posted.clone()));
        entries.expect_delete_draft().never();
        let mut state = app_state();
        let entries = Arc::new(entries);
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "DELETE",
                &format!("/api/journal_entries/delete?uuid={id}"),
                json!(null),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::tenant::journal_entries::service::POSTED_IMMUTABLE)
        );
    }

    #[tokio::test]
    async fn test_reversed_entry_cannot_be_reversed_again() {
        let mut posted = full("posted", &[("1", "0"), ("0", "1")]);
        posted.entry.reversed_by_id = Some(Uuid::now_v7());
        let id = posted.entry.id;
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_full()
            .returning(move |_| Ok(posted.clone()));
        entries.expect_reverse().never();
        let mut state = app_state();
        let entries = Arc::new(entries);
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/reverse",
                json!({"id": id, "entry_date": "2027-02-01"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            extract_json_response(response).await["error"]["message"],
            json!(crate::tenant::journal_entries::service::ALREADY_REVERSED)
        );
    }

    /// A reversal request for a posted, not yet reversed entry dated
    /// 2027-01-15; `reverse` sets what the repository answers.
    async fn reverse_with(
        entry_date: &str,
        reverse: impl Fn(&mut MockJournalEntriesRepository),
    ) -> (StatusCode, serde_json::Value) {
        let posted = full("posted", &[("1", "0"), ("0", "1")]);
        let id = posted.entry.id;
        let year = test_fiscal_year("2027", "2027-01-01", "2027-12-31", "open");
        let mut entries = MockJournalEntriesRepository::new();
        entries
            .expect_get_full()
            .returning(move |_| Ok(posted.clone()));
        reverse(&mut entries);
        let mut years = MockFiscalYearsRepository::new();
        years
            .expect_find_containing()
            .returning(move |_| Ok(Some(year.clone())));
        let mut state = app_state();
        let (entries, years) = (Arc::new(entries), Arc::new(years));
        state
            .expect_journal_entries_repo()
            .returning(move |_| Ok(entries.clone()));
        state
            .expect_fiscal_years_repo()
            .returning(move |_| Ok(years.clone()));
        let response = app(state)
            .oneshot(request(
                Uuid::now_v7(),
                "POST",
                "/api/journal_entries/reverse",
                json!({"id": id, "entry_date": entry_date}),
            ))
            .await
            .unwrap();
        (response.status(), extract_json_response(response).await)
    }

    /// Two reversals at the same time: the second hits the unique
    /// `reversal_of_id` and gets the clear message, not an internal error.
    #[tokio::test]
    async fn test_concurrent_second_reversal_is_already_reversed() {
        use crate::common::error::RepositoryError;
        use crate::common::handler::tests::MockUniqueViolation;
        let (status, body) = reverse_with("2027-02-01", |entries| {
            entries
                .expect_reverse()
                .times(1)
                .returning(|_, _, _, _, _| {
                    Err(RepositoryError::Database(sqlx::Error::Database(Box::new(
                        MockUniqueViolation,
                    ))))
                });
        })
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"]["message"],
            json!(crate::tenant::journal_entries::service::ALREADY_REVERSED)
        );
    }

    #[tokio::test]
    async fn test_reversal_cannot_predate_the_original() {
        let (status, body) = reverse_with("2027-01-14", |entries| {
            entries.expect_reverse().never();
        })
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body["error"]["fields"]["entry_date"],
            json!(crate::tenant::journal_entries::service::REVERSAL_BEFORE_ORIGINAL)
        );
    }

    #[tokio::test]
    async fn test_reverse_a_posted_entry() {
        let reversal = entry("posted");
        let returned = reversal.clone();
        let (status, body) = reverse_with("2027-01-15", move |entries| {
            let returned = returned.clone();
            entries
                .expect_reverse()
                .times(1)
                .returning(move |_, _, _, _, _| Ok(returned.clone()));
        })
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(body, json!({"meta": null, "data": reversal}));
    }
}
