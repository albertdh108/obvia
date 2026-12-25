/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use std::collections::HashMap;

use crate::common::dto::PaginatorMeta;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::common::model::SelectOption;
use crate::common::query_parser::ResourceQuery;
use crate::tenant::address::repository::{
    delete_address_by_id, get_resolved_addresses_by_ids, insert_address, update_address,
};
use crate::tenant::customers::dto::ContactRole;
use crate::tenant::customers::dto::user_input::CustomerUserInput;
use crate::tenant::customers::model::{Customer, CustomerFull, CustomerResolved};
use crate::tenant::customers::types::customer::{CustomerFilterBy, CustomerOrderBy};
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};

use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait CustomersRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Customer>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<CustomerResolved>;
    async fn get_full(&self, id: Uuid) -> RepositoryResult<CustomerFull>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<CustomerOrderBy, CustomerFilterBy>,
        role: ContactRole,
    ) -> RepositoryResult<(PaginatorMeta, Vec<CustomerResolved>)>;
    async fn get_select_list_items(&self, role: ContactRole)
    -> RepositoryResult<Vec<SelectOption>>;
    async fn insert(
        &self,
        customer_user_input: &CustomerUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Customer>;
    async fn update(
        &self,
        customer_user_input: &CustomerUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Customer>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
}

#[async_trait]
impl CustomersRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Customer> {
        Ok(sqlx::query_as::<_, Customer>(
            r#"
            SELECT *
            FROM customers
            WHERE customers.deleted_at IS NULL
                AND customers.id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<CustomerResolved> {
        get_resolved_by_id(self, id, false).await
    }

    async fn get_full(&self, id: Uuid) -> RepositoryResult<CustomerFull> {
        get_full(self, id, false).await
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<CustomerOrderBy, CustomerFilterBy>,
        role: ContactRole,
    ) -> RepositoryResult<(PaginatorMeta, Vec<CustomerResolved>)> {
        // Security: a fixed text per role.
        let role_clause = match role {
            ContactRole::Any => "",
            ContactRole::Customer => " AND customers.is_customer",
            ContactRole::Supplier => " AND customers.is_supplier",
        };
        let total: (i64,) = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                // TODO: check pg_trgm
                sqlx::query_as(AssertSqlSafe(format!(
                    r#"SELECT COUNT(*) FROM customers
                           WHERE deleted_at IS NULL{role_clause}
                               AND ($1::TEXT IS NULL OR customers.{filter_by}::TEXT ILIKE '%' || $1 || '%')"#
                )))
                .bind(value_unchecked)
                .fetch_one(self)
                .await?
            }
            (_, _) => {
                sqlx::query_as(AssertSqlSafe(format!(
                    "SELECT COUNT(*) FROM customers WHERE deleted_at IS NULL{role_clause}"
                )))
                .fetch_one(self)
                .await?
            }
        };

        let order_by_clause = match (
            query_params.ordering().order_by(), // Security: ValueObject
            query_params.ordering().order(),    // Security: enum
        ) {
            (Some(order_by), Some(order)) => format!("ORDER BY customers.{order_by} {order}"),
            (_, _) => "ORDER BY customers.updated_at DESC".to_string(),
        };

        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;

        let customers = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                let sql = format!(
                    r#"
                        SELECT
                            customers.id as id,
                            customers.name as name,
                            customers.contact_name as contact_name,
                            customers.email as email,
                            customers.phone_number as phone_number,
                            customers.vat_number as vat_number,
                            customers.language as language,
                            customers.payment_days as payment_days,
                            customers.is_customer as is_customer,
                            customers.is_supplier as is_supplier,
                            customers.iban as iban,
                            customers.bic as bic,
                            customers.expense_account_id as expense_account_id,
                            customers.peppol_id as peppol_id,
                            customers.on_peppol as on_peppol,
                            customers.peppol_checked_at as peppol_checked_at,
                            customers.status as status,
                            customers.customer_type as customer_type,
                            customers.created_by_id as created_by_id,
                            users.last_name || ' ' || users.first_name as created_by,
                            customers.created_at as created_at,
                            customers.updated_at as updated_at,
                            customers.deleted_at as deleted_at,
                            customers.billing_address as billing_address,
                            customers.mailing_address as mailing_address
                        FROM customers
                        LEFT JOIN users ON customers.created_by_id = users.id
                        WHERE customers.deleted_at IS NULL{role_clause}
                            AND ($1::TEXT IS NULL OR customers.{filter_by}::TEXT ILIKE '%' || $1 || '%')
                        {order_by_clause}
                        LIMIT $2
                        OFFSET $3
                    "#
                );

                sqlx::query_as::<_, CustomerResolved>(AssertSqlSafe(sql))
                    .bind(value_unchecked)
                    .bind(limit)
                    .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
                    .fetch_all(self)
                    .await?
            }
            (_, _) => {
                let sql = format!(
                    r#"
                        SELECT
                            customers.id as id,
                            customers.name as name,
                            customers.contact_name as contact_name,
                            customers.email as email,
                            customers.phone_number as phone_number,
                            customers.vat_number as vat_number,
                            customers.language as language,
                            customers.payment_days as payment_days,
                            customers.is_customer as is_customer,
                            customers.is_supplier as is_supplier,
                            customers.iban as iban,
                            customers.bic as bic,
                            customers.expense_account_id as expense_account_id,
                            customers.peppol_id as peppol_id,
                            customers.on_peppol as on_peppol,
                            customers.peppol_checked_at as peppol_checked_at,
                            customers.status as status,
                            customers.customer_type as customer_type,
                            customers.created_by_id as created_by_id,
                            users.last_name || ' ' || users.first_name as created_by,
                            customers.created_at as created_at,
                            customers.updated_at as updated_at,
                            customers.deleted_at as deleted_at,
                            customers.billing_address as billing_address,
                            customers.mailing_address as mailing_address
                        FROM customers
                        LEFT JOIN users ON customers.created_by_id = users.id
                        WHERE customers.deleted_at IS NULL{role_clause}
                        {order_by_clause}
                        LIMIT $1
                        OFFSET $2
                        "#
                );

                sqlx::query_as::<_, CustomerResolved>(AssertSqlSafe(sql))
                    .bind(limit)
                    .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
                    .fetch_all(self)
                    .await?
            }
        };

        Ok((
            PaginatorMeta {
                page: query_params.paging().page().unwrap_or(1).try_into()?,
                limit,
                total: total.0,
            },
            customers,
        ))
    }

    async fn get_select_list_items(
        &self,
        role: ContactRole,
    ) -> RepositoryResult<Vec<SelectOption>> {
        Ok(sqlx::query_as::<_, SelectOption>(
            "SELECT customers.id::VARCHAR as value, customers.name as title FROM customers
             WHERE deleted_at IS NULL AND status <> 'inactive'
               AND ($1 <> 'customer' OR is_customer) AND ($1 <> 'supplier' OR is_supplier)
             ORDER BY name",
        )
        .bind(match role {
            ContactRole::Any => "",
            ContactRole::Customer => "customer",
            ContactRole::Supplier => "supplier",
        })
        .fetch_all(self)
        .await?)
    }

    async fn insert(
        &self,
        customer_user_input: &CustomerUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Customer> {
        let mut tx = self.begin().await?;
        let value = insert_on(&mut tx, customer_user_input, sub).await?;
        tx.commit().await?;
        Ok(value)
    }

    async fn update(
        &self,
        customer_user_input: &CustomerUserInput,
        sub: Uuid,
    ) -> RepositoryResult<Customer> {
        let mut tx = self.begin().await?;
        let value = update_on(&mut tx, customer_user_input, sub).await?;
        tx.commit().await?;
        Ok(value)
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        sqlx::query(
            r#"
            UPDATE customers
            SET deleted_at = NOW()
            WHERE id = $1
                AND deleted_at IS NULL
            "#,
        )
        .bind(id)
        .execute(self)
        .await?;

        Ok(())
    }
}

