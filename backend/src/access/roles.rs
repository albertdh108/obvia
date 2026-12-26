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

//! The standard roles, shipped by Obvia and the same in every company
//! (`docs/access-control.md`, "Standard company roles"). The server writes
//! them into each company database at start; a company adapts one by
//! copying it to a custom role.

use super::{Action, CATALOGUE, Module, Permission};
use std::collections::BTreeSet;

use Action::{
    Administer as AD, Approve as A, Close as CL, Create as C, Delete as D, Export as E, File as F,
    Post as P, Update as U, View as V,
};
use Module::*;

/// What a standard role holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grants {
    /// Every pair of the catalogue, also of modules added later
    /// (bedrijfsbeheerder only).
    All,
    /// Every pair except these (lid (overgang): today's rights of a member).
    AllExcept(&'static [(Module, Action)]),
    /// These actions per module.
    Only(&'static [(Module, &'static [Action])]),
}

#[derive(Debug, Clone, Copy)]
pub struct StandardRole {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub grants: Grants,
}

pub const BEDRIJFSBEHEERDER: &str = "bedrijfsbeheerder";
pub const LID_OVERGANG: &str = "lid_overgang";
pub const EXTERNE_ACCOUNTANT: &str = "externe_accountant";

pub const STANDARD_ROLES: &[StandardRole] = &[
    StandardRole {
        key: BEDRIJFSBEHEERDER,
        name: "Bedrijfsbeheerder",
        description: "Alle rechten in het bedrijf, ook gebruikers en rollen",
        // Decision 30 (approved by the owner, 24 Dec 2026): only the
        // bedrijfsbeheerder manages apps (activates or deactivates modules
        // per company), through company:administer, which no other
        // standard role holds.
        grants: Grants::All,
    },
    StandardRole {
        key: "financieel_directeur",
        name: "Financieel directeur",
        description: "Alle financiële taken, ook afsluiten en goedkeuren; geen gebruikersbeheer",
        grants: Grants::Only(&[
            (Company, &[V]),
            (Users, &[V]),
            (AuditLog, &[V, E]),
            // Approve: trusts vendor bank accounts (decision 27).
            (Contacts, &[V, C, U, A]),
            (Products, &[V]),
            (Taxes, &[V, C, U]),
            (Quotes, &[V]),
            (SalesOrders, &[V]),
            (Deliveries, &[V]),
            (SalesInvoices, &[V, A, E]),
            (PurchaseInvoices, &[V, A, P, E]),
            // Decision 31: purchase orders and receipts, all.
            (PurchaseOrders, &[V, C, U, D, A, P, E, AD]),
            (Receipts, &[V, C, U, D, P, E]),
            (Peppol, &[V]),
            (Bank, &[V, C, U, D, P, A, E]),
            // Decision 27: approves batch payments.
            (Payments, &[V, C, U, D, A, P, E]),
            // Decision 28: the follow-up, also its levels.
            (Followup, &[V, U, E, AD]),
            (JournalEntries, &[V, C, U, D, P, E]),
            (Accounts, &[V, C, U, D]),
            (Journals, &[V, C, U, AD]),
            (FiscalYears, &[V, C, U, D]),
            (OpeningBalances, &[V, C, U, D, P]),
            (AccountingReports, &[V, E]),
            (VatReturns, &[V, C, U, D, CL, F, E, AD]),
            (VatListings, &[V, F, E]),
            (Fiches28150, &[V, U, F]),
            (AnnualAccounts, &[V, U, D, F, E]),
            (YearEnd, &[V, CL]),
            (Warehouses, &[V]),
            (Stock, &[V]),
            (StockReservations, &[V]),
            // Decision 29: stock valuation and fixed assets.
            (StockValuation, &[V, C, U, D, P, CL, E, AD]),
            (Assets, &[V, C, D, P, E, AD]),
            // Decision 36 (proposed): sees currencies and rates.
            (Currencies, &[V]),
            (Work, &[V]),
            // Decision 33 (approved by the owner on 25 Dec 2026): sees the import history.
            (DataImport, &[V]),
        ]),
    },
    StandardRole {
        key: "boekhouder",
        name: "Boekhouder",
        description: "Alles doen en zien, behalve gebruikers, rollen en het bedrijf beheren",
        // Decision 26 (owner, 19 Dec 2026): everything but the users module,
        // also of modules added later; revises decision 9 for him. Company
        // administration (deleting the company, its settings) stays with
        // the bedrijfsbeheerder, who has two-factor (to confirm by the owner).
        // Decision 27: he prepares, validates and downloads batch
        // payments but does not approve them, nor trust vendor bank accounts.
        grants: Grants::AllExcept(&[
            (Users, V),
            (Users, AD),
            (Company, AD),
            (Payments, A),
            (Contacts, A),
            // Decision 31: he views orders and receipts and
            // matches bills (purchase_invoices), but does not buy or
            // receive.
            (PurchaseOrders, C),
            (PurchaseOrders, U),
            (PurchaseOrders, D),
            (PurchaseOrders, A),
            (PurchaseOrders, P),
            (PurchaseOrders, AD),
            (Receipts, C),
            (Receipts, U),
            (Receipts, D),
            (Receipts, P),
            // Decision 32 (approved by the owner on 25 Dec 2026): integrations, API keys and
            // webhooks are for the bedrijfsbeheerder only; the full
            // data export for him and the externe accountant.
            (Integrations, V),
            (Integrations, AD),
            (DataExport, V),
            (DataExport, E),
        ]),
    },
    StandardRole {
        key: "verkoper",
        name: "Verkoper",
        description: "Klanten, offertes, orders en de facturen ervan; geen aankoopprijzen of boekhouding",
        grants: Grants::Only(&[
            // Company view: the invoicing settings of the forms; Peppol view:
            // finalizing with Peppol (owner, 17 Dec 2026). No accounts or
            // journals: no view of the accounting (decision 26).
            (Company, &[V]),
            (Contacts, &[V, C, U]),
            (Products, &[V]),
            (Taxes, &[V]),
            (Quotes, &[V, C, U, D, P]),
            (SalesOrders, &[V, C, U, D, P, E]),
            (Deliveries, &[V]),
            (SalesInvoices, &[V, C, U, D, P]),
            // Decision 36 (proposed): chooses a currency on his documents.
            (Currencies, &[V]),
            // Decision 28: sees and sends reminders, without
            // the levels.
            (Followup, &[V, U]),
            (Peppol, &[V]),
            (Warehouses, &[V]),
            (Stock, &[V]),
            (StockReservations, &[V, C, U, D]),
            (Work, &[V, C, U, D]),
        ]),
    },
    StandardRole {
        key: "aankoper",
        name: "Aankoper",
        description: "Leveranciers, producten en aankoopfacturen als ontwerp",
        grants: Grants::Only(&[
            (Company, &[V]),
            (Contacts, &[V, C, U]),
            (Products, &[V, C, U]),
            (SalesOrders, &[V]),
            (Deliveries, &[V]),
            (Taxes, &[V]),
            (PurchaseInvoices, &[V, C, U, D]),
            // Decision 31: purchase orders and receipts, all
            // but approving an order above the approval amount.
            (PurchaseOrders, &[V, C, U, D, P, E, AD]),
            (Receipts, &[V, C, U, D, P, E]),
            (Accounts, &[V]),
            (Journals, &[V]),
            (Warehouses, &[V]),
            (Stock, &[V]),
            (StockReservations, &[V]),
            // Decision 29: draft landed costs and the product
            // data of the valuation; validating is post.
            (StockValuation, &[V, C, U, D]),
            // Decision 36 (proposed): chooses a currency on his documents.
            (Currencies, &[V]),
        ]),
    },
    StandardRole {
        key: "magazijnmedewerker",
        name: "Magazijnmedewerker",
        description: "Leveringen, voorraadbewegingen en reservaties",
        grants: Grants::Only(&[
            (Company, &[V]),
            (Products, &[V]),
            // Only the delivery work, without the orders: the delivery
            // note carries what he needs (decision 26). Post: validate
            // and cancel.
            (Deliveries, &[V, U, P]),
            // Decision 31: receipts and returns, without the
            // orders and without prices (the receipt shows none).
            (Receipts, &[V, C, U, P]),
            (Warehouses, &[V]),
            (Stock, &[V, C, U, D]),
            (StockReservations, &[V, C, U, D]),
        ]),
    },
    StandardRole {
        key: "auditor",
        name: "Auditor",
        description: "Alles lezen en exporteren; geen aangiftebestanden",
        grants: Grants::Only(&[
            (Company, &[V]),
            (Users, &[V]),
            (AuditLog, &[V, E]),
            (Contacts, &[V, E]),
            (Products, &[V, E]),
            (Taxes, &[V, E]),
            (Quotes, &[V, E]),
            (SalesOrders, &[V, E]),
            (Deliveries, &[V, E]),
            (SalesInvoices, &[V, E]),
            (PurchaseInvoices, &[V, E]),
            (PurchaseOrders, &[V, E]),
            (Receipts, &[V, E]),
            (Peppol, &[V]),
            (Bank, &[V, E]),
            (Payments, &[V]),
            (Followup, &[V, E]),
            (JournalEntries, &[V, E]),
            (Accounts, &[V, E]),
            (Journals, &[V, E]),
            (FiscalYears, &[V]),
            (OpeningBalances, &[V, E]),
            (AccountingReports, &[V, E]),
            (VatReturns, &[V, E]),
            (VatListings, &[V, E]),
            (Fiches28150, &[V]),
            (AnnualAccounts, &[V, E]),
            (YearEnd, &[V]),
            (Warehouses, &[V]),
            (Stock, &[V, E]),
            (StockReservations, &[V, E]),
            (StockValuation, &[V, E]),
            (Assets, &[V, E]),
            // Decision 36 (proposed).
            (Currencies, &[V]),
            (Work, &[V]),
            // Decision 33 (approved by the owner on 25 Dec 2026): reads the import history.
            (DataImport, &[V]),
        ]),
    },
    StandardRole {
        key: EXTERNE_ACCOUNTANT,
        name: "Externe accountant",
        description: "Lezen en exporteren; btw-aangiften, listings, fiches 281.50 en jaarrekening",
        grants: Grants::Only(&[
            (Company, &[V]),
            (AuditLog, &[V, E]),
            (Contacts, &[V, E]),
            (Products, &[V, E]),
            (Taxes, &[V, E]),
            (Quotes, &[V, E]),
            (SalesOrders, &[V, E]),
            (Deliveries, &[V, E]),
            (SalesInvoices, &[V, E]),
            (PurchaseInvoices, &[V, E]),
            (PurchaseOrders, &[V, E]),
            (Receipts, &[V, E]),
            (Peppol, &[V]),
            (Bank, &[V, E]),
            (Payments, &[V]),
            (Followup, &[V, E]),
            (JournalEntries, &[V, E]),
            (Accounts, &[V, E]),
            (Journals, &[V, E]),
            (FiscalYears, &[V]),
            (OpeningBalances, &[V, E]),
            (AccountingReports, &[V, E]),
            (VatReturns, &[V, C, U, D, CL, F, E, AD]),
            (VatListings, &[V, F, E]),
            (Fiches28150, &[V, U, F]),
            (AnnualAccounts, &[V, U, D, F, E]),
            (YearEnd, &[V]),
            (StockValuation, &[V, E]),
            (Assets, &[V, E]),
            // Decision 36 (proposed).
            (Currencies, &[V]),
            // Decision 32 (approved by the owner on 25 Dec 2026): the full data export, read-only.
            (DataExport, &[V, E]),
        ]),
    },
    StandardRole {
        key: LID_OVERGANG,
        name: "Lid (overgang)",
        description: "Overgangsrol voor bestaande leden: alles behalve gebruikers- en bedrijfsbeheer",
        grants: Grants::AllExcept(&[
            (Users, AD),
            (Company, AD),
            // Nobody gains rights: integrations, the data export and the
            // data import came after the migration.
            (Integrations, V),
            (Integrations, AD),
            (DataExport, V),
            (DataExport, E),
            (DataImport, V),
            (DataImport, C),
            (DataImport, D),
            (DataImport, P),
            (DataImport, AD),
            // Decision 36 (proposed): currencies came later as well; he
            // sees them (a document in a currency is his document's
            // choice) but does not manage them.
            (Currencies, AD),
        ]),
    },
];

