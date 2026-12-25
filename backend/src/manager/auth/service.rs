/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use super::dto::{claims::Claims, login::UserPublic};
use crate::common::AppStateInterface;
use crate::common::i18n::tr;
use crate::manager::auth::dto::register::{ForgottenPasswordRequest, NewPasswordRequest};
use crate::manager::two_factor::service::{
    self as two_factor_service, Factor, Passed, TwoFactorError,
};
use crate::manager::two_factor::{LOCK_MINUTES, TwoFactorKey};
use crate::{common::error::RepositoryError, manager::auth::model::ForgottenPassword};
use crate::{
    common::service::{BaseService, BaseServiceError},
    manager::{auth::dto::claims::ClaimsError, users::model::UserModelError},
};
use crate::{
    common::value_object::ValueObjectError,
    manager::{
        auth::{dto::register::ResendEmailValidationRequest, model::EmailVerification},
        users::model::User,
    },
};
use crate::{
    common::{
        error::v2::{AppError, AppErrorVisibility},
        extractors::ClientContext,
    },
    manager::auth::{
        dto::{login::LoginRequest, register::RegisterRequest},
        model::{AccountEventStatus, AccountEventType},
    },
};
use anyhow::Result;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::http::StatusCode;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use handlebars::Handlebars;
use lettre::{
    Message,
    address::AddressError,
    message::{Mailbox, header::ContentType},
};
use rand::RngExt;
use serde_json::json;
use thiserror::Error;
use time::Duration as TimeDuration;
use tokio::time::{Duration as TokioDuration, sleep};
use tracing::Level;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AuthServiceError {
    #[error("Repository error: {0}")]
    Repository(#[from] RepositoryError),

    #[error("Hibás e-mail cím vagy jelszó")]
    UserNotFound,

    #[error("A megadott e-mail cím már foglalt!")]
    UserExists,

    #[error("A rendszer jelenleg zárt béta állapotban van. Látogass vissza később!")]
    UserInactive,

    #[error("Hibás e-mail cím vagy jelszó")]
    InvalidPassword,

    #[error("Hibás e-mail megerősítő hivatkozás")]
    InvalidEmailValidationToken,

    #[error("A megerősítő e-mail újraküldése sikertelen")]
    EmailValidationResend,

    #[error("Hash error: {0}")]
    Hash(String),

    #[error("Token generation: {0}")]
    Token(String),

    #[error("RefreshTokenError: {0}")]
    RefreshTokenError(String),

    #[error("RefreshCookieError: {0}")]
    RefreshCookieError(&'static str),

    #[error("MailTransport error: {0}")]
    MailTransport(String),

    #[error("Nincs jogosultságod az erőforrás használatához")]
    Unauthorized,

    #[error("Túl sok próbálkozás történt. Próbáld újra {0} perc múlva!")]
    TooManyAttempts(i64),

    #[error("totp-required")]
    MfaRequired,

    #[error("Hibás kétlépcsős azonosító kód!")]
    MfaInvalid,

    #[error("Hibás elfelejtett jelszó hivatkozás!")]
    InvalidForgottenPasswordToken,

    #[error("Unexpected ValueObjectError: {0}")]
    UnexpectedValueObjectError(#[from] ValueObjectError),

    #[error("UserModelError: {0}")]
    UserModelError(#[from] UserModelError),

    #[error("ClaimsError: {0}")]
    ClaimsError(#[from] ClaimsError),
}

impl From<BaseServiceError> for AuthServiceError {
    fn from(value: BaseServiceError) -> Self {
        match value {
            BaseServiceError::Unauthorized => AuthServiceError::Unauthorized,
        }
    }
}

impl From<AuthServiceError> for AppError {
    fn from(value: AuthServiceError) -> Self {
        match value {
            AuthServiceError::UserNotFound
            | AuthServiceError::InvalidPassword
            | AuthServiceError::UserInactive
            | AuthServiceError::EmailValidationResend
            | AuthServiceError::InvalidEmailValidationToken
            | AuthServiceError::Unauthorized
            | AuthServiceError::TooManyAttempts(_)
            | AuthServiceError::MfaRequired
            | AuthServiceError::MfaInvalid
            | AuthServiceError::InvalidForgottenPasswordToken => Self::new(
                Level::DEBUG,
                StatusCode::UNAUTHORIZED,
                AppErrorVisibility::UserFacing,
                json!({"message": value.to_string()}),
            ),
            AuthServiceError::UserExists => Self::new(
                Level::DEBUG,
                StatusCode::CONFLICT,
                AppErrorVisibility::UserFacing,
                json!({"message": value.to_string()}),
            ),
            _ => Self::new(
                Level::ERROR,
                StatusCode::INTERNAL_SERVER_ERROR,
                AppErrorVisibility::Internal,
                json!({"message": value.to_string()}),
            ),
        }
    }
}

pub type AuthServiceResult<T> = Result<T, AuthServiceError>;

pub trait AuthService {
    fn try_login(
        &self,
        payload: &LoginRequest,
        client_context: &ClientContext,
    ) -> impl Future<Output = AuthServiceResult<(String, Claims, String, Claims, UserPublic)>> + Send;
    fn refresh(
        &self,
        jar: CookieJar,
        client_context: &ClientContext,
    ) -> impl Future<Output = AuthServiceResult<(String, Claims, String, Claims, UserPublic)>> + Send;
    fn logout(
        &self,
        jar: CookieJar,
        client_context: &ClientContext,
    ) -> impl Future<Output = AuthServiceResult<()>> + Send;
    fn try_register(
        &self,
        payload: &RegisterRequest,
    ) -> impl Future<Output = AuthServiceResult<()>> + Send;
    fn verify_email(&self, token: &str) -> impl Future<Output = AuthServiceResult<()>> + Send;
    fn resend_email_verification(
        &self,
        payload: ResendEmailValidationRequest,
    ) -> impl Future<Output = AuthServiceResult<()>> + Send;
    fn forgotten_password(
        &self,
        payload: ForgottenPasswordRequest,
        client_context: &ClientContext,
    ) -> impl Future<Output = AuthServiceResult<()>> + Send;
    fn new_password(
        &self,
        payload: NewPasswordRequest,
        client_context: &ClientContext,
    ) -> impl Future<Output = AuthServiceResult<()>> + Send;
}

impl<'a, T> AuthService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn try_login(
        &self,
        payload: &LoginRequest,
        client_context: &ClientContext,
    ) -> AuthServiceResult<(String, Claims, String, Claims, UserPublic)> {
        // Before any work: an address no account can have.
        if crate::common::security::email_too_long(&payload.email) {
            return Err(AuthServiceError::UserNotFound);
        }
        rate_limit_by_event_status(
            60,
            10,
            self.module(),
            Some(payload.email.clone()),
            client_context,
            AccountEventStatus::Failure,
            AccountEventType::Login,
        )
        .await?;
        // Failed logins per account, from this address and from all
        // (docs/security.md, "Logins").
        if let Err(minutes) =
            crate::common::security::login_locked(&payload.email, client_context.ip)
        {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    None,
                    Some(payload.email.clone()),
                    AccountEventType::Login,
                    AccountEventStatus::Blocked,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({ "reason": "account", "minutes": minutes })),
                )
                .await?;
            return Err(AuthServiceError::TooManyAttempts(minutes));
        }

        let user = match self
            .module()
            .auth_repo()
            .get_user_by_email(&payload.email)
            .await
        {
            Ok(user) => user,
            Err(e) => {
                crate::common::security::login_failed(&payload.email, client_context.ip);
                // The same work as for a known address, so the answer time
                // does not tell whether the address exists.
                let _ = verify_password(payload.password.clone(), DUMMY_HASH.to_string()).await;
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        None,
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Failure,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::UserNotFound);
            }
        };

        if let Err(e) = PasswordHash::new(&user.password_hash) {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.clone()),
                    AccountEventType::Login,
                    AccountEventStatus::Error,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": e.to_string()
                    })),
                )
                .await?;
            return Err(AuthServiceError::Hash(e.to_string()));
        }

        // The password first, for every account, then whether the account
        // may log in: a wrong password gets the same answer, after the same
        // work, as an unknown or inactive address.
        if !verify_password(payload.password.clone(), user.password_hash.clone()).await {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.clone()),
                    AccountEventType::Login,
                    AccountEventStatus::Failure,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": "invalid password"
                    })),
                )
                .await?;
            crate::common::security::login_failed(&payload.email, client_context.ip);
            return Err(AuthServiceError::InvalidPassword);
        }

        // After a correct password the clear message (closed beta, blocked).
        if !user.is_active() {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.clone()),
                    AccountEventType::Login,
                    AccountEventStatus::Failure,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": "Inactive user".to_string()
                    })),
                )
                .await?;
            return Err(AuthServiceError::UserInactive);
        }

        // The second factor (R4c): a code of the app or a recovery code,
        // each used once; five wrong entries lock it for 15 minutes.
        // `is_mfa_enabled` without a secret counts as not set up.
        let mut second_factor: Option<i32> = None;
        let two_factor_on = user.is_mfa_enabled()
            && self
                .module()
                .two_factor_repo()
                .row(user.id)
                .await?
                .is_some_and(|row| row.is_on());
        if two_factor_on {
            let factor = match (&payload.otp, &payload.recovery_code) {
                (Some(code), _) if !code.trim().is_empty() => Factor::Code(code),
                (_, Some(code)) if !code.trim().is_empty() => Factor::Recovery(code),
                _ => return Err(AuthServiceError::MfaRequired),
            };
            let key = TwoFactorKey::from_config(self.module().config().auth())
                .map_err(AuthServiceError::Token)?;
            let outcome = two_factor_service::verify_with_epoch(
                &*self.module().two_factor_repo(),
                &key,
                user.id,
                factor,
                Utc::now(),
            )
            .await;
            match outcome {
                Ok((passed, epoch)) => {
                    second_factor = Some(epoch);
                    if let Passed::Recovery { left } = passed {
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                Some(user.id),
                                Some(payload.email.clone()),
                                AccountEventType::MfaRecoveryCodeUsed,
                                AccountEventStatus::Success,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({ "left": left })),
                            )
                            .await?;
                    }
                }
                Err(e) => {
                    if matches!(e, TwoFactorError::Invalid | TwoFactorError::LockedNow) {
                        crate::common::security::login_failed(&payload.email, client_context.ip);
                    }
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(payload.email.clone()),
                            AccountEventType::Login,
                            AccountEventStatus::Failure,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": "second factor",
                                "via": match factor {
                                    Factor::Code(_) => "code",
                                    Factor::Recovery(_) => "recovery_code",
                                },
                            })),
                        )
                        .await?;
                    if matches!(e, TwoFactorError::LockedNow) {
                        tracing::warn!(
                            user = %user.id,
                            ip = %client_context.ip,
                            "two-factor locked after too many wrong entries"
                        );
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                Some(user.id),
                                Some(payload.email.clone()),
                                AccountEventType::AccountLocked,
                                AccountEventStatus::Success,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({
                                    "reason": "two_factor",
                                    "minutes": LOCK_MINUTES,
                                })),
                            )
                            .await?;
                    }
                    return Err(match e {
                        TwoFactorError::Locked(minutes) => {
                            AuthServiceError::TooManyAttempts(minutes)
                        }
                        TwoFactorError::LockedNow => {
                            AuthServiceError::TooManyAttempts(i64::from(LOCK_MINUTES))
                        }
                        TwoFactorError::Invalid | TwoFactorError::NotOn => {
                            AuthServiceError::MfaInvalid
                        }
                        other => AuthServiceError::Token(other.to_string()),
                    });
                }
            }
        }

        let active_user_tenant = match self
            .module()
            .auth_repo()
            .get_user_active_tenant(user.id)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        let active_tenant_id = match active_user_tenant {
            None => None,
            Some(user_tenant) => Some(user_tenant.tenant_id),
        };

        let (access_token, access_token_claims) = match gen_jwt(
            user.id,
            self.module().config().auth().jwt_issuer().to_string(),
            format!("{}-api", self.module().config().auth().jwt_audience()),
            match gen_exp(self.module().config().auth().access_token_expiration_mins()) {
                Ok(v) => v,
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(payload.email.clone()),
                            AccountEventType::Login,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e);
                }
            },
            user.locale.clone(),
            user.timezone()?,
            active_tenant_id,
            self.module().config().auth(),
            None,
            second_factor,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Token(e.to_string()));
            }
        };

        let (refresh_token, refresh_token_claims) = match gen_jwt(
            user.id,
            self.module().config().auth().jwt_issuer().to_string(),
            format!("{}-auth", self.module().config().auth().jwt_audience()),
            match gen_exp(
                self.module()
                    .config()
                    .auth()
                    .refresh_token_expiration_mins(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(payload.email.clone()),
                            AccountEventType::Login,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e);
                }
            },
            user.locale.clone(),
            user.timezone()?,
            active_tenant_id,
            self.module().config().auth(),
            Some(Uuid::now_v7()),
            second_factor,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Token(e.to_string()));
            }
        };

        match self
            .module()
            .auth_repo()
            .insert_refresh_token(&refresh_token_claims)
            .await
        {
            Ok(_) => (),
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        match self
            .module()
            .auth_repo()
            .update_user_last_login_at(user.id)
            .await
        {
            Ok(_) => (),
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(payload.email.clone()),
                        AccountEventType::Login,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        let _ = self
            .module()
            .auth_repo()
            .insert_account_event_log(
                Some(user.id),
                Some(payload.email.clone()),
                AccountEventType::Login,
                AccountEventStatus::Success,
                Some(client_context.ip),
                client_context.user_agent.clone(),
                None,
            )
            .await?;
        crate::common::security::login_succeeded(&payload.email, client_context.ip);

        Ok((
            access_token,
            access_token_claims,
            refresh_token,
            refresh_token_claims,
            user.into(),
        ))
    }

    async fn refresh(
        &self,
        jar: CookieJar,
        client_context: &ClientContext,
    ) -> AuthServiceResult<(String, Claims, String, Claims, UserPublic)> {
        let current_refresh_token = jar
            .get("refresh_token")
            .ok_or_else(|| AuthServiceError::Unauthorized)?
            .value_trimmed()
            .to_string();
        let current_refresh_token_claims = match Claims::from_token(
            &current_refresh_token,
            self.module().config().auth(),
            self.module().config().auth().jwt_issuer(),
            &format!("{}-auth", self.module().config().auth().jwt_audience()),
        ) {
            Ok(v) => v,
            Err(e) => {
                match Claims::dangerous_from_token_allow_expired(
                    &current_refresh_token,
                    self.module().config().auth(),
                    self.module().config().auth().jwt_issuer(),
                    &format!("{}-auth", self.module().config().auth().jwt_audience()),
                ) {
                    Ok(dangerous_claims) => {
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                Some(dangerous_claims.sub()),
                                Some(dangerous_claims.sub().to_string()),
                                AccountEventType::Refresh,
                                AccountEventStatus::Blocked,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({
                                    "error": e.to_string()
                                })),
                            )
                            .await?;
                    }
                    Err(_) => {
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                None,
                                None,
                                AccountEventType::Refresh,
                                AccountEventStatus::Blocked,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({
                                    "error": e.to_string()
                                })),
                            )
                            .await?;
                    }
                };
                return Err(AuthServiceError::Unauthorized);
            }
        };

        let user = match self
            .module()
            .auth_repo()
            .get_user_by_id(current_refresh_token_claims.sub())
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(current_refresh_token_claims.sub()),
                        Some(current_refresh_token_claims.sub().to_string()),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Unauthorized);
            }
        };

        if !user.is_active() {
            match self
                .module()
                .auth_repo()
                .revoke_refresh_tokens_by_user_id(current_refresh_token_claims.sub())
                .await
            {
                Ok(_) => (),
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(user.email),
                            AccountEventType::Refresh,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e.into());
                }
            };

            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(user.email),
                    AccountEventType::Refresh,
                    AccountEventStatus::Blocked,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": "Inactive user".to_string()
                    })),
                )
                .await?;
            return Err(AuthServiceError::Unauthorized);
        }

        let family_id = match current_refresh_token_claims.family_id() {
            Some(family_id) => family_id,
            None => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": "missing family_id".to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::RefreshTokenError(
                    "missing family_id".to_string(),
                ));
            }
        };

        let _ = match self
            .module()
            .auth_repo()
            .get_refresh_token(current_refresh_token_claims.jti())
            .await
        {
            Ok(refresh_token_record) => refresh_token_record,
            Err(e) => {
                match self
                    .module()
                    .auth_repo()
                    .revoke_refresh_tokens_by_family_id(family_id)
                    .await
                {
                    Ok(_) => (),
                    Err(e) => {
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                Some(user.id),
                                Some(user.email),
                                AccountEventType::Refresh,
                                AccountEventStatus::Error,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({
                                    "error": e.to_string()
                                })),
                            )
                            .await?;
                        return Err(e.into());
                    }
                };

                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Blocked,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Unauthorized);
            }
        };

        let active_user_tenant = match self
            .module()
            .auth_repo()
            .get_user_active_tenant(user.id)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        let active_tenant_id = match active_user_tenant {
            None => None,
            Some(user_tenant) => Some(user_tenant.tenant_id),
        };

        let (access_token, access_token_claims) = match gen_jwt(
            user.id,
            self.module().config().auth().jwt_issuer().to_string(),
            format!("{}-api", self.module().config().auth().jwt_audience()),
            match gen_exp(self.module().config().auth().access_token_expiration_mins()) {
                Ok(v) => v,
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(user.email),
                            AccountEventType::Refresh,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e);
                }
            },
            user.locale.clone(),
            user.timezone()?,
            active_tenant_id,
            self.module().config().auth(),
            None,
            current_refresh_token_claims.passed_epoch(),
        ) {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Token(e.to_string()));
            }
        };

        let (new_refresh_token, new_refresh_token_claims) = match gen_jwt(
            user.id,
            self.module().config().auth().jwt_issuer().to_string(),
            format!("{}-auth", self.module().config().auth().jwt_audience()),
            current_refresh_token_claims.exp(),
            user.locale.clone(),
            user.timezone()?,
            active_tenant_id,
            self.module().config().auth(),
            current_refresh_token_claims.family_id(),
            current_refresh_token_claims.passed_epoch(),
        ) {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Token(e.to_string()));
            }
        };

        match self
            .module()
            .auth_repo()
            .insert_refresh_token(&new_refresh_token_claims)
            .await
        {
            Ok(_) => (),
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        match self
            .module()
            .auth_repo()
            .consume_refresh_token(
                current_refresh_token_claims.jti(),
                new_refresh_token_claims.jti(),
            )
            .await
        {
            Ok(_) => (),
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(user.id),
                        Some(user.email),
                        AccountEventType::Refresh,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        let _ = self
            .module()
            .auth_repo()
            .insert_account_event_log(
                Some(user.id),
                Some(user.email.clone()),
                AccountEventType::Refresh,
                AccountEventStatus::Success,
                Some(client_context.ip),
                client_context.user_agent.clone(),
                None,
            )
            .await?;

        Ok((
            access_token,
            access_token_claims,
            new_refresh_token,
            new_refresh_token_claims,
            user.into(),
        ))
    }

    async fn logout(
        &self,
        jar: CookieJar,
        client_context: &ClientContext,
    ) -> AuthServiceResult<()> {
        let refresh_token = jar
            .get("refresh_token")
            .ok_or_else(|| AuthServiceError::Unauthorized)?
            .value_trimmed()
            .to_string();
        let dangerous_refresh_claims = match Claims::dangerous_from_token_allow_expired(
            &refresh_token,
            self.module().config().auth(),
            self.module().config().auth().jwt_issuer(),
            &format!("{}-auth", self.module().config().auth().jwt_audience()),
        ) {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        None,
                        None,
                        AccountEventType::Logout,
                        AccountEventStatus::Failure,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::Unauthorized);
            }
        };

        let family_id = match dangerous_refresh_claims.family_id() {
            Some(family_id) => family_id,
            None => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(dangerous_refresh_claims.sub()),
                        Some(dangerous_refresh_claims.sub().to_string()),
                        AccountEventType::Logout,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": "missing family_id".to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::RefreshTokenError(
                    "missing family_id".to_string(),
                ));
            }
        };
        match self
            .module()
            .auth_repo()
            .revoke_refresh_tokens_by_family_id(family_id)
            .await
        {
            Ok(_) => (),
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(dangerous_refresh_claims.sub()),
                        Some(dangerous_refresh_claims.sub().to_string()),
                        AccountEventType::Logout,
                        AccountEventStatus::Error,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": "missing family_id".to_string()
                        })),
                    )
                    .await?;
                return Err(e.into());
            }
        };

        let _ = self
            .module()
            .auth_repo()
            .insert_account_event_log(
                Some(dangerous_refresh_claims.sub()),
                Some(dangerous_refresh_claims.sub().to_string()),
                AccountEventType::Logout,
                AccountEventStatus::Success,
                Some(client_context.ip),
                client_context.user_agent.clone(),
                None,
            )
            .await?;

        Ok(())
    }

    async fn try_register(&self, payload: &RegisterRequest) -> AuthServiceResult<()> {
        let password_hash =
            generate_password_hash_blocking(payload.password.as_str()?.to_string()).await?;

        let user = self
            .module()
            .auth_repo()
            .insert_user(payload, &password_hash)
            .await
            .map_err(|e| {
                if e.is_unique_violation() {
                    AuthServiceError::UserExists
                } else {
                    e.into()
                }
            })?;
        let email_verification = self
            .module()
            .auth_repo()
            .insert_email_verification(user.id)
            .await?;
        send_email_verification(self.module(), &user, email_verification).await?;
        Ok(())
    }
    async fn verify_email(&self, token: &str) -> AuthServiceResult<()> {
        let parsed_token =
            Uuid::parse_str(token).map_err(|_| AuthServiceError::InvalidEmailValidationToken)?;
        // One statement: the link is used once, and only the status of an
        // unconfirmed account changes (never a full-row write, which could
        // undo a concurrent takeover by an invitation).
        let confirmed = self
            .module()
            .auth_repo()
            .confirm_email_verification(parsed_token)
            .await
            .map_err(|_| AuthServiceError::InvalidEmailValidationToken)?;
        if !confirmed {
            return Err(AuthServiceError::InvalidEmailValidationToken);
        }
        Ok(())
    }
    async fn resend_email_verification(
        &self,
        payload: ResendEmailValidationRequest,
    ) -> AuthServiceResult<()> {
        let user = self
            .module()
            .auth_repo()
            .get_user_by_email(payload.email.as_str()?)
            .await
            .map_err(|_| AuthServiceError::EmailValidationResend)?;
        if user.need_email_verification() {
            let email_verification = self
                .module()
                .auth_repo()
                .insert_email_verification(user.id)
                .await?;
            send_email_verification(self.module(), &user, email_verification).await?;
            Ok(())
        } else {
            Err(AuthServiceError::EmailValidationResend)
        }
    }

    async fn forgotten_password(
        &self,
        payload: ForgottenPasswordRequest,
        client_context: &ClientContext,
    ) -> AuthServiceResult<()> {
        rate_limit_by_event_type(
            120,
            5,
            self.module(),
            Some(payload.email.to_string()),
            client_context,
            AccountEventType::PasswordResetRequest,
        )
        .await?;
        rate_limit_by_event_status(
            60,
            10,
            self.module(),
            Some(payload.email.to_string()),
            client_context,
            AccountEventStatus::Failure,
            AccountEventType::PasswordResetRequest,
        )
        .await?;
        let user = match self
            .module()
            .auth_repo()
            .get_user_by_email(payload.email.as_str()?)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        None,
                        Some(payload.email.to_string()),
                        AccountEventType::PasswordResetRequest,
                        AccountEventStatus::Failure,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                let sleep_secs = rand::rng().random_range(1000..=6000);
                sleep(TokioDuration::from_millis(sleep_secs)).await;
                return Ok(());
            }
        };
        // E-mails per account per hour: more requests get the same answer
        // but send nothing (docs/security.md).
        if user.is_active() && !crate::common::security::password_reset_allowed(&user.email) {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.to_string()),
                    AccountEventType::PasswordResetRequest,
                    AccountEventStatus::Blocked,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({ "reason": "account" })),
                )
                .await?;
            let sleep_secs = rand::rng().random_range(1000..=4000);
            sleep(TokioDuration::from_millis(sleep_secs)).await;
            return Ok(());
        }
        if user.is_active() {
            let forgotten_password = self
                .module()
                .auth_repo()
                .insert_forgotten_password(user.id)
                .await?;
            send_forgotten_password_email(self.module(), &user, forgotten_password).await?;
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.to_string()),
                    AccountEventType::PasswordResetRequest,
                    AccountEventStatus::Success,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    None,
                )
                .await?;
            let sleep_secs = rand::rng().random_range(1000..=4000);
            sleep(TokioDuration::from_millis(sleep_secs)).await;
            Ok(())
        } else {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(payload.email.to_string()),
                    AccountEventType::PasswordResetRequest,
                    AccountEventStatus::Failure,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": "Inactive user".to_string()
                    })),
                )
                .await?;
            let sleep_secs = rand::rng().random_range(1000..=6000);
            sleep(TokioDuration::from_millis(sleep_secs)).await;
            Ok(())
        }
    }
    async fn new_password(
        &self,
        payload: NewPasswordRequest,
        client_context: &ClientContext,
    ) -> AuthServiceResult<()> {
        rate_limit_by_event_type(
            120,
            5,
            self.module(),
            Some(payload.token.to_string()),
            client_context,
            AccountEventType::PasswordChange,
        )
        .await?;
        rate_limit_by_event_status(
            60,
            10,
            self.module(),
            Some(payload.token.to_string()),
            client_context,
            AccountEventStatus::Failure,
            AccountEventType::PasswordChange,
        )
        .await?;

        let forgotten_password = match self
            .module()
            .auth_repo()
            .get_forgotten_password(payload.token.as_uuid()?)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        None,
                        Some(payload.token.to_string()),
                        AccountEventType::PasswordChange,
                        AccountEventStatus::Failure,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::InvalidForgottenPasswordToken);
            }
        };

        let mut user = match self
            .module()
            .auth_repo()
            .get_user_by_id(forgotten_password.user_id)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.module()
                    .auth_repo()
                    .insert_account_event_log(
                        Some(forgotten_password.user_id),
                        Some(payload.token.to_string()),
                        AccountEventType::PasswordChange,
                        AccountEventStatus::Failure,
                        Some(client_context.ip),
                        client_context.user_agent.clone(),
                        Some(json!({
                            "error": e.to_string()
                        })),
                    )
                    .await?;
                return Err(AuthServiceError::InvalidForgottenPasswordToken);
            }
        };

        if user.is_active() {
            user.password_hash =
                match generate_password_hash_blocking(payload.password.as_str()?.to_string()).await
                {
                    Ok(v) => v,
                    Err(e) => {
                        self.module()
                            .auth_repo()
                            .insert_account_event_log(
                                Some(user.id),
                                Some(user.email),
                                AccountEventType::PasswordChange,
                                AccountEventStatus::Error,
                                Some(client_context.ip),
                                client_context.user_agent.clone(),
                                Some(json!({
                                    "error": e.to_string()
                                })),
                            )
                            .await?;
                        return Err(e);
                    }
                };

            match self.module().auth_repo().update_user(&user).await {
                Ok(_) => (),
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(user.email),
                            AccountEventType::PasswordChange,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e.into());
                }
            };
            // A new password ends every session: the refresh tokens and the
            // passed second factor of the earlier tokens.
            self.module().auth_repo().end_sessions(user.id).await?;
            match self
                .module()
                .auth_repo()
                .invalidate_forgotten_password(forgotten_password.id)
                .await
            {
                Ok(_) => (),
                Err(e) => {
                    self.module()
                        .auth_repo()
                        .insert_account_event_log(
                            Some(user.id),
                            Some(user.email),
                            AccountEventType::PasswordChange,
                            AccountEventStatus::Error,
                            Some(client_context.ip),
                            client_context.user_agent.clone(),
                            Some(json!({
                                "error": e.to_string()
                            })),
                        )
                        .await?;
                    return Err(e.into());
                }
            };
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(user.email),
                    AccountEventType::PasswordChange,
                    AccountEventStatus::Success,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    None,
                )
                .await?;
            Ok(())
        } else {
            self.module()
                .auth_repo()
                .insert_account_event_log(
                    Some(user.id),
                    Some(user.email),
                    AccountEventType::PasswordChange,
                    AccountEventStatus::Blocked,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": "Inactive user".to_string()
                    })),
                )
                .await?;
            Err(AuthServiceError::UserInactive)
        }
    }
}

