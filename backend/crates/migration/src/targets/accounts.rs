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

//! The accounts of the old chart (Odoo: account.account). Each row maps an
//! old code to an account of the Obvia chart: the account named in
//! `obvia_code`, else the account with the same code, else (when the job
//! allows it and the row has a name) a new account. The mapping is kept as
//! an external id, so the opening balance, the open items and the
//! contacts can name the old codes.

use super::{
    Ctx, Done, Field, Importer, Kind, Outcome, Problem, Problems, Row, db_problem, fill, lookup,
    problems_of,
};
use crate::messages::{ACCOUNT_NOT_CREATED, ACCOUNT_TARGET_MISSING, DUPLICATE_IN_FILE};
use async_trait::async_trait;
use obvia::tenant::accounts::dto::user_input::{AccountUserInput, AccountUserInputHelper};
use obvia::tenant::accounts::repository::insert_account;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

pub const FIELDS: &[Field] = &[
    Field {
        key: "code",
        required: true,
        kind: Kind::Code,
        synonyms: &[
            "code",
            "accountcode",
            "rekening",
            "rekeningnummer",
            "compte",
            "numerodecompte",
            "szamlaszam",
            "account",
        ],
        example: "604000",
    },
    Field {
        key: "name",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "name",
            "naam",
            "nom",
            "nev",
            "accountname",
            "omschrijving",
            "libelle",
            "megnevezes",
        ],
        example: "Aankopen handelsgoederen",
    },
    Field {
        key: "obvia_code",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "obviacode",
            "newcode",
            "nieuwerekening",
            "nieuwecode",
            "nouveaucompte",
            "ujszamlaszam",
            "target",
            "mappedto",
        ],
        example: "604000",
    },
];

#[derive(Default)]
pub struct Accounts {
    seen: HashMap<String, usize>,
}

const MODEL: &str = "account.account";
const TABLE: &str = "accounting_accounts";

async fn by_code(conn: &mut PgConnection, code: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT id FROM accounting_accounts WHERE code = $1")
        .bind(code)
        .fetch_optional(&mut *conn)
        .await
}

async fn create(
    conn: &mut PgConnection,
    code: &str,
    name: &str,
    sub: Uuid,
) -> Result<Uuid, Vec<Problem>> {
    let input = AccountUserInput::try_from(AccountUserInputHelper {
        id: None,
        code: code.to_string(),
        name: name.to_string(),
        allows_posting: true,
        is_active: true,
        fiche_28150_box: None,
        reference_code: None,
    })
    .map_err(|e| problems_of(&serde_json::to_value(&e).unwrap_or_default(), ""))?;
    insert_account(conn, input, sub)
        .await
        .map(|a| a.id)
        .map_err(|e| vec![db_problem(e)])
}

#[async_trait]
impl Importer for Accounts {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let mut p = Problems::default();
        let code = p.take(ctx.required(row, "code").map(str::to_string));
        p.into_result()?;
        let code = code.unwrap_or_default();
        if let Some(first) = self.seen.get(&code) {
            return Err(vec![
                Problem::error(Some("code"), fill(DUPLICATE_IN_FILE, &[&first.to_string()]))
                    .with_value(&code),
            ]);
        }
        let target = row.text("obvia_code").unwrap_or(&code).to_string();
        let name = row.text("name");
        let before = lookup::find(conn, &ctx.source_system, MODEL, &code, TABLE)
            .await
            .map_err(|e| vec![db_problem(e)])?;
        let (id, created) = match by_code(conn, &target)
            .await
            .map_err(|e| vec![db_problem(e)])?
        {
            Some(id) => (id, false),
            None => match name {
                Some(name) if ctx.create_accounts => {
                    (create(conn, &target, name, ctx.user).await?, true)
                }
                _ if row.text("obvia_code").is_some() => {
                    return Err(vec![
                        Problem::error(
                            Some("obvia_code"),
                            fill(ACCOUNT_TARGET_MISSING, &[&target]),
                        )
                        .with_value(&target),
                    ]);
                }
                _ => {
                    return Err(vec![
                        Problem::error(Some("code"), fill(ACCOUNT_NOT_CREATED, &[&code]))
                            .with_value(&code),
                    ]);
                }
            },
        };
        self.seen.insert(code.clone(), row.number);
        if before == Some(id) {
            return Ok(Done::from(Outcome::Unchanged));
        }
        lookup::remember(conn, &ctx.source_system, MODEL, &code, TABLE, id, ctx.job)
            .await
            .map_err(|e| vec![db_problem(e)])?;
        Ok(Done::from(if created {
            Outcome::Created
        } else {
            Outcome::Updated
        }))
    }
}
