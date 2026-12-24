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

//! The routes of the follow-up. Each runs one transaction on the company
//! database: committed when the step succeeds, rolled back otherwise. An
//! e-mail is sent inside the transaction: when it fails nothing is kept.

use crate::common::AppStateInterface;
use crate::common::error::RepositoryError;
use crate::common::extractors::{ClientContext, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::i18n;
use crate::common::service::BaseService;
use crate::manager::auth::dto::claims::Claims;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::followup::dto::*;
use crate::tenant::followup::model::Letter;
use crate::tenant::followup::report;
use crate::tenant::followup::repository::{
    self as repo, Actor, Channel, LevelInput, NO_CHARGES, R,
};
use crate::tenant::invoices::dto::InvoiceInput;
use crate::tenant::invoices::service::InvoicesService;
use crate::tenant::sales::calc::Discount;
use crate::tenant::sales::document::{DocumentInput, MAIL_OFF};
use crate::tenant::sales::handler::{pdf_response, respond};
use crate::tenant::sales::lines::SalesLineInput;
use crate::tenant::sales::print::document_lang;
use crate::tenant::sales::service::MAIL_FAILED;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use bigdecimal::{BigDecimal, Zero};
use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

/// The interest and indemnity per invoice number.
type ChargeList = Vec<(String, crate::tenant::followup::interest::Charges)>;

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

async fn fail<A: AppStateInterface>(app: Arc<A>, e: E) -> HandlerResult {
    Err(map_handler_err(Err::<(), E>(e), app).await.unwrap_err())
}

/// Commits on success and answers with `data`; rolls back otherwise.
async fn finish<A: AppStateInterface, T: Serialize + Send + Sync>(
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

fn conn<'a>(tx: &'a mut Transaction<'static, Postgres>) -> &'a mut PgConnection {
    tx
}

fn letter_pdf(letter: &Letter) -> R<Vec<u8>> {
    report::render(letter).map_err(|e| E::Internal(e.to_string()))
}

async fn pdf_in_language(letter: &Letter) -> R<Vec<u8>> {
    i18n::scope(document_lang(&letter.language), async {
        letter_pdf(letter)
    })
    .await
}

/// E-mails a recorded follow-up; without mail settings it is refused (and
/// rolled back), as for invoices.
async fn email<A: AppStateInterface>(app: &Arc<A>, prepared: &repo::Prepared) -> R<()> {
    let Some(to) = prepared.email_to.as_deref() else {
        return Ok(());
    };
    let lang = document_lang(&prepared.language);
    let letter = &prepared.letter;
    let message = i18n::scope(lang, async {
        let pdf = letter_pdf(letter)?;
        report::message(app.config(), to, letter, pdf).ok_or(E::Fields(
            json!({ "to": crate::tenant::sales::document::EMAIL_INVALID }),
        ))
    })
    .await?;
    let enabled = app.config().mail().mail_enabled();
    match app.send(message).await {
        Ok(_) if enabled => Ok(()),
        Ok(_) => Err(E::Rule(MAIL_OFF)),
        Err(e) => {
            tracing::error!("Sending a follow-up failed: {e:?}");
            Err(E::Rule(MAIL_FAILED))
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Sent {
    pub communication_id: Uuid,
    /// A level was reached (else the last one was repeated).
    pub advanced: bool,
}

#[utoipa::path(
    get, path = "/api/followup/overview", tag = "Follow-up",
    summary = "Customers with overdue invoices and their follow-up (level, next reminder, status)",
    params(OverviewQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::followup::model::CustomerFollowup>>), (status = 401, description = "Authentication required"))
)]
pub async fn overview<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<OverviewQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let status = q.status.as_deref().filter(|s| !s.is_empty());
        repo::overview(conn(&mut tx), c.today, status).await
    })
}

pub const STATUS_ACTION: &str = "Emlékeztető esedékes";
pub const STATUS_OVERDUE: &str = "Lejárt számlák";
pub const STATUS_NONE: &str = "Nincs teendő";
pub const STATUS_EXCLUDED: &str = "Kizárva";
pub const COL_CUSTOMER: &str = "Ügyfél";
pub const COL_STATUS: &str = "Állapot";
pub const COL_LEVEL: &str = "Fizetési felszólítás szintje";
pub const COL_NEXT_LEVEL: &str = "Következő szint";
pub const COL_NEXT_REMINDER: &str = "Következő emlékeztető";
pub const COL_OVERDUE_COUNT: &str = "Lejárt tételek";
pub const COL_OLDEST: &str = "Legrégebbi határidő";
pub const COL_OVERDUE: &str = "Lejárt összeg";
pub const COL_OPEN: &str = "Nyitott összeg";
pub const COL_NOTE: &str = "Megjegyzés";

