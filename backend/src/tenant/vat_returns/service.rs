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
use crate::tenant::vat_returns::dto::{
    CloseInput, CreateInput, GRID_INVALID, ManualGrids, UpdateInput, parse_date, parse_id,
    parse_version,
};
use crate::tenant::vat_returns::model::{GridLine, VatReturnView, XmlFile};
use crate::tenant::vat_returns::repository::{
    CloseOutcome, CreateOutcome, DeleteOutcome, UpdateOutcome, XmlOutcome,
};
use serde_json::json;
use uuid::Uuid;

pub const NO_PACK: &str = "A cég országára az Obviában nincs áfabevallás";
pub const BAD_START: &str = "A hónap vagy a negyedév első napját adja meg (a beállítások szerint)";
pub const NOT_NEXT: &str = "Csak az utolsó bevallás utáni időszakra készíthető új bevallás";
pub const EXISTS: &str = "Erre az időszakra már van bevallás";
pub const CHANGED: &str = "A bevallás időközben módosult, töltse be újra";
pub const CLOSED: &str = "Lezárt bevallás nem módosítható és nem törölhető";
pub const NOT_LAST: &str = "Csak az utolsó bevallás törölhető";
pub const EARLIER_OPEN: &str = "Előbb a korábbi bevallásokat kell lezárni";
pub const SETTLEMENT_ACCOUNTS: &str =
    "Állítsa be az áfa elszámolási számlákat (Beállítások / Számlázás)";
pub const MANUAL_GRID_ACCOUNT: &str = "A beírt áfarovat könyveléséhez hiányzik a számla a számlatükörből (Hollandia: 1c 1510, 1d 1515)";
pub const NO_JOURNAL: &str = "Nincs aktív vegyes napló az áfa elszámolásához";
pub const NO_FISCAL_YEAR: &str = "Az időszak végére nincs nyitott üzleti év";
pub const ENTRIES_WITHOUT_GRIDS: &str = "Az időszak egyes számláinak nincsenek áfarovatai (az adókulcs nem szerepel a bevallásban); javítsa az adókulcsot, majd zárja le újra";
pub const DELETED: &str = "Az áfabevallás törölve";

fn field(name: &str, message: &'static str) -> AccountingServiceError {
    AccountingServiceError::Fields(json!({ name: message }))
}

