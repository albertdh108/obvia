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

//! The answer `202 approval_required` in the OpenAPI document of version 1:
//! added to every write the policy can name, so a client knows the answer
//! exists (an additive change: a new response). The schema of the approval
//! is `ApprovalStatus` (added to the components), the answer of
//! `approvals/get`, which version 1 has whenever this crate is built.

use crate::operations::OPERATIONS;
use utoipa::openapi::path::Operation as PathOperation;
use utoipa::openapi::schema::{ObjectBuilder, Ref, Type};
use utoipa::openapi::{ContentBuilder, HeaderBuilder, OpenApi, RefOr, ResponseBuilder};

const DESCRIPTION: &str = "Not run: the company's policy needs a person's approval first \
    (docs/approvals.md). `data.approval` is the stored request; follow its status at the \
    Location (`/api/v1/approvals/get?uuid=...`) or with the webhook event approval.decided. \
    The same Idempotency-Key returns the same approval.";

fn response() -> utoipa::openapi::Response {
    let data = ObjectBuilder::new()
        .schema_type(Type::Object)
        .property(
            "code",
            ObjectBuilder::new()
                .schema_type(Type::String)
                .enum_values(Some(["approval_required"])),
        )
        .required("code")
        .property("message", ObjectBuilder::new().schema_type(Type::String))
        .required("message")
        .property("approval", Ref::from_schema_name("ApprovalStatus"))
        .required("approval");
    let body = ObjectBuilder::new()
        .schema_type(Type::Object)
        .property("data", data)
        .required("data");
    ResponseBuilder::new()
        .description(DESCRIPTION)
        .content(
            "application/json",
            ContentBuilder::new().schema(Some(body)).build(),
        )
        .header(
            "Location",
            HeaderBuilder::new()
                .schema(Some(ObjectBuilder::new().schema_type(Type::String)))
                .description(Some("The status of the request"))
                .build(),
        )
        .build()
}

fn add(operation: &mut Option<PathOperation>) {
    if let Some(op) = operation {
        op.responses
            .responses
            .insert("202".into(), RefOr::T(response()));
    }
}

/// Adds the `202` answer to the writes of the document of version 1.
pub fn extend(doc: &mut OpenApi) {
    use utoipa::PartialSchema;
    doc.components
        .get_or_insert_with(Default::default)
        .schemas
        .insert(
            "ApprovalStatus".into(),
            crate::model::ApprovalStatus::schema(),
        );
    for op in OPERATIONS {
        let Some(item) = doc.paths.paths.get_mut(&format!("/api/v1{}", op.path)) else {
            continue;
        };
        match op.method {
            "POST" => add(&mut item.post),
            "PUT" => add(&mut item.put),
            _ => {}
        }
    }
}
