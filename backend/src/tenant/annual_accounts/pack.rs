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

//! The country-pack data of the annual accounts: per model the table cells
//! of the taxonomy (generated, `countries/be/annual_accounts/<version>/<model>.json`) and the mapping from
//! accounts to rubric codes (written by hand, `mapping.json` in the same folder).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The version of the CBSO taxonomy the pack data comes from.
/// The NBB taxonomy version of the model files.
pub fn taxonomy() -> &'static str {
    &crate::countries::be::taxonomy(crate::countries::be::today()).version
}

/// A file of the NBB taxonomy version valid today (`countries/be/annual_accounts/`).
pub fn be_file(name: &str) -> &'static str {
    crate::countries::be::annual_accounts_file(name, crate::countries::be::today())
}

/// The annual-account models Obvia can make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Model {
    /// Micro, without capital (BV).
    #[serde(rename = "m87-f")]
    M87,
    /// Abbreviated, without capital.
    #[serde(rename = "m81-f")]
    M81,
    /// Micro, with capital (NV).
    #[serde(rename = "m07-f")]
    M07,
    /// Abbreviated, with capital.
    #[serde(rename = "m01-f")]
    M01,
}

impl Model {
    pub const ALL: [Model; 4] = [Model::M87, Model::M81, Model::M07, Model::M01];

    pub fn code(self) -> &'static str {
        match self {
            Model::M87 => "m87-f",
            Model::M81 => "m81-f",
            Model::M07 => "m07-f",
            Model::M01 => "m01-f",
        }
    }

    pub fn parse(text: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.code() == text)
    }

    /// Micro models (no notes on debts, no statement of the employees'
    /// training).
    pub fn is_micro(self) -> bool {
        matches!(self, Model::M87 | Model::M07)
    }

    pub fn with_capital(self) -> bool {
        matches!(self, Model::M07 | Model::M01)
    }

    pub fn pack(self) -> &'static ModelPack {
        match self {
            Model::M87 => &M87,
            Model::M81 => &M81,
            Model::M07 => &M07,
            Model::M01 => &M01,
        }
    }
}

pub type Labels = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Current,
    Previous,
}

/// A row or column of a table.
#[derive(Clone, Debug, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub depth: u32,
    #[serde(default, rename = "abstract")]
    pub is_abstract: bool,
    #[serde(default)]
    pub rub: Option<String>,
    #[serde(default)]
    pub label: Labels,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Table {
    pub section: String,
    pub id: String,
    pub rows: Vec<Node>,
    pub columns: Vec<Node>,
}

/// A cell that can be filed: a rubric code in a period, with its XBRL
/// metric and dimensions.
#[derive(Clone, Debug, Deserialize)]
pub struct Cell {
    pub code: String,
    pub section: String,
    pub table: String,
    pub row: String,
    pub column: String,
    pub metric: String,
    pub period: Period,
    pub dims: BTreeMap<String, String>,
}

impl Cell {
    /// Amounts in euro (`met:am*`), as opposed to numbers of people,
    /// hours, shares.
    pub fn is_amount(&self) -> bool {
        self.metric.starts_with("met:am")
    }
}

#[derive(Debug, Deserialize)]
pub struct ModelPack {
    pub note: String,
    pub model: String,
    pub schema_ref: String,
    pub namespaces: BTreeMap<String, String>,
    pub tables: Vec<Table>,
    pub cells: Vec<Cell>,
}

impl ModelPack {
    pub fn cell(&self, code: &str, period: Period) -> Option<&Cell> {
        self.cells
            .iter()
            .find(|c| c.code == code && c.period == period)
    }

    pub fn cells_in(&self, period: Period) -> impl Iterator<Item = &Cell> {
        self.cells.iter().filter(move |c| c.period == period)
    }
}

fn parse(source: &str) -> ModelPack {
    serde_json::from_str(source).expect("annual-account pack is valid")
}

static M87: LazyLock<ModelPack> = LazyLock::new(|| parse(be_file("m87-f.json")));
static M81: LazyLock<ModelPack> = LazyLock::new(|| parse(be_file("m81-f.json")));
static M07: LazyLock<ModelPack> = LazyLock::new(|| parse(be_file("m07-f.json")));
static M01: LazyLock<ModelPack> = LazyLock::new(|| parse(be_file("m01-f.json")));

/// How a rubric is computed from the books: see the note in mapping.json.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    #[serde(default)]
    pub debit: Vec<String>,
    #[serde(default)]
    pub credit: Vec<String>,
    #[serde(default)]
    pub debit_positive: Vec<String>,
    #[serde(default)]
    pub credit_positive: Vec<String>,
    #[serde(default)]
    pub except: Vec<String>,
    #[serde(default)]
    pub sum: Vec<String>,
    #[serde(default)]
    pub minus: Vec<String>,
    /// A total that also has its own accounts (13): not a leaf.
    #[serde(default)]
    pub total: bool,
}

impl Spec {
    pub fn has_accounts(&self) -> bool {
        !(self.debit.is_empty()
            && self.credit.is_empty()
            && self.debit_positive.is_empty()
            && self.credit_positive.is_empty())
    }
}

#[derive(Debug, Deserialize)]
pub struct Mapping {
    pub rubrics: BTreeMap<String, Spec>,
    #[serde(default)]
    pub models: BTreeMap<String, BTreeMap<String, Spec>>,
}

impl Mapping {
    pub fn spec(&self, model: Model, code: &str) -> Option<&Spec> {
        self.models
            .get(model.code())
            .and_then(|m| m.get(code))
            .or_else(|| self.rubrics.get(code))
    }
}

pub static MAPPING: LazyLock<Mapping> =
    LazyLock::new(|| serde_json::from_str(be_file("mapping.json")).expect("mapping.json is valid"));