/// The follow-up overview as CSV (the list as shown, for a spreadsheet).
pub fn overview_rows(rows: &[crate::tenant::followup::model::CustomerFollowup]) -> String {
    use crate::common::i18n::tr;
    use crate::tenant::followup::levels::Status;
    let lang = i18n::current();
    let money = |v: &BigDecimal| {
        let text = format!("{:.2}", v.with_scale(2));
        if lang == i18n::Lang::En {
            text
        } else {
            text.replace('.', ",")
        }
    };
    let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let mut out = vec![
        [
            COL_CUSTOMER,
            COL_STATUS,
            COL_LEVEL,
            COL_NEXT_LEVEL,
            COL_NEXT_REMINDER,
            COL_OVERDUE_COUNT,
            COL_OLDEST,
            COL_OVERDUE,
            COL_OPEN,
            COL_NOTE,
        ]
        .iter()
        .map(|h| tr(h))
        .collect::<Vec<_>>(),
    ];
    for r in rows {
        let status = match r.status {
            Status::Action => STATUS_ACTION,
            Status::Overdue => STATUS_OVERDUE,
            Status::None => STATUS_NONE,
            Status::Excluded => STATUS_EXCLUDED,
        };
        out.push(vec![
            r.customer_name.clone(),
            tr(status),
            r.level_name.clone().unwrap_or_default(),
            r.level_due_name.clone().unwrap_or_default(),
            date(r.next_reminder),
            r.overdue_count.to_string(),
            date(r.oldest_due_date),
            money(&r.total_overdue),
            money(&r.total_open),
            r.note.clone(),
        ]);
    }
    crate::tenant::partner_reports::export::csv(&out)
}

#[utoipa::path(
    get, path = "/api/followup/overview_csv", tag = "Follow-up",
    summary = "The follow-up overview as CSV",
    params(OverviewQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "CSV", content_type = "text/csv", body = String), (status = 401, description = "Authentication required"))
)]
pub async fn overview_csv<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<OverviewQuery>,
) -> HandlerResult {
    let result = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        let status = q.status.as_deref().filter(|s| !s.is_empty());
        repo::overview(conn(&mut tx), c.today, status).await
    }
    .await;
    match result {
        Ok(rows) => Ok((
            StatusCode::OK,
            [
                (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    axum::http::header::CONTENT_DISPOSITION,
                    "attachment; filename=\"followup.csv\"",
                ),
            ],
            overview_rows(&rows),
        )
            .into_response()),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/followup/count", tag = "Follow-up",
    summary = "The number of customers a reminder is due for today",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, i64>), (status = 401, description = "Authentication required"))
)]
pub async fn count<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::count_due(
        conn(&mut tx),
        c.today
    )
    .await)
}

#[utoipa::path(
    get, path = "/api/followup/customer", tag = "Follow-up",
    summary = "The follow-up of a customer: overdue items, levels, interest, history",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::followup::model::CustomerDetail>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn customer<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::customer(
        conn(&mut tx),
        q.uuid,
        c.today
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/followup/send", tag = "Follow-up",
    summary = "Send by e-mail or print (letter) the follow-up report of a customer; the due level is recorded",
    request_body = SendInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "OK", body = Sent), (status = 401, description = "Authentication required"), (status = 409, description = "Sent in the meantime"), (status = 422, description = "Refused by a rule"))
)]
pub async fn send<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SendInput>,
) -> HandlerResult {
    let app = app_state.clone();
    run!(app_state, claims, StatusCode::CREATED, |tx, c| async {
        let channel = match input.channel.as_str() {
            "email" => Channel::Email,
            "letter" => Channel::Letter,
            _ => return Err(E::Fields(json!({ "channel": repo::ITEM_NOT_FOUND }))),
        };
        let prepared = repo::prepare(
            conn(&mut tx),
            input.customer_id,
            channel,
            input.to.clone(),
            Actor::User(c.sub),
            c.today,
            false,
        )
        .await?
        .ok_or(E::Rule(repo::NOTHING_OVERDUE))?;
        email(&app, &prepared).await?;
        Ok(Sent {
            communication_id: prepared.communication_id,
            advanced: prepared.advanced,
        })
    }
    .await)
}