pub trait VatReturnsService {
    fn list(&self) -> impl Future<Output = AccountingServiceResult<Vec<VatReturnView>>> + Send;
    fn get(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<VatReturnView>> + Send;
    fn create(
        &self,
        input: &CreateInput,
    ) -> impl Future<Output = AccountingServiceResult<VatReturnView>> + Send;
    fn update(
        &self,
        input: &UpdateInput,
    ) -> impl Future<Output = AccountingServiceResult<VatReturnView>> + Send;
    fn close(
        &self,
        input: &CloseInput,
    ) -> impl Future<Output = AccountingServiceResult<VatReturnView>> + Send;
    fn lines(
        &self,
        id: &str,
        grid: &str,
    ) -> impl Future<Output = AccountingServiceResult<Vec<GridLine>>> + Send;
    fn without_grids(
        &self,
        id: &str,
    ) -> impl Future<Output = AccountingServiceResult<Vec<GridLine>>> + Send;
    fn xml(&self, id: &str) -> impl Future<Output = AccountingServiceResult<XmlFile>> + Send;
    /// The PDF of a return with a form layout (the Netherlands).
    fn pdf(
        &self,
        id: &str,
    ) -> impl Future<
        Output = AccountingServiceResult<crate::tenant::annual_accounts::model::Download>,
    > + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
}

pub fn xml_result(outcome: XmlOutcome) -> AccountingServiceResult<XmlFile> {
    match outcome {
        XmlOutcome::File(file) => Ok(file),
        XmlOutcome::NoPack => Err(AccountingServiceError::Rule(NO_PACK)),
        XmlOutcome::Xml(e) => Err(AccountingServiceError::Rule(e.message())),
        XmlOutcome::Invalid(problems) => Err(AccountingServiceError::Messages(problems)),
    }
}

impl<'a, T> VatReturnsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn list(&self) -> AccountingServiceResult<Vec<VatReturnView>> {
        let tenant = self.active_tenant()?;
        Ok(self.module().vat_returns_repo(tenant)?.list().await?)
    }

    async fn get(&self, id: Uuid) -> AccountingServiceResult<VatReturnView> {
        let tenant = self.active_tenant()?;
        Ok(self.module().vat_returns_repo(tenant)?.get(id).await?)
    }

    async fn create(&self, input: &CreateInput) -> AccountingServiceResult<VatReturnView> {
        let tenant = self.active_tenant()?;
        let start = match input.period_start.trim() {
            "" => None,
            text => Some(parse_date(text).map_err(|e| field("period_start", e))?),
        };
        let sub = self.claims()?.sub();
        let repo = self.module().vat_returns_repo(tenant)?;
        match repo.create(start, sub).await? {
            CreateOutcome::Created(id) => Ok(repo.get(id).await?),
            CreateOutcome::NoPack => Err(AccountingServiceError::Rule(NO_PACK)),
            CreateOutcome::BadStart => Err(field("period_start", BAD_START)),
            CreateOutcome::SmallBusiness => Err(AccountingServiceError::Rule(
                crate::countries::small_business::NO_VAT_RETURN,
            )),
            CreateOutcome::NotNext => Err(field("period_start", NOT_NEXT)),
            CreateOutcome::Exists => Err(AccountingServiceError::Duplicate {
                message: EXISTS,
                field: "period_start",
            }),
        }
    }

    async fn update(&self, input: &UpdateInput) -> AccountingServiceResult<VatReturnView> {
        let tenant = self.active_tenant()?;
        let repo = self.module().vat_returns_repo(tenant)?;
        // Negative grids only where the pack takes them: the return first.
        let current = match crate::tenant::vat_returns::dto::parse_id(&input.id) {
            Ok(id) => Some(repo.get(id).await?),
            Err(_) => None,
        };
        let signed = current.as_ref().is_some_and(|c| c.signed_manual);
        let parsed = ManualGrids::parse(input, signed).map_err(AccountingServiceError::Fields)?;
        let current = match current {
            Some(current) => current,
            None => repo.get(parsed.id).await?,
        };
        if let Some(code) = parsed
            .grids
            .keys()
            .find(|code| !current.manual_codes.contains(code))
        {
            return Err(field(&format!("grid_{code}"), GRID_INVALID));
        }
        // The grids of a form with a layout sent empty are removed.
        let mut grids = parsed.grids;
        for code in input.grids.keys() {
            if current.manual_codes.contains(code) {
                grids.entry(code.clone()).or_default();
            }
        }
        match repo
            .update_manual(parsed.id, parsed.updated_at, grids)
            .await?
        {
            UpdateOutcome::Updated => Ok(repo.get(parsed.id).await?),
            UpdateOutcome::Changed => Err(AccountingServiceError::Conflict(CHANGED)),
            UpdateOutcome::Closed => Err(AccountingServiceError::Rule(CLOSED)),
        }
    }

    async fn close(&self, input: &CloseInput) -> AccountingServiceResult<VatReturnView> {
        let tenant = self.active_tenant()?;
        let id = parse_id(&input.id).map_err(|e| field("id", e))?;
        let updated_at = parse_version(&input.updated_at).map_err(|e| field("updated_at", e))?;
        let sub = self.claims()?.sub();
        let repo = self.module().vat_returns_repo(tenant)?;
        let rule = AccountingServiceError::Rule;
        match repo.close(id, updated_at, sub).await? {
            CloseOutcome::Closed => Ok(repo.get(id).await?),
            CloseOutcome::Changed => Err(AccountingServiceError::Conflict(CHANGED)),
            CloseOutcome::AlreadyClosed => Err(rule(CLOSED)),
            CloseOutcome::EarlierOpen => Err(rule(EARLIER_OPEN)),
            CloseOutcome::NoPack => Err(rule(NO_PACK)),
            CloseOutcome::SmallBusiness => {
                Err(rule(crate::countries::small_business::NO_VAT_RETURN))
            }
            CloseOutcome::SettlementAccounts => Err(rule(SETTLEMENT_ACCOUNTS)),
            CloseOutcome::ManualGridAccount(_) => Err(rule(MANUAL_GRID_ACCOUNT)),
            CloseOutcome::NoJournal => Err(rule(NO_JOURNAL)),
            CloseOutcome::NoFiscalYear => Err(rule(NO_FISCAL_YEAR)),
            CloseOutcome::EntriesWithoutGrids(_) => Err(rule(ENTRIES_WITHOUT_GRIDS)),
            CloseOutcome::Xml(e) => Err(rule(e.message())),
        }
    }

    async fn lines(&self, id: &str, grid: &str) -> AccountingServiceResult<Vec<GridLine>> {
        let tenant = self.active_tenant()?;
        let id = parse_id(id).map_err(|e| field("id", e))?;
        let grid = grid.trim();
        if !crate::tenant::vat_returns::dto::grid_code_ok(grid) {
            return Err(field("grid", GRID_INVALID));
        }
        Ok(self
            .module()
            .vat_returns_repo(tenant)?
            .lines(id, grid.to_string())
            .await?)
    }

    async fn pdf(
        &self,
        id: &str,
    ) -> AccountingServiceResult<crate::tenant::annual_accounts::model::Download> {
        use crate::common::pdf::{PdfGenerator, PdfTemplates};
        use crate::tenant::vat_returns::print::{NO_PRINT, print_return};
        let tenant = self.active_tenant()?;
        let id = parse_id(id).map_err(|e| field("id", e))?;
        let view = self.module().vat_returns_repo(tenant)?.get(id).await?;
        let owner = self.module().owner_profile_repo(tenant)?.get_full().await?;
        let document = print_return(
            &view,
            &owner.name,
            owner.vat_number.as_deref().unwrap_or_default(),
            crate::common::i18n::current(),
        )
        .ok_or(AccountingServiceError::Rule(NO_PRINT))?;
        let content = PdfGenerator::gen_pdf_temporary(&PdfTemplates::VatReturnView, document)
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok(crate::tenant::annual_accounts::model::Download {
            file_name: format!("btw-aangifte-{}.pdf", view.period_start.format("%Y-%m-%d")),
            content_type: "application/pdf",
            content,
        })
    }

    async fn without_grids(&self, id: &str) -> AccountingServiceResult<Vec<GridLine>> {
        let tenant = self.active_tenant()?;
        let id = parse_id(id).map_err(|e| field("id", e))?;
        Ok(self
            .module()
            .vat_returns_repo(tenant)?
            .without_grids(id)
            .await?)
    }

    async fn xml(&self, id: &str) -> AccountingServiceResult<XmlFile> {
        let tenant = self.active_tenant()?;
        let id = parse_id(id).map_err(|e| field("id", e))?;
        xml_result(self.module().vat_returns_repo(tenant)?.xml(id).await?)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let tenant = self.active_tenant()?;
        match self.module().vat_returns_repo(tenant)?.delete(id).await? {
            DeleteOutcome::Deleted => Ok(()),
            DeleteOutcome::Closed => Err(AccountingServiceError::Rule(CLOSED)),
            DeleteOutcome::NotLast => Err(AccountingServiceError::Rule(NOT_LAST)),
        }
    }
}
