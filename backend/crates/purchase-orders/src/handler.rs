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

//! The routes of purchase orders, receipts and vendor prices. Each runs
//! one transaction on the company database: committed when the step
//! succeeds, rolled back otherwise (the style of the stock valuation).

use crate::dto::*;
use crate::model::*;
use crate::print;
use crate::query::{OrderFilterBy, OrderOrderBy, ReceiptFilterBy, ReceiptOrderBy};
use crate::repository::{self as repo, R};
use crate::{jobs, matching};
use axum::Extension;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use bigdecimal::BigDecimal;
use chrono::{NaiveDate, Utc};
use obvia::access::check::Gate;
use obvia::access::{Action, Module, Permission};
use obvia::common::AppStateInterface;
use obvia::common::dto::{SimpleMessageResponse, SuccessResponseBuilder};
use obvia::common::error::RepositoryError;
use obvia::common::extractors::{ClientContext, ValidJson};
use obvia::common::handler::{HandlerResult, map_handler_err};
use obvia::common::i18n;
use obvia::common::query_parser::{CommonRawQuery, ResourceQuery};
use obvia::common::service::BaseService;
use obvia::manager::auth::dto::claims::Claims;
use obvia::manager::auth::middleware::AuthenticatedUser;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::purchase_invoices::repository::PurchaseInvoicesRepository;
use obvia::tenant::sales::handler::{pdf_response, respond};
use obvia::tenant::sales::print::document_lang;
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::str::FromStr;
use std::sync::Arc;
use uuid::Uuid;

pub const ORDER_DELETED: &str = "A beszerzési rendelés törlése sikeresen megtörtént";
pub const RECEIPT_DELETED: &str = "A bevételezés törlése sikeresen megtörtént";
pub const PRICE_DELETED: &str = "A szállítói ár törlése sikeresen megtörtént";

pub struct Ctx {
    pub pool: Arc<PgPool>,
    pub sub: Uuid,
    pub today: NaiveDate,
}

pub fn ctx<A: AppStateInterface>(claims: &Claims, app: &Arc<A>) -> R<Ctx> {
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

pub async fn begin(ctx: &Ctx) -> R<Transaction<'static, Postgres>> {
    Ok(ctx.pool.begin().await.map_err(RepositoryError::from)?)
}

pub async fn fail<A: AppStateInterface>(app: Arc<A>, e: E) -> HandlerResult {
    Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err())
}

/// Commits on success and answers with `data`; rolls back otherwise.
pub async fn finish<A: AppStateInterface, T: Serialize + Send + Sync>(
    app: Arc<A>,
    tx: Transaction<'static, Postgres>,
    result: R<T>,
    status: StatusCode,
) -> HandlerResult {
    match result {
        Ok(data) => {
            if let Err(e) = tx.commit().await {
                return fail(app, E::Repository(e.into())).await;
            }
            respond(app, status, data).await
        }
        Err(e) => {
            drop(tx);
            fail(app, e).await
        }
    }
}

pub fn conn<'a>(tx: &'a mut Transaction<'static, Postgres>) -> &'a mut PgConnection {
    tx
}

/// Runs `$body` (an expression using `tx`, `c`) in a transaction.
macro_rules! run {
    ($app:expr, $claims:expr, $status:expr, |$tx:ident, $c:ident| $body:expr) => {{
        let $c = match ctx(&$claims, &$app) {
            Ok(c) => c,
            Err(e) => return fail($app, e).await,
        };
        let mut $tx = match begin(&$c).await {
            Ok(tx) => tx,
            Err(e) => return fail($app, e).await,
        };
        let result = $body;
        finish($app, $tx, result, $status).await
    }};
}

/// Runs `$body` in a transaction and commits it, giving its value (or
/// answering with the error).
macro_rules! step {
    ($app:expr, $claims:expr, |$tx:ident, $c:ident| $body:expr) => {{
        let $c = match ctx(&$claims, &$app) {
            Ok(c) => c,
            Err(e) => return fail($app, e).await,
        };
        let mut $tx = match begin(&$c).await {
            Ok(tx) => tx,
            Err(e) => return fail($app, e).await,
        };
        match $body {
            Ok(value) => {
                if let Err(e) = $tx.commit().await {
                    return fail($app, E::Repository(e.into())).await;
                }
                (value, $c)
            }
            Err(e) => {
                drop($tx);
                return fail($app, e).await;
            }
        }
    }};
}

