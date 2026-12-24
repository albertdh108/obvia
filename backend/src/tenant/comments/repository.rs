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

use crate::common::error::RepositoryResult;
use crate::tenant::comments::dto::CommentUserInput;
use crate::tenant::comments::model::Comment;
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait CommentsRepository: Send + Sync {
    async fn post(
        &self,
        comment_user_input: &CommentUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Comment>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
    /// The type of the record a comment belongs to and its author, for the
    /// access check (docs/access-control.md); `None` when there is none.
    async fn get_meta(&self, id: Uuid) -> RepositoryResult<Option<(String, Option<Uuid>)>>;
}

#[async_trait]
impl CommentsRepository for PgPool {
    async fn post(
        &self,
        comment_user_input: &CommentUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Comment> {
        Ok(sqlx::query_as::<_, Comment>(
            r#"
            INSERT INTO comments (
                id,
                commentable_type,
                commentable_id,
                comment,
                created_by_id
            ) VALUES (
                $1,
                $2,
                $3,
                $4,
                $5
            ) RETURNING *
        "#,
        )
        .bind(Uuid::now_v7())
        .bind(comment_user_input.commentable_type.as_str()?)
        .bind(comment_user_input.commentable_id.as_uuid()?)
        .bind(comment_user_input.comment.as_str()?)
        .bind(sub)
        .fetch_one(self)
        .await?)
    }
    async fn get_meta(&self, id: Uuid) -> RepositoryResult<Option<(String, Option<Uuid>)>> {
        Ok(sqlx::query_as(
            "SELECT commentable_type, created_by_id FROM comments
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(self)
        .await?)
    }
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        sqlx::query(
            r#"
            UPDATE comments
            SET deleted_at = NOW()
            WHERE id = $1
                AND deleted_at IS NULL
            "#,
        )
        .bind(id)
        .execute(self)
        .await?;

        Ok(())
    }
}
