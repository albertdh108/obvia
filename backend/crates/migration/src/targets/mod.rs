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

//! What can be imported (Odoo: the model of an import) and how a row
//! becomes a record. Each target reuses the domain code of its records
//! (value objects, repositories, checks); nothing is inserted around them.

pub mod accounts;
pub mod contacts;
pub mod lookup;
pub mod opening;
pub mod products;
#[cfg(feature = "stock-valuation")]
pub mod stock;
#[cfg(feature = "ubl")]
pub mod ubl;

use crate::messages::{self, REQUIRED};
use crate::values::{DateOrder, parse_bool, parse_date, parse_decimal};
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use obvia::access::{Action, Module};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

/// What an import makes or updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Customers and suppliers (Odoo: res.partner).
    Contacts,
    /// Products with price, VAT rate and unit (Odoo: product.product).
    Products,
    /// The accounts of the old chart, mapped to (or created in) the Obvia
    /// chart (Odoo: account.account).
    Accounts,
    /// The balances per account of the opening balance.
    OpeningBalance,
    /// Open customer and supplier invoices, as open items of the opening
    /// balance (Odoo: posted, unpaid account.move).
    OpenItems,
    /// Stock on hand with a unit cost per product (Odoo: stock.quant).
    Stock,
    /// UBL invoices and credit notes as draft purchase invoices.
    Ubl,
}

impl Target {
    pub const ALL: &'static [Target] = &[
        Target::Contacts,
        Target::Products,
        Target::Accounts,
        Target::OpeningBalance,
        Target::OpenItems,
        Target::Stock,
        Target::Ubl,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Target::Contacts => "contacts",
            Target::Products => "products",
            Target::Accounts => "accounts",
            Target::OpeningBalance => "opening_balance",
            Target::OpenItems => "open_items",
            Target::Stock => "stock",
            Target::Ubl => "ubl",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.key() == key)
    }

    /// The fields a column can be mapped to; none for UBL (the file is
    /// the document).
    pub fn fields(self) -> &'static [Field] {
        match self {
            Target::Contacts => contacts::FIELDS,
            Target::Products => products::FIELDS,
            Target::Accounts => accounts::FIELDS,
            Target::OpeningBalance => opening::BALANCE_FIELDS,
            Target::OpenItems => opening::ITEM_FIELDS,
            Target::Stock => STOCK_FIELDS,
            Target::Ubl => &[],
        }
    }

    /// The model of the external ids, as Odoo names it (also for files:
    /// an Odoo CSV export carries these models' ids).
    pub fn source_model(self) -> &'static str {
        match self {
            Target::Contacts => "res.partner",
            Target::Products => "product.product",
            Target::Accounts => "account.account",
            Target::OpeningBalance => "account.move.line",
            Target::OpenItems => "account.move",
            Target::Stock => "stock.quant",
            Target::Ubl => "ubl",
        }
    }

    /// The permissions the user needs besides `data_import` (decision 33,
    /// proposed): those of the records the target makes.
    pub fn needs(self) -> &'static [(Module, Action)] {
        match self {
            Target::Contacts => &[
                (Module::Contacts, Action::Create),
                (Module::Contacts, Action::Update),
            ],
            Target::Products => &[
                (Module::Products, Action::Create),
                (Module::Products, Action::Update),
            ],
            Target::Accounts => &[
                (Module::Accounts, Action::Create),
                (Module::Accounts, Action::Update),
            ],
            Target::OpeningBalance | Target::OpenItems => &[
                (Module::OpeningBalances, Action::Create),
                (Module::OpeningBalances, Action::Update),
            ],
            Target::Stock => &[
                (Module::Stock, Action::Create),
                (Module::StockValuation, Action::Post),
            ],
            Target::Ubl => &[(Module::PurchaseInvoices, Action::Create)],
        }
    }

    /// Whether the server is built with what the target needs.
    #[allow(clippy::match_like_matches_macro)]
    pub fn built(self) -> bool {
        match self {
            Target::Stock => cfg!(feature = "stock-valuation"),
            Target::Ubl => cfg!(feature = "ubl"),
            _ => true,
        }
    }

    /// The module (app) that must be active for the company.
    pub fn module(self) -> Option<&'static str> {
        match self {
            Target::Stock => Some("stock_valuation"),
            Target::Ubl => Some("peppol"),
            _ => None,
        }
    }

    /// Whether the target reads rows of a CSV or XLSX file (else UBL).
    pub fn tabular(self) -> bool {
        self != Target::Ubl
    }

    /// Whether the target can be fetched from Odoo.
    pub fn from_odoo(self) -> bool {
        self != Target::Ubl
    }
}

/// The kind of a field's values, for the screen and the example file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Number,
    Date,
    Bool,
    /// An id or a code (external id, account code, product reference).
    Code,
}