pub fn gen_refresh_cookie(
    refresh_token: String,
    secure_cookie: bool,
    refresh_token_expiration_mins: u64,
) -> AuthServiceResult<Cookie<'static>> {
    let max_age: i64 = refresh_token_expiration_mins.try_into().map_err(|_| {
        AuthServiceError::RefreshCookieError(
            "refresh_token_expiration_mins could not be converted to i64",
        )
    })?;
    Ok(Cookie::build(("refresh_token", refresh_token))
        .http_only(true)
        .secure(secure_cookie)
        .same_site(SameSite::Strict)
        .path("/api/auth/t")
        .max_age(TimeDuration::minutes(max_age))
        .build())
}

pub(crate) async fn rate_limit_by_event_status<T>(
    attempt_interval_mins: i64,
    max_attempts: i64,
    auth_module: &T,
    identifier: Option<String>,
    client_context: &ClientContext,
    event_status: AccountEventStatus,
    event_type: AccountEventType,
) -> AuthServiceResult<()>
where
    T: AppStateInterface,
{
    let event_log_entries = match auth_module
        .auth_repo()
        .account_event_log_ip_and_event_status_count(
            client_context.ip,
            event_status,
            attempt_interval_mins,
        )
        .await
    {
        Ok(val) => val,
        Err(e) => {
            auth_module
                .auth_repo()
                .insert_account_event_log(
                    None,
                    identifier,
                    event_type,
                    AccountEventStatus::Error,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": e.to_string()
                    })),
                )
                .await?;
            return Err(AuthServiceError::TooManyAttempts(attempt_interval_mins));
        }
    };

    if event_log_entries >= max_attempts {
        auth_module
            .auth_repo()
            .insert_account_event_log(
                None,
                identifier,
                event_type,
                AccountEventStatus::Blocked,
                Some(client_context.ip),
                client_context.user_agent.clone(),
                Some(json!({
                    "error":
                        AuthServiceError::TooManyAttempts(attempt_interval_mins).to_string()
                })),
            )
            .await?;
        return Err(AuthServiceError::TooManyAttempts(attempt_interval_mins));
    }
    Ok(())
}

