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

//! Responses shared by the quote and invoice handlers.

use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SuccessResponseBuilder};
use crate::common::handler::{HandlerResult, map_handler_err};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use serde::Serialize;
use std::sync::Arc;

pub async fn respond<A: AppStateInterface, D: Serialize + Send + Sync>(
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

/// A PDF shown in the browser, with its file name.
pub fn pdf_response(pdf: Vec<u8>, file_name: &str) -> HandlerResult {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    let safe: String = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    if let Ok(value) = HeaderValue::from_str(&format!(r#"inline; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, pdf).into_response())
}
