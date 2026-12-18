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

//! The routes of members, invitations, custom roles and the audit log
//! (step R4a). The rules are in [`super::admin`]; the route's permission
//! (users.view, users.administer, audit_log.view, audit_log.export) is
//! checked by its layer before the handler runs.

use super::admin::{
    self, AdminError, AuditEntry, Company, InvitationPreview, InvitationView, Issued, MemberView,
    NewRole, RoleChange, RoleView,
};
use crate::common::AppStateInterface;
use crate::common::dto::{
    EmptyType, PaginatorMeta, SimpleMessageResponse, SuccessResponseBuilder, UuidParam,
};
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::extractors::ClientContext;
use crate::common::extractors::valid_json::ValidJson;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::i18n::tr;
use crate::common::types::{Email, FirstName, LastName, Password};
use crate::common::value_object::ValueObjectRequired;
use crate::manager::auth::middleware::AuthenticatedUser;
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use handlebars::Handlebars;
use lettre::Message;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use tracing::{Level, instrument};
use utoipa::ToSchema;
use uuid::Uuid;

pub const INVITATION_SENT: &str = "A meghívó elküldve";
pub const INVITATION_REVOKED: &str = "A meghívó visszavonva";
pub const INVITATION_ACCEPTED: &str = "A meghívó elfogadva";
pub const MEMBER_REMOVED: &str = "A tag eltávolítva";
pub const MEMBER_SUSPENDED: &str = "A tag felfüggesztve";
pub const MEMBER_REACTIVATED: &str = "A tag újra aktív";
pub const ROLES_SAVED: &str = "A szerepkörök mentve";
pub const ROLE_SAVED: &str = "A szerepkör mentve";
pub const ROLE_DELETED: &str = "A szerepkör törölve";
pub const UNAVAILABLE: &str = "A cég adatbázisa most nem érhető el, próbálja újra később";

impl From<AdminError> for AppError {
    fn from(error: AdminError) -> Self {
        let (status, level) = match &error {
            AdminError::NotFound(_) => (StatusCode::NOT_FOUND, Level::DEBUG),
            AdminError::Forbidden(_) => (StatusCode::FORBIDDEN, Level::INFO),
            AdminError::Conflict(_) => (StatusCode::CONFLICT, Level::DEBUG),
            AdminError::Invalid(..) => (StatusCode::UNPROCESSABLE_ENTITY, Level::DEBUG),
            AdminError::TooMany => (StatusCode::TOO_MANY_REQUESTS, Level::INFO),
            AdminError::Busy => (StatusCode::SERVICE_UNAVAILABLE, Level::WARN),
            AdminError::InvitationInvalid => (StatusCode::GONE, Level::DEBUG),
            AdminError::Repository(e) => {
                return AppError::new(
                    Level::ERROR,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    AppErrorVisibility::Internal,
                    json!({"message": e.to_string()}),
                );
            }
        };
        let mut body = json!({"message": error.message()});
        if let AdminError::Invalid(field, message) = &error {
            body["fields"] = json!({ *field: message });
        }
        AppError::new(level, status, AppErrorVisibility::UserFacing, body)
    }
}

fn unavailable() -> AppError {
    AppError::new(
        Level::ERROR,
        StatusCode::SERVICE_UNAVAILABLE,
        AppErrorVisibility::UserFacing,
        json!({"message": UNAVAILABLE}),
    )
}

/// The active company's id and databases.
fn company_pools<A: AppStateInterface>(
    app_state: &Arc<A>,
    tenant: Uuid,
) -> Result<(Arc<PgPool>, Arc<PgPool>), AppError> {
    let db = app_state.get_tenant_pool(tenant).map_err(|e| {
        tracing::error!(%tenant, "company database not available: {e}");
        unavailable()
    })?;
    Ok((app_state.get_main_pool(), db))
}

fn active_tenant(claims: &crate::manager::auth::dto::claims::Claims) -> Result<Uuid, AppError> {
    claims
        .active_tenant()
        .ok_or_else(|| super::check::Refusal::NoCompany.into())
}