/// The user's rights on purchase orders, read again by the gate (the
/// route already checked `action`): whether he may approve.
async fn may_approve(
    gate: &Gate,
    claims: &Claims,
    action: Action,
) -> Result<bool, obvia::common::error::v2::AppError> {
    let access = gate
        .check(claims, Permission::Grant(Module::PurchaseOrders, action))
        .await?;
    Ok(access.allows(Module::PurchaseOrders, Action::Approve))
}

fn message(text: &'static str) -> SimpleMessageResponse {
    SimpleMessageResponse::new(text)
}

async fn page<A, T, O, F>(
    app: Arc<A>,
    claims: &Claims,
    raw: &CommonRawQuery,
    select: String,
    default_order: &str,
) -> HandlerResult
where
    A: AppStateInterface,
    T: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin + Serialize + Sync,
    O: obvia::common::value_object::ValueObjectData<DataType = String>
        + std::fmt::Debug
        + Send
        + Sync,
    F: obvia::common::value_object::ValueObjectData<DataType = String>
        + std::fmt::Debug
        + Send
        + Sync,
{
    let query = map_handler_err(ResourceQuery::<O, F>::from_str(raw.q()), app.clone()).await?;
    let c = match ctx(claims, &app) {
        Ok(c) => c,
        Err(e) => return fail(app, e).await,
    };
    let result =
        obvia::tenant::sales::repository::paged::<T, O, F>(&c.pool, &select, default_order, &query)
            .await
            .map_err(E::Repository);
    let (meta, data) = map_handler_err(result, app.clone()).await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::new()
            .status_code(StatusCode::OK)
            .meta(meta)
            .data(data)
            .build(),
        app,
    )
    .await
    .into_response())
}

#[utoipa::path(
    get, path = "/api/purchase_orders/get", tag = "Purchase orders",
    summary = "Get a request for quotation or purchase order with its lines, receipts and bills",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    let approve = match may_approve(&gate, &claims, Action::View).await {
        Ok(a) => a,
        Err(e) => return Err(e),
    };
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::order_full(conn(&mut tx), q.uuid, approve).await
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/list", tag = "Purchase orders",
    summary = "List requests for quotation and purchase orders",
    description = "Filter on supplier_id, supplier_name, status (draft, sent, to_approve, purchase, done, cancel), stage (rfq, order, cancel), receipt_status, billing_status (no, to_bill, billed: the To bill list), display_number, vendor_reference or order_date; order on order_date, planned_date, display_number, supplier_name, status, billing_status, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::PaginatorMeta, Vec<crate::model::OrderHead>>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list_orders<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(raw): Query<CommonRawQuery>,
) -> HandlerResult {
    page::<A, OrderHead, OrderOrderBy, OrderFilterBy>(
        app_state,
        &claims,
        &raw,
        repo::order_select(),
        "d.order_date DESC, d.created_at DESC",
    )
    .await
}

#[utoipa::path(
    post, path = "/api/purchase_orders/create", tag = "Purchase orders",
    summary = "Create a request for quotation",
    request_body = OrderInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn create_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(mut input): ValidJson<OrderInput>,
) -> HandlerResult {
    input.id = None;
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        match repo::save_order(conn(&mut tx), &input, c.today, c.sub).await {
            Ok(id) => repo::order_full(conn(&mut tx), id, false).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    put, path = "/api/purchase_orders/update", tag = "Purchase orders",
    summary = "Update a request for quotation (draft or sent)",
    request_body = OrderInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn update_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<OrderInput>,
) -> HandlerResult {
    if input.id.is_none() {
        return fail(
            app_state,
            E::Fields(serde_json::json!({"id": repo::REQUIRED})),
        )
        .await;
    }
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        match repo::save_order(conn(&mut tx), &input, c.today, c.sub).await {
            Ok(id) => repo::order_full(conn(&mut tx), id, false).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/delete", tag = "Purchase orders",
    summary = "Delete a cancelled order",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::SimpleMessageResponse>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_order(conn(&mut tx), input.id)
            .await
            .map(|_| message(ORDER_DELETED))
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/confirm", tag = "Purchase orders",
    summary = "Confirm a request for quotation (Odoo Confirm Order)",
    description = "Above the approval amount (when approvals are on) an order of a user without the approve right waits for approval (to_approve); else it becomes a purchase order, locked at once with the lock setting, and its receipt is made.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn confirm_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<VersionInput>,
) -> HandlerResult {
    let approve = may_approve(&gate, &claims, Action::Post).await?;
    let (order, c) = step!(app_state, claims, |tx, c| {
        match repo::confirm(conn(&mut tx), &input, approve, c.today, c.sub).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, approve).await,
            Err(e) => Err(e),
        }
    });
    let _ = c;
    respond(app_state, StatusCode::OK, order).await
}