async fn rate_limit_by_event_type<T>(
    attempt_interval_mins: i64,
    max_attempts: i64,
    auth_module: &T,
    identifier: Option<String>,
    client_context: &ClientContext,
    event_type: AccountEventType,
) -> AuthServiceResult<()>
where
    T: AppStateInterface,
{
    let event_log_entries = match auth_module
        .auth_repo()
        .account_event_log_by_ip_and_event_type_count(
            client_context.ip,
            event_type.clone(),
            attempt_interval_mins,
        )
        .await
    {
        Ok(val) => val,
        Err(e) => {
            auth_module
                .auth_repo()
                .insert_account_event_log(
                    None,
                    identifier,
                    event_type,
                    AccountEventStatus::Error,
                    Some(client_context.ip),
                    client_context.user_agent.clone(),
                    Some(json!({
                        "error": e.to_string()
                    })),
                )
                .await?;
            return Err(AuthServiceError::TooManyAttempts(attempt_interval_mins));
        }
    };

    if event_log_entries >= max_attempts {
        auth_module
            .auth_repo()
            .insert_account_event_log(
                None,
                identifier,
                event_type,
                AccountEventStatus::Blocked,
                Some(client_context.ip),
                client_context.user_agent.clone(),
                Some(json!({
                    "error":
                        AuthServiceError::TooManyAttempts(attempt_interval_mins).to_string()
                })),
            )
            .await?;
        return Err(AuthServiceError::TooManyAttempts(attempt_interval_mins));
    }
    Ok(())
}