fn ok<T: Serialize + Send + Sync>(status: StatusCode, data: T) -> HandlerResult {
    Ok(SuccessResponseBuilder::<EmptyType, _>::new()
        .status_code(status)
        .data(data)
        .build()
        .map_err(|e| {
            AppError::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": e.to_string()}),
            )
        })?
        .into_response())
}

fn message(status: StatusCode, text: &str) -> HandlerResult {
    ok(status, SimpleMessageResponse::new(text))
}

async fn run<A: AppStateInterface, T: Send + Sync>(
    app_state: &Arc<A>,
    result: Result<T, AdminError>,
) -> Result<T, AppError> {
    map_handler_err(result, app_state.clone()).await
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

#[utoipa::path(
    get, path = "/api/members/list", tag = "Access",
    summary = "The members of the active company with their roles",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Members", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<MemberView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.view missing")
    )
)]
#[instrument(name = "obvia::access::admin::members_list", skip(app_state))]
pub async fn members_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let members = run(&app_state, admin::list_members(company).await).await?;
    ok(StatusCode::OK, members)
}

/// The roles a member is to hold, all of them.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MemberRolesInput {
    pub user_id: Uuid,
    pub role_ids: Vec<Uuid>,
}

#[utoipa::path(
    put, path = "/api/members/roles", tag = "Access",
    summary = "Give a member exactly these roles",
    request_body = MemberRolesInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Roles saved", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, own roles, or a permission the user does not hold"),
        (status = 404, description = "Member or role not found"),
        (status = 409, description = "The last active bedrijfsbeheerder would lose the role"),
        (status = 422, description = "No role")
    )
)]
#[instrument(name = "obvia::access::admin::member_roles", skip(app_state))]
pub async fn member_roles<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<MemberRolesInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::set_member_roles(company, claims.sub(), input.user_id, &input.role_ids).await,
    )
    .await?;
    message(StatusCode::OK, ROLES_SAVED)
}

/// A member to suspend or reactivate.
#[derive(Debug, Deserialize, ToSchema)]
pub struct MemberInput {
    pub user_id: Uuid,
}

#[utoipa::path(
    post, path = "/api/members/suspend", tag = "Access",
    summary = "Suspend a member: his next request is refused",
    request_body = MemberInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Suspended", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, oneself, or a member with permissions the user does not hold"),
        (status = 404, description = "Member not found"),
        (status = 409, description = "The last active bedrijfsbeheerder")
    )
)]
#[instrument(name = "obvia::access::admin::member_suspend", skip(app_state))]
pub async fn member_suspend<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<MemberInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::suspend_member(company, claims.sub(), input.user_id).await,
    )
    .await?;
    message(StatusCode::OK, MEMBER_SUSPENDED)
}

#[utoipa::path(
    post, path = "/api/members/reactivate", tag = "Access",
    summary = "Lift the suspension of a member",
    request_body = MemberInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Active again", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, oneself, or a member with permissions the user does not hold"),
        (status = 404, description = "Member not found"),
        (status = 409, description = "Not suspended")
    )
)]
#[instrument(name = "obvia::access::admin::member_reactivate", skip(app_state))]
pub async fn member_reactivate<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<MemberInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::reactivate_member(company, claims.sub(), input.user_id).await,
    )
    .await?;
    message(StatusCode::OK, MEMBER_REACTIVATED)
}

#[utoipa::path(
    delete, path = "/api/members/delete", tag = "Access",
    summary = "Remove a member and his roles",
    params(("uuid" = uuid::Uuid, Query, description = "User ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Removed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, oneself, or a member with permissions the user does not hold"),
        (status = 404, description = "Member not found"),
        (status = 409, description = "The last active bedrijfsbeheerder")
    )
)]
#[instrument(name = "obvia::access::admin::member_delete", skip(app_state))]
pub async fn member_delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(input): Query<UuidParam>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::remove_member(company, claims.sub(), input.uuid).await,
    )
    .await?;
    message(StatusCode::OK, MEMBER_REMOVED)
}

// ---------------------------------------------------------------------------
// Invitations
// ---------------------------------------------------------------------------

