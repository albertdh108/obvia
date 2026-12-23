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

//! The routes of payments and batch payments. Each handler runs one
//! transaction on the company database: committed when the step succeeds,
//! rolled back otherwise.

use crate::common::AppStateInterface;
use crate::common::dto::UuidParam;
use crate::common::error::RepositoryError;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::dto::claims::Claims;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::payments::dto::*;
use crate::tenant::payments::repository::{
    self as repo, AMOUNT_INVALID, Approval, BatchChange, BatchInput, DocumentRef, PaymentChange, R,
    RegisterInput, SAME_USER, TRUST_SAME_USER, Trust,
};
use crate::tenant::sales::handler::respond;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use bigdecimal::BigDecimal;
use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

struct Ctx {
    pool: Arc<PgPool>,
    sub: Uuid,
    today: NaiveDate,
}

fn ctx<A: AppStateInterface>(claims: &Claims, app: &Arc<A>) -> R<Ctx> {
    let tenant = claims.active_tenant().ok_or(E::Unauthorized)?;
    let today = match claims.tz() {
        Ok(tz) => Utc::now().with_timezone(&tz).date_naive(),
        Err(_) => Utc::now().date_naive(),
    };
    Ok(Ctx {
        pool: app.get_tenant_pool(tenant)?,
        sub: claims.sub(),
        today,
    })
}

async fn begin(ctx: &Ctx) -> R<Transaction<'static, Postgres>> {
    Ok(ctx.pool.begin().await.map_err(RepositoryError::from)?)
}

/// Commits on success and answers with `data`; rolls back otherwise.
async fn finish<A: AppStateInterface, T: Serialize + Send + Sync>(
    app: Arc<A>,
    tx: Transaction<'static, Postgres>,
    result: R<T>,
    status: StatusCode,
) -> HandlerResult {
    let data = match result {
        Ok(data) => {
            map_handler_err(
                tx.commit().await.map_err(|e| E::Repository(e.into())),
                app.clone(),
            )
            .await?;
            data
        }
        Err(e) => {
            drop(tx);
            return Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err());
        }
    };
    respond(app, status, data).await
}

fn amount(text: &Option<String>) -> R<Option<BigDecimal>> {
    match text.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) => t
            .replace(',', ".")
            .parse::<BigDecimal>()
            .ok()
            .filter(|a| a.fractional_digit_count() <= 2)
            .map(Some)
            .ok_or(E::Fields(json!({ "amount": AMOUNT_INVALID }))),
    }
}

/// Runs `$body` (an expression using `tx`, `c`) in a transaction.
macro_rules! run {
    ($app:expr, $claims:expr, $status:expr, |$tx:ident, $c:ident| $body:expr) => {{
        let $c = match ctx(&$claims, &$app) {
            Ok(c) => c,
            Err(e) => return Err(map_handler_err(Err::<(), E>(e), $app).await.unwrap_err()),
        };
        let mut $tx = match begin(&$c).await {
            Ok(tx) => tx,
            Err(e) => return Err(map_handler_err(Err::<(), E>(e), $app).await.unwrap_err()),
        };
        let result = $body;
        finish($app, $tx, result, $status).await
    }};
}

fn conn<'a>(tx: &'a mut Transaction<'static, Postgres>) -> &'a mut PgConnection {
    tx
}