#[utoipa::path(
    post, path = "/api/purchase_orders/approve", tag = "Purchase orders",
    summary = "Approve an order waiting for approval",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn approve_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<VersionInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        match repo::approve(conn(&mut tx), &input, c.today, c.sub).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, true).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/cancel", tag = "Purchase orders",
    summary = "Cancel an order (nothing received, no bills)",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn cancel_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    let approve = may_approve(&gate, &claims, Action::View).await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::cancel(conn(&mut tx), input.id).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, approve).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/draft", tag = "Purchase orders",
    summary = "Set a cancelled order back to request for quotation",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn draft_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    let approve = may_approve(&gate, &claims, Action::View).await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::set_draft(conn(&mut tx), input.id).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, approve).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/lock", tag = "Purchase orders",
    summary = "Lock a purchase order",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn lock_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    let approve = may_approve(&gate, &claims, Action::View).await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::set_locked(conn(&mut tx), input.id, true).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, approve).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/unlock", tag = "Purchase orders",
    summary = "Unlock a locked purchase order",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn unlock_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    let approve = may_approve(&gate, &claims, Action::View).await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::set_locked(conn(&mut tx), input.id, false).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, approve).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/print", tag = "Purchase orders",
    summary = "The request for quotation or purchase order as PDF",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = Vec<u8>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn print_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    let (order, _) = step!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::order_full(conn(&mut tx), q.uuid, false).await
    });
    match order_pdf(&app_state, &claims, &order).await {
        Ok((pdf, _)) => pdf_response(
            pdf,
            &print::file_name(&order.order.status, &order.order.display_number),
        ),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    post, path = "/api/purchase_orders/send", tag = "Purchase orders",
    summary = "E-mail the request for quotation or purchase order to the supplier",
    request_body = SendInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn send_order<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SendInput>,
) -> HandlerResult {
    let (order, _) = step!(app_state, claims, |tx, c| {
        let _ = &c;
        repo::order_full(conn(&mut tx), input.id, false).await
    });
    let o = &order.order;
    let (pdf, seller) = match order_pdf(&app_state, &claims, &order).await {
        Ok(v) => v,
        Err(e) => return fail(app_state, e).await,
    };
    let service = BaseService::new(Some(&claims), app_state.clone());
    let sent = service
        .send_document(
            &input.to,
            o.supplier_email.as_deref(),
            &o.language,
            &seller,
            || print::subject(&o.status, &o.display_number),
            &print::file_name(&o.status, &o.display_number),
            pdf,
        )
        .await;
    if let Err(e) = sent {
        return fail(app_state, e).await;
    }
    // Odoo: sending a request for quotation marks it sent.
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::mark_sent(conn(&mut tx), input.id).await {
            Ok(()) => repo::order_full(conn(&mut tx), input.id, false).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/to_receipt", tag = "Purchase orders",
    summary = "Make a receipt of what is still to receive on a purchase order",
    request_body = ToReceiptInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn order_to_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ToReceiptInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        match repo::to_receipt(conn(&mut tx), &input, c.today, c.sub).await {
            Ok(id) => repo::receipt_full(conn(&mut tx), id).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/to_bill", tag = "Purchase orders",
    summary = "Create a draft vendor bill of what is to bill on a purchase order (Odoo Create Bill)",
    description = "Under the received policy the received quantity less what is billed, under the ordered policy the ordered quantity less what is billed; the bill keeps the link per line.",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::tenant::purchase_invoices::model::PurchaseInvoiceFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn order_to_bill<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    // The route needs purchase_invoices.create; the order is read too.
    gate.check(
        &claims,
        Permission::Grant(Module::PurchaseOrders, Action::View),
    )
    .await?;
    let (draft, c) = step!(app_state, claims, |tx, c| repo::bill_draft(
        conn(&mut tx),
        input.id,
        c.today
    )
    .await);
    let created = c.pool.insert_draft(draft, c.sub).await.map_err(E::from);
    let bill = map_handler_err(created, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, bill).await
}

#[utoipa::path(
    post, path = "/api/purchase_orders/link_bill", tag = "Purchase orders",
    summary = "Link the lines of a draft vendor bill to a purchase order",
    request_body = LinkBillInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::BillMatch>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn link_bill<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<LinkBillInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        Permission::Grant(Module::PurchaseOrders, Action::View),
    )
    .await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::link_bill(conn(&mut tx), &input).await {
            Ok(()) => repo::bill_match(conn(&mut tx), input.purchase_invoice_id).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/unlink_bill", tag = "Purchase orders",
    summary = "Unlink a draft vendor bill from its purchase order (linked to the wrong one)",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::BillMatch>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn unlink_bill<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        Permission::Grant(Module::PurchaseOrders, Action::View),
    )
    .await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::unlink_bill(conn(&mut tx), input.id).await {
            Ok(()) => repo::bill_match(conn(&mut tx), input.id).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/bill_match", tag = "Purchase orders",
    summary = "The three-way match of a vendor bill: ordered, received and billed per line",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::BillMatch>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn bill_match<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    gate.check(
        &claims,
        Permission::Grant(Module::PurchaseOrders, Action::View),
    )
    .await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::bill_match(conn(&mut tx), q.uuid).await
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/vendor_price", tag = "Purchase orders",
    summary = "The price a new line of this supplier and product gets (vendor pricelist)",
    params(PriceQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::PriceProposal>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn vendor_price<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<PriceQuery>,
) -> HandlerResult {
    let quantity = match q
        .quantity
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        None => BigDecimal::from(1),
        Some(text) => match repo::decimal(text, 12, 4) {
            Ok(Some(v)) => v,
            _ => {
                return fail(
                    app_state,
                    E::Fields(serde_json::json!({"quantity": repo::INVALID_NUMBER})),
                )
                .await;
            }
        },
    };
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let date = q.date.unwrap_or(c.today);
        repo::propose_price(
            conn(&mut tx),
            q.supplier_id,
            q.product_id,
            &quantity,
            date,
            q.currency_code.as_deref().filter(|c| !c.is_empty()),
        )
        .await
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/count", tag = "Purchase orders",
    summary = "The to-do counts of purchases: orders waiting bills or approval",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::OrderCounts>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn count_orders<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::counts(conn(&mut tx)).await
    })
}