#[utoipa::path(
    get, path = "/api/invitations/list", tag = "Access",
    summary = "The open invitations of the active company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Invitations; never the token", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<InvitationView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.view missing")
    )
)]
#[instrument(name = "obvia::access::admin::invitations_list", skip(app_state))]
pub async fn invitations_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let invitations = run(&app_state, admin::list_invitations(company).await).await?;
    ok(StatusCode::OK, invitations)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InviteInput {
    pub email: String,
    pub role_ids: Vec<Uuid>,
}

/// The answer to an invitation: the same whether or not an account exists
/// for the address.
#[derive(Debug, Serialize, ToSchema)]
pub struct Invited {
    pub id: Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub message: String,
}

/// Sends the invitation e-mail with the link. The token is in the link
/// only; the server log names the subject and the address, as for every
/// e-mail (and only those with mail switched off).
async fn send_invitation<A: AppStateInterface>(
    app_state: &Arc<A>,
    issued: &Issued,
    company_name: &str,
    inviter: &str,
) -> Result<(), String> {
    let config = app_state.config();
    // The token in the fragment: browsers never send it to a server, nor
    // in a Referer header.
    let link = format!(
        "https://{}/meghivas#{}",
        config.server().public_base_url(),
        issued.token
    );
    // Names come from users: no control characters (no header injection);
    // the subject is plain text, the body HTML-escaped.
    let (company_name, inviter) = (one_line(company_name), one_line(inviter));
    let values = json!({"company": company_name, "inviter": inviter, "link": link});
    let mut plain = Handlebars::new();
    plain.register_escape_fn(handlebars::no_escape);
    let subject = plain
        .render_template(&tr("Meghívó a(z) {{company}} céghez"), &values)
        .map_err(|e| e.to_string())?;
    let handlebars = Handlebars::new();
    let body = handlebars
        .render_template(
            &format!(
                r##"
                <p>{intro}</p>
                <p>{instruction}<br><a href="{{{{link}}}}">{{{{link}}}}</a></p>
                <p>{ignore}</p>
                "##,
                intro = tr("{{inviter}} meghívta Önt a(z) {{company}} céghez."),
                instruction = tr(
                    "A meghívó elfogadásához kattintson a következő hivatkozásra (7 napig érvényes):"
                ),
                ignore = tr("Ha nem számított erre a meghívóra, hagyja figyelmen kívül ezt az e-mailt."),
            ),
            &values,
        )
        .map_err(|e| e.to_string())?;
    let from = config
        .mail()
        .default_from()
        .parse()
        .map_err(|e: lettre::address::AddressError| e.to_string())?;
    let to = issued
        .email
        .parse()
        .map_err(|e: lettre::address::AddressError| e.to_string())?;
    let mail = Message::builder()
        .from(Mailbox::new(
            Some(config.mail().default_from_name().to_owned()),
            from,
        ))
        .to(Mailbox::new(None, to))
        .subject(subject)
        .header(ContentType::TEXT_HTML)
        .body(body)
        .map_err(|e| e.to_string())?;
    app_state
        .send(mail)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The company's name and the inviter's name, for the e-mail.
async fn mail_names(main: &PgPool, tenant: Uuid, user: Uuid) -> (String, String) {
    let company: Option<String> = sqlx::query_scalar("SELECT name FROM tenants WHERE id = $1")
        .bind(tenant)
        .fetch_optional(main)
        .await
        .ok()
        .flatten();
    let inviter: Option<(Option<String>, Option<String>, String)> =
        sqlx::query_as("SELECT first_name, last_name, email FROM users WHERE id = $1")
            .bind(user)
            .fetch_optional(main)
            .await
            .ok()
            .flatten();
    let inviter = inviter
        .map(|(first, last, email)| {
            let name = [first, last]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            if name.trim().is_empty() { email } else { name }
        })
        .unwrap_or_default();
    (company.unwrap_or_default(), inviter)
}

/// The text on one line: control characters (CR, LF, tab, ...) become
/// spaces.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Sends the invitation e-mail off the request path, in every case: the
/// answer and its timing are the same whether the e-mail goes out or the
/// recipient limit holds it back. A failed send is logged; the invitation
/// stays and can be resent.
fn mail_in_background<A: AppStateInterface>(
    app_state: &Arc<A>,
    main: Arc<PgPool>,
    tenant: Uuid,
    actor: Uuid,
    issued: Issued,
) {
    let app_state = app_state.clone();
    tokio::spawn(async move {
        if !issued.deliver {
            tracing::info!(invitation = %issued.id, "invitation e-mail held back (recipient limit)");
            return;
        }
        let (company_name, inviter) = mail_names(&main, tenant, actor).await;
        if let Err(e) = send_invitation(&app_state, &issued, &company_name, &inviter).await {
            tracing::error!(invitation = %issued.id, "invitation e-mail not sent: {e}");
        }
    });
}

#[utoipa::path(
    post, path = "/api/invitations/create", tag = "Access",
    summary = "Invite an e-mail address to the active company with roles",
    request_body = InviteInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Invitation sent; the same answer whether or not an account exists", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Invited>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, or a role whose permissions the user does not hold"),
        (status = 404, description = "Role not found"),
        (status = 409, description = "Already a member"),
        (status = 422, description = "Invalid address or no role"),
        (status = 429, description = "Too many invitations")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_create", skip(app_state))]
