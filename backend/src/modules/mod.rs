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

//! Modules: Odoo's "apps" (ADR 0017, `docs/modules.md`).
//!
//! The catalogue below is every module Obvia knows, whether or not this
//! server is built with it, as the permission catalogue lists every
//! module of the access control. The application marks the modules it is
//! built with ([`register_built`]) and their activation steps
//! ([`register_install`]). Each company stores which modules it uses
//! (`company_modules`, [`repository`]).
//!
//! As in Odoo, activating a module activates its dependencies first and
//! installs its data; deactivating is refused while an active module
//! depends on it. Unlike Odoo, deactivating never deletes data: the
//! module's tables and rows stay, and activating it again shows them as
//! before.

mod catalogue;
#[cfg(test)]
mod db_tests;
pub mod gate;
pub mod handler;
pub mod hooks;
pub mod repository;
pub mod routes;

use crate::access::Module;
use crate::common::error::RepositoryResult;
pub use catalogue::CATALOGUE;
use futures_util::future::BoxFuture;
use serde::Serialize;
use sqlx::PgConnection;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, RwLock};

/// The message of a request to a module that is not active (404).
pub const MODULE_INACTIVE: &str = "A modul nincs bekapcsolva ennél a cégnél";
pub const UNKNOWN_MODULE: &str = "Ismeretlen modul";
pub const NOT_IN_BUILD: &str = "Ez a modul nincs benne ebben a szerverben";
pub const WRONG_COUNTRY: &str = "Ez a modul a cég országában nem érhető el";
pub const REQUIRED_BY_ACTIVE: &str = "A modul nem kapcsolható ki: egy bekapcsolt modul használja";

/// A text in the four languages of Obvia.
#[derive(Debug, Clone, Copy, Serialize, utoipa::ToSchema, PartialEq, Eq)]
pub struct Names {
    pub nl: &'static str,
    pub en: &'static str,
    pub fr: &'static str,
    pub hu: &'static str,
}

/// The manifest of a module (Odoo's `__manifest__.py`).
#[derive(Debug, Clone, Copy)]
pub struct Manifest {
    /// Stored in `company_modules.module`; never changes.
    pub id: &'static str,
    pub name: Names,
    /// One line on what the module does.
    pub summary: Names,
    /// Where the Apps screen lists it (Odoo's `category`).
    pub category: &'static str,
    /// The modules it needs (Odoo's `depends`).
    pub depends: &'static [&'static str],
    /// The country pack it needs, if any (ISO code).
    pub country: Option<&'static str>,
    /// Active for a new company.
    pub default_active: bool,
    /// The access modules only this module uses: their permissions are
    /// refused and hidden while it is not active (role AND module).
    pub owns: &'static [Module],
}

/// The manifest of `id`.
pub fn manifest(id: &str) -> Option<&'static Manifest> {
    CATALOGUE.iter().find(|m| m.id == id)
}

/// The module that alone uses the access module `module`, if any.
pub fn owner_of(module: Module) -> Option<&'static Manifest> {
    CATALOGUE.iter().find(|m| m.owns.contains(&module))
}

/// The activation step of a module: installs its data; must be safe to
/// run again (Odoo's `data` files).
pub type Install = for<'c> fn(&'c mut PgConnection) -> BoxFuture<'c, RepositoryResult<()>>;

/// The modules of the core that are in this build (Cargo features).
const CORE_BUILT: &[&str] = &[
    #[cfg(feature = "peppol")]
    "peppol",
    #[cfg(feature = "be-intervat")]
    "be_intervat",
];

static BUILT: LazyLock<RwLock<BTreeSet<&'static str>>> =
    LazyLock::new(|| RwLock::new(CORE_BUILT.iter().copied().collect()));

static INSTALL: LazyLock<RwLock<BTreeMap<&'static str, Install>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));

/// Marks modules as built into this server; called by the application at
/// start (and by tests). Unknown ids are ignored.
pub fn register_built(ids: &[&'static str]) {
    let mut built = BUILT.write().unwrap_or_else(|e| e.into_inner());
    for id in ids {
        if manifest(id).is_some() {
            built.insert(id);
        }
    }
}

/// Registers the activation step of a module.
pub fn register_install(id: &'static str, install: Install) {
    INSTALL
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, install);
}

/// Whether the module is in this build.
pub fn is_built(id: &str) -> bool {
    BUILT.read().unwrap_or_else(|e| e.into_inner()).contains(id)
}

pub(crate) fn install_of(id: &str) -> Option<Install> {
    INSTALL
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
        .copied()
}

/// The modules `id` needs, directly or not, dependencies first; `id` last.
pub fn with_dependencies(id: &'static str) -> Vec<&'static str> {
    fn visit(id: &'static str, out: &mut Vec<&'static str>) {
        if out.contains(&id) {
            return;
        }
        if let Some(m) = manifest(id) {
            for dep in m.depends {
                visit(dep, out);
            }
        }
        out.push(id);
    }
    let mut out = Vec::new();
    visit(id, &mut out);
    out
}

/// The modules that need `id`, directly or not.
pub fn dependents(id: &str) -> Vec<&'static str> {
    CATALOGUE
        .iter()
        .filter(|m| m.id != id && with_dependencies(m.id).contains(&id))
        .map(|m| m.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_consistent() {
        let mut seen = BTreeSet::new();
        for m in CATALOGUE {
            assert!(seen.insert(m.id), "{} twice", m.id);
            assert!(
                m.id.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{}",
                m.id
            );
            for dep in m.depends {
                assert!(manifest(dep).is_some(), "{} needs unknown {dep}", m.id);
            }
            for text in [m.name, m.summary] {
                for t in [text.nl, text.en, text.fr, text.hu] {
                    assert!(!t.is_empty(), "{}", m.id);
                }
            }
            assert!(
                [
                    "accounting",
                    "sales",
                    "inventory",
                    "purchases",
                    "localization"
                ]
                .contains(&m.category),
                "{}",
                m.id
            );
        }
        // An access module belongs to one module at most.
        let owned: Vec<_> = CATALOGUE.iter().flat_map(|m| m.owns).collect();
        let unique: BTreeSet<_> = owned.iter().collect();
        assert_eq!(owned.len(), unique.len());
    }

    #[test]
    fn dependencies_come_first_and_dependents_are_found() {
        assert_eq!(
            with_dependencies("followup"),
            vec!["partner_reports", "followup"]
        );
        assert_eq!(with_dependencies("payments"), vec!["payments"]);
        assert_eq!(dependents("partner_reports"), vec!["followup"]);
        assert!(dependents("followup").is_empty());
    }

    #[test]
    fn owners_of_access_modules() {
        assert_eq!(owner_of(Module::Followup).map(|m| m.id), Some("followup"));
        assert_eq!(
            owner_of(Module::Deliveries).map(|m| m.id),
            Some("sales_orders")
        );
        assert!(owner_of(Module::SalesInvoices).is_none());
        assert!(owner_of(Module::AccountingReports).is_none());
    }
}