/// Makes the change inside the caller's transaction (the data import
/// runs a whole file in one transaction, `obvia-migration`).
pub async fn insert_on(
    conn: &mut PgConnection,
    customer_user_input: &CustomerUserInput,
    sub: Uuid,
) -> RepositoryResult<Customer> {
    // Who changes the IBAN: customers_iban_trust (docs/payments.md).
    sqlx::query("SELECT set_config('obvia.actor_user_id', $1, true)")
        .bind(sub.to_string())
        .execute(&mut *conn)
        .await?;
    let contact_name = match &customer_user_input.contact_name {
        Some(v) => Some(v.as_str()?),
        None => None,
    };

    let billing_address = if let Some(billing_address) = &customer_user_input.billing_address {
        insert_address(&mut *conn, billing_address, sub).await.ok()
    } else {
        None
    };

    let mailing_address = if let Some(mailing_address) = &customer_user_input.mailing_address {
        insert_address(&mut *conn, mailing_address, sub).await.ok()
    } else {
        None
    };
    let customer = sqlx::query_as::<_, Customer>(
        r#"
            INSERT INTO customers (
                name,
                contact_name,
                email,
                phone_number,
                status,
                customer_type,
                created_by_id,
                billing_address,
                mailing_address,
                vat_number,
                language,
                payment_days,
                is_customer,
                is_supplier,
                iban,
                bic,
                expense_account_id
            ) VALUES (
                $1,
                $2,
                $3,
                $4,
                $5,
                $6,
                $7,
                $8,
                $9,
                $10,
                $11,
                $12,
                $13,
                $14,
                $15,
                $16,
                $17
            ) RETURNING *
        "#,
    )
    .bind(customer_user_input.name.as_str()?)
    .bind(contact_name)
    .bind(customer_user_input.email.as_str())
    .bind(customer_user_input.phone_number.as_str())
    .bind(customer_user_input.status.as_str()?)
    .bind(customer_user_input.customer_type.as_str()?)
    .bind(sub)
    .bind(billing_address.map(|v| v.id))
    .bind(mailing_address.map(|v| v.id))
    .bind(customer_user_input.vat_number.as_str())
    .bind(&customer_user_input.language)
    .bind(customer_user_input.payment_days)
    .bind(customer_user_input.is_customer)
    .bind(customer_user_input.is_supplier)
    .bind(&customer_user_input.iban)
    .bind(&customer_user_input.bic)
    .bind(customer_user_input.expense_account_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(customer)
}

/// Makes the change inside the caller's transaction (the data import
/// runs a whole file in one transaction, `obvia-migration`).
pub async fn update_on(
    conn: &mut PgConnection,
    customer_user_input: &CustomerUserInput,
    sub: Uuid,
) -> RepositoryResult<Customer> {
    let id = customer_user_input
        .id
        .as_uuid()
        .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
    let contact_name = match &customer_user_input.contact_name {
        Some(v) => Some(v.as_str()?),
        None => None,
    };

    // Who changes the IBAN: customers_iban_trust (docs/payments.md).
    sqlx::query("SELECT set_config('obvia.actor_user_id', $1, true)")
        .bind(sub.to_string())
        .execute(&mut *conn)
        .await?;

    let customer_resolved = get_resolved_by_id(&mut *conn, id, true).await?;

    let billing_address = match (
        customer_resolved.billing_address,
        &customer_user_input.billing_address,
    ) {
        (None, None) => None,
        (None, Some(address_user_input)) => insert_address(&mut *conn, address_user_input, sub)
            .await
            .ok(),
        (Some(current_address_id), None) => {
            delete_address_by_id(&mut *conn, current_address_id).await?;
            None
        }
        (Some(current_address_id), Some(address_user_input)) => {
            if let Some(user_address_id) = address_user_input.id.as_uuid()
                && user_address_id == current_address_id
            {
                update_address(&mut *conn, address_user_input).await.ok()
            } else {
                return Err(RepositoryError::InvalidState(
                    "unexpected billing_address id missmatch",
                ));
            }
        }
    };

    let mailing_address = match (
        customer_resolved.mailing_address,
        &customer_user_input.mailing_address,
    ) {
        (None, None) => None,
        (None, Some(address_user_input)) => insert_address(&mut *conn, address_user_input, sub)
            .await
            .ok(),
        (Some(current_address_id), None) => {
            delete_address_by_id(&mut *conn, current_address_id).await?;
            None
        }
        (Some(current_address_id), Some(address_user_input)) => {
            if let Some(user_address_id) = address_user_input.id.as_uuid()
                && user_address_id == current_address_id
            {
                update_address(&mut *conn, address_user_input).await.ok()
            } else {
                return Err(RepositoryError::InvalidState(
                    "unexpected mailing_address id missmatch",
                ));
            }
        }
    };

    let customer_updated = sqlx::query_as::<_, Customer>(
        r#"
        UPDATE customers
        SET name = $1,
            contact_name = $2,
            email = $3,
            phone_number = $4,
            status = $5,
            customer_type = $6,
            billing_address = $7,
            mailing_address = $8,
            vat_number = $10,
            language = $11,
            payment_days = $12,
            is_customer = $13,
            is_supplier = $14,
            iban = $15,
            bic = $16,
            expense_account_id = $17
        WHERE id = $9
            AND deleted_at IS NULL
        RETURNING *
        "#,
    )
    .bind(customer_user_input.name.as_str()?)
    .bind(contact_name)
    .bind(customer_user_input.email.as_str())
    .bind(customer_user_input.phone_number.as_str())
    .bind(customer_user_input.status.as_str()?)
    .bind(customer_user_input.customer_type.as_str()?)
    .bind(billing_address.map(|v| v.id))
    .bind(mailing_address.map(|v| v.id))
    .bind(id)
    .bind(customer_user_input.vat_number.as_str())
    .bind(&customer_user_input.language)
    .bind(customer_user_input.payment_days)
    .bind(customer_user_input.is_customer)
    .bind(customer_user_input.is_supplier)
    .bind(&customer_user_input.iban)
    .bind(&customer_user_input.bic)
    .bind(customer_user_input.expense_account_id)
    .fetch_one(&mut *conn)
    .await?;

    Ok(customer_updated)
}

pub async fn get_resolved_by_id<'e, E>(
    executor: E,
    id: Uuid,
    for_update: bool,
) -> RepositoryResult<CustomerResolved>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let for_update = match for_update {
        true => "FOR UPDATE OF customers",
        false => "",
    }; // Safety: generated value

    Ok(sqlx::query_as::<_, CustomerResolved>(AssertSqlSafe(format!(
        r#"
        SELECT
            customers.id as id,
            customers.name as name,
            customers.contact_name as contact_name,
            customers.email as email,
            customers.phone_number as phone_number,
                            customers.vat_number as vat_number,
                            customers.language as language,
                            customers.payment_days as payment_days,
                            customers.is_customer as is_customer,
                            customers.is_supplier as is_supplier,
                            customers.iban as iban,
                            customers.bic as bic,
                            customers.expense_account_id as expense_account_id,
                            customers.peppol_id as peppol_id,
                            customers.on_peppol as on_peppol,
                            customers.peppol_checked_at as peppol_checked_at,
            customers.status as status,
            customers.customer_type as customer_type,
            customers.created_by_id as created_by_id,
            users.last_name || ' ' || users.first_name as created_by,
            customers.created_at as created_at,
            customers.updated_at as updated_at,
            customers.deleted_at as deleted_at,
            customers.billing_address as billing_address,
            customers.mailing_address as mailing_address
        FROM customers
        LEFT JOIN users ON customers.created_by_id = users.id
        WHERE customers.deleted_at IS NULL
            AND customers.id = $1
        {for_update}
        "#
    )))
    .bind(id)
    .fetch_one(executor)
    .await?)
}