pub async fn invitation_create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<InviteInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let email = input.email.trim().to_lowercase();
    if email.is_empty() {
        return Err(AdminError::Invalid("email", admin::REQUIRED).into());
    }
    if email.parse::<ValueObjectRequired<Email>>().is_err() {
        return Err(AdminError::Invalid("email", Email::VALIDATION_ERROR).into());
    }
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let issued = run(
        &app_state,
        admin::invite(company, claims.sub(), &email, &input.role_ids).await,
    )
    .await?;
    mail_in_background(
        &app_state,
        main.clone(),
        tenant,
        claims.sub(),
        issued.clone(),
    );
    ok(
        StatusCode::CREATED,
        Invited {
            id: issued.id,
            expires_at: issued.expires_at,
            message: INVITATION_SENT.into(),
        },
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InvitationIdInput {
    pub id: Uuid,
}

#[utoipa::path(
    post, path = "/api/invitations/resend", tag = "Access",
    summary = "Send an invitation again with a new link and 7 more days",
    request_body = InvitationIdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Sent again; the old link no longer works", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Invited>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, or a role whose permissions the user does not hold"),
        (status = 404, description = "No open invitation of this company"),
        (status = 429, description = "Too many invitations")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_resend", skip(app_state))]
pub async fn invitation_resend<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<InvitationIdInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let issued = run(
        &app_state,
        admin::resend(company, claims.sub(), input.id).await,
    )
    .await?;
    mail_in_background(
        &app_state,
        main.clone(),
        tenant,
        claims.sub(),
        issued.clone(),
    );
    ok(
        StatusCode::OK,
        Invited {
            id: issued.id,
            expires_at: issued.expires_at,
            message: INVITATION_SENT.into(),
        },
    )
}

#[utoipa::path(
    post, path = "/api/invitations/revoke", tag = "Access",
    summary = "Revoke an open invitation",
    request_body = InvitationIdInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Revoked", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing"),
        (status = 404, description = "No open invitation of this company")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_revoke", skip(app_state))]
pub async fn invitation_revoke<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<InvitationIdInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::revoke(company, claims.sub(), input.id).await,
    )
    .await?;
    message(StatusCode::OK, INVITATION_REVOKED)
}

/// The token from the invitation link. Sent in the body, never in a URL
/// the server logs.
#[derive(Deserialize, ToSchema)]
pub struct TokenInput {
    pub token: String,
}

impl std::fmt::Debug for TokenInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TokenInput { token: [hidden] }")
    }
}

/// The company of a token, with its databases.
async fn invitation_pools<A: AppStateInterface>(
    app_state: &Arc<A>,
    token: &str,
) -> Result<(Uuid, Arc<PgPool>, Arc<PgPool>), AppError> {
    let main = app_state.get_main_pool();
    let tenant = run(app_state, admin::invitation_company(&main, token).await).await?;
    let (main, db) = company_pools(app_state, tenant)?;
    Ok((tenant, main, db))
}

#[utoipa::path(
    post, path = "/api/invitations/accept", tag = "Access",
    summary = "Accept an invitation as the logged-in user (the invited address)",
    request_body = TokenInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Member of the company", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "The invitation is for another address"),
        (status = 409, description = "Already a member"),
        (status = 410, description = "Unknown, used, revoked or expired")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_accept", skip(app_state))]
