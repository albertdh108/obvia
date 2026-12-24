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
pub(crate) struct PdfDocument(#[allow(dead_code)] Vec<u8>);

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
        crate::tenant::vat_returns::handler::xml,
        crate::tenant::vat_returns::handler::delete,
        crate::tenant::year_end::handler::preview,
        crate::tenant::year_end::handler::simulate,
        crate::tenant::year_end::handler::close,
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
        crate::tenant::vat_listings::handler::clients,
        crate::tenant::vat_listings::handler::clients_xml,
        crate::tenant::vat_listings::handler::intra,
        crate::tenant::vat_listings::handler::intra_xml,
        crate::tenant::peppol::handler::status,
        crate::tenant::peppol::handler::register_company,
        crate::tenant::peppol::handler::verify_customer,
        crate::tenant::peppol::handler::send,
        crate::tenant::peppol::handler::refresh,
        crate::tenant::peppol::handler::fetch,
        crate::tenant::peppol::handler::inbox,
        crate::tenant::peppol::handler::retry_import,
        crate::tenant::peppol::handler::xml,
        crate::tenant::quotes::handler::get,
        crate::tenant::quotes::handler::list,
        crate::tenant::quotes::handler::create,
        crate::tenant::quotes::handler::update,
        crate::tenant::quotes::handler::delete,
        crate::tenant::quotes::handler::issue,
        crate::tenant::quotes::handler::set_status,
        crate::tenant::quotes::handler::to_invoice,
        crate::tenant::quotes::handler::confirm,
        crate::tenant::sales_orders::handler::get,
        crate::tenant::sales_orders::handler::list,
        crate::tenant::sales_orders::handler::create,
        crate::tenant::sales_orders::handler::update,
        crate::tenant::sales_orders::handler::delete,
        crate::tenant::sales_orders::handler::confirm,
        crate::tenant::sales_orders::handler::cancel,
        crate::tenant::sales_orders::handler::to_invoice,
        crate::tenant::sales_orders::handler::to_delivery,
        crate::tenant::sales_orders::handler::print,
        crate::tenant::sales_orders::handler::send,
        crate::tenant::delivery_notes::handler::get,
        crate::tenant::delivery_notes::handler::list,
        crate::tenant::delivery_notes::handler::update,
        crate::tenant::delivery_notes::handler::delete,
        crate::tenant::delivery_notes::handler::validate,
        crate::tenant::delivery_notes::handler::cancel,
        crate::tenant::delivery_notes::handler::print,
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
        crate::tenant::vat_regimes::imports::handler::list,
        crate::tenant::vat_regimes::imports::handler::get,
        crate::tenant::vat_regimes::imports::handler::create,
        crate::tenant::vat_regimes::imports::handler::update,
        crate::tenant::vat_regimes::imports::handler::delete,
        crate::tenant::vat_regimes::imports::handler::finalize,
        crate::tenant::payments::handler::payables,
        crate::tenant::payments::handler::register,
        crate::tenant::payments::handler::list,
        crate::tenant::payments::handler::get,
        crate::tenant::payments::handler::update,
        crate::tenant::payments::handler::cancel,
        crate::tenant::payments::handler::vendor,
        crate::tenant::payments::handler::trust,
        crate::tenant::payments::handler::method,
        crate::tenant::payments::handler::get_settings,
        crate::tenant::payments::handler::save_settings,
        crate::tenant::payments::handler::batch_list,
        crate::tenant::payments::handler::batch_get,
        crate::tenant::payments::handler::batch_create,
        crate::tenant::payments::handler::batch_update,
        crate::tenant::payments::handler::batch_cancel,
        crate::tenant::payments::handler::batch_submit,
        crate::tenant::payments::handler::batch_validate,
        crate::tenant::payments::handler::batch_to_approve,
        crate::tenant::payments::handler::batch_open_bank_lines,
        crate::tenant::payments::handler::batch_reconcile,
        crate::tenant::payments::handler::batch_approve,
        crate::tenant::payments::handler::batch_xml,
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
        crate::tenant::stock_valuation::handler::get_settings,
        crate::tenant::stock_valuation::handler::save_settings,
        crate::tenant::stock_valuation::handler::categories,
        crate::tenant::stock_valuation::handler::save_category,
        crate::tenant::stock_valuation::handler::delete_category,
        crate::tenant::stock_valuation::handler::products,
        crate::tenant::stock_valuation::handler::save_product,
        crate::tenant::stock_valuation::handler::layers,
        crate::tenant::stock_valuation::handler::run_now,
        crate::tenant::stock_valuation::handler::opening_proposal,
        crate::tenant::stock_valuation::handler::opening,
        crate::tenant::stock_valuation::handler::price_difference,
        crate::tenant::stock_valuation::handler::report,
        crate::tenant::stock_valuation::handler::closings,
        crate::tenant::stock_valuation::handler::closing,
        crate::tenant::stock_valuation::handler::count,
        crate::tenant::stock_valuation::handler::landed_costs,
        crate::tenant::stock_valuation::handler::landed_cost,
        crate::tenant::stock_valuation::handler::landed_cost_receipts,
        crate::tenant::stock_valuation::handler::save_landed_cost,
        crate::tenant::stock_valuation::handler::delete_landed_cost,
        crate::tenant::stock_valuation::handler::cancel_landed_cost,
        crate::tenant::stock_valuation::handler::validate_landed_cost,
        crate::tenant::stock_valuation::handler::report_csv,
        crate::tenant::stock_valuation::handler::report_pdf,
        crate::tenant::assets::handler::get_settings,
        crate::tenant::assets::handler::save_settings,
        crate::tenant::assets::handler::models,
        crate::tenant::assets::handler::save_model,
        crate::tenant::assets::handler::delete_model,
        crate::tenant::assets::handler::model_from_template,
        crate::tenant::assets::handler::list,
        crate::tenant::assets::handler::get,
        crate::tenant::assets::handler::save,
        crate::tenant::assets::handler::delete,
        crate::tenant::assets::handler::confirm,
        crate::tenant::assets::handler::pause,
        crate::tenant::assets::handler::resume,
        crate::tenant::assets::handler::post_until,
        crate::tenant::assets::handler::modify,
        crate::tenant::assets::handler::dispose,
        crate::tenant::assets::handler::purchase_lines,
        crate::tenant::assets::handler::from_purchase,
        crate::tenant::assets::handler::dismiss_purchase_line,
        crate::tenant::assets::handler::register,
        crate::tenant::assets::handler::count,
        crate::tenant::assets::handler::register_csv,
        crate::tenant::assets::handler::register_pdf,
        crate::tenant::followup::handler::overview,
        crate::tenant::followup::handler::count,
        crate::tenant::followup::handler::customer,
        crate::tenant::followup::handler::send,
        crate::tenant::followup::handler::preview,
        crate::tenant::followup::handler::pdf,
        crate::tenant::followup::handler::postpone,
        crate::tenant::followup::handler::exclude,
        crate::tenant::followup::handler::note,
        crate::tenant::followup::handler::block,
        crate::tenant::followup::handler::interest_invoice,
        crate::tenant::followup::handler::levels,
        crate::tenant::followup::handler::save_levels,
        crate::tenant::followup::handler::get_settings,
        crate::tenant::followup::handler::save_settings,
        crate::tenant::followup::handler::overview_csv,
        crate::tenant::partner_reports::handler::aged,
        crate::tenant::partner_reports::handler::aged_csv,
        crate::tenant::partner_reports::handler::aged_pdf,
        crate::tenant::partner_reports::handler::partner_ledger,
        crate::tenant::partner_reports::handler::partner_ledger_csv,
        crate::tenant::partner_reports::handler::partner_ledger_pdf,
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
        crate::tenant::worksheets::handler::print
    ),
    modifiers(&BearerSecurity, &UniqueOperationIds),
    tags(
        (name = "Authentication", description = "Public registration, login, and token operations"),
        (name = "Users", description = "Authenticated user and two-factor authentication operations"),
        (name = "Tenants", description = "Tenant management operations"),
        (name = "Accounting", description = "Double-entry bookkeeping: accounts, fiscal years, journals, entries and reports"),
        (name = "Activity Feed", description = "Tenant activity feed operations"),
        (name = "Addresses", description = "Address selection operations"),
        (name = "Comments", description = "Comment operations"),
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
pub(crate) struct ApiDoc;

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

pub(crate) fn routes() -> Router {
    SwaggerUi::new("/api/swagger-ui")
        .url("/api/api-docs/openapi.json", ApiDoc::openapi())
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::MockAppState;
    use crate::tenant::customers;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use serde_json::Value;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn assert_local_references_resolve(value: &Value, document: &Value) {
        match value {
            Value::Object(object) => {
                if let Some(reference) = object.get("$ref").and_then(Value::as_str)
                    && let Some(pointer) = reference.strip_prefix('#')
                {
                    assert!(
                        document.pointer(pointer).is_some(),
                        "unresolved reference: {reference}"
                    );
                }
                for child in object.values() {
                    assert_local_references_resolve(child, document);
                }
            }
            Value::Array(array) => {
                for child in array {
                    assert_local_references_resolve(child, document);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn operation_ids_are_unique() {
        let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let mut operation_ids = std::collections::HashMap::new();
        for (path, path_item) in document["paths"].as_object().unwrap() {
            for (method, operation) in path_item.as_object().unwrap() {
                let operation_id = operation["operationId"].as_str().unwrap();
                let previous = operation_ids.insert(operation_id, (method, path));
                assert!(
                    previous.is_none(),
                    "duplicate operationId {operation_id}: {previous:?} and {method} {path}"
                );
            }
        }
    }

    #[test]
    fn customer_and_activity_lists_have_distinct_operations() {
        let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let customer_list = &document["paths"]["/api/customers/list"]["get"];
        let activity_list = &document["paths"]["/api/activity_feed/list"]["get"];

        assert_ne!(customer_list["operationId"], activity_list["operationId"]);
        assert!(
            customer_list["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|parameter| parameter["name"] != "resource_id")
        );
        assert!(
            activity_list["parameters"].as_array().unwrap().iter().any(
                |parameter| parameter["name"] == "resource_id" && parameter["required"] == true
            )
        );
    }

    #[test]
    fn backend_openapi_contract() {
        let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
        assert_local_references_resolve(&document, &document);
        let paths = document["paths"].as_object().unwrap();
        assert_eq!(paths.len(), 356);
        for (prefix, expected_count) in [
            ("/api/auth/", 8),
            ("/api/users/", 6),
            ("/api/access", 1),
            ("/api/members/", 5),
            ("/api/invitations/", 7),
            ("/api/roles/", 4),
            ("/api/audit_log/", 2),
            ("/api/tenants/", 6),
            ("/api/accounts/", 7),
            ("/api/fiscal_years/", 6),
            ("/api/journals/", 7),
            ("/api/journal_entries/", 7),
            ("/api/invoicing_settings/", 2),
            ("/api/vat_returns/", 9),
            ("/api/vat_listings/", 4),
            ("/api/countries", 3),
            ("/api/onboarding", 2),
            ("/api/quotes/", 11),
            ("/api/sales_orders/", 11),
            ("/api/delivery_notes/", 7),
            ("/api/invoices/", 9),
            ("/api/import_declarations/", 6),
            ("/api/accounting_reports/", 2),
            ("/api/year_end/", 3),
            ("/api/fiches_28150/", 4),
            ("/api/annual_accounts/", 6),
            ("/api/opening_balances/", 6),
            ("/api/payments/", 10),
            ("/api/batch_payments/", 12),
            ("/api/followup/", 14),
            ("/api/stock_valuation/", 14),
            ("/api/landed_costs/", 7),
            ("/api/assets/", 21),
            ("/api/partner_reports/", 6),
            ("/api/activity_feed/", 1),
            ("/api/address/", 1),
            ("/api/comments/", 2),
            ("/api/customers/", 9),
            ("/api/handover_and_acceptance/", 7),
            ("/api/inventory/", 8),
            ("/api/inventory_movements/", 8),
            ("/api/inventory_reservations/", 8),
            ("/api/owner_profile/", 2),
            ("/api/peppol/", 9),
            ("/api/products/", 8),
            ("/api/services/", 8),
            ("/api/tasks/", 8),
            ("/api/taxes/", 8),
            ("/api/warehouses/", 7),
            ("/api/worksheets/", 8),
        ] {
            assert_eq!(
                paths.keys().filter(|path| path.starts_with(prefix)).count(),
                expected_count,
                "unexpected operation count for {prefix}"
            );
        }
        for (path, path_item) in paths {
            for (method, operation) in path_item.as_object().unwrap() {
                assert!(
                    operation["summary"].is_string(),
                    "missing summary: {method} {path}"
                );
                assert!(
                    operation["responses"]
                        .as_object()
                        .is_some_and(|responses| !responses.is_empty()),
                    "missing responses: {method} {path}"
                );
                if path != "/api/auth/t/logout"
                    && (operation["responses"].get("200").is_some()
                        || operation["responses"].get("201").is_some())
                {
                    let success = operation["responses"]
                        .get("200")
                        .or_else(|| operation["responses"].get("201"))
                        .unwrap();
                    assert!(
                        success["content"].as_object().is_some(),
                        "missing response schema: {method} {path}"
                    );
                }
                if path.starts_with("/api/auth/")
                    || path == "/api/invitations/preview"
                    || path == "/api/invitations/register"
                {
                    assert!(operation.get("security").is_none(), "public path {path}");
                } else {
                    assert_eq!(
                        operation["security"][0]["bearer_auth"],
                        serde_json::json!([]),
                        "{path}"
                    );
                }
                if path == "/api/purchase_invoices/attachments/upload"
                    || path == "/api/bank_statements/import"
                    || path == "/api/opening_balances/import"
                {
                    assert!(
                        operation["requestBody"]["content"]["multipart/form-data"]["schema"]
                            .is_object(),
                        "missing multipart schema: {path}"
                    );
                } else if method == "put"
                    || (method == "post"
                        && path != "/api/auth/t/refresh"
                        && path != "/api/auth/t/logout")
                    || path == "/api/auth/resend_email_verification"
                {
                    assert!(
                        operation["requestBody"]["content"]["application/json"]["schema"]
                            .is_object(),
                        "missing request schema: {method} {path}"
                    );
                }
            }
        }
        let operations = [
            ("get", "get"),
            ("get_resolved", "get"),
            ("get_full", "get"),
            ("list", "get"),
            ("create", "post"),
            ("update", "put"),
            ("delete", "delete"),
            ("print", "get"),
        ];
        for (endpoint, method) in operations {
            let operation = &paths[&format!("/api/customers/{endpoint}")][method];
            assert!(operation.is_object(), "missing {method} {endpoint}");
            assert_eq!(
                operation["security"][0]["bearer_auth"],
                serde_json::json!([])
            );
            assert!(operation["responses"]["400"].is_object());
            assert!(operation["responses"]["401"]["content"]["text/plain"].is_object());
            assert!(operation["responses"]["401"]["content"]["application/json"].is_object());
        }
        assert_eq!(
            document["components"]["securitySchemes"]["bearer_auth"]["scheme"],
            "bearer"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["bearer_auth"]["bearerFormat"],
            "JWT"
        );

        let get = &paths["/api/customers/get"]["get"];
        assert_eq!(get["parameters"][0]["name"], "uuid");
        assert_eq!(get["parameters"][0]["in"], "query");
        assert_eq!(get["parameters"][0]["required"], true);
        let list = &paths["/api/customers/list"]["get"];
        assert_eq!(list["parameters"][0]["name"], "q");
        assert_eq!(list["parameters"][0]["required"], false);

        let create = &paths["/api/customers/create"]["post"];
        assert!(create["requestBody"]["content"]["application/json"]["schema"].is_object());
        assert!(create["responses"]["201"]["content"]["application/json"].is_object());
        assert!(create["responses"]["409"].is_object());
        assert!(create["responses"]["422"].is_object());
        let print = &paths["/api/customers/print"]["get"]["responses"]["200"];
        assert!(print["content"]["application/pdf"].is_object());
        assert!(print["headers"]["Content-Disposition"].is_object());

        let schemas = &document["components"]["schemas"];
        assert!(schemas.get("JsonObjectSchema").is_none());
        for schema in [
            "LoginResponse",
            "Claims",
            "PublicTenantManaged",
            "PublicTenant",
            "NewTokenResponse",
            "ActivityFeedResolved",
            "SelectOption",
            "Comment",
            "HandoverAndAcceptance",
            "HandoverAndAcceptanceFull",
            "Inventory",
            "InventoryResolved",
            "InventoryMovement",
            "InventoryMovementResolved",
            "InventoryReservation",
            "InventoryReservationResolved",
            "OwnerProfileFull",
            "Product",
            "ProductResolved",
            "Service",
            "ServiceResolved",
            "Task",
            "TaskResolved",
            "Tax",
            "TaxResolved",
            "Warehouse",
            "WarehouseResolved",
            "Worksheet",
            "WorksheetResolved",
        ] {
            assert!(
                schemas.get(schema).is_some(),
                "missing response schema {schema}"
            );
        }
        let tax_select_list = &paths["/api/taxes/select_list"]["get"]["responses"]["200"]["content"]
            ["application/json"]["schema"];
        assert!(
            tax_select_list["$ref"]
                .as_str()
                .unwrap()
                .contains("SelectOption")
        );
        assert!(schemas["SelectOption"]["properties"]["value"].is_object());
        assert!(schemas["SelectOption"]["properties"]["title"].is_object());
        let tax_page = &paths["/api/taxes/list"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"];
        assert!(
            tax_page
                .as_str()
                .unwrap()
                .contains("SuccessResponse_PaginatorMeta_Vec_TaxResolved")
        );
        let login = &paths["/api/auth/login"]["post"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"];
        assert!(login.as_str().unwrap().contains("LoginResponse"));
        assert_eq!(
            get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/SuccessResponse_EmptyType_Customer"
        );
        assert!(
            schemas["SuccessResponse_EmptyType_Customer"]["properties"]["data"]["properties"]["id"]
                .is_object()
        );
        assert!(schemas["SuccessResponse_EmptyType_Customer"]["properties"]["meta"].is_object());
        assert!(
            schemas["SuccessResponse_EmptyType_Customer"]["properties"]
                .get("status_code")
                .is_none()
        );
        assert!(schemas["SuccessResponse_PaginatorMeta_Vec_CustomerFull"]["properties"]["meta"]["properties"]["total"].is_object());
        let error_response_ref =
            create["responses"]["422"]["content"]["application/json"]["schema"]["$ref"]
                .as_str()
                .unwrap();
        let error_response_name = error_response_ref.rsplit('/').next().unwrap();
        let error_response = &schemas[error_response_name];
        assert!(error_response["properties"].get("status_code").is_none());
        let error_body = &error_response["properties"]["error"];
        assert!(error_body["properties"]["message"].is_object());
        assert!(error_body["properties"]["fields"].is_object());
        assert!(schemas["CustomerUserInputHelper"]["properties"]["billing_address"].is_object());
        assert!(schemas["AddressUserInputHelper"]["properties"]["type"].is_object());
        assert!(schemas["AddressResolved"]["properties"]["type"].is_object());
        assert!(schemas["CustomerUserInputError"]["properties"]["billing_address"].is_object());
        // The account reference code and the scheme of the pack.
        for (schema, property) in [
            ("Account", "reference_code"),
            ("AccountResolved", "reference_code"),
            ("AccountUserInputHelper", "reference_code"),
            ("AccountUserInputHelper", "fiche_28150_box"),
            ("CompanyPack", "account_reference_scheme"),
        ] {
            assert!(
                schemas[schema]["properties"][property].is_object(),
                "missing {schema}.{property}"
            );
        }
        for (schema, property) in [
            ("AccountUserInputHelper", "reference_code"),
            ("CompanyPack", "account_reference_scheme"),
        ] {
            let required = schemas[schema]["required"].as_array();
            assert!(
                required.is_none_or(|r| !r.iter().any(|p| p == property)),
                "{schema}.{property} is optional"
            );
        }
        assert_eq!(schemas["PdfDocument"]["type"], "string");
        assert_eq!(schemas["PdfDocument"]["format"], "binary");
    }

    #[tokio::test]
    async fn docs_routes_are_public_and_customer_routes_remain_protected() {
        let app = Router::new().merge(routes()).nest(
            "/api",
            customers::routes::routes(Arc::new(MockAppState::new())),
        );

        for path in [
            "/api/swagger-ui/",
            "/api/swagger-ui/swagger-ui-bundle.js",
            "/api/swagger-ui/swagger-initializer.js",
            "/api/api-docs/openapi.json",
        ] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            assert!(!body.is_empty(), "{path}");
            if path.ends_with("swagger-initializer.js") {
                assert!(String::from_utf8_lossy(&body).contains("/api/api-docs/openapi.json"));
            }
            if path.ends_with("openapi.json") {
                let document: Value = serde_json::from_slice(&body).unwrap();
                assert!(document["paths"]["/api/customers/get"].is_object());
            }
        }

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/swagger-ui")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers()["location"], "/api/swagger-ui/");
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/customers/get?uuid=00000000-0000-0000-0000-000000000000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
