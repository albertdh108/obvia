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

use axum::Router;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi, ToSchema};
use utoipa_swagger_ui::SwaggerUi;

#[derive(ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct PdfDocument(#[allow(dead_code)] Vec<u8>);

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::manager::auth::handler::login,
        crate::manager::auth::handler::refresh,
        crate::manager::auth::handler::logout,
        crate::manager::auth::handler::register,
        crate::manager::auth::handler::verify_email,
        crate::manager::auth::handler::resend_email_verification,
        crate::manager::auth::handler::forgotten_password,
        crate::manager::auth::handler::new_password,
        crate::manager::users::handler::get_claims,
        crate::access::handler::get,
        crate::modules::handler::list,
        crate::modules::handler::activate,
        crate::modules::handler::deactivate,
        crate::access::admin_handler::members_list,
        crate::access::admin_handler::member_roles,
        crate::access::admin_handler::member_suspend,
        crate::access::admin_handler::member_reactivate,
        crate::access::admin_handler::member_delete,
        crate::access::admin_handler::invitations_list,
        crate::access::admin_handler::invitation_create,
        crate::access::admin_handler::invitation_resend,
        crate::access::admin_handler::invitation_revoke,
        crate::access::admin_handler::invitation_accept,
        crate::access::admin_handler::invitation_preview,
        crate::access::admin_handler::invitation_register,
        crate::access::admin_handler::roles_list,
        crate::access::admin_handler::role_create,
        crate::access::admin_handler::role_update,
        crate::access::admin_handler::role_delete,
        crate::access::admin_handler::audit_list,
        crate::access::admin_handler::audit_export,
        crate::manager::two_factor::handler::status,
        crate::manager::two_factor::handler::setup,
        crate::manager::two_factor::handler::confirm,
        crate::manager::two_factor::handler::recovery_codes,
        crate::manager::two_factor::handler::disable,
        crate::manager::tenants::handler::create,
        crate::manager::tenants::handler::get,
        crate::manager::tenants::handler::get_resolved,
        crate::manager::tenants::handler::list,
        crate::manager::tenants::handler::activate,
        crate::manager::tenants::handler::delete,
        crate::tenant::accounts::handler::get,
        crate::tenant::accounts::handler::list,
        crate::tenant::accounts::handler::create,
        crate::tenant::accounts::handler::update,
        crate::tenant::accounts::handler::delete,
        crate::tenant::accounts::handler::select_list,
        crate::tenant::accounts::handler::load_template,
        crate::tenant::fiscal_years::handler::get,
        crate::tenant::fiscal_years::handler::list,
        crate::tenant::fiscal_years::handler::create,
        crate::tenant::fiscal_years::handler::update,
        crate::tenant::fiscal_years::handler::delete,
        crate::tenant::fiscal_years::handler::select_list,
        crate::tenant::journals::handler::get,
        crate::tenant::journals::handler::list,
        crate::tenant::journals::handler::create,
        crate::tenant::journals::handler::update,
        crate::tenant::journals::handler::delete,
        crate::tenant::journals::handler::create_defaults,
        crate::tenant::journals::handler::select_list,
        crate::tenant::invoicing_settings::handler::get,
        crate::tenant::invoicing_settings::handler::update,
        crate::tenant::vat_returns::handler::list,
        crate::tenant::vat_returns::handler::get,
        crate::tenant::vat_returns::handler::create,
        crate::tenant::vat_returns::handler::update,
        crate::tenant::vat_returns::handler::close,
        crate::tenant::vat_returns::handler::lines,
        crate::tenant::vat_returns::handler::without_grids,
        crate::tenant::vat_returns::handler::delete,
        crate::tenant::year_end::handler::preview,
        crate::tenant::year_end::handler::simulate,
        crate::tenant::year_end::handler::close,
        crate::tenant::opening_balances::handler::get,
        crate::tenant::opening_balances::handler::save,
        crate::tenant::opening_balances::handler::import,
        crate::tenant::opening_balances::handler::post,
        crate::tenant::opening_balances::handler::delete,
        crate::tenant::opening_balances::handler::open_items,
        crate::countries::handler::get_legal_mentions,
        crate::countries::handler::get_company,
        crate::countries::handler::get_countries,
        crate::countries::onboarding::get_status,
        crate::countries::onboarding::install,
        crate::countries::onboarding::confirm,
        crate::tenant::quotes::handler::get,
        crate::tenant::quotes::handler::list,
        crate::tenant::quotes::handler::create,
        crate::tenant::quotes::handler::update,
        crate::tenant::quotes::handler::delete,
        crate::tenant::quotes::handler::issue,
        crate::tenant::quotes::handler::set_status,
        crate::tenant::quotes::handler::to_invoice,
        crate::tenant::quotes::handler::print,
        crate::tenant::quotes::handler::send,
        crate::tenant::invoices::handler::get,
        crate::tenant::invoices::handler::list,
        crate::tenant::invoices::handler::create,
        crate::tenant::invoices::handler::update,
        crate::tenant::invoices::handler::delete,
        crate::tenant::invoices::handler::finalize,
        crate::tenant::invoices::handler::credit,
        crate::tenant::invoices::handler::print,
        crate::tenant::invoices::handler::send,
        crate::tenant::purchase_invoices::handler::get,
        crate::tenant::purchase_invoices::handler::list,
        crate::tenant::purchase_invoices::handler::create,
        crate::tenant::purchase_invoices::handler::update,
        crate::tenant::purchase_invoices::handler::delete,
        crate::tenant::purchase_invoices::handler::finalize,
        crate::tenant::purchase_invoices::handler::credit,
        crate::tenant::purchase_invoices::handler::upload_attachment,
        crate::tenant::purchase_invoices::handler::get_attachment,
        crate::tenant::purchase_invoices::handler::delete_attachment,
        crate::tenant::bank_statements::handler::get,
        crate::tenant::bank_statements::handler::list,
        crate::tenant::bank_statements::handler::import,
        crate::tenant::bank_statements::handler::delete,
        crate::tenant::bank_statements::handler::post,
        crate::tenant::bank_statements::handler::allocate,
        crate::tenant::bank_statements::handler::unallocate,
        crate::tenant::bank_statements::handler::accept_suggestion,
        crate::tenant::bank_statements::handler::open_documents,
        crate::tenant::journal_entries::handler::get,
        crate::tenant::journal_entries::handler::list,
        crate::tenant::journal_entries::handler::create,
        crate::tenant::journal_entries::handler::update,
        crate::tenant::journal_entries::handler::delete,
        crate::tenant::journal_entries::handler::post,
        crate::tenant::journal_entries::handler::reverse,
        crate::tenant::accounting_reports::handler::trial_balance,
        crate::tenant::accounting_reports::handler::general_ledger,
        crate::tenant::activity_feed::handler::list,
        crate::tenant::address::handler::select_list,
        crate::tenant::comments::handler::post,
        crate::tenant::comments::handler::delete,
        crate::tenant::customers::handler::get,
        crate::tenant::customers::handler::get_resolved,
        crate::tenant::customers::handler::get_full,
        crate::tenant::customers::handler::select_list,
        crate::tenant::customers::handler::list,
        crate::tenant::customers::handler::create,
        crate::tenant::customers::handler::update,
        crate::tenant::customers::handler::delete,
        crate::tenant::customers::handler::print,
        crate::tenant::handover_and_acceptance::handler::get_full,
        crate::tenant::handover_and_acceptance::handler::list,
        crate::tenant::handover_and_acceptance::handler::select_list,
        crate::tenant::handover_and_acceptance::handler::create,
        crate::tenant::handover_and_acceptance::handler::update,
        crate::tenant::handover_and_acceptance::handler::delete,
        crate::tenant::handover_and_acceptance::handler::print,
        crate::tenant::inventory::handler::get,
        crate::tenant::inventory::handler::get_resolved,
        crate::tenant::inventory::handler::list,
        crate::tenant::inventory::handler::select_list,
        crate::tenant::inventory::handler::create,
        crate::tenant::inventory::handler::update,
        crate::tenant::inventory::handler::delete,
        crate::tenant::inventory::handler::print,
        crate::tenant::inventory_movements::handler::get,
        crate::tenant::inventory_movements::handler::get_resolved,
        crate::tenant::inventory_movements::handler::list,
        crate::tenant::inventory_movements::handler::select_list,
        crate::tenant::inventory_movements::handler::create,
        crate::tenant::inventory_movements::handler::update,
        crate::tenant::inventory_movements::handler::delete,
        crate::tenant::inventory_movements::handler::print,
        crate::tenant::inventory_reservations::handler::get,
        crate::tenant::inventory_reservations::handler::get_resolved,
        crate::tenant::inventory_reservations::handler::list,
        crate::tenant::inventory_reservations::handler::select_list,
        crate::tenant::inventory_reservations::handler::create,
        crate::tenant::inventory_reservations::handler::update,
        crate::tenant::inventory_reservations::handler::delete,
        crate::tenant::inventory_reservations::handler::print,
        crate::tenant::owner_profile::handler::get_full,
        crate::tenant::owner_profile::handler::update,
        crate::tenant::products::handler::get,
        crate::tenant::products::handler::get_resolved,
        crate::tenant::products::handler::list,
        crate::tenant::products::handler::select_list,
        crate::tenant::products::handler::create,
        crate::tenant::products::handler::update,
        crate::tenant::products::handler::delete,
        crate::tenant::products::handler::print,
        crate::tenant::services::handler::get,
        crate::tenant::services::handler::get_resolved,
        crate::tenant::services::handler::list,
        crate::tenant::services::handler::select_list,
        crate::tenant::services::handler::create,
        crate::tenant::services::handler::update,
        crate::tenant::services::handler::delete,
        crate::tenant::services::handler::print,
        crate::tenant::tasks::handler::get,
        crate::tenant::tasks::handler::get_resolved,
        crate::tenant::tasks::handler::list,
        crate::tenant::tasks::handler::select_list,
        crate::tenant::tasks::handler::create,
        crate::tenant::tasks::handler::update,
        crate::tenant::tasks::handler::delete,
        crate::tenant::tasks::handler::print,
        crate::tenant::taxes::handler::get,
        crate::tenant::taxes::handler::get_resolved,
        crate::tenant::taxes::handler::list,
        crate::tenant::taxes::handler::select_list,
        crate::tenant::taxes::handler::create,
        crate::tenant::taxes::handler::update,
        crate::tenant::taxes::handler::delete,
        crate::tenant::taxes::handler::print,
        crate::tenant::warehouses::handler::get,
        crate::tenant::warehouses::handler::get_resolved,
        crate::tenant::warehouses::handler::list,
        crate::tenant::warehouses::handler::create,
        crate::tenant::warehouses::handler::update,
        crate::tenant::warehouses::handler::delete,
        crate::tenant::warehouses::handler::print,
        crate::tenant::worksheets::handler::get,
        crate::tenant::worksheets::handler::get_resolved,
        crate::tenant::worksheets::handler::list,
        crate::tenant::worksheets::handler::select_list,
        crate::tenant::worksheets::handler::create,
        crate::tenant::worksheets::handler::update,
        crate::tenant::worksheets::handler::delete,
        crate::tenant::worksheets::handler::print,
        crate::data_export::handler::list,
        crate::data_export::handler::start,
        crate::data_export::handler::download
    ),
    modifiers(&BearerSecurity, &UniqueOperationIds),
    tags(
        (name = "Authentication", description = "Public registration, login, and token operations"),
        (name = "Users", description = "Authenticated user and two-factor authentication operations"),
        (name = "Tenants", description = "Tenant management operations"),
        (name = "Modules", description = "Apps: the modules of the server and which ones a company uses"),
        (name = "Accounting", description = "Double-entry bookkeeping: accounts, fiscal years, journals, entries and reports"),
        (name = "Activity Feed", description = "Tenant activity feed operations"),
        (name = "Addresses", description = "Address selection operations"),
        (name = "Comments", description = "Comment operations"),
        (name = "Data export", description = "The full data export of a company (docs/data-export.md)"),
        (name = "Customers", description = "Customer operations for the active tenant in the bearer token"),
        (name = "Handover and Acceptance", description = "Handover and acceptance records"),
        (name = "Inventory", description = "Inventory operations"),
        (name = "Inventory Movements", description = "Inventory movement operations"),
        (name = "Inventory Reservations", description = "Inventory reservation operations"),
        (name = "Owner Profile", description = "Tenant owner profile operations"),
        (name = "Follow-up", description = "Payment follow-up of overdue customer invoices"),
        (name = "Peppol", description = "E-invoicing over the Peppol network through a provider"),
        (name = "Products", description = "Product operations"),
        (name = "Services", description = "Service operations"),
        (name = "Tasks", description = "Task operations"),
        (name = "Taxes", description = "Tax operations"),
        (name = "Warehouses", description = "Warehouse operations"),
        (name = "Worksheets", description = "Worksheet operations")
    )
)]
pub struct ApiDoc;