pub async fn invitation_accept<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<TokenInput>,
) -> HandlerResult {
    let (tenant, main, db) = invitation_pools(&app_state, &input.token).await?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::accept(company, &input.token, admin::Joiner::Existing(claims.sub()))
            .await
            .map(|_| ()),
    )
    .await?;
    message(StatusCode::OK, INVITATION_ACCEPTED)
}

#[utoipa::path(
    post, path = "/api/invitations/preview", tag = "Access",
    summary = "The company and address of an invitation link (public)",
    request_body = TokenInput,
    responses(
        (status = 200, description = "A valid invitation", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, InvitationPreview>),
        (status = 410, description = "Unknown, used, revoked or expired")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_preview", skip(app_state))]
pub async fn invitation_preview<A: AppStateInterface>(
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<TokenInput>,
) -> HandlerResult {
    let (tenant, main, db) = invitation_pools(&app_state, &input.token).await?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let preview = run(&app_state, admin::preview(company, &input.token).await).await?;
    ok(StatusCode::OK, preview)
}

/// A new account through an invitation link; the address is the
/// invitation's.
#[derive(Deserialize, ToSchema)]
pub struct InvitedRegistration {
    pub token: String,
    pub first_name: String,
    pub last_name: String,
    pub password: String,
    pub password_confirm: String,
}

impl std::fmt::Debug for InvitedRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InvitedRegistration")
            .field("first_name", &self.first_name)
            .field("last_name", &self.last_name)
            .finish_non_exhaustive()
    }
}

fn field_error(fields: serde_json::Value) -> AppError {
    AppError::new(
        Level::DEBUG,
        StatusCode::UNPROCESSABLE_ENTITY,
        AppErrorVisibility::UserFacing,
        json!({"message": "Kérjük ellenőrizze a hibás mezőket!", "fields": fields}),
    )
}

#[utoipa::path(
    post, path = "/api/invitations/register", tag = "Access",
    summary = "Create an account through an invitation link and accept it (public)",
    request_body = InvitedRegistration,
    responses(
        (status = 201, description = "Account created, member of the company; log in", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 409, description = "An account exists for the address: log in and accept"),
        (status = 410, description = "Unknown, used, revoked or expired"),
        (status = 422, description = "Invalid fields")
    )
)]
#[instrument(name = "obvia::access::admin::invitation_register", skip(app_state))]
pub async fn invitation_register<A: AppStateInterface>(
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<InvitedRegistration>,
) -> HandlerResult {
    let first_name = input.first_name.parse::<ValueObjectRequired<FirstName>>();
    let last_name = input.last_name.parse::<ValueObjectRequired<LastName>>();
    let password = input.password.parse::<ValueObjectRequired<Password>>();
    let mut fields = serde_json::Map::new();
    if let Err(e) = &first_name {
        fields.insert("first_name".into(), json!(e.to_string()));
    }
    if let Err(e) = &last_name {
        fields.insert("last_name".into(), json!(e.to_string()));
    }
    if let Err(e) = &password {
        fields.insert("password".into(), json!(e.to_string()));
    } else if input.password != input.password_confirm {
        fields.insert(
            "password_confirm".into(),
            json!("A jelszó és a jelszó megerősítés mező nem egyezik"),
        );
    }
    let (Ok(first_name), Ok(last_name), Ok(password), true) =
        (first_name, last_name, password, fields.is_empty())
    else {
        return Err(field_error(fields.into()));
    };
    let text = |v: Result<&str, _>| -> Result<String, AppError> {
        v.map(str::to_string)
            .map_err(|_: crate::common::value_object::ValueObjectError| field_error(json!({})))
    };
    let (first_name, last_name, password) = (
        text(first_name.as_str())?,
        text(last_name.as_str())?,
        text(password.as_str())?,
    );
    let (tenant, main, db) = invitation_pools(&app_state, &input.token).await?;
    let hash = crate::manager::auth::service::generate_password_hash(password.as_bytes())
        .map_err(AppError::from)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    // Every check before anything is written; the account and the
    // membership in one transaction.
    run(
        &app_state,
        admin::accept(
            company,
            &input.token,
            admin::Joiner::New {
                first_name: &first_name,
                last_name: &last_name,
                password_hash: &hash,
            },
        )
        .await,
    )
    .await?;
    message(StatusCode::CREATED, INVITATION_ACCEPTED)
}