/// A field a column can be mapped to.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct Field {
    pub key: &'static str,
    pub required: bool,
    pub kind: Kind,
    /// Header names that suggest this field, normalized
    /// (`values::normalize`), in the four languages and as Odoo exports
    /// them; the field key itself always matches.
    #[serde(skip)]
    pub synonyms: &'static [&'static str],
    /// A value for the example file (made up).
    pub example: &'static str,
}

/// The fields of the stock target (here, so the list is there in every
/// build; the target itself needs the stock valuation crate).
pub const STOCK_FIELDS: &[Field] = &[
    Field {
        key: "product",
        required: true,
        kind: Kind::Code,
        synonyms: &[
            "product",
            "productid",
            "artikel",
            "produit",
            "termek",
            "productreference",
            "internalreference",
            "defaultcode",
            "sku",
        ],
        example: "ZP-400",
    },
    Field {
        key: "warehouse",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "warehouse",
            "magazijn",
            "entrepot",
            "raktar",
            "location",
            "locatie",
            "emplacement",
            "warehouseid",
        ],
        example: "Hoofdmagazijn",
    },
    Field {
        key: "quantity",
        required: true,
        kind: Kind::Number,
        synonyms: &[
            "quantity",
            "qty",
            "aantal",
            "hoeveelheid",
            "quantite",
            "mennyiseg",
            "onhand",
            "quantityonhand",
            "voorraad",
            "stock",
        ],
        example: "12",
    },
    Field {
        key: "unit_cost",
        required: true,
        kind: Kind::Number,
        synonyms: &[
            "unitcost",
            "cost",
            "kostprijs",
            "aankoopprijs",
            "costprice",
            "standardprice",
            "prixderevient",
            "cout",
            "beszerzesiar",
            "onkoltseg",
            "valuation",
        ],
        example: "180,00",
    },
];

/// One row of the file, as the mapping reads it: the value per field.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    /// The line of the file (1 = the first data line).
    pub number: usize,
    pub values: HashMap<&'static str, String>,
}

impl Row {
    /// The trimmed value of a field; `None` when not mapped or empty.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.values
            .get(key)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
    }

    /// Whether the field is mapped (a column was chosen for it), even when
    /// this row leaves it empty: only mapped fields change a record.
    /// The record's database id in Odoo (the fetch gives it; an Odoo
    /// export's `.id` column), when the row has one.
    pub fn odoo_id(&self) -> Option<i64> {
        self.text("odoo_id").and_then(|t| t.trim().parse().ok())
    }

    pub fn has(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }
}

/// A problem of a row (or, with row 0, of the file).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Problem {
    pub field: Option<String>,
    /// A catalog key, `{0}` filled in.
    pub message: String,
    pub value: Option<String>,
    /// A warning does not stop the import.
    pub warning: bool,
}

impl Problem {
    pub fn error(field: Option<&str>, message: impl Into<String>) -> Self {
        Problem {
            field: field.map(str::to_string),
            message: message.into(),
            value: None,
            warning: false,
        }
    }

    pub fn warning(field: Option<&str>, message: impl Into<String>) -> Self {
        Problem {
            warning: true,
            ..Problem::error(field, message)
        }
    }

    pub fn with_value(mut self, value: &str) -> Self {
        self.value = Some(value.chars().take(200).collect());
        self
    }
}

/// A catalog text with its `{0}` (and `{1}`, `{2}`) filled in.
pub fn fill(message: &str, values: &[&str]) -> String {
    values
        .iter()
        .enumerate()
        .fold(message.to_string(), |text, (i, value)| {
            text.replace(&format!("{{{i}}}"), value)
        })
}

/// What happened to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Created,
    Updated,
    /// Found, and already as the file has it.
    Unchanged,
}

/// The outcome of a row and the warnings it gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub outcome: Outcome,
    pub warnings: Vec<Problem>,
}

impl From<Outcome> for Done {
    fn from(outcome: Outcome) -> Self {
        Done {
            outcome,
            warnings: Vec::new(),
        }
    }
}

/// How the values of a job are read, and by whom it runs.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub job: Uuid,
    pub user: Uuid,
    /// The namespace of the external ids: `import` or `odoo`, and the
    /// source's name within it.
    pub source: lookup::Source,
    pub target: Target,
    pub decimal: char,
    pub dates: DateOrder,
    /// Dates may be Excel serial numbers (the file came from XLSX).
    pub excel_dates: bool,
    /// Whether a record without an external id may be matched by its VAT
    /// number, code or name (on by default; Odoo always creates).
    pub match_existing: bool,
    /// Accounts: create a missing account (when the row has a name).
    pub create_accounts: bool,
    /// The company's country (ISO code): the default of addresses.
    pub country: String,
}

impl Ctx {
    pub fn decimal(&self, row: &Row, key: &str) -> Result<Option<BigDecimal>, Problem> {
        match row.text(key) {
            None => Ok(None),
            Some(text) => parse_decimal(text, self.decimal)
                .map_err(|m| Problem::error(Some(key), m).with_value(text)),
        }
    }