struct BearerSecurity;

struct UniqueOperationIds;

impl Modify for UniqueOperationIds {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for (path, path_item) in &mut openapi.paths.paths {
            let encoded_path = path.bytes().fold(String::new(), |mut encoded, byte| {
                if byte.is_ascii_alphanumeric() {
                    encoded.push(char::from(byte));
                } else {
                    use std::fmt::Write;
                    write!(encoded, "_{byte:02x}").expect("writing to a string cannot fail");
                }
                encoded
            });
            for (method, operation) in [
                ("get", &mut path_item.get),
                ("put", &mut path_item.put),
                ("post", &mut path_item.post),
                ("delete", &mut path_item.delete),
                ("options", &mut path_item.options),
                ("head", &mut path_item.head),
                ("patch", &mut path_item.patch),
                ("trace", &mut path_item.trace),
                ("query", &mut path_item.query),
            ] {
                if let Some(operation) = operation {
                    operation.operation_id = Some(format!("{method}{encoded_path}"));
                }
            }
        }
    }
}

impl Modify for BearerSecurity {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearer_auth",
                SecurityScheme::Http(
                    HttpBuilder::new()
                        .scheme(HttpAuthScheme::Bearer)
                        .bearer_format("JWT")
                        .build(),
                ),
            );
        }
    }
}

