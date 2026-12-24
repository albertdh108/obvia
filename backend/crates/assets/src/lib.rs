pub mod board;
#[cfg(test)]
mod db_tests;
pub mod dto;
pub mod export;
pub mod handler;
pub mod jobs;
pub mod model;
#[cfg(test)]
mod proptests;
pub mod repository;
pub mod routes;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::get_settings,
    crate::handler::save_settings,
    crate::handler::models,
    crate::handler::save_model,
    crate::handler::delete_model,
    crate::handler::model_from_template,
    crate::handler::list,
    crate::handler::get,
    crate::handler::save,
    crate::handler::delete,
    crate::handler::confirm,
    crate::handler::pause,
    crate::handler::resume,
    crate::handler::post_until,
    crate::handler::modify,
    crate::handler::dispose,
    crate::handler::purchase_lines,
    crate::handler::from_purchase,
    crate::handler::dismiss_purchase_line,
    crate::handler::register,
    crate::handler::count,
    crate::handler::register_csv,
    crate::handler::register_pdf,
))]
pub struct ApiDoc;