#[utoipa::path(
    get, path = "/api/purchase_orders/settings", tag = "Purchase orders",
    summary = "The purchase settings",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::PurchaseSettings>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::settings(conn(&mut tx)).await
    })
}

#[utoipa::path(
    put, path = "/api/purchase_orders/settings", tag = "Purchase orders",
    summary = "Save the purchase settings: bill control, lock, approval, price tolerance",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::PurchaseSettings>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    // The approval of orders is changed only by who may approve
    // (decision 31): an aankoper with administer cannot switch it off.
    let approve = may_approve(&gate, &claims, Action::Administer).await?;
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::settings(conn(&mut tx)).await {
            Ok(current) if !approve && repo::approval_changes(&current, &input) => {
                Err(E::Forbidden(repo::APPROVAL_SETTINGS))
            }
            Ok(_) => repo::save_settings(conn(&mut tx), &input).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    get, path = "/api/supplier_prices/list", tag = "Purchase orders",
    summary = "The vendor prices (of a supplier, a product, or all)",
    params(PricesQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, Vec<crate::model::SupplierPrice>>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list_prices<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<PricesQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::supplier_prices(conn(&mut tx), &q).await
    })
}

#[utoipa::path(
    get, path = "/api/supplier_prices/get", tag = "Purchase orders",
    summary = "A vendor price",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::SupplierPrice>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_price<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::supplier_price(conn(&mut tx), q.uuid).await
    })
}