// ---------------------------------------------------------------------------
// Custom roles
// ---------------------------------------------------------------------------

#[utoipa::path(
    get, path = "/api/roles/list", tag = "Access",
    summary = "The roles of the active company with their permissions",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Roles, standard first", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<RoleView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.view missing")
    )
)]
#[instrument(name = "obvia::access::admin::roles_list", skip(app_state))]
pub async fn roles_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (_, db) = company_pools(&app_state, tenant)?;
    let roles = run(&app_state, admin::list_roles(&db).await).await?;
    ok(StatusCode::OK, roles)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RoleInput {
    /// Lowercase letters, digits and `_`; made from the name when left out.
    /// The keys of the standard roles are reserved.
    pub key: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Start from the permissions of this role (a copy).
    pub copy_from: Option<Uuid>,
    /// `module:action`; added to the copied ones.
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Created {
    pub id: Uuid,
}

#[utoipa::path(
    post, path = "/api/roles/create", tag = "Access",
    summary = "Create a custom role, from scratch or as a copy",
    request_body = RoleInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Created>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, or a permission the user does not hold"),
        (status = 404, description = "The role to copy is not found"),
        (status = 409, description = "The key is taken"),
        (status = 422, description = "Invalid name, key or permission")
    )
)]
#[instrument(name = "obvia::access::admin::role_create", skip(app_state))]
pub async fn role_create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<RoleInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let role = NewRole {
        key: input.key,
        name: input.name,
        description: input.description,
        copy_from: input.copy_from,
        permissions: input.permissions,
    };
    let id = run(
        &app_state,
        admin::create_role(company, claims.sub(), &role).await,
    )
    .await?;
    ok(StatusCode::CREATED, Created { id })
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RoleUpdateInput {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// All permissions of the role, `module:action`.
    pub permissions: Vec<String>,
}

#[utoipa::path(
    put, path = "/api/roles/update", tag = "Access",
    summary = "Change a custom role (name, description, permissions)",
    request_body = RoleUpdateInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Saved", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, or a permission the user does not hold"),
        (status = 404, description = "Role not found"),
        (status = 409, description = "A standard role"),
        (status = 422, description = "Invalid name or permission")
    )
)]
#[instrument(name = "obvia::access::admin::role_update", skip(app_state))]
pub async fn role_update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(input): ValidJson<RoleUpdateInput>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    let change = RoleChange {
        id: input.id,
        name: input.name,
        description: input.description,
        permissions: input.permissions,
    };
    run(
        &app_state,
        admin::update_role(company, claims.sub(), &change).await,
    )
    .await?;
    message(StatusCode::OK, ROLE_SAVED)
}

#[utoipa::path(
    delete, path = "/api/roles/delete", tag = "Access",
    summary = "Delete a custom role that nobody holds",
    params(("uuid" = uuid::Uuid, Query, description = "Role ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "users.administer missing, or a permission the user does not hold"),
        (status = 404, description = "Role not found"),
        (status = 409, description = "A standard role, or still held or in an open invitation")
    )
)]
#[instrument(name = "obvia::access::admin::role_delete", skip(app_state))]
pub async fn role_delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(input): Query<UuidParam>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (main, db) = company_pools(&app_state, tenant)?;
    let company = Company {
        tenant,
        main: &main,
        db: &db,
    };
    run(
        &app_state,
        admin::delete_role(company, claims.sub(), input.uuid).await,
    )
    .await?;
    message(StatusCode::OK, ROLE_DELETED)
}

// ---------------------------------------------------------------------------
// Audit log
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
pub struct AuditQuery {
    /// Only this event (`role_granted`, `denied`, ...).
    pub event: Option<String>,
    /// Only entries by or about this user.
    pub user_id: Option<Uuid>,
    /// 1 to 200, default 50.
    pub limit: Option<i64>,
    /// Page, from 1.
    pub page: Option<i64>,
}