    pub fn date(&self, row: &Row, key: &str) -> Result<Option<NaiveDate>, Problem> {
        match row.text(key) {
            None => Ok(None),
            Some(text) => parse_date(text, self.dates, self.excel_dates)
                .map_err(|m| Problem::error(Some(key), m).with_value(text)),
        }
    }

    /// A yes/no value; Odoo's ranks (`customer_rank` 3) count as yes when
    /// above zero.
    pub fn flag(&self, row: &Row, key: &str) -> Result<Option<bool>, Problem> {
        match row.text(key) {
            None => Ok(None),
            Some(text) => match text.parse::<i64>() {
                Ok(n) => Ok(Some(n > 0)),
                Err(_) => {
                    parse_bool(text).map_err(|m| Problem::error(Some(key), m).with_value(text))
                }
            },
        }
    }

    pub fn required<'r>(&self, row: &'r Row, key: &str) -> Result<&'r str, Problem> {
        row.text(key)
            .ok_or_else(|| Problem::error(Some(key), REQUIRED))
    }
}

/// Collects the errors of several values of a row, so the report shows
/// them all at once.
#[derive(Debug, Default)]
pub struct Problems(pub Vec<Problem>);

impl Problems {
    pub fn take<T>(&mut self, value: Result<T, Problem>) -> Option<T> {
        match value {
            Ok(v) => Some(v),
            Err(p) => {
                self.0.push(p);
                None
            }
        }
    }

    pub fn push(&mut self, problem: Problem) {
        self.0.push(problem);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn into_result(self) -> Result<(), Vec<Problem>> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(self.0)
        }
    }
}

/// The errors of a value object (the `…UserInputError` structs of the
/// core, serialized: field to message, nested for addresses) as problems.
pub fn problems_of(errors: &serde_json::Value, prefix: &str) -> Vec<Problem> {
    let mut out = Vec::new();
    if let Some(map) = errors.as_object() {
        for (field, value) in map {
            let name = if prefix.is_empty() {
                field.clone()
            } else {
                format!("{prefix}.{field}")
            };
            match value {
                serde_json::Value::String(message) => {
                    out.push(Problem::error(Some(&name), message.clone()))
                }
                serde_json::Value::Object(_) => out.extend(problems_of(value, &name)),
                _ => {}
            }
        }
    }
    out
}

/// A database error inside a row: the row is not saved, the rest goes on
/// (its savepoint is rolled back).
pub fn db_problem(e: impl std::fmt::Display) -> Problem {
    Problem::error(None, fill(messages::ROW_NOT_SAVED, &[&e.to_string()]))
}

/// The import of one target: one call per row inside the job's
/// transaction, then `finish` (checks over the whole file, such as the
/// balance of the opening balance). An error of `finish` stops the import.
#[async_trait]
pub trait Importer: Send {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>>;

    async fn finish(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
    ) -> Result<Vec<Problem>, Vec<Problem>> {
        let _ = (conn, ctx);
        Ok(Vec::new())
    }
}

/// The importer of a target, prepared on the job's transaction.
pub async fn importer(conn: &mut PgConnection, ctx: &Ctx) -> Result<Box<dyn Importer>, Problem> {
    Ok(match ctx.target {
        Target::Contacts => Box::new(contacts::Contacts::new(conn).await?),
        Target::Products => Box::new(products::Products::new(conn).await?),
        Target::Accounts => Box::new(accounts::Accounts::default()),
        Target::OpeningBalance => Box::new(opening::Opening::new(conn, false).await?),
        Target::OpenItems => Box::new(opening::Opening::new(conn, true).await?),
        #[cfg(feature = "stock-valuation")]
        Target::Stock => Box::new(stock::Stock::new(conn).await?),
        #[cfg(feature = "ubl")]
        Target::Ubl => Box::new(ubl::Ubl::new(conn).await?),
        #[allow(unreachable_patterns)]
        _ => return Err(Problem::error(None, messages::TARGET_NOT_BUILT)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_has_a_key_and_its_fields_are_unique() {
        for target in Target::ALL {
            assert_eq!(Target::parse(target.key()), Some(*target));
            let mut keys: Vec<&str> = target.fields().iter().map(|f| f.key).collect();
            keys.sort();
            let before = keys.len();
            keys.dedup();
            assert_eq!(before, keys.len(), "{target:?}");
            for field in target.fields() {
                for s in field.synonyms {
                    assert_eq!(*s, crate::values::normalize(s), "{target:?} {}", field.key);
                }
            }
        }
        assert!(!Target::Ubl.tabular());
        assert_eq!(fill("a {0} b {1}", &["x", "y"]), "a x b y");
    }

    #[test]
    fn value_object_errors_become_problems() {
        let errors = serde_json::json!({
            "name": "A mező kitöltése kötelező",
            "email": null,
            "billing_address": {"postal_code": "Hibás"}
        });
        let problems = problems_of(&errors, "");
        assert_eq!(problems.len(), 2);
        assert!(
            problems
                .iter()
                .any(|p| p.field.as_deref() == Some("billing_address.postal_code"))
        );
    }
}