/// The standard role with this key.
pub fn standard_role(key: &str) -> Option<&'static StandardRole> {
    STANDARD_ROLES.iter().find(|role| role.key == key)
}

impl StandardRole {
    pub fn all_permissions(&self) -> bool {
        self.grants == Grants::All
    }

    /// The pairs written to `role_permissions`; none for
    /// [`Grants::All`], which `roles.all_permissions` covers.
    pub fn pairs(&self) -> BTreeSet<(Module, Action)> {
        match self.grants {
            Grants::All => BTreeSet::new(),
            Grants::AllExcept(except) => catalogue_pairs()
                .filter(|pair| !except.contains(pair))
                .collect(),
            Grants::Only(grants) => grants
                .iter()
                .flat_map(|(module, actions)| actions.iter().map(move |a| (*module, *a)))
                .collect(),
        }
    }
}

/// Every pair of the catalogue.
pub fn catalogue_pairs() -> impl Iterator<Item = (Module, Action)> {
    CATALOGUE
        .iter()
        .flat_map(|(module, actions)| actions.iter().map(move |a| (*module, *a)))
}

/// What `user_tenants.role` maps to (docs/access-control.md, "Migration of
/// existing companies"); `None` for an unknown value, which gets
/// lid (overgang) and a warning.
pub fn role_for_membership(role: &str) -> Option<&'static str> {
    match role {
        "owner" => Some(BEDRIJFSBEHEERDER),
        "member" => Some(LID_OVERGANG),
        "accountant" => Some(EXTERNE_ACCOUNTANT),
        _ => None,
    }
}

