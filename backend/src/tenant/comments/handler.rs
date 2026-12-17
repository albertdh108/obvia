/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
use crate::common::extractors::{ClientContext, UserInput};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::comments::dto::{CommentUserInput, CommentUserInputHelper};
use crate::tenant::comments::service::CommentService;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;
use tracing::instrument;

#[utoipa::path(
    post, path = "/api/comments/post", tag = "Comments",
    summary = "Post a comment",
    request_body = CommentUserInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Comment created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::comments::model::Comment>),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(name = "obvia::tenant::comments::handler::post", skip(app_state))]
pub async fn post<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(checker): axum::Extension<crate::access::check::Checker>,
    UserInput(user_input, _): UserInput<CommentUserInput, CommentUserInputHelper>,
) -> HandlerResult {
    // A comment needs view on the module of its record.
    let resource = map_handler_err(user_input.commentable_type.as_str(), app_state.clone()).await?;
    crate::access::check::require_view_of(&checker, &claims, resource).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.post(&user_input).await, app_state.clone()).await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::CREATED)
            .data(result)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[utoipa::path(
    delete, path = "/api/comments/delete", tag = "Comments",
    summary = "Delete a comment",
    params(("uuid" = uuid::Uuid, Query, description = "Comment ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Comment deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Comment not found")
    )
)]
#[instrument(name = "obvia::tenant::comments::handler::delete", skip(app_state))]
pub async fn delete<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    axum::Extension(checker): axum::Extension<crate::access::check::Checker>,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    // View on the module of its record, and its author or users.administer.
    if let Some(tenant) = claims.active_tenant() {
        let meta = map_handler_err(
            async {
                app_state
                    .comments_repo(tenant)?
                    .get_meta(payload.uuid)
                    .await
            }
            .await
            .map_err(crate::tenant::accounting_error::AccountingServiceError::Repository),
            app_state.clone(),
        )
        .await?;
        if let Some((resource, author)) = meta {
            let access =
                crate::access::check::require_view_of(&checker, &claims, &resource).await?;
            if author != Some(claims.sub())
                && !access.allows(
                    crate::access::Module::Users,
                    crate::access::Action::Administer,
                )
            {
                return Err(crate::access::check::Refusal::Missing(
                    crate::access::Permission::Grant(
                        crate::access::Module::Users,
                        crate::access::Action::Administer,
                    ),
                )
                .into());
            }
        }
    }
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(service.delete(payload.uuid).await, app_state.clone()).await?;
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(SimpleMessageResponse::new(
                "A megjegyzés törlése sikeresen megtörtént",
            ))
            .build(),
        app_state,
    )
    .await?
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::handler::tests::{
        extract_json_response, generate_expired_jwt, generate_jwt_with_invalid_signature,
        generate_valid_jwt,
    };
    use crate::common::tests::MockAppState;
    use crate::{
        common::config::tests::test_app_config_builder,
        tenant::comments::{self, model::Comment, repository::MockCommentsRepository},
    };
    use axum::body::Body;
    use axum::{Router, http::Request};
    use chrono::Utc;
    use mockall::predicate::eq;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use tower::ServiceExt;
    use uuid::Uuid;

    #[tokio::test]
    async fn test_post_success() {
        let active_tenant_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let comment_id = Uuid::now_v7();
        let commentable_id = Uuid::now_v7();
        let created_by_id = Uuid::now_v7();
        let utc_now = Utc::now();

        let user_input_helper = CommentUserInputHelper {
            id: None,
            commentable_type: "worksheets".to_string(),
            commentable_id: commentable_id.to_string(),
            comment: "Test comment".to_string(),
        };
        let user_input = CommentUserInput::try_from(user_input_helper.clone()).unwrap();
        let comment = Comment {
            id: comment_id,
            commentable_type: "worksheets".to_string(),
            commentable_id,
            comment: "Test comment".to_string(),
            created_by_id,
            created_at: utc_now,
            updated_at: utc_now,
            deleted_at: None,
        };

        let mut repo = MockCommentsRepository::new();
        repo.expect_post()
            .times(1)
            .withf({
                let user_input_expected = user_input.clone();
                move |user_input, user_id_inner| {
                    user_input.commentable_type == user_input_expected.commentable_type
                        && user_input.commentable_id == user_input_expected.commentable_id
                        && user_input.comment == user_input_expected.comment
                        && user_id == *user_id_inner
                }
            })
            .returning({
                let comment = comment.clone();
                move |_, _| Ok(comment.clone())
            });

        let mut app_state = MockAppState::new();
        let repo = Arc::new(repo);
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_comments_repo()
            .with(eq(active_tenant_id))
            .times(1)
            .returning(move |_| Ok(repo.clone()));
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let payload = serde_json::to_string(&user_input_helper).unwrap();
        let request = Request::builder()
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    generate_valid_jwt(Some(user_id), Some(active_tenant_id))
                ),
            )
            .header("Content-Type", "application/json")
            .method("POST")
            .uri("/api/comments/post")
            .body(Body::from(payload))
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "meta": null,
            "data": comment
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_post_invalid_user_input() {
        let active_tenant_id = Uuid::now_v7();
        let commentable_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        let user_input_helper = CommentUserInputHelper {
            id: None,
            commentable_type: "worksheets".to_string(),
            commentable_id: commentable_id.to_string(),
            comment: "".to_string(),
        };

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let payload = serde_json::to_string(&user_input_helper).unwrap();
        let request = Request::builder()
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    generate_valid_jwt(Some(user_id), Some(active_tenant_id))
                ),
            )
            .header("Content-Type", "application/json")
            .method("POST")
            .uri("/api/comments/post")
            .body(Body::from(payload))
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let user_input_error = CommentUserInput::try_from(user_input_helper).unwrap_err();

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "error": {
                "message": "Kérjük ellenőrizze a hibás mezőket!",
                "fields": user_input_error
            }
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_post_unauthorized_expired() {
        let commentable_id = Uuid::now_v7();

        let user_input_helper = CommentUserInputHelper {
            id: None,
            commentable_type: "worksheets".to_string(),
            commentable_id: commentable_id.to_string(),
            comment: "Test comment".to_string(),
        };

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let payload = serde_json::to_string(&user_input_helper).unwrap();
        let request = Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_expired_jwt()),
            )
            .header("Content-Type", "application/json")
            .method("POST")
            .uri("/api/comments/post")
            .body(Body::from(payload))
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "error": {
                "message": "Hozzáférés megtagadva!"
            }
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_post_unauthorized_invalid_signature() {
        let commentable_id = Uuid::now_v7();

        let user_input_helper = CommentUserInputHelper {
            id: None,
            commentable_type: "worksheets".to_string(),
            commentable_id: commentable_id.to_string(),
            comment: "Test comment".to_string(),
        };

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let payload = serde_json::to_string(&user_input_helper).unwrap();
        let request = Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_jwt_with_invalid_signature()),
            )
            .header("Content-Type", "application/json")
            .method("POST")
            .uri("/api/comments/post")
            .body(Body::from(payload))
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "error": {
                "message": "Hozzáférés megtagadva!"
            }
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_post_unauthorized_missing() {
        let commentable_id = Uuid::now_v7();
        let user_input_helper = CommentUserInputHelper {
            id: None,
            commentable_type: "worksheets".to_string(),
            commentable_id: commentable_id.to_string(),
            comment: "Test comment".to_string(),
        };

        let app_state = MockAppState::new();
        let payload = serde_json::to_string(&user_input_helper).unwrap();
        let request = Request::builder()
            .header("Content-Type", "application/json")
            .method("POST")
            .uri("/api/comments/post")
            .body(Body::from(payload))
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({});

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_delete_success() {
        let active_tenant_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let comment_id = Uuid::now_v7();
        let mut repo = MockCommentsRepository::new();

        repo.expect_get_meta()
            .with(eq(comment_id))
            .returning(|_| Ok(Some(("worksheets".to_string(), None))));
        repo.expect_delete_by_id()
            .times(1)
            .with(eq(comment_id))
            .returning(move |_| Ok(()));

        let mut app_state = MockAppState::new();
        let repo = Arc::new(repo);
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_comments_repo()
            .with(eq(active_tenant_id))
            .times(2)
            .returning(move |_| Ok(repo.clone()));
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let request = Request::builder()
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    generate_valid_jwt(Some(user_id), Some(active_tenant_id))
                ),
            )
            .header("Content-Type", "application/json")
            .method("DELETE")
            .uri(format!("/api/comments/delete?uuid={comment_id}"))
            .body("".to_string())
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "meta": null,
            "data": {"message": "A megjegyzés törlése sikeresen megtörtént"}
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_delete_invalid_user_input() {
        let active_tenant_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let request = Request::builder()
            .header(
                "Authorization",
                format!(
                    "Bearer {}",
                    generate_valid_jwt(Some(user_id), Some(active_tenant_id))
                ),
            )
            .header("Content-Type", "application/json")
            .method("DELETE")
            .uri("/api/comments/delete?uuid=invalid_user_input")
            .body("".to_string())
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({});

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_delete_unauthorized_expired() {
        let comment_id = Uuid::now_v7();

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let request = Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_expired_jwt()),
            )
            .header("Content-Type", "application/json")
            .method("DELETE")
            .uri(format!("/api/comments/delete?uuid={comment_id}"))
            .body("".to_string())
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "error": {
                "message": "Hozzáférés megtagadva!"
            }
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_delete_unauthorized_invalid_signature() {
        let comment_id = Uuid::now_v7();

        let mut app_state = MockAppState::new();
        let test_config = test_app_config_builder().build().unwrap();
        app_state
            .expect_config()
            .times(1)
            .return_const(test_config.clone());
        let request = Request::builder()
            .header(
                "Authorization",
                format!("Bearer {}", generate_jwt_with_invalid_signature()),
            )
            .header("Content-Type", "application/json")
            .method("DELETE")
            .uri(format!("/api/comments/delete?uuid={comment_id}"))
            .body("".to_string())
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({
            "error": {
                "message": "Hozzáférés megtagadva!"
            }
        });

        assert_eq!(response_body, expected_body);
    }

    #[tokio::test]
    async fn test_delete_unauthorized_missing() {
        let comment_id = Uuid::now_v7();

        let app_state = MockAppState::new();
        let request = Request::builder()
            .header("Content-Type", "application/json")
            .method("DELETE")
            .uri(format!("/api/comments/delete?uuid={comment_id}"))
            .body("".to_string())
            .unwrap();

        let app = Router::new().nest(
            "/api",
            Router::new().merge(comments::routes::routes(Arc::new(app_state))),
        );

        let response = app.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response_body = extract_json_response(response).await;
        let expected_body = json!({});

        assert_eq!(response_body, expected_body);
    }
}