fn gen_exp(expiration_mins: u64) -> AuthServiceResult<usize> {
    (Utc::now()
        + Duration::minutes(expiration_mins.try_into().map_err(|_| {
            AuthServiceError::Token(
                "refresh_token_expiration_mins can not be converted to i64".to_string(),
            )
        })?))
    .timestamp()
    .try_into()
    .map_err(|_| AuthServiceError::Token("exp can not be converted to usize".to_string()))
}

#[expect(clippy::too_many_arguments)]
fn gen_jwt(
    sub: Uuid,
    iss: String,
    aud: String,
    exp: usize,
    loc: String,
    tz: Tz,
    active_tenant_id: Option<Uuid>,
    keys: &crate::common::config::AuthConfig,
    family_id: Option<Uuid>,
    mfa: Option<i32>,
) -> AuthServiceResult<(String, Claims)> {
    let now = Utc::now().timestamp() as usize;
    let nbf = now;

    let claims = Claims::new(
        sub,
        exp,
        now,
        nbf,
        iss,
        aud,
        Uuid::now_v7(),
        loc,
        tz,
        family_id,
        active_tenant_id,
    )
    .with_mfa(mfa.is_some())
    .with_mfa_epoch(mfa.unwrap_or(0));

    Ok((
        claims.to_token(keys).map_err(AuthServiceError::Token)?,
        claims,
    ))
}

