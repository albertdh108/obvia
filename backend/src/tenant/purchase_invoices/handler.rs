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
use crate::common::dto::{SimpleMessageResponse, SuccessResponseBuilder, UuidParam};
use crate::common::extractors::{ClientContext, UserInput, ValidJson};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::query_parser::{CommonRawQuery, ResourceQuery};
use crate::common::service::BaseService;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::invoicing_settings::dto::UUID_INVALID;
use crate::tenant::purchase_invoices::dto::{
    AttachmentUploadForm, CreditInput, PurchaseInvoiceInput, PurchaseInvoiceInputHelper,
};
use crate::tenant::purchase_invoices::repository::AttachmentUpload;
use crate::tenant::purchase_invoices::service::{ATTACHMENT_TOO_LARGE, PurchaseInvoicesService};
use crate::tenant::sales::document::VersionInput;
use crate::tenant::sales::handler::respond;
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::query::{PurchaseInvoiceFilterBy, PurchaseInvoiceOrderBy};
use axum::extract::{Multipart, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;

use std::str::FromStr;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

pub const PURCHASE_INVOICE_DELETED: &str = "A beszerzési számla törlése sikeresen megtörtént";
pub const ATTACHMENT_DELETED: &str = "A melléklet törölve";
pub const UPLOAD_INVALID: &str = "Hibás feltöltés";

#[utoipa::path(
    get, path = "/api/purchase_invoices/get", tag = "Purchases",
    summary = "Get a purchase invoice or credit note with its lines, totals and attachments",
    params(("uuid" = uuid::Uuid, Query, description = "Purchase invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Purchase invoice", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::get",
    skip(app_state)
)]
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
    get, path = "/api/purchase_invoices/list", tag = "Purchases",
    summary = "List purchase invoices and credit notes",
    description = "Filter on kind (invoice or credit_note), supplier_id, supplier_name, supplier_number, status, display_number or invoice_date; order on invoice_date, display_number, supplier_name, supplier_number, status, due_date, total or created_at.",
    params(("q" = Option<String>, Query, description = "Optional filtering, ordering, and paging expression")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Page of purchase invoices", body = crate::common::dto::SuccessResponse<crate::common::dto::PaginatorMeta, Vec<crate::tenant::purchase_invoices::model::PurchaseInvoiceResolved>>),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::list",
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
        ResourceQuery::<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>::from_str(payload.q()),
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
    post, path = "/api/purchase_invoices/create", tag = "Purchases",
    summary = "Create a draft purchase invoice",
    request_body = PurchaseInvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Invalid input")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::create",
    skip(app_state)
)]
pub async fn create<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<PurchaseInvoiceInput, PurchaseInvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.create(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

#[utoipa::path(
    put, path = "/api/purchase_invoices/update", tag = "Purchases",
    summary = "Update a draft purchase invoice or credit note; its lines are replaced",
    request_body = PurchaseInvoiceInputHelper,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft updated", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Invalid input or not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::update",
    skip(app_state)
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<PurchaseInvoiceInput, PurchaseInvoiceInputHelper>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.update(&input).await, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    delete, path = "/api/purchase_invoices/delete", tag = "Purchases",
    summary = "Delete a draft purchase invoice or credit note with its attachments",
    params(("uuid" = uuid::Uuid, Query, description = "Purchase invoice ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Draft deleted", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 422, description = "Not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::delete",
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
        SimpleMessageResponse::new(PURCHASE_INVOICE_DELETED),
    )
    .await
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/finalize", tag = "Purchases",
    summary = "Make a draft purchase invoice or credit note final",
    description = "In one transaction: the next number of the year (journal code/year/number), a copy of the supplier, the totals and the posted journal entry in the purchase journal. Only if updated_at still equals the one sent. A final document never changes.",
    request_body = VersionInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Final", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The draft changed after it was read; reload it"),
        (status = 422, description = "Already final, no lines, zero total, incomplete settings, no open fiscal year, unusable account or tax, credit exceeds the invoice, date before the last final one")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::finalize",
    skip(app_state)
)]
pub async fn finalize<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<VersionInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.finalize(&payload).await, app_state.clone()).await?;
    // The price differences of a bill linked to a purchase order (ADR 0017).
    crate::modules::hooks::after_purchase_bill(&app_state, &claims).await;
    respond(app_state, StatusCode::OK, result).await
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/credit", tag = "Purchases",
    summary = "Make a draft credit note with the lines of a final purchase invoice",
    description = "`supplier_number` is the number of the supplier's credit note (required).",
    request_body = CreditInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Draft credit note created", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::PurchaseInvoiceFull>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 409, description = "The supplier number was already entered for this supplier"),
        (status = 422, description = "Not a final invoice, or no supplier number")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::credit",
    skip(app_state)
)]
pub async fn credit<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(payload): ValidJson<CreditInput>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result = map_handler_err(service.credit(&payload).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

/// The invoice id and the file of an upload form.
async fn read_form(
    mut multipart: Multipart,
) -> Result<(Uuid, AttachmentUpload), AccountingServiceError> {
    let field_error = |field: &str, message: &str| {
        let mut fields = serde_json::Map::new();
        fields.insert(field.into(), message.into());
        AccountingServiceError::Fields(serde_json::Value::Object(fields))
    };
    let upload_error = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            field_error("file", ATTACHMENT_TOO_LARGE)
        } else {
            field_error("file", UPLOAD_INVALID)
        }
    };
    let mut id: Option<String> = None;
    let mut file: Option<AttachmentUpload> = None;
    while let Some(field) = multipart.next_field().await.map_err(upload_error)? {
        match field.name() {
            Some("purchase_invoice_id") => id = Some(field.text().await.map_err(upload_error)?),
            Some("file") => {
                let file_name = field.file_name().unwrap_or_default().to_string();
                let data = field.bytes().await.map_err(upload_error)?.to_vec();
                file = Some(AttachmentUpload {
                    file_name,
                    content_type: String::new(),
                    data,
                });
            }
            _ => {}
        }
    }
    let id = match id.as_deref().map(str::trim) {
        None | Some("") => return Err(field_error("purchase_invoice_id", REQUIRED)),
        Some(text) => text
            .parse::<Uuid>()
            .map_err(|_| field_error("purchase_invoice_id", UUID_INVALID))?,
    };
    let file = file.ok_or_else(|| field_error("file", REQUIRED))?;
    Ok((id, file))
}