#[cfg(feature = "peppol")]
#[derive(OpenApi)]
#[openapi(paths(
    crate::tenant::peppol::handler::status,
    crate::tenant::peppol::handler::register_company,
    crate::tenant::peppol::handler::verify_customer,
    crate::tenant::peppol::handler::send,
    crate::tenant::peppol::handler::refresh,
    crate::tenant::peppol::handler::fetch,
    crate::tenant::peppol::handler::inbox,
    crate::tenant::peppol::handler::retry_import,
    crate::tenant::peppol::handler::xml,
))]
struct PeppolApiDoc;

#[cfg(feature = "be")]
#[derive(OpenApi)]
#[openapi(paths(
    crate::tenant::fiches_28150::handler::beneficiary,
    crate::tenant::fiches_28150::handler::save_beneficiary,
    crate::tenant::fiches_28150::handler::check_beneficiary,
    crate::tenant::fiches_28150::handler::report,
    crate::tenant::fiches_28150::handler::jsonl,
    crate::tenant::annual_accounts::handler::company,
    crate::tenant::annual_accounts::handler::save_company,
    crate::tenant::annual_accounts::handler::get,
    crate::tenant::annual_accounts::handler::save,
    crate::tenant::annual_accounts::handler::previous_filing,
    crate::tenant::annual_accounts::handler::remove_previous_filing,
    crate::tenant::annual_accounts::handler::xbrl,
    crate::tenant::annual_accounts::handler::pdf,
    crate::tenant::vat_listings::handler::clients,
    crate::tenant::vat_listings::handler::intra,
))]
struct BelgianReportsApiDoc;