/// A hash of a random password with the parameters of
/// [`generate_password_hash`], checked when the address is unknown.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$Zb0Rkw6Xp1ODsi1nAAQ+9Ln9XmrNOyPBOI2lWTIRYuQ";

/// Checks a password against a stored hash on the blocking pool: Argon2
/// takes tens of milliseconds of CPU, which must not hold an async worker.
pub(crate) async fn verify_password(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await
    .unwrap_or(false)
}

/// [`generate_password_hash`] on the blocking pool.
pub(crate) async fn generate_password_hash_blocking(password: String) -> AuthServiceResult<String> {
    tokio::task::spawn_blocking(move || generate_password_hash(password.as_bytes()))
        .await
        .map_err(|e| AuthServiceError::Hash(e.to_string()))?
}

pub(crate) fn generate_password_hash(password: &[u8]) -> AuthServiceResult<String> {
    Argon2::default()
        .hash_password(password)
        .map(|hash| hash.to_string())
        .map_err(|e| AuthServiceError::Hash(e.to_string()))
}

async fn send_email_verification<T>(
    auth_module: &T,
    user: &User,
    email_verification: EmailVerification,
) -> AuthServiceResult<()>
where
    T: AppStateInterface,
{
    let handlebars = Handlebars::new();
    let hostname = auth_module.config().server().public_base_url().to_owned();
    let verification_uuid = email_verification.id;
    let verification_link = format!("https://{hostname}/email_megerosites/{verification_uuid}");
    let email = Message::builder()
        .from(Mailbox::new(
            Some(auth_module.config().mail().default_from_name().to_owned()),
            auth_module
                .config()
                .mail()
                .default_from()
                .parse()
                .map_err(|e: AddressError| AuthServiceError::MailTransport(e.to_string()))?,
        ))
        .to(Mailbox::new(
            None,
            user.email
                .parse()
                .map_err(|e: AddressError| AuthServiceError::MailTransport(e.to_string()))?,
        ))
        .subject(tr("Kérlek, erősítsd meg az e-mail címedet!"))
        .header(ContentType::TEXT_HTML)
        .body(
            handlebars
                .render_template(
                    &format!(
                        r##"
                <p style="font-weight: bold; margin-bottom: 25px;">
                    {greeting}
                </p>
                <p>
                    {instruction}<br>
                    <a href="{{{{verification_link}}}}">{{{{verification_link}}}}</a>
                </p>
                "##,
                        greeting = tr("Kedves {{last_name}} {{first_name}}!"),
                        instruction = tr(
                            "Kérlek a következő hivatkozásra kattintva erősítsd meg az e-mail címedet!"
                        ),
                    ),
                    &json!({
                        "last_name": user.last_name,
                        "first_name": user.first_name,
                        "verification_link": verification_link,
                    }),
                )
                .map_err(|e| AuthServiceError::MailTransport(e.to_string()))?,
        )
        .map_err(|e| AuthServiceError::MailTransport(e.to_string()))?;

    match auth_module.send(email).await {
        Ok(_) => Ok(()),
        Err(e) => Err(AuthServiceError::MailTransport(e.to_string())),
    }
}