/// The permissions of a user in a company: the sum of his roles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Granted {
    pub all: bool,
    pub pairs: BTreeSet<(String, String)>,
}

impl Granted {
    pub fn allows(&self, permission: Permission) -> bool {
        match permission {
            Permission::Grant(module, action) => {
                self.all
                    || self
                        .pairs
                        .contains(&(module.key().to_string(), action.key().to_string()))
            }
            _ => true,
        }
    }

    pub fn everything() -> Self {
        Granted {
            all: true,
            pairs: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::in_catalogue;
    use pretty_assertions::assert_eq;

    #[test]
    fn standard_roles_hold_only_catalogue_pairs() {
        for role in STANDARD_ROLES {
            for (module, action) in role.pairs() {
                assert!(
                    in_catalogue(module, action),
                    "{}: {}:{}",
                    role.key,
                    module.key(),
                    action.key()
                );
            }
            if let Grants::Only(grants) = role.grants {
                let modules: BTreeSet<_> = grants.iter().map(|(m, _)| m).collect();
                assert_eq!(
                    modules.len(),
                    grants.len(),
                    "{} lists a module twice",
                    role.key
                );
            }
        }
    }

    #[test]
    fn only_bedrijfsbeheerder_has_all_permissions() {
        let all: Vec<_> = STANDARD_ROLES
            .iter()
            .filter(|role| role.all_permissions())
            .map(|role| role.key)
            .collect();
        assert_eq!(all, [BEDRIJFSBEHEERDER]);
        let keys: BTreeSet<_> = STANDARD_ROLES.iter().map(|role| role.key).collect();
        assert_eq!(keys.len(), STANDARD_ROLES.len());
        assert_eq!(keys.len(), 9);
    }

    /// Decision 30 (approved by the owner, 24 Dec 2026): only the
    /// bedrijfsbeheerder manages apps (`/api/modules/activate` and
    /// `deactivate` need company:administer).
    #[test]
    fn only_bedrijfsbeheerder_manages_apps() {
        let managers: Vec<_> = STANDARD_ROLES
            .iter()
            .filter(|role| role.all_permissions() || role.pairs().contains(&(Company, AD)))
            .map(|role| role.key)
            .collect();
        assert_eq!(managers, [BEDRIJFSBEHEERDER]);
    }

    /// Decision 32 (approved by the owner on 25 Dec 2026): only the bedrijfsbeheerder manages
    /// integrations, API keys and webhooks.
    #[test]
    fn only_bedrijfsbeheerder_manages_integrations() {
        let holders: Vec<_> = STANDARD_ROLES
            .iter()
            .filter(|role| {
                role.all_permissions() || role.pairs().iter().any(|(m, _)| *m == Integrations)
            })
            .map(|role| role.key)
            .collect();
        assert_eq!(holders, [BEDRIJFSBEHEERDER]);
    }

    /// Decision 32 (approved by the owner on 25 Dec 2026): the full data export only for the
    /// bedrijfsbeheerder and the externe accountant.
    #[test]
    fn only_bedrijfsbeheerder_and_externe_accountant_export_everything() {
        let holders: Vec<_> = STANDARD_ROLES
            .iter()
            .filter(|role| role.all_permissions() || role.pairs().contains(&(DataExport, E)))
            .map(|role| role.key)
            .collect();
        assert_eq!(holders, [BEDRIJFSBEHEERDER, EXTERNE_ACCOUNTANT]);
    }

    #[test]
    fn lid_overgang_is_everything_but_user_and_company_administration() {
        let lid = standard_role(LID_OVERGANG).unwrap().pairs();
        // Integrations, the data export and the data import came later:
        // lid (overgang) gains nothing (decisions 32 and 33); of the
        // currencies he sees them only (decision 36, proposed).
        assert_eq!(lid.len(), catalogue_pairs().count() - 12);
        assert!(!lid.contains(&(Currencies, AD)));
        assert!(!lid.contains(&(DataExport, E)));
        assert!(!lid.contains(&(DataImport, V)));
        assert!(!lid.contains(&(Integrations, V)));
        assert!(!lid.contains(&(Users, AD)));
        assert!(!lid.contains(&(Company, AD)));
        assert!(lid.contains(&(VatReturns, CL)));
    }

    #[test]
    fn memberships_map_to_roles() {
        assert_eq!(role_for_membership("owner"), Some(BEDRIJFSBEHEERDER));
        assert_eq!(role_for_membership("member"), Some(LID_OVERGANG));
        assert_eq!(role_for_membership("accountant"), Some(EXTERNE_ACCOUNTANT));
        assert_eq!(role_for_membership("boss"), None);
    }

    #[test]
    fn decisions_in_the_role_table() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        // Decision 9, revised by decision 26 for the boekhouder: he
        // closes too.
        assert!(pairs("boekhouder").contains(&(VatReturns, CL)));
        assert!(pairs("boekhouder").contains(&(YearEnd, CL)));
        assert!(pairs("financieel_directeur").contains(&(VatReturns, CL)));
        assert!(pairs(EXTERNE_ACCOUNTANT).contains(&(VatReturns, CL)));
        // Decision 6: the auditor exports but files nothing.
        assert!(pairs("auditor").iter().all(|(_, a)| matches!(a, V | E)));
        // Decision 8: the verkoper makes sales invoices final.
        assert!(pairs("verkoper").contains(&(SalesInvoices, P)));
        // The verkoper reserves stock but moves none.
        assert!(pairs("verkoper").contains(&(StockReservations, C)));
        assert!(!pairs("verkoper").contains(&(Stock, C)));
        // Decision 26 (owner, 19 Dec 2026).
        // The boekhouder: everything except user and role administration.
        let boekhouder = pairs("boekhouder");
        assert_eq!(boekhouder.len(), catalogue_pairs().count() - 19);
        assert!(!boekhouder.contains(&(Company, AD)));
        assert!(boekhouder.contains(&(Company, V)));
        assert!(!boekhouder.contains(&(Users, V)));
        assert!(!boekhouder.contains(&(Users, AD)));
        assert!(boekhouder.contains(&(AuditLog, V)));
        // The verkoper sells and invoices his orders, sees no accounting.
        let verkoper = pairs("verkoper");
        assert!(verkoper.contains(&(SalesOrders, P)));
        assert!(verkoper.contains(&(SalesInvoices, C)));
        assert!(!verkoper.contains(&(Deliveries, C)));
        for module in [
            Accounts,
            Journals,
            JournalEntries,
            Bank,
            PurchaseInvoices,
            AccountingReports,
            VatReturns,
            FiscalYears,
        ] {
            assert!(!verkoper.iter().any(|(m, _)| *m == module), "{module:?}");
        }
        // The magazijnmedewerker delivers, without orders, contacts or work.
        let magazijn = pairs("magazijnmedewerker");
        assert!(magazijn.contains(&(Deliveries, U)));
        assert!(magazijn.contains(&(Deliveries, P)));
        assert!(!magazijn.contains(&(Deliveries, C)));
        assert!(!magazijn.contains(&(Deliveries, D)));
        for module in [SalesOrders, Contacts, Work, Quotes, SalesInvoices] {
            assert!(!magazijn.iter().any(|(m, _)| *m == module), "{module:?}");
        }
    }

    /// Decision 36 (proposed): the boekhouder and the bedrijfsbeheerder
    /// manage currencies and rates; the others that make or read
    /// documents with prices see them; the magazijnmedewerker not.
    #[test]
    fn currency_rights() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        assert!(standard_role(BEDRIJFSBEHEERDER).unwrap().all_permissions());
        assert!(pairs("boekhouder").contains(&(Currencies, AD)));
        for key in [
            "financieel_directeur",
            "verkoper",
            "aankoper",
            "auditor",
            EXTERNE_ACCOUNTANT,
            LID_OVERGANG,
        ] {
            assert!(pairs(key).contains(&(Currencies, V)), "{key}");
            assert!(!pairs(key).contains(&(Currencies, AD)), "{key}");
        }
        assert!(
            !pairs("magazijnmedewerker")
                .iter()
                .any(|(m, _)| *m == Currencies)
        );
    }