#[utoipa::path(
    get, path = "/api/audit_log/list", tag = "Access",
    summary = "The access audit log of the active company, newest first",
    params(AuditQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "A page of entries", body = crate::common::dto::SuccessResponse<PaginatorMeta, Vec<AuditEntry>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "audit_log.view missing")
    )
)]
#[instrument(name = "obvia::access::admin::audit_list", skip(app_state))]
pub async fn audit_list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<AuditQuery>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let (_, db) = company_pools(&app_state, tenant)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let page = query.page.unwrap_or(1).max(1);
    let (entries, total) = run(
        &app_state,
        admin::audit_log(
            &db,
            query.event.as_deref(),
            query.user_id,
            limit,
            (page - 1) * limit,
        )
        .await,
    )
    .await?;
    let meta = PaginatorMeta {
        page: i32::try_from(page).unwrap_or(i32::MAX),
        limit: i32::try_from(limit).unwrap_or(200),
        total,
    };
    Ok(SuccessResponseBuilder::new()
        .status_code(StatusCode::OK)
        .meta(meta)
        .data(entries)
        .build()
        .map_err(|e| {
            AppError::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": e.to_string()}),
            )
        })?
        .into_response())
}

/// The period and filters of the CSV export.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
pub struct AuditExportQuery {
    /// First day, included (required).
    pub from: Option<chrono::NaiveDate>,
    /// Last day, included (required); at most one year after `from`.
    pub to: Option<chrono::NaiveDate>,
    pub event: Option<String>,
    pub user_id: Option<Uuid>,
}

/// Rows per database read of the export.
const EXPORT_PAGE: i64 = 1000;