async fn send_forgotten_password_email<T>(
    auth_module: &T,
    user: &User,
    forgotten_password: ForgottenPassword,
) -> AuthServiceResult<()>
where
    T: AppStateInterface,
{
    let handlebars = Handlebars::new();
    let hostname = auth_module.config().server().public_base_url().to_owned();
    let forgotten_password_uuid = forgotten_password.id;
    let forgotten_password_link =
        format!("https://{hostname}/elfelejtett_jelszo/{forgotten_password_uuid}");
    let email = Message::builder()
            .from(Mailbox::new(
                Some(auth_module.config().mail().default_from_name().to_owned()),
                auth_module
                    .config()
                    .mail()
                    .default_from()
                    .parse()
                    .map_err(|e: AddressError| AuthServiceError::MailTransport(e.to_string()))?,
            ))
            .to(Mailbox::new(
                None,
                user
                    .email
                    .parse()
                    .map_err(|e: AddressError| AuthServiceError::MailTransport(e.to_string()))?,
            ))
            .subject(tr("Elfelejtett jelszó"))
            .header(ContentType::TEXT_HTML)
            .body(
                handlebars
                    .render_template(
                        &format!(
                            r##"
                <p style="font-weight: bold; margin-bottom: 25px;">
                    {greeting}
                </p>
                <p>
                    {instruction}<br>
                    {warning}<br>
                    <a href="{{{{forgotten_password_link}}}}">{{{{forgotten_password_link}}}}</a>
                </p>
                "##,
                            greeting = tr("Kedves {{last_name}} {{first_name}}!"),
                            instruction = tr(
                                "A következő hivatkozásra kattintva megváltoztathatod a fiókodhoz tartozó jelszavadat."
                            ),
                            warning = tr(
                                "Ha nem te kérted a jelszó emlékeztető e-mail-t, ne használd a hivatkozást és értesítd a rendszergazdát a következő e-mail címen: {{admin_email}}!"
                            ),
                        ),
                        &json!({
                            "last_name": user.last_name,
                            "first_name": user.first_name,
                            "forgotten_password_link": forgotten_password_link,
                            "admin_email": auth_module
                            .config()
                            .mail()
                            .default_notification_email()
                        }),
                    )
                    .map_err(|e| AuthServiceError::MailTransport(e.to_string()))?,
            )
            .map_err(|e| AuthServiceError::MailTransport(e.to_string()))?;

    match auth_module.send(email).await {
        Ok(_) => Ok(()),
        Err(e) => Err(AuthServiceError::MailTransport(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_password_hash() {
        let hash = generate_password_hash("correctpassword".as_bytes()).unwrap();
        let hash = PasswordHash::new(&hash).unwrap();
        assert!(
            Argon2::default()
                .verify_password("correctpassword".as_bytes(), &hash)
                .is_ok()
        )
    }

    /// The hash parameters (docs/security.md): Argon2id, 19 MiB, 2 passes,
    /// 1 lane, the OWASP minimum. A dependency update that lowers them
    /// fails here.
    #[test]
    fn password_hashes_use_argon2id_with_the_owasp_parameters() {
        let hash = generate_password_hash(b"correctpassword").unwrap();
        assert!(
            hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{hash}"
        );
    }

    #[test]
    fn the_dummy_hash_parses_and_refuses() {
        let hash = PasswordHash::new(DUMMY_HASH).unwrap();
        assert!(Argon2::default().verify_password(b"x", &hash).is_err());
    }
}