#[utoipa::path(
    post, path = "/api/supplier_prices/save", tag = "Purchase orders",
    summary = "Create or change a vendor price",
    request_body = SupplierPriceInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::SupplierPrice>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_price<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SupplierPriceInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        repo::save_supplier_price(conn(&mut tx), &input, c.sub).await
    })
}

#[utoipa::path(
    post, path = "/api/supplier_prices/delete", tag = "Purchase orders",
    summary = "Delete a vendor price",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::SimpleMessageResponse>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_price<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_supplier_price(conn(&mut tx), input.id)
            .await
            .map(|_| message(PRICE_DELETED))
    })
}

#[utoipa::path(
    get, path = "/api/purchase_receipts/get", tag = "Receipts",
    summary = "Get a receipt or return with its lines (no prices)",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn get_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::receipt_full(conn(&mut tx), q.uuid).await
    })
}

#[utoipa::path(
    get, path = "/api/purchase_receipts/list", tag = "Receipts",
    summary = "List receipts and returns",
    description = "Filter on purchase_order_id, supplier_id, supplier_name, warehouse_id, kind (receipt, return), status (ready, done), display_number, order_display_number, agenda (all, open, today, week), planned_date or done_date; default order: ready first by planned date.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::PaginatorMeta, Vec<crate::model::ReceiptHead>>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn list_receipts<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(raw): Query<CommonRawQuery>,
) -> HandlerResult {
    page::<A, ReceiptHead, ReceiptOrderBy, ReceiptFilterBy>(
        app_state,
        &claims,
        &raw,
        repo::receipt_select(),
        "(d.status = 'ready') DESC, d.planned_date, d.created_at DESC",
    )
    .await
}

#[utoipa::path(
    put, path = "/api/purchase_receipts/update", tag = "Receipts",
    summary = "Update a ready receipt or return: warehouse, day, notes and quantities",
    request_body = ReceiptInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn update_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ReceiptInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        match repo::update_receipt(conn(&mut tx), &input).await {
            Ok(()) => repo::receipt_full(conn(&mut tx), input.id).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    post, path = "/api/purchase_receipts/delete", tag = "Receipts",
    summary = "Delete a ready receipt or return",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, obvia::common::dto::SimpleMessageResponse>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn delete_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::delete_receipt(conn(&mut tx), input.id)
            .await
            .map(|_| message(RECEIPT_DELETED))
    })
}

#[utoipa::path(
    post, path = "/api/purchase_receipts/validate", tag = "Receipts",
    summary = "Validate a receipt (goods in at the order price) or a return (goods out)",
    description = "What is not received goes to a new ready receipt (backorder) unless backorder is false.",
    request_body = ValidateInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn validate_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ValidateInput>,
) -> HandlerResult {
    let (receipt, _) = step!(app_state, claims, |tx, c| {
        match repo::validate(conn(&mut tx), &input, c.today, c.sub).await {
            Ok(()) => repo::receipt_full(conn(&mut tx), input.id).await,
            Err(e) => Err(e),
        }
    });
    // The valuation and the price differences right after the commit.
    obvia::modules::hooks::after_stock_movement(&app_state, &claims).await;
    jobs::after_change(&app_state, &claims).await;
    respond(app_state, StatusCode::OK, receipt).await
}

#[utoipa::path(
    post, path = "/api/purchase_receipts/return", tag = "Receipts",
    summary = "Make a return of a validated receipt",
    request_body = IdInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptFull>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn return_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<IdInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::CREATED, |tx, c| {
        match repo::create_return(conn(&mut tx), input.id, c.today, c.sub).await {
            Ok(id) => repo::receipt_full(conn(&mut tx), id).await,
            Err(e) => Err(e),
        }
    })
}

