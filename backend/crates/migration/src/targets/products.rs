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

//! Products (Odoo: product.product) with their sale price, VAT rate, unit
//! and revenue account. A row becomes a `ProductUserInput` of the core and
//! is stored by the products repository. Products have no reference
//! column: the reference (Odoo `default_code`) is kept as an external id,
//! so a later file (stock) can name the product by it.

use super::lookup::{self, PRODUCT_CODE_MODEL};
use super::{
    Ctx, Done, Field, Importer, Kind, Outcome, Problem, Problems, Row, db_problem, fill,
    problems_of,
};
use crate::messages::{ACCOUNT_UNKNOWN, DUPLICATE_IN_FILE, TAX_NOT_FOUND};
use crate::values::parse_decimal;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use obvia::tenant::products::dto::user_input::{ProductUserInput, ProductUserInputHelper};
use obvia::tenant::products::repository::{insert_on, update_on};
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

pub const FIELDS: &[Field] = &[
    Field {
        key: "external_id",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "externalid",
            "id",
            "externeid",
            "identifiantexterne",
            "kulsoazonosito",
            "xmlid",
        ],
        example: "prod-001",
    },
    Field {
        key: "odoo_id",
        required: false,
        kind: Kind::Code,
        synonyms: &["odooid", "databaseid"],
        example: "",
    },
    Field {
        key: "default_code",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "defaultcode",
            "internalreference",
            "reference",
            "referenceinterne",
            "sku",
            "code",
            "productcode",
            "artikelnummer",
            "artikelcode",
            "internereferentie",
            "cikkszam",
            "itemcode",
        ],
        example: "ZP-400",
    },
    Field {
        key: "name",
        required: true,
        kind: Kind::Text,
        synonyms: &[
            "name",
            "naam",
            "nom",
            "nev",
            "productname",
            "productnaam",
            "omschrijvingkort",
            "designation",
            "termeknev",
            "product",
        ],
        example: "Zonnepaneel 400 W",
    },
    Field {
        key: "description",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "description",
            "descriptionsale",
            "salesdescription",
            "omschrijving",
            "beschrijving",
            "leiras",
        ],
        example: "Proefproduct",
    },
    Field {
        key: "unit",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "unit",
            "uom",
            "uomid",
            "unitofmeasure",
            "eenheid",
            "maateenheid",
            "unite",
            "unitedemesure",
            "mertekegyseg",
        ],
        example: "stuk",
    },
    Field {
        key: "sale_price",
        required: false,
        kind: Kind::Number,
        synonyms: &[
            "saleprice",
            "salesprice",
            "listprice",
            "lstprice",
            "price",
            "unitprice",
            "prijs",
            "verkoopprijs",
            "eenheidsprijs",
            "prix",
            "prixdevente",
            "eladasiar",
            "ar",
        ],
        example: "250,00",
    },
    Field {
        key: "vat_rate",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "vatrate",
            "vat",
            "btw",
            "btwtarief",
            "tva",
            "tauxtva",
            "taxes",
            "taxesid",
            "customertaxes",
            "tax",
            "afa",
            "afakulcs",
        ],
        example: "21",
    },
    Field {
        key: "revenue_account",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "revenueaccount",
            "incomeaccount",
            "propertyaccountincomeid",
            "opbrengstrekening",
            "omzetrekening",
            "comptedeproduits",
            "arbevetelszamla",
        ],
        example: "700000",
    },
    Field {
        key: "active",
        required: false,
        kind: Kind::Bool,
        synonyms: &["active", "actief", "actif", "aktiv", "status"],
        example: "1",
    },
];

/// The rate in a text: `21`, `21%`, `21,00`, `VAT 21% (goods)`.
pub fn rate_in(text: &str) -> Option<BigDecimal> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let number: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    parse_decimal(number.trim_end_matches(['.', ',']), ',')
        .ok()
        .flatten()
}

/// A usable tax of the company's country with this rate: the default one
/// first, then a standard or reduced rate for goods.
async fn tax_by_rate(
    conn: &mut PgConnection,
    country: &str,
    rate: &BigDecimal,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT id FROM taxes
         WHERE deleted_at IS NULL AND status = 'active' AND country_code = $1
           AND ((is_rate_applicable AND rate = $2) OR ($2 = 0 AND NOT is_rate_applicable))
         ORDER BY is_default DESC,
                  (tax_category IN ('S', 'standard', 'reduced', 'Z')) DESC,
                  (supply_kind IS NULL OR supply_kind = 'goods') DESC,
                  created_at
         LIMIT 1",
    )
    .bind(country)
    .bind(rate)
    .fetch_optional(&mut *conn)
    .await
}