#[utoipa::path(
    get, path = "/api/followup/preview", tag = "Follow-up",
    summary = "The follow-up report of a customer as it would be sent now (PDF, nothing recorded)",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn preview<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    let result: R<(Vec<u8>, String)> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        // Recorded in a transaction that is rolled back: the same letter
        // as "Print", without a trace.
        let prepared = repo::prepare(
            conn(&mut tx),
            q.uuid,
            Channel::Letter,
            None,
            Actor::User(c.sub),
            c.today,
            false,
        )
        .await?
        .ok_or(E::Rule(repo::NOTHING_OVERDUE))?;
        drop(tx);
        let pdf = pdf_in_language(&prepared.letter).await?;
        Ok((pdf, report::file_name(&prepared.letter)))
    }
    .await;
    match result {
        Ok((pdf, name)) => pdf_response(pdf, &name),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    get, path = "/api/followup/pdf", tag = "Follow-up",
    summary = "The letter of a follow-up as it was sent (PDF)",
    params(UuidQuery),
    security(("bearer_auth" = [])),
    responses((status = 200, description = "PDF document", body = crate::common::api_docs::PdfDocument, content_type = "application/pdf"), (status = 401, description = "Authentication required"), (status = 422, description = "Not found"))
)]
pub async fn pdf<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(q): Query<UuidQuery>,
) -> HandlerResult {
    let result: R<(Vec<u8>, String)> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        let (letter, _) = repo::communication(conn(&mut tx), q.uuid).await?;
        drop(tx);
        Ok((pdf_in_language(&letter).await?, report::file_name(&letter)))
    }
    .await;
    match result {
        Ok((pdf, name)) => pdf_response(pdf, &name),
        Err(e) => fail(app_state, e).await,
    }
}

#[utoipa::path(
    post, path = "/api/followup/postpone", tag = "Follow-up",
    summary = "Do it later: the next reminder of a customer not before a date",
    request_body = PostponeInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn postpone<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<PostponeInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::postpone(
        conn(&mut tx),
        input.customer_id,
        input.until,
        c.today,
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/followup/exclude", tag = "Follow-up",
    summary = "Exclude a customer from the follow-up, or take him in again",
    request_body = ExcludeInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn exclude<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<ExcludeInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::exclude(
        conn(&mut tx),
        input.customer_id,
        input.excluded,
        input.note.clone(),
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/followup/note", tag = "Follow-up",
    summary = "The note on a customer's follow-up (e.g. a payment promise)",
    request_body = NoteInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn note<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<NoteInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::set_note(
        conn(&mut tx),
        input.customer_id,
        input.note.clone(),
        c.sub
    )
    .await)
}

#[utoipa::path(
    post, path = "/api/followup/block", tag = "Follow-up",
    summary = "Block an item from the follow-up (disputed), or release it",
    request_body = BlockInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::EmptyType>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn block<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<BlockInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| repo::block(
        conn(&mut tx),
        &input.target,
        input.id,
        input.blocked,
        input.note.clone(),
        c.sub
    )
    .await)
}

pub const INTEREST_ON: &str = "Késedelmi kamat, {0}";
pub const INDEMNITY_ON: &str = "Átalány kártérítés, {0}";