#[utoipa::path(
    get, path = "/api/purchase_receipts/print", tag = "Receipts",
    summary = "The receipt or return as PDF (no prices)",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = Vec<u8>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn print_receipt<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    let ((receipt, language), _) = step!(app_state, claims, |tx, c| {
        let _ = &c;
        match repo::receipt_full(conn(&mut tx), q.uuid).await {
            Ok(r) => repo::order_head(conn(&mut tx), r.receipt.purchase_order_id)
                .await
                .map(|o| (r, o.language)),
            Err(e) => Err(e),
        }
    });
    let lang = document_lang(&language);
    let parties = parties(&app_state, &claims, receipt.receipt.supplier_id, &language).await;
    let (buyer, supplier) = match parties {
        Ok(p) => p,
        Err(e) => return fail(app_state, e).await,
    };
    let document = print::print_receipt(&receipt, buyer, supplier, lang);
    let pdf = i18n::scope(lang, async { print::render_receipt(document) }).await;
    match pdf {
        Ok(pdf) => pdf_response(
            pdf,
            &print::receipt_file_name(
                &receipt.receipt.kind,
                receipt.receipt.display_number.as_deref(),
            ),
        ),
        Err(e) => fail(app_state, E::Internal(e.to_string())).await,
    }
}

#[utoipa::path(
    get, path = "/api/purchase_receipts/count", tag = "Receipts",
    summary = "The to-do count of the warehouse: receipts and returns ready for today",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::ReceiptCounts>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn count_receipts<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let _ = &c;
        repo::receipt_counts(conn(&mut tx)).await
    })
}

#[utoipa::path(
    post, path = "/api/purchase_orders/match", tag = "Purchase orders",
    summary = "Book the price differences of the bills linked to purchase orders now",
    request_body = obvia::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, crate::model::MatchResult>), (status = 401, description = "Authentication required"), (status = 403, description = "Not allowed"), (status = 404, description = "Not found or the module is not active"), (status = 409, description = "Changed after it was read; reload it"), (status = 422, description = "Refused by a rule"))
)]
pub async fn match_now<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
) -> HandlerResult {
    // The route needs purchase_invoices.update; the orders are read too.
    gate.check(
        &claims,
        Permission::Grant(Module::PurchaseOrders, Action::View),
    )
    .await?;
    // The reasons kept for a failed price difference are in the company's
    // language, as when the job runs.
    let lang = match claims
        .active_tenant()
        .and_then(|t| app_state.get_tenant_pool(t).ok())
    {
        Some(pool) => obvia_stock_valuation::jobs::company_lang(&pool).await,
        None => return fail(app_state, E::Unauthorized).await,
    };
    i18n::scope(lang, async move {
        run!(app_state, claims, StatusCode::OK, |tx, c| matching::run(
            conn(&mut tx),
            c.sub
        )
        .await)
    })
    .await
}

/// The buyer (the company) and the supplier as they are now, in `language`.
async fn parties<A: AppStateInterface>(
    app: &Arc<A>,
    claims: &Claims,
    supplier_id: Uuid,
    language: &str,
) -> R<(Value, Value)> {
    let tenant = claims.active_tenant().ok_or(E::Unauthorized)?;
    let repo = app.sales_repo(tenant)?;
    i18n::scope(document_lang(language), async {
        repo.parties(supplier_id, language.to_string())
            .await
            .map_err(E::from)
    })
    .await
}

/// The PDF of an order and the company's data (for the e-mail).
async fn order_pdf<A: AppStateInterface>(
    app: &Arc<A>,
    claims: &Claims,
    order: &OrderFull,
) -> R<(Vec<u8>, Value)> {
    let o = &order.order;
    let lang = document_lang(&o.language);
    let (buyer, supplier) = parties(app, claims, o.supplier_id, &o.language).await?;
    let delivery = o.warehouse_name.clone().unwrap_or_default();
    let pdf = i18n::scope(lang, async {
        print::render_order(print::print_order(
            order,
            buyer.clone(),
            supplier,
            delivery,
            lang,
        ))
    })
    .await
    .map_err(|e| E::Internal(e.to_string()))?;
    Ok((pdf, buyer))
}