#[utoipa::path(
    get, path = "/api/payments/payables", tag = "Payments",
    summary = "Bills, credit notes and open payables that can still be paid, by due date",
    params(PayablesQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::payments::model::Payable>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn payables<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<PayablesQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::payables(
        conn(&mut tx),
        q.supplier_id,
        q.due_until,
        q.all
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/payments/register", tag = "Payments",
    summary = "Pay: register payments for documents (one per document, or grouped per vendor)",
    request_body = RegisterPaymentInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = Vec<uuid::Uuid>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn register<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<RegisterPaymentInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| async {
        let input = RegisterInput {
            documents: input
                .documents
                .iter()
                .map(|d| DocumentRef {
                    target: d.target.clone(),
                    id: d.id,
                })
                .collect(),
            journal_id: input.journal_id,
            payment_date: input.payment_date,
            group: input.group,
            amount: amount(&input.amount)?,
            communication: input.communication.clone().filter(|c| !c.trim().is_empty()),
            payment_method: input
                .payment_method
                .clone()
                .filter(|m| !m.trim().is_empty()),
        };
        repo::register(conn(&mut tx), input, c.today, c.sub).await
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/payments/list", tag = "Payments",
    summary = "List payments, newest first",
    params(PaymentsQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::payments::model::PaymentView>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<PaymentsQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::payments(
        conn(&mut tx),
        q.status.clone(),
        q.batch_id,
        q.unbatched,
        q.payment_method.clone()
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/payments/get", tag = "Payments",
    summary = "A payment with what it pays",
    params(("uuid" = uuid::Uuid, Query, description = "ID")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::PaymentFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidParam>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::payment(
        conn(&mut tx),
        q.uuid
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/payments/update", tag = "Payments",
    summary = "Change a payment in process (date, amount of a one-document payment, communication); resets the approval of its batch",
    request_body = UpdatePaymentInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::PaymentFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<UpdatePaymentInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        let change = PaymentChange {
            id: input.id,
            updated_at: input.updated_at,
            payment_date: input.payment_date,
            amount: amount(&input.amount)?,
            communication: input.communication.clone(),
        };
        repo::update_payment(conn(&mut tx), change, c.today, c.sub).await?;
        repo::payment(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/payments/cancel", tag = "Payments",
    summary = "Cancel a payment in process that is not in a validated batch",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::PaymentFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn cancel<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::cancel_payment(conn(&mut tx), input.id, c.sub).await?;
        repo::payment(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/payments/vendor", tag = "Payments",
    summary = "The payment data of a vendor: IBAN, trusted, preferred payment method",
    params(("uuid" = uuid::Uuid, Query, description = "ID")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::VendorPayment>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn vendor<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidParam>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::vendor(
        conn(&mut tx),
        q.uuid
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/payments/vendor/trust", tag = "Payments",
    summary = "Mark the vendor's IBAN trusted (or not); a changed IBAN is no longer trusted",
    request_body = TrustInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::VendorPayment>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn trust<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<TrustInput>,
) -> HandlerResult {
    let result: R<_> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        let trust = repo::trust_iban(
            conn(&mut tx),
            input.customer_id,
            input.trusted,
            input.iban.as_deref(),
            c.sub,
        )
        .await?;
        let vendor = repo::vendor(conn(&mut tx), input.customer_id).await?;
        // A refusal is committed: it stays in the history and audit log.
        tx.commit().await?;
        match trust {
            Trust::Done => Ok(vendor),
            Trust::SameUser => Err(E::Forbidden(TRUST_SAME_USER)),
        }
    }
    .await;
    let vendor = map_handler_err(result, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, vendor).await
}

#[utoipa::path(
    post, path = "/api/payments/vendor/method", tag = "Payments",
    summary = "Set the vendor's preferred payment method",
    request_body = MethodInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::VendorPayment>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn method<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<MethodInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::set_vendor_method(
            conn(&mut tx),
            input.customer_id,
            input.payment_method.trim(),
        )
        .await?;
        repo::vendor(conn(&mut tx), input.customer_id).await
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/payments/settings", tag = "Payments",
    summary = "Payment settings: approval of batch payments",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::PaymentSettings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::settings(
        conn(&mut tx)
    )
    .await)
}

#[utoipa::path(
    put, path = "/api/payments/settings", tag = "Payments",
    summary = "Change the payment settings",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::PaymentSettings>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::save_settings(conn(&mut tx), input.batch_approval, c.sub).await?;
        repo::settings(conn(&mut tx)).await
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/batch_payments/list", tag = "Payments",
    summary = "List batch payments, newest first",
    params(StatusQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::payments::model::BatchView>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<StatusQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::batches(
        conn(&mut tx),
        q.status.clone()
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/batch_payments/get", tag = "Payments",
    summary = "A batch payment with its payments and history",
    params(("uuid" = uuid::Uuid, Query, description = "ID")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidParam>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::batch(
        conn(&mut tx),
        q.uuid
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/create", tag = "Payments",
    summary = "Create a batch payment of SEPA payments in process of one bank journal",
    request_body = CreateBatchInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<CreateBatchInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| async {
        let id = repo::create_batch(
            conn(&mut tx),
            BatchInput {
                journal_id: input.journal_id,
                execution_date: input.execution_date,
                payment_ids: input.payment_ids.clone(),
            },
            c.today,
            c.sub,
        )
        .await?;
        repo::batch(conn(&mut tx), id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/update", tag = "Payments",
    summary = "Change the execution date or the payments of a batch that is not validated; resets its approval",
    request_body = UpdateBatchInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<UpdateBatchInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::update_batch(
            conn(&mut tx),
            BatchChange {
                id: input.id,
                updated_at: input.updated_at,
                execution_date: input.execution_date,
                add: input.add.clone(),
                remove: input.remove.clone(),
            },
            c.today,
            c.sub,
        )
        .await?;
        repo::batch(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/cancel", tag = "Payments",
    summary = "Cancel a batch that is not validated; its payments stay in process",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_cancel<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::cancel_batch(conn(&mut tx), input.id, c.sub).await?;
        repo::batch(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/submit", tag = "Payments",
    summary = "Ask approval of a draft batch (when the company asks approval)",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_submit<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        let pack = crate::countries::pack_for(conn(&mut tx)).await?;
        repo::submit_batch(conn(&mut tx), pack, input.id, c.today, c.sub).await?;
        repo::batch(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/validate", tag = "Payments",
    summary = "Validate a batch: no payments can be added any more and the SEPA file (pain.001.001.09) is made",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_validate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        let pack = crate::countries::pack_for(conn(&mut tx)).await?;
        repo::validate_batch(conn(&mut tx), pack, input.id, c.today, c.sub).await?;
        repo::batch(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/batch_payments/to_approve", tag = "Payments",
    summary = "The number of batch payments waiting for approval",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = i64), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_to_approve<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::to_approve_count(conn(&mut tx)).await
    })
}

#[utoipa::path(
    get, path = "/api/batch_payments/open_bank_lines", tag = "Payments",
    summary = "Outgoing lines of draft bank statements, not yet matched, to reconcile a batch with",
    params(("uuid" = uuid::Uuid, Query, description = "ID")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::payments::model::OpenBankLine>>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_open_bank_lines<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidParam>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        let batch = repo::batch(conn(&mut tx), q.uuid).await?;
        repo::open_bank_lines(conn(&mut tx), batch.batch.journal_id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/reconcile", tag = "Payments",
    summary = "Reconcile a validated batch with one bank line (its payments in process, minus those the bank did not execute)",
    request_body = ReconcileInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_reconcile<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ReconcileInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        repo::reconcile(
            conn(&mut tx),
            input.line_id,
            &[],
            Some((input.id, input.exclude.clone())),
            false,
            c.sub,
        )
        .await?;
        repo::batch(conn(&mut tx), input.id).await
    }
    .await)
}

#[utoipa::path(
    post, path = "/api/batch_payments/approve", tag = "Payments",
    summary = "Approve a batch payment: by another user than who made or submitted it",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::payments::model::BatchFull>), (status = 401, description = "Authentication required"), (status = 403, description = "The approver prepared the batch"), (status = 422, description = "Refused by a rule"))
)]
pub async fn batch_approve<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    let result: R<_> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        match repo::approve_batch(conn(&mut tx), input.id, c.sub).await? {
            Approval::Approved => {
                let batch = repo::batch(conn(&mut tx), input.id).await?;
                tx.commit().await?;
                Ok(batch)
            }
            Approval::SameUser(_) => {
                // The refusal is kept: in the batch's history and in the
                // audit log (segregation of duties).
                tx.commit().await?;
                Err(E::Forbidden(SAME_USER))
            }
        }
    }
    .await;
    let batch = map_handler_err(result, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, batch).await
}

#[utoipa::path(
    get, path = "/api/batch_payments/xml", tag = "Payments",
    summary = "Download the SEPA credit transfer file (pain.001.001.09) of a validated batch",
    params(("uuid" = uuid::Uuid, Query, description = "ID")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "XML file", content_type = "application/xml"), (status = 401, description = "Authentication required"), (status = 422, description = "No file yet"))
)]
pub async fn batch_xml<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidParam>,
) -> HandlerResult {
    let result: R<_> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        let file = repo::batch_file(conn(&mut tx), q.uuid, c.sub).await?;
        tx.commit().await?;
        Ok(file)
    }
    .await;
    let file = map_handler_err(result, app_state).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    let safe: String = file
        .file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    if let Ok(value) = HeaderValue::from_str(&format!(r#"attachment; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, file.xml).into_response())
}