#[cfg(feature = "be-intervat")]
#[derive(OpenApi)]
#[openapi(paths(
    crate::tenant::vat_returns::handler::xml,
    crate::tenant::vat_listings::handler::clients_xml,
    crate::tenant::vat_listings::handler::intra_xml,
))]
struct IntervatApiDoc;

/// The document of the core with its optional parts (Cargo features),
/// before the crates outside the core are merged into it.
pub fn document() -> utoipa::openapi::OpenApi {
    #[allow(unused_mut)]
    let mut doc = ApiDoc::openapi();
    #[cfg(feature = "peppol")]
    doc.merge(PeppolApiDoc::openapi());
    #[cfg(feature = "be")]
    doc.merge(BelgianReportsApiDoc::openapi());
    #[cfg(feature = "be-intervat")]
    doc.merge(IntervatApiDoc::openapi());
    doc
}

/// The operations of the crates outside the core are merged into the core
/// document by the application (`obvia-app`, ADR 0017); this gives the
/// merged document its unique operation ids again.
pub fn finish(openapi: &mut utoipa::openapi::OpenApi) {
    UniqueOperationIds.modify(openapi);
}

/// Swagger UI and the JSON of `document`, outside the `/api` router.
pub fn routes(document: utoipa::openapi::OpenApi) -> Router {
    SwaggerUi::new("/api/swagger-ui")
        .url("/api/api-docs/openapi.json", document)
        .into()
}

/// As [`routes`], with the document of the public version 1 (ADR 0018) at
/// `/api/v1/openapi.json`, also offered in Swagger UI.
pub fn routes_with_v1(document: utoipa::openapi::OpenApi, v1: utoipa::openapi::OpenApi) -> Router {
    SwaggerUi::new("/api/swagger-ui")
        .url("/api/api-docs/openapi.json", document)
        .url("/api/v1/openapi.json", v1)
        .into()
}