#[utoipa::path(
    post, path = "/api/purchase_invoices/attachments/upload", tag = "Purchases",
    summary = "Attach a PDF, PNG or JPEG file (at most 10 MB) to a draft",
    description = "multipart/form-data with the fields `purchase_invoice_id` (text) and `file` (the file). The type is read from the file's content.",
    request_body(content = AttachmentUploadForm, content_type = "multipart/form-data"),
    security(("bearer_auth" = [])),
    responses(
        (status = 201, description = "Attached", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::tenant::purchase_invoices::model::AttachmentInfo>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Purchase invoice not found"),
        (status = 422, description = "No file, too large, not PDF/PNG/JPEG, or not a draft")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::upload_attachment",
    skip(app_state, multipart)
)]
pub async fn upload_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    multipart: Multipart,
) -> HandlerResult {
    let (id, file) = map_handler_err(read_form(multipart).await, app_state.clone()).await?;
    let service = BaseService::new(Some(&claims), app_state.clone());
    let result =
        map_handler_err(service.upload_attachment(id, file).await, app_state.clone()).await?;
    respond(app_state, StatusCode::CREATED, result).await
}

/// `Content-Disposition` for a file shown in the browser: an ASCII name and
/// the full name in UTF-8 (RFC 6266).
fn disposition(file_name: &str) -> Option<HeaderValue> {
    let ascii: String = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_. ".contains(*c))
        .collect();
    let encoded: String = file_name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    HeaderValue::from_str(&format!(
        r#"inline; filename="{ascii}"; filename*=UTF-8''{encoded}"#
    ))
    .ok()
}

#[utoipa::path(
    get, path = "/api/purchase_invoices/attachments/get", tag = "Purchases",
    summary = "The attached file itself",
    params(("uuid" = uuid::Uuid, Query, description = "Attachment ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The file, with its type (application/pdf, image/png or image/jpeg)", content_type = "application/octet-stream", headers(("Content-Disposition" = String))),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Attachment not found")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::get_attachment",
    skip(app_state)
)]
pub async fn get_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    let file = map_handler_err(service.get_attachment(payload.uuid).await, app_state).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&file.content_type)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(value) = disposition(&file.file_name) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok((StatusCode::OK, headers, file.data).into_response())
}

