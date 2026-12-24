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

use super::{Action, Module, Permission, admin_handler as admin, handler, permission, requires};
use crate::common::AppStateInterface;
use crate::manager::auth::middleware::require_auth;
use axum::Router;
use axum::middleware::from_fn_with_state;
use axum::routing::{delete, get, post, put};
use std::sync::Arc;

pub fn routes<A: AppStateInterface>(module: Arc<A>) -> Router {
    let view = || permission(&module, Module::Users, Action::View);
    let administer = || permission(&module, Module::Users, Action::Administer);
    let authenticated = Router::new()
        .route(
            "/access",
            // Self-service: the user's own permissions; the handler checks
            // the membership of the active company like every request. Open
            // before the second factor: the screens learn from it that its
            // setup is needed.
            get(handler::get::<A>).route_layer(requires(&module, Permission::TwoFactorSetup)),
        )
        .nest(
            "/members",
            Router::new()
                .route("/list", get(admin::members_list::<A>).route_layer(view()))
                .route(
                    "/roles",
                    put(admin::member_roles::<A>).route_layer(administer()),
                )
                .route(
                    "/suspend",
                    post(admin::member_suspend::<A>).route_layer(administer()),
                )
                .route(
                    "/reactivate",
                    post(admin::member_reactivate::<A>).route_layer(administer()),
                )
                .route(
                    "/delete",
                    delete(admin::member_delete::<A>).route_layer(administer()),
                ),
        )
        .nest(
            "/invitations",
            Router::new()
                .route(
                    "/list",
                    get(admin::invitations_list::<A>).route_layer(view()),
                )
                .route(
                    "/create",
                    post(admin::invitation_create::<A>).route_layer(administer()),
                )
                .route(
                    "/resend",
                    post(admin::invitation_resend::<A>).route_layer(administer()),
                )
                .route(
                    "/revoke",
                    post(admin::invitation_revoke::<A>).route_layer(administer()),
                )
                .route(
                    "/accept",
                    // The invited user, not yet a member: his own account.
                    post(admin::invitation_accept::<A>)
                        .route_layer(requires(&module, Permission::SelfService)),
                ),
        )
        .nest(
            "/roles",
            Router::new()
                .route("/list", get(admin::roles_list::<A>).route_layer(view()))
                .route(
                    "/create",
                    post(admin::role_create::<A>).route_layer(administer()),
                )
                .route(
                    "/update",
                    put(admin::role_update::<A>).route_layer(administer()),
                )
                .route(
                    "/delete",
                    delete(admin::role_delete::<A>).route_layer(administer()),
                ),
        )
        .nest(
            "/audit_log",
            Router::new()
                .route(
                    "/list",
                    get(admin::audit_list::<A>).route_layer(permission(
                        &module,
                        Module::AuditLog,
                        Action::View,
                    )),
                )
                .route(
                    "/export",
                    get(admin::audit_export::<A>).route_layer(permission(
                        &module,
                        Module::AuditLog,
                        Action::Export,
                    )),
                ),
        )
        .layer(from_fn_with_state(module.clone(), require_auth))
        .with_state(module.clone());
    // Public: the invitation link, before login (`PUBLIC_ROUTES`).
    let public = Router::new()
        .nest(
            "/invitations",
            Router::new()
                .route("/preview", post(admin::invitation_preview::<A>))
                .route("/register", post(admin::invitation_register::<A>)),
        )
        // Requests per client address (docs/security.md).
        .layer(axum::middleware::from_fn(crate::common::security::throttle))
        .with_state(module);
    authenticated.merge(public)
}