    /// Decision 29 (approved by the owner, 24 Dec 2026): stock valuation and
    /// fixed assets.
    #[test]
    fn valuation_and_asset_rights() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        let has = |key: &str, module| pairs(key).iter().any(|(m, _)| *m == module);
        for key in ["verkoper", "magazijnmedewerker"] {
            assert!(!has(key, StockValuation), "{key}");
            assert!(!has(key, Assets), "{key}");
        }
        // The aankoper: landed costs (drafts), no posting, no assets.
        let aankoper = pairs("aankoper");
        assert!(aankoper.contains(&(StockValuation, C)));
        assert!(!aankoper.contains(&(StockValuation, P)));
        assert!(!has("aankoper", Assets));
        assert!(
            standard_role("bedrijfsbeheerder")
                .unwrap()
                .all_permissions()
        );
        for key in ["boekhouder", "financieel_directeur"] {
            assert!(pairs(key).contains(&(StockValuation, CL)), "{key}");
            assert!(pairs(key).contains(&(Assets, AD)), "{key}");
        }
        for key in ["auditor", EXTERNE_ACCOUNTANT] {
            for module in [StockValuation, Assets] {
                let actions: Vec<_> = pairs(key)
                    .into_iter()
                    .filter(|(m, _)| *m == module)
                    .map(|(_, a)| a)
                    .collect();
                assert_eq!(actions, vec![V, E], "{key} {module:?}");
            }
        }
        // Decision 26: purchase prices only with purchase_invoices.view;
        // the valuation shows them.
        for role in STANDARD_ROLES {
            let p = role.pairs();
            if p.contains(&(StockValuation, V)) {
                assert!(p.contains(&(PurchaseInvoices, V)), "{}", role.key);
            }
        }
    }

    /// Decision 27 (approved by the owner, 24 Dec 2026): payments.
    #[test]
    fn payment_rights() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        let boekhouder = pairs("boekhouder");
        for action in [V, C, U, D, P, E] {
            assert!(boekhouder.contains(&(Payments, action)), "{action:?}");
        }
        assert!(!boekhouder.contains(&(Payments, A)));
        assert!(!boekhouder.contains(&(Contacts, A)));
        let directeur = pairs("financieel_directeur");
        assert!(directeur.contains(&(Payments, A)));
        assert!(directeur.contains(&(Contacts, A)));
        for key in ["auditor", EXTERNE_ACCOUNTANT] {
            let payments: Vec<_> = pairs(key)
                .into_iter()
                .filter(|(m, _)| *m == Payments)
                .collect();
            assert_eq!(payments, [(Payments, V)], "{key}");
        }
        for key in ["verkoper", "aankoper", "magazijnmedewerker"] {
            assert!(!pairs(key).iter().any(|(m, _)| *m == Payments), "{key}");
        }
    }

    /// Decision 28 (approved by the owner, 24 Dec 2026): the follow-up.
    #[test]
    fn followup_rights() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        let of = |key: &str| -> Vec<Action> {
            pairs(key)
                .into_iter()
                .filter(|(m, _)| *m == Followup)
                .map(|(_, a)| a)
                .collect()
        };
        assert_eq!(of("boekhouder"), [V, U, E, AD]);
        assert_eq!(of("financieel_directeur"), [V, U, E, AD]);
        assert_eq!(of("verkoper"), [V, U]);
        assert_eq!(of("auditor"), [V, E]);
        assert_eq!(of(EXTERNE_ACCOUNTANT), [V, E]);
        assert_eq!(of("aankoper"), []);
        assert_eq!(of("magazijnmedewerker"), []);
    }

    /// Decision 31: purchase orders and receipts. The
    /// magazijnmedewerker receives without seeing orders or prices; the
    /// boekhouder only views (he matches bills through purchase_invoices);
    /// only the financieel directeur (and the bedrijfsbeheerder) approve.
    #[test]
    fn purchase_order_rights() {
        let pairs = |key: &str| standard_role(key).unwrap().pairs();
        let of = |key: &str, module: Module| -> Vec<Action> {
            pairs(key)
                .into_iter()
                .filter(|(m, _)| *m == module)
                .map(|(_, a)| a)
                .collect()
        };
        assert_eq!(of("aankoper", PurchaseOrders), [V, C, U, D, P, E, AD]);
        assert_eq!(of("aankoper", Receipts), [V, C, U, D, P, E]);
        assert_eq!(of("magazijnmedewerker", PurchaseOrders), []);
        assert_eq!(of("magazijnmedewerker", Receipts), [V, C, U, P]);
        assert_eq!(of("boekhouder", PurchaseOrders), [V, E]);
        assert_eq!(of("boekhouder", Receipts), [V, E]);
        assert_eq!(
            of("financieel_directeur", PurchaseOrders),
            [V, C, U, D, A, P, E, AD]
        );
        for key in ["auditor", EXTERNE_ACCOUNTANT] {
            assert_eq!(of(key, PurchaseOrders), [V, E], "{key}");
            assert_eq!(of(key, Receipts), [V, E], "{key}");
        }
        assert_eq!(of("verkoper", PurchaseOrders), []);
        assert_eq!(of("verkoper", Receipts), []);
        // Orders show purchase prices: only with purchase_invoices.view.
        for role in STANDARD_ROLES {
            let p = role.pairs();
            if p.contains(&(PurchaseOrders, V)) {
                assert!(p.contains(&(PurchaseInvoices, V)), "{}", role.key);
            }
        }
    }

    #[test]
    fn granted_adds_up_and_all_covers_everything() {
        let mut granted = Granted::default();
        let close = Permission::Grant(VatReturns, CL);
        assert!(!granted.allows(close));
        granted.pairs.insert(("vat_returns".into(), "close".into()));
        assert!(granted.allows(close));
        assert!(Granted::everything().allows(Permission::Grant(Users, AD)));
        assert!(Granted::default().allows(Permission::SelfService));
    }
}