async fn tax_by_name(conn: &mut PgConnection, name: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT id FROM taxes WHERE deleted_at IS NULL AND status = 'active'
           AND lower(btrim(description)) = lower(btrim($1)) ORDER BY is_default DESC LIMIT 1",
    )
    .bind(name)
    .fetch_optional(&mut *conn)
    .await
}

#[derive(sqlx::FromRow)]
struct Existing {
    name: String,
    description: Option<String>,
    unit_of_measure_id: Option<Uuid>,
    status: String,
    sale_price: Option<BigDecimal>,
    default_tax_id: Option<Uuid>,
    revenue_account_id: Option<Uuid>,
}

async fn helper_of(conn: &mut PgConnection, id: Uuid) -> sqlx::Result<ProductUserInputHelper> {
    let e: Existing = sqlx::query_as(
        "SELECT name, description, unit_of_measure_id, status, sale_price, default_tax_id,
                revenue_account_id
         FROM products WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(ProductUserInputHelper {
        id: Some(id.to_string()),
        name: e.name,
        description: e.description.unwrap_or_default(),
        unit_of_measure_id: e
            .unit_of_measure_id
            .map(|u| u.to_string())
            .unwrap_or_else(|| "other".into()),
        new_unit_of_measure: String::new(),
        status: e.status,
        sale_price: e
            .sale_price
            .map(|p| p.normalized().to_plain_string())
            .unwrap_or_default(),
        default_tax_id: e.default_tax_id.map(|t| t.to_string()),
        revenue_account_id: e.revenue_account_id.map(|a| a.to_string()),
    })
}

pub struct Products {
    /// Units of products by lower-case name.
    units: HashMap<String, Uuid>,
    /// The unit of a new product without one: the most used.
    default_unit: Option<Uuid>,
    seen: HashMap<String, usize>,
}

/// The unit a new product gets when the file has none and the company has
/// no unit yet (Odoo's default unit).
const FALLBACK_UNIT: &str = "Units";

impl Products {
    pub async fn new(conn: &mut PgConnection) -> Result<Self, Problem> {
        let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT u.id, u.unit_of_measure,
                    (SELECT count(*) FROM products p WHERE p.unit_of_measure_id = u.id AND p.deleted_at IS NULL)
             FROM units_of_measure u
             WHERE u.deleted_at IS NULL AND (u.module = 'products' OR u.module IS NULL)
             ORDER BY 3 DESC, u.created_at",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db_problem)?;
        Ok(Products {
            default_unit: rows.first().map(|r| r.0),
            units: rows
                .into_iter()
                .map(|(id, name, _)| (name.to_lowercase(), id))
                .collect(),
            seen: HashMap::new(),
        })
    }

    async fn existing(
        &self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Option<Uuid>, Problem> {
        if let Some(ext) = row.text("external_id")
            && let Some(id) = lookup::find(
                conn,
                &ctx.source,
                "product.product",
                ext,
                row.odoo_id(),
                "products",
            )
            .await
            .map_err(db_problem)?
        {
            return Ok(Some(id));
        }
        if let Some(code) = row.text("default_code")
            && let Some(id) = lookup::find(
                conn,
                &ctx.source,
                PRODUCT_CODE_MODEL,
                code,
                None,
                "products",
            )
            .await
            .map_err(db_problem)?
        {
            return Ok(Some(id));
        }
        if ctx.match_existing
            && row.text("external_id").is_none()
            && let Some(name) = row.text("name")
        {
            return lookup::product_by_name(conn, name, "name").await;
        }
        Ok(None)
    }
}

#[async_trait]
impl Importer for Products {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let mut p = Problems::default();
        let name = p.take(ctx.required(row, "name").map(str::to_string));
        let key = row
            .text("external_id")
            .map(|e| format!("id:{e}"))
            .or_else(|| row.text("default_code").map(|c| format!("code:{c}")))
            .or_else(|| name.as_ref().map(|n| format!("name:{}", n.to_lowercase())));
        if let Some(key) = &key
            && let Some(first) = self.seen.get(key)
        {
            return Err(vec![Problem::error(
                None,
                fill(DUPLICATE_IN_FILE, &[&first.to_string()]),
            )]);
        }
        let existing = p.take(self.existing(conn, ctx, row).await).flatten();
        let before = match existing {
            Some(id) => Some(helper_of(conn, id).await.map_err(|e| vec![db_problem(e)])?),
            None => None,
        };
        let mut h = before.clone().unwrap_or_else(|| ProductUserInputHelper {
            id: None,
            name: String::new(),
            description: String::new(),
            unit_of_measure_id: self
                .default_unit
                .map(|u| u.to_string())
                .unwrap_or_else(|| "other".into()),
            new_unit_of_measure: if self.default_unit.is_some() {
                String::new()
            } else {
                FALLBACK_UNIT.into()
            },
            status: "active".into(),
            sale_price: String::new(),
            default_tax_id: None,
            revenue_account_id: None,
        });
        if let Some(name) = &name {
            h.name = name.clone();
        }
        if row.has("description") {
            h.description = row.text("description").unwrap_or_default().to_string();
        }
        if let Some(unit) = row.text("unit") {
            match self.units.get(&unit.to_lowercase()) {
                Some(id) => {
                    h.unit_of_measure_id = id.to_string();
                    h.new_unit_of_measure = String::new();
                }
                None => {
                    h.unit_of_measure_id = "other".into();
                    h.new_unit_of_measure = unit.to_string();
                }
            }
        }
        if row.has("sale_price") {
            h.sale_price = p
                .take(ctx.decimal(row, "sale_price"))
                .flatten()
                .map(|v| v.normalized().to_plain_string())
                .unwrap_or_default();
        }
        if let Some(active) = p.take(ctx.flag(row, "active")).flatten() {
            h.status = if active { "active" } else { "inactive" }.into();
        }
        if row.has("vat_rate") {
            h.default_tax_id = match row.text("vat_rate") {
                None => None,
                Some(text) => {
                    let found = match rate_in(text) {
                        Some(rate) => tax_by_rate(conn, &ctx.country, &rate).await,
                        None => tax_by_name(conn, text).await,
                    }
                    .map_err(|e| vec![db_problem(e)])?;
                    if found.is_none() {
                        p.push(
                            Problem::error(Some("vat_rate"), fill(TAX_NOT_FOUND, &[text]))
                                .with_value(text),
                        );
                    }
                    found.map(|id| id.to_string())
                }
            };
        }
        if row.has("revenue_account") {
            h.revenue_account_id = match row.text("revenue_account") {
                None => None,
                Some(code) => {
                    match lookup::account(conn, &ctx.source, code, "revenue_account").await {
                        Ok((id, _, true)) => Some(id.to_string()),
                        Ok(_) => {
                            p.push(
                                Problem::error(
                                    Some("revenue_account"),
                                    fill(ACCOUNT_UNKNOWN, &[code]),
                                )
                                .with_value(code),
                            );
                            None
                        }
                        Err(problem) => {
                            p.push(problem);
                            None
                        }
                    }
                }
            };
        }
        p.into_result()?;
        if let Some(key) = key {
            self.seen.insert(key, row.number);
        }
        let unchanged = before
            .as_ref()
            .is_some_and(|b| serde_json::to_value(b).ok() == serde_json::to_value(&h).ok());
        let mut made_unit: Option<(String, Uuid)> = None;
        let (id, outcome) = match existing {
            Some(id) if unchanged => (id, Outcome::Unchanged),
            _ => {
                let new_unit =
                    (h.unit_of_measure_id == "other").then(|| h.new_unit_of_measure.to_lowercase());
                let input = ProductUserInput::try_from(h)
                    .map_err(|e| problems_of(&serde_json::to_value(&e).unwrap_or_default(), ""))?;
                let made = match existing {
                    Some(_) => update_on(conn, &input, ctx.user).await,
                    None => insert_on(conn, &input, ctx.user).await,
                }
                .map_err(|e| vec![db_problem(e)])?;
                if let Some(unit) = new_unit {
                    made_unit = Some((unit, made.unit_of_measure_id));
                }
                (
                    made.id,
                    if existing.is_some() {
                        Outcome::Updated
                    } else {
                        Outcome::Created
                    },
                )
            }
        };
        if let Some(ext) = row.text("external_id") {
            lookup::remember(
                conn,
                &ctx.source,
                "product.product",
                ext,
                row.odoo_id(),
                "products",
                id,
                ctx.job,
            )
            .await
            .map_err(|e| vec![db_problem(e)])?;
        }
        if let Some(code) = row.text("default_code") {
            lookup::remember(
                conn,
                &ctx.source,
                PRODUCT_CODE_MODEL,
                code,
                None,
                "products",
                id,
                ctx.job,
            )
            .await
            .map_err(|e| vec![db_problem(e)])?;
        }
        // A unit made for this row serves the next rows too; kept only
        // now, when the row can no longer fail (a failed row's savepoint
        // takes the unit away again).
        if let Some((unit, unit_id)) = made_unit {
            self.units.insert(unit, unit_id);
            self.default_unit.get_or_insert(unit_id);
        }
        Ok(Done::from(outcome))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_in_tax_names() {
        let r = |t: &str| rate_in(t).map(|v| v.normalized().to_string());
        assert_eq!(r("21"), Some("21".into()));
        assert_eq!(r("21%"), Some("21".into()));
        assert_eq!(r("VAT 6% (goods)"), Some("6".into()));
        assert_eq!(r("5,5 %"), Some("5.5".into()));
        assert_eq!(r("21.00"), Some("21".into()));
        assert_eq!(r("exempt"), None);
    }
}