pub async fn get_full<'e, E>(
    executor: E,
    id: Uuid,
    for_update: bool,
) -> RepositoryResult<CustomerFull>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres> + Clone,
{
    let customer_resolved = get_resolved_by_id(executor.clone(), id, for_update).await?;

    let mut addresses = {
        let mut address_ids = vec![];
        if let Some(billing_address) = customer_resolved.billing_address {
            address_ids.push(billing_address);
        }
        if let Some(mailing_address) = customer_resolved.mailing_address {
            address_ids.push(mailing_address);
        }
        get_resolved_addresses_by_ids(executor, &address_ids)
            .await?
            .into_iter()
            .map(|v| (v.id, v))
            .collect::<HashMap<_, _>>()
    };

    Ok(
        match (
            customer_resolved.billing_address,
            customer_resolved.mailing_address,
        ) {
            (None, None) => customer_resolved.into_full(None, None),
            (None, Some(mailing_address)) => {
                customer_resolved.into_full(None, addresses.remove(&mailing_address))
            }
            (Some(billing_address), None) => {
                customer_resolved.into_full(addresses.remove(&billing_address), None)
            }
            (Some(billing_address), Some(mailing_address)) => customer_resolved.into_full(
                addresses.remove(&billing_address),
                addresses.remove(&mailing_address),
            ),
        },
    )
}