#[utoipa::path(
    delete, path = "/api/purchase_invoices/attachments/delete", tag = "Purchases",
    summary = "Remove an attachment of a draft",
    params(("uuid" = uuid::Uuid, Query, description = "Attachment ID")),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Removed", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, crate::common::dto::SimpleMessageResponse>),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Attachment not found"),
        (status = 422, description = "The purchase invoice is final")
    )
)]
#[instrument(
    name = "obvia::tenant::purchase_invoices::handler::delete_attachment",
    skip(app_state)
)]
pub async fn delete_attachment<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(payload): Query<UuidParam>,
) -> HandlerResult {
    let service = BaseService::new(Some(&claims), app_state.clone());
    map_handler_err(
        service.delete_attachment(payload.uuid).await,
        app_state.clone(),
    )
    .await?;
    respond(
        app_state,
        StatusCode::OK,
        SimpleMessageResponse::new(ATTACHMENT_DELETED),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::config::tests::test_app_config_builder;
    use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
    use crate::common::tests::MockAppState;
    use crate::tenant::accounts::model::tests::test_account;
    use crate::tenant::accounts::repository::MockAccountsRepository;
    use crate::tenant::invoices::repository::{CreditOutcome, FinalizeOutcome};
    use crate::tenant::invoicing_settings::model::tests::test_settings;
    use crate::tenant::invoicing_settings::repository::MockInvoicingSettingsRepository;
    use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
    use crate::tenant::purchase_invoices::model::tests::{test_purchase_invoice, test_supplier};
    use crate::tenant::purchase_invoices::model::{AttachmentFile, AttachmentInfo, SupplierFacts};
    use crate::tenant::purchase_invoices::repository::MockPurchaseInvoicesRepository;
    use crate::tenant::purchase_invoices::service::{
        ATTACHMENT_TYPE, NOT_A_SUPPLIER, PURCHASE_INVOICE_CHANGED, PURCHASE_SETTINGS_INCOMPLETE,
    };
    use crate::tenant::sales::document::ONLY_DRAFT;
    use crate::tenant::sales::repository::MockSalesRepository;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use tower::ServiceExt;

    fn app_state() -> MockAppState {
        let mut app_state = MockAppState::new();
        app_state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        app_state
    }

    fn bearer() -> String {
        format!("Bearer {}", generate_valid_jwt(None, Some(Uuid::now_v7())))
    }

    fn request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
        Request::builder()
            .header("Authorization", bearer())
            .header("Content-Type", "application/json")
            .method(method)
            .uri(uri)
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    fn app(app_state: MockAppState) -> Router {
        Router::new().nest(
            "/api",
            crate::tenant::purchase_invoices::routes::routes(Arc::new(app_state)),
        )
    }

    fn with_repo(state: &mut MockAppState, repo: MockPurchaseInvoicesRepository) {
        let repo = Arc::new(repo);
        state
            .expect_purchase_invoices_repo()
            .returning(move |_| Ok(repo.clone()));
    }

    /// Taxes `usable`, the accounts given, and the settings.
    fn with_lookups(
        state: &mut MockAppState,
        usable: Vec<Uuid>,
        accounts: Vec<crate::tenant::accounts::model::Account>,
    ) {
        let mut sales = MockSalesRepository::new();
        sales
            .expect_usable_taxes()
            .returning(move |_| Ok(usable.clone()));
        let sales = Arc::new(sales);
        state
            .expect_sales_repo()
            .returning(move |_| Ok(sales.clone()));
        let mut accounts_repo = MockAccountsRepository::new();
        accounts_repo
            .expect_get_by_ids()
            .returning(move |_| Ok(accounts.clone()));
        let accounts_repo = Arc::new(accounts_repo);
        state
            .expect_accounts_repo()
            .returning(move |_| Ok(accounts_repo.clone()));
        let mut settings = MockInvoicingSettingsRepository::new();
        settings.expect_get().returning(|| Ok(test_settings()));
        let settings = Arc::new(settings);
        state
            .expect_invoicing_settings_repo()
            .returning(move |_| Ok(settings.clone()));
        crate::countries::repository::tests::with_country(state, Some("BE"));
    }

    fn body(supplier_id: Uuid, tax_id: Uuid) -> serde_json::Value {
        json!({
            "supplier_id": supplier_id,
            "supplier_number": "F-2027-15",
            "invoice_date": "2027-01-15",
            "lines": [{
                "description": "Brake pads",
                "quantity": "2",
                "unit_price": "50",
                "tax_id": tax_id,
                "deductible_percent": "50",
            }],
        })
    }

    fn supplier_with(account_id: Uuid, vat_number: &str) -> SupplierFacts {
        SupplierFacts {
            expense_account_id: Some(account_id),
            vat_number: Some(vat_number.to_string()),
            payment_days: Some(14),
            ..test_supplier()
        }
    }

    #[tokio::test]
    async fn test_create_fills_in_due_date_account_and_reverse_charge() {
        let tax_id = Uuid::now_v7();
        let account = test_account("604000");
        let supplier = supplier_with(account.id, "NL123456789B01");
        let (supplier_id, account_id) = (supplier.id, account.id);
        let mut state = app_state();
        with_lookups(&mut state, vec![tax_id], vec![account]);
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_supplier()
            .returning(move |_| Ok(Some(supplier.clone())));
        repo.expect_insert_draft()
            .withf(move |draft, _| {
                draft.due_date == "2027-01-29".parse().unwrap()
                    && draft.reverse_charge
                    && draft.supplier_number == "F-2027-15"
                    && draft.lines[0].expense_account_id == account_id
                    && draft.lines[0].net == 100
                    && draft.lines[0].deductible_percent == 50
            })
            .times(1)
            .returning(|_, _| Ok(test_purchase_invoice("invoice", "draft")));
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/purchase_invoices/create",
                body(supplier_id, tax_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let json = extract_json_response(response).await;
        assert_eq!(json["data"]["total"], "121.00");
        assert_eq!(json["data"]["total_payable"], "121.00");
    }

    #[tokio::test]
    async fn test_create_refuses_a_contact_that_is_not_a_supplier() {
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_supplier().returning(|_| {
            Ok(Some(SupplierFacts {
                is_supplier: false,
                ..test_supplier()
            }))
        });
        repo.expect_insert_draft().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/purchase_invoices/create",
                body(Uuid::now_v7(), Uuid::now_v7()),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json = extract_json_response(response).await;
        assert_eq!(json["error"]["fields"]["supplier_id"], NOT_A_SUPPLIER);
    }

    #[tokio::test]
    async fn test_create_needs_a_usable_expense_account() {
        let tax_id = Uuid::now_v7();
        let mut account = test_account("604000");
        account.is_active = false;
        let supplier = supplier_with(account.id, "BE0123456749");
        let supplier_id = supplier.id;
        let mut state = app_state();
        with_lookups(&mut state, vec![tax_id], vec![account]);
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_supplier()
            .returning(move |_| Ok(Some(supplier.clone())));
        repo.expect_insert_draft().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/purchase_invoices/create",
                body(supplier_id, tax_id),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json = extract_json_response(response).await;
        assert_eq!(
            json["error"]["fields"]["line_errors"][0]["expense_account_id"],
            ACCOUNT_UNUSABLE
        );
    }

    #[tokio::test]
    async fn test_finalize_outcomes() {
        for (outcome, status, message) in [
            (
                FinalizeOutcome::Changed,
                StatusCode::CONFLICT,
                PURCHASE_INVOICE_CHANGED,
            ),
            (
                FinalizeOutcome::SettingsIncomplete,
                StatusCode::UNPROCESSABLE_ENTITY,
                PURCHASE_SETTINGS_INCOMPLETE,
            ),
        ] {
            let mut state = app_state();
            let mut repo = MockPurchaseInvoicesRepository::new();
            repo.expect_finalize()
                .returning(move |_, _, _| Ok(outcome.clone()));
            with_repo(&mut state, repo);
            let response = app(state)
                .oneshot(request(
                    "POST",
                    "/api/purchase_invoices/finalize",
                    json!({"id": Uuid::now_v7(), "updated_at": "2027-01-15T10:00:00Z"}),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), status);
            let json = extract_json_response(response).await;
            assert_eq!(json["error"]["message"], message);
        }
    }

    #[tokio::test]
    async fn test_credit_needs_the_supplier_number() {
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_credit().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/purchase_invoices/credit",
                json!({"id": Uuid::now_v7(), "supplier_number": " "}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        let credit_id = Uuid::now_v7();
        repo.expect_credit()
            .withf(|_, number, _, _| number == "CN-7")
            .returning(move |_, _, _, _| Ok(CreditOutcome::Created(credit_id)));
        repo.expect_get_full()
            .returning(|_| Ok(test_purchase_invoice("credit_note", "draft")));
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "POST",
                "/api/purchase_invoices/credit",
                json!({"id": Uuid::now_v7(), "supplier_number": "CN-7"}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    fn multipart(id: &str, file_name: &str, data: &[u8]) -> Request<Body> {
        let boundary = "XyZboundary";
        let mut body = Vec::new();
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"purchase_invoice_id\"\r\n\r\n{id}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        Request::builder()
            .header("Authorization", bearer())
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .method("POST")
            .uri("/api/purchase_invoices/attachments/upload")
            .body(Body::from(body))
            .unwrap()
    }

    fn info(invoice_id: Uuid) -> AttachmentInfo {
        AttachmentInfo {
            id: Uuid::now_v7(),
            purchase_invoice_id: invoice_id,
            file_name: "factuur.pdf".to_string(),
            content_type: "application/pdf".to_string(),
            size: 9,
            sha256: "0".repeat(64),
            created_at: *crate::common::TEST_TIME,
        }
    }

    #[tokio::test]
    async fn test_upload_reads_the_type_from_the_content() {
        let invoice_id = Uuid::now_v7();
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_purchase_invoice("invoice", "draft")));
        repo.expect_add_attachment()
            .withf(move |id, file, _| {
                *id == invoice_id
                    && file.content_type == "application/pdf"
                    && file.file_name == "factuur.pdf"
                    && file.data == b"%PDF-1.7\n"
            })
            .times(1)
            .returning(move |_, _, _| Ok(info(invoice_id)));
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(multipart(
                &invoice_id.to_string(),
                "factuur.pdf",
                b"%PDF-1.7\n",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let json = extract_json_response(response).await;
        assert_eq!(json["data"]["file_name"], "factuur.pdf");
    }

    #[tokio::test]
    async fn test_upload_refuses_other_files_and_final_invoices() {
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_add_attachment().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(multipart(
                &Uuid::now_v7().to_string(),
                "evil.pdf",
                b"<html></html>",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json = extract_json_response(response).await;
        assert_eq!(json["error"]["fields"]["file"], ATTACHMENT_TYPE);

        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_get_full()
            .returning(|_| Ok(test_purchase_invoice("invoice", "final")));
        repo.expect_add_attachment().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(multipart(&Uuid::now_v7().to_string(), "a.pdf", b"%PDF-1.4"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let json = extract_json_response(response).await;
        assert_eq!(json["error"]["message"], ONLY_DRAFT);
    }

    #[tokio::test]
    async fn test_get_attachment_returns_the_file() {
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_get_attachment().returning(|_| {
            Ok(AttachmentFile {
                purchase_invoice_id: Uuid::now_v7(),
                file_name: "fäctuur 1.pdf".to_string(),
                content_type: "application/pdf".to_string(),
                data: b"%PDF-1.7\n".to_vec(),
            })
        });
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "GET",
                &format!(
                    "/api/purchase_invoices/attachments/get?uuid={}",
                    Uuid::now_v7()
                ),
                json!({}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(
            response.headers()[header::CONTENT_DISPOSITION],
            "inline; filename=\"fctuur 1.pdf\"; filename*=UTF-8''f%C3%A4ctuur%201.pdf"
        );
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&bytes[..], b"%PDF-1.7\n");
    }

    #[tokio::test]
    async fn test_delete_attachment_of_a_final_invoice_is_refused() {
        let mut state = app_state();
        let mut repo = MockPurchaseInvoicesRepository::new();
        repo.expect_get_attachment().returning(|_| {
            Ok(AttachmentFile {
                purchase_invoice_id: Uuid::now_v7(),
                file_name: "a.pdf".to_string(),
                content_type: "application/pdf".to_string(),
                data: Vec::new(),
            })
        });
        repo.expect_get_full()
            .returning(|_| Ok(test_purchase_invoice("invoice", "final")));
        repo.expect_delete_attachment().never();
        with_repo(&mut state, repo);
        let response = app(state)
            .oneshot(request(
                "DELETE",
                &format!(
                    "/api/purchase_invoices/attachments/delete?uuid={}",
                    Uuid::now_v7()
                ),
                json!({}),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}