#[utoipa::path(
    post, path = "/api/followup/interest_invoice", tag = "Follow-up",
    summary = "A draft sales invoice with today's late-payment interest and indemnity of a customer (needs sales_invoices:create as well)",
    request_body = InterestInvoiceInput,
    security(("bearer_auth" = [])),
    responses((status = 201, description = "The draft invoice", body = crate::tenant::invoices::model::InvoiceFull), (status = 401, description = "Authentication required"), (status = 403, description = "No create on sales invoices"), (status = 422, description = "Refused by a rule"))
)]
pub async fn interest_invoice<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(gate): axum::Extension<crate::access::check::Gate>,
    ValidJson(input): ValidJson<InterestInvoiceInput>,
) -> HandlerResult {
    gate.check(
        &claims,
        crate::access::Permission::Grant(
            crate::access::Module::SalesInvoices,
            crate::access::Action::Create,
        ),
    )
    .await?;
    let prepared: R<(ChargeList, String, NaiveDate)> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        let charges = repo::charges_now(conn(&mut tx), input.customer_id, c.today).await?;
        let facts =
            crate::tenant::sales::document::customer_facts(conn(&mut tx), input.customer_id)
                .await?
                .ok_or(E::Rule(repo::CUSTOMER_NOT_FOUND))?;
        let settings =
            crate::tenant::invoicing_settings::repository::settings_on(conn(&mut tx)).await?;
        drop(tx);
        Ok((
            charges,
            facts.language.unwrap_or(settings.language),
            c.today,
        ))
    }
    .await;
    let (charges, language, today) = match prepared {
        Ok(p) => p,
        Err(e) => return fail(app_state, e).await,
    };
    if charges.is_empty() {
        return fail(app_state, E::Rule(NO_CHARGES)).await;
    }
    let lines = i18n::scope(document_lang(&language), async {
        let mut lines = Vec::new();
        let line = |description: String, amount: &BigDecimal| SalesLineInput {
            product_id: None,
            service_id: None,
            description,
            quantity: BigDecimal::from(1),
            unit_price: amount.clone(),
            discount: Discount::None,
            discount_value: BigDecimal::zero(),
            tax_id: input.tax_id,
            net: amount.clone(),
            sales_order_line_id: None,
            purchase_price: None,
        };
        for (number, c) in &charges {
            if !c.interest.is_zero() {
                let detail = format!(
                    "{number} ({}%, {})",
                    c.rates.join("% / "),
                    c.interest_from.map(|d| d.to_string()).unwrap_or_default()
                );
                lines.push(line(i18n::tr_format(INTEREST_ON, detail), &c.interest));
            }
            if !c.indemnity.is_zero() {
                lines.push(line(i18n::tr_format(INDEMNITY_ON, number), &c.indemnity));
            }
        }
        lines
    })
    .await;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let draft = InvoiceInput(DocumentInput {
        id: None,
        customer_id: input.customer_id,
        date: today,
        second_date: None,
        language: Some(language),
        notes: String::new(),
        lines,
    });
    let invoice = map_handler_err(service.create(&draft).await, app_state.clone()).await?;
    // The history notes it; the invoice itself is in the sales invoices.
    let recorded: R<()> = async {
        let c = ctx(&claims, &app_state)?;
        let mut tx = begin(&c).await?;
        repo::event(
            conn(&mut tx),
            Actor::User(c.sub),
            Some(input.customer_id),
            "interest_invoice",
            json!({ "invoice_id": invoice.invoice.id, "total": invoice.invoice.total.to_string() }),
        )
        .await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }
    .await;
    if let Err(e) = recorded {
        tracing::warn!("The interest invoice was not noted in the follow-up history: {e}");
    }
    respond(app_state, StatusCode::CREATED, invoice).await
}

#[utoipa::path(
    get, path = "/api/followup/levels", tag = "Follow-up",
    summary = "The follow-up levels of the company, in order",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<crate::tenant::followup::levels::Level>>), (status = 401, description = "Authentication required"))
)]
pub async fn levels<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, _c| repo::levels(
        conn(&mut tx)
    )
    .await)
}

#[utoipa::path(
    put, path = "/api/followup/levels", tag = "Follow-up",
    summary = "Replace the follow-up levels (in order; left out: removed)",
    request_body = LevelsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = Vec<crate::tenant::followup::levels::Level>), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_levels<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<LevelsInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| {
        let levels = input
            .levels
            .iter()
            .map(|l| LevelInput {
                id: l.id,
                days: l.days,
                send_email: l.send_email,
                print_letter: l.print_letter,
                automatic: l.automatic,
                add_interest: l.add_interest,
                names: l.names.clone(),
                texts: l.texts.clone(),
            })
            .collect();
        repo::save_levels(conn(&mut tx), levels, c.sub).await
    })
}

#[utoipa::path(
    get, path = "/api/followup/settings", tag = "Follow-up",
    summary = "The follow-up settings (automatic follow-up, tolerance, consumer damages clause)",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::followup::model::FollowupSettings>), (status = 401, description = "Authentication required"))
)]
pub async fn get_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, _c| repo::settings(
        conn(&mut tx)
    )
    .await)
}

#[utoipa::path(
    put, path = "/api/followup/settings", tag = "Follow-up",
    summary = "Save the follow-up settings",
    request_body = SettingsInput,
    security(("bearer_auth" = [])),
    responses((status = 200, description = "OK", body = crate::tenant::followup::model::FollowupSettings), (status = 401, description = "Authentication required"), (status = 422, description = "Refused by a rule"))
)]
pub async fn save_settings<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<SettingsInput>,
) -> HandlerResult {
    run!(app_state, claims, StatusCode::OK, |tx, c| async {
        let tolerance = input
            .tolerance
            .trim()
            .replace(',', ".")
            .parse::<BigDecimal>()
            .map_err(|_| E::Fields(json!({ "tolerance": repo::TOLERANCE_INVALID })))?;
        repo::save_settings(
            conn(&mut tx),
            input.automatic,
            tolerance,
            input.consumer_damages_clause,
            c.sub,
        )
        .await
    }
    .await)
}
