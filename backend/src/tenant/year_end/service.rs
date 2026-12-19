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

use crate::common::AppStateInterface;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::year_end::dto::{
    CloseInput, SimulateInput, parse_id, parse_signed_amount, parse_version,
};
use crate::tenant::year_end::model::{CloseResult, Preview, Simulation};
use crate::tenant::year_end::repository::CloseOutcome;
use crate::tenant::year_end::rules::{checks, plan};
use bigdecimal::Zero;
use serde_json::{Map, json};

pub const CHANGED: &str = "Az üzleti év időközben módosult, töltse be újra";
pub const RESULT_CHANGED: &str =
    "Az eredmény időközben módosult (új könyvelések); töltse be újra az előnézetet";
pub const BLOCKED: &str = "Az üzleti év még nem zárható le; nézze meg az ellenőrzéseket";

fn field(name: &str, message: &'static str) -> AccountingServiceError {
    AccountingServiceError::Fields(json!({ name: message }))
}

pub trait YearEndService {
    fn preview(
        &self,
        fiscal_year_id: &str,
    ) -> impl Future<Output = AccountingServiceResult<Preview>> + Send;
    fn simulate(
        &self,
        input: &SimulateInput,
    ) -> impl Future<Output = AccountingServiceResult<Simulation>> + Send;
    fn close(
        &self,
        input: &CloseInput,
    ) -> impl Future<Output = AccountingServiceResult<CloseResult>> + Send;
}

impl<'a, T> YearEndService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn preview(&self, fiscal_year_id: &str) -> AccountingServiceResult<Preview> {
        let tenant = self.active_tenant()?;
        let id = parse_id(fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let state = self.module().year_end_repo(tenant)?.state(id).await?;
        let checks = checks(&state);
        let result_to_allocate = (&state.result_of_year + &state.carried_forward).with_scale(2);
        Ok(Preview {
            fiscal_year: state.fiscal_year,
            next_fiscal_year: state.next_fiscal_year,
            checks,
            result_of_year: state.result_of_year,
            carried_forward: state.carried_forward,
            result_to_allocate,
            accounts: state.accounts,
            allocation_entry_id: state.allocation_entry_id,
            opening_entry_id: state.opening_entry_id,
        })
    }

    async fn simulate(&self, input: &SimulateInput) -> AccountingServiceResult<Simulation> {
        let tenant = self.active_tenant()?;
        let id = parse_id(&input.fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let state = self.module().year_end_repo(tenant)?.state(id).await?;
        let (allocation, field_errors) = match input.allocation.parse() {
            Ok(allocation) => (allocation, Map::new()),
            Err(errors) => (Default::default(), errors),
        };
        let plan = plan(&state, &allocation);
        Ok(Simulation {
            carry_forward: if field_errors.is_empty() {
                plan.carry_forward
            } else {
                bigdecimal::BigDecimal::zero()
            },
            allocation_lines: plan.allocation_lines,
            opening_lines: plan.opening_lines,
            errors: plan.errors,
            field_errors,
        })
    }

    async fn close(&self, input: &CloseInput) -> AccountingServiceResult<CloseResult> {
        let tenant = self.active_tenant()?;
        let id = parse_id(&input.fiscal_year_id).map_err(|e| field("fiscal_year_id", e))?;
        let updated_at = parse_version(&input.updated_at).map_err(|e| field("updated_at", e))?;
        let result_to_allocate = parse_signed_amount(&input.result_to_allocate)
            .map_err(|e| field("result_to_allocate", e))?;
        let allocation = input
            .allocation
            .parse()
            .map_err(|errors| AccountingServiceError::Fields(json!({ "allocation": errors })))?;
        let sub = self.claims()?.sub();
        let outcome = self
            .module()
            .year_end_repo(tenant)?
            .close(id, updated_at, result_to_allocate, allocation, sub)
            .await?;
        match outcome {
            CloseOutcome::Closed {
                allocation_entry_id,
                opening_entry_id,
            } => Ok(CloseResult {
                fiscal_year: self
                    .module()
                    .fiscal_years_repo(tenant)?
                    .get_resolved_by_id(id)
                    .await?,
                allocation_entry_id,
                opening_entry_id,
            }),
            CloseOutcome::Changed => Err(AccountingServiceError::Conflict(CHANGED)),
            CloseOutcome::ResultChanged => Err(AccountingServiceError::Conflict(RESULT_CHANGED)),
            CloseOutcome::Blocked(_) => Err(AccountingServiceError::Rule(BLOCKED)),
            CloseOutcome::Invalid(errors) => Err(AccountingServiceError::Messages(errors)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_join() {
        assert_eq!(
            AccountingServiceError::Messages(vec!["a".into(), "b".into()]).to_string(),
            "a\nb"
        );
    }
}