#[utoipa::path(
    get, path = "/api/audit_log/export", tag = "Access",
    summary = "The access audit log of the active company as CSV, for a period",
    params(AuditExportQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "CSV, oldest first, streamed; at most 100 000 rows. Header X-Obvia-Truncated: true when the period has more (then narrow it); X-Obvia-Rows: the rows in the period", content_type = "text/csv", body = String),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "audit_log.export missing"),
        (status = 422, description = "No period, or longer than a year")
    )
)]
#[instrument(name = "obvia::access::admin::audit_export", skip(app_state))]
pub async fn audit_export<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<AuditExportQuery>,
) -> HandlerResult {
    let tenant = active_tenant(&claims)?;
    let tz = claims.tz().unwrap_or(chrono_tz::UTC);
    let export = admin::AuditExport::period(query.from, query.to, tz, query.event, query.user_id)?;
    let (_, db) = company_pools(&app_state, tenant)?;
    let total = run(&app_state, admin::audit_export_count(&db, &export).await).await?;
    let truncated = total > admin::EXPORT_MAX_ROWS;
    // Streamed page by page: the rows are never all in memory.
    struct Cursor {
        db: Arc<PgPool>,
        export: admin::AuditExport,
        after: Option<(chrono::DateTime<chrono::Utc>, Uuid)>,
        left: i64,
        header: bool,
    }
    let start = Cursor {
        db,
        export,
        after: None,
        left: admin::EXPORT_MAX_ROWS,
        header: true,
    };
    let stream = futures_util::stream::unfold(start, |mut cursor| async move {
        if cursor.header {
            cursor.header = false;
            return Some((
                Ok::<_, std::io::Error>(admin::AUDIT_CSV_HEADER.to_string()),
                cursor,
            ));
        }
        if cursor.left <= 0 {
            return None;
        }
        let page = admin::audit_export_page(
            &cursor.db,
            &cursor.export,
            cursor.after,
            EXPORT_PAGE.min(cursor.left),
        )
        .await;
        match page {
            Ok(rows) if rows.is_empty() => None,
            Ok(rows) => {
                cursor.left -= rows.len() as i64;
                cursor.after = rows.last().map(|e| (e.at, e.id));
                Some((Ok(admin::audit_csv_rows(&rows)), cursor))
            }
            Err(e) => {
                tracing::error!("audit export stopped: {e:?}");
                cursor.left = 0;
                Some((Err(std::io::Error::other("audit export stopped")), cursor))
            }
        }
    });
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"access_audit.csv\"".to_string(),
            ),
            (
                header::HeaderName::from_static("x-obvia-truncated"),
                truncated.to_string(),
            ),
            (
                header::HeaderName::from_static("x-obvia-rows"),
                total.to_string(),
            ),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::tests::MockAppState;

    #[tokio::test]
    async fn the_invitation_email_carries_the_link_and_no_other_secret() {
        let issued = Issued {
            id: Uuid::now_v7(),
            email: "invited@example.com".into(),
            token: "token-abc_123".into(),
            expires_at: chrono::Utc::now(),
            deliver: true,
        };
        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        state
            .expect_send()
            .withf(|message| {
                let raw = String::from_utf8_lossy(&message.formatted()).to_string();
                raw.contains("To: invited@example.com")
                    && raw.contains("/meghivas#token-abc_123")
                    && raw.contains("Bedrijf A")
                    && raw.contains("Anna Admin")
            })
            .times(1)
            .returning(|_| Ok(None));
        let state = Arc::new(state);
        send_invitation(&state, &issued, "Bedrijf A", "Anna Admin")
            .await
            .unwrap();
    }

    #[test]
    fn refusals_get_their_status() {
        for (error, status) in [
            (
                AdminError::Forbidden(admin::ESCALATION),
                StatusCode::FORBIDDEN,
            ),
            (
                AdminError::Conflict(admin::LAST_ADMIN),
                StatusCode::CONFLICT,
            ),
            (
                AdminError::NotFound(admin::ROLE_NOT_FOUND),
                StatusCode::NOT_FOUND,
            ),
            (AdminError::InvitationInvalid, StatusCode::GONE),
            (AdminError::TooMany, StatusCode::TOO_MANY_REQUESTS),
            (
                AdminError::Invalid("role_ids", admin::NO_ROLES),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
        ] {
            let response = AppError::from(error).into_response();
            assert_eq!(response.status(), status);
        }
    }

    #[tokio::test]
    async fn names_cannot_inject_mail_headers() {
        let issued = Issued {
            id: Uuid::now_v7(),
            email: "invited@example.com".into(),
            token: "t".into(),
            expires_at: chrono::Utc::now(),
            deliver: true,
        };
        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        state
            .expect_send()
            .withf(|message| {
                let raw = String::from_utf8_lossy(&message.formatted()).to_string();
                let headers = raw.split("\r\n\r\n").next().unwrap_or_default();
                !headers
                    .lines()
                    .any(|line| line.starts_with("Bcc:") || line.starts_with("X-Evil:"))
            })
            .times(1)
            .returning(|_| Ok(None));
        let state = Arc::new(state);
        send_invitation(
            &state,
            &issued,
            "Bedrijf A\r\nBcc: evil@example.com",
            "Anna\nX-Evil: 1",
        )
        .await
        .unwrap();
        assert_eq!(one_line("A\r\nB\tC "), "A  B C");
    }

    #[test]
    fn the_export_needs_a_period_of_at_most_a_year() {
        let day = |s: &str| Some(s.parse::<chrono::NaiveDate>().unwrap());
        for (from, to) in [
            (None, day("2026-12-31")),
            (day("2026-01-01"), None),
            (day("2026-02-01"), day("2026-01-01")),
            (day("2025-01-01"), day("2026-01-02")),
        ] {
            assert!(
                admin::AuditExport::period(from, to, chrono_tz::UTC, None, None).is_err(),
                "{from:?} {to:?}"
            );
        }
        let year = admin::AuditExport::period(
            day("2026-01-01"),
            day("2026-12-31"),
            chrono_tz::UTC,
            None,
            None,
        )
        .unwrap();
        assert_eq!(year.until.to_rfc3339(), "2027-01-01T00:00:00+00:00");
        // The user's days: in Brussels a day starts an hour before UTC in
        // winter.
        let brussels = admin::AuditExport::period(
            day("2026-01-01"),
            day("2026-12-31"),
            chrono_tz::Europe::Brussels,
            None,
            None,
        )
        .unwrap();
        assert_eq!(brussels.from.to_rfc3339(), "2025-12-31T23:00:00+00:00");
        assert_eq!(brussels.until.to_rfc3339(), "2026-12-31T23:00:00+00:00");
    }
}