pub async fn get_full_by_ids_with_archive<'e, E>(
    executor: E,
    ids: &[Uuid],
) -> RepositoryResult<Vec<CustomerFull>>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres> + Clone,
{
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let customer_resolved_vec = sqlx::query_as::<_, CustomerResolved>(AssertSqlSafe(
        r#"
        SELECT
            customers.id as id,
            customers.name as name,
            customers.contact_name as contact_name,
            customers.email as email,
            customers.phone_number as phone_number,
                            customers.vat_number as vat_number,
                            customers.language as language,
                            customers.payment_days as payment_days,
                            customers.is_customer as is_customer,
                            customers.is_supplier as is_supplier,
                            customers.iban as iban,
                            customers.bic as bic,
                            customers.expense_account_id as expense_account_id,
                            customers.peppol_id as peppol_id,
                            customers.on_peppol as on_peppol,
                            customers.peppol_checked_at as peppol_checked_at,
            customers.status as status,
            customers.customer_type as customer_type,
            customers.created_by_id as created_by_id,
            users.last_name || ' ' || users.first_name as created_by,
            customers.created_at as created_at,
            customers.updated_at as updated_at,
            customers.deleted_at as deleted_at,
            customers.billing_address as billing_address,
            customers.mailing_address as mailing_address
        FROM customers
        LEFT JOIN users ON customers.created_by_id = users.id
        WHERE customers.id = ANY($1)
        "#,
    ))
    .bind(ids)
    .fetch_all(executor.clone())
    .await?;

    let mut addresses = {
        let mut address_ids: Vec<Uuid> = vec![];
        for customer in &customer_resolved_vec {
            if let Some(billing_address) = customer.billing_address {
                address_ids.push(billing_address);
            }
            if let Some(mailing_address) = customer.mailing_address {
                address_ids.push(mailing_address);
            }
        }
        get_resolved_addresses_by_ids(executor, &address_ids)
            .await?
            .into_iter()
            .map(|v| (v.id, v))
            .collect::<HashMap<_, _>>()
    };

    let mut customer_full_vec: Vec<CustomerFull> = vec![];

    for customer in customer_resolved_vec {
        match (customer.billing_address, customer.mailing_address) {
            (None, None) => {
                customer_full_vec.push(customer.into_full(None, None));
            }
            (None, Some(mailing_address)) => {
                customer_full_vec
                    .push(customer.into_full(None, addresses.remove(&mailing_address)));
            }
            (Some(billing_address), None) => {
                customer_full_vec
                    .push(customer.into_full(addresses.remove(&billing_address), None));
            }
            (Some(billing_address), Some(mailing_address)) => {
                customer_full_vec.push(customer.into_full(
                    addresses.remove(&billing_address),
                    addresses.remove(&mailing_address),
                ));
            }
        }
    }

    Ok(customer_full_vec)
}
