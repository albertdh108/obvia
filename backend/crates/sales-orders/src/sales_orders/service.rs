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

use crate::OrderRepoProvider;
use crate::delivery_notes::dto::QUANTITY_DECIMALS;
use crate::delivery_notes::model::DeliveryNoteFull;
use crate::sales_orders::dto::{SalesOrderInput, ToDeliveryInput};
use crate::sales_orders::model::{SalesOrderFull, SalesOrderResolved};
use crate::sales_orders::repository::{
    CancelOutcome, ConfirmOutcome, ConfirmQuoteOutcome, ToDeliveryOutcome, ToInvoiceOutcome,
};
use chrono::Days;
use obvia::common::AppStateInterface;
use obvia::common::dto::PaginatorMeta;
use obvia::common::i18n;
use obvia::common::query_parser::ResourceQuery;
use obvia::common::service::BaseService;
use obvia::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use obvia::tenant::invoices::model::InvoiceFull;
use obvia::tenant::sales::document::{
    IdInput, NO_LINES, NOT_ISSUED, ONLY_DRAFT, SendInput, VersionInput,
};
use obvia::tenant::sales::lines::{REQUIRED, SalesLineInput};
use obvia::tenant::sales::print::{
    CurrencySource, PrintSource, document_lang, file_name, print_document, render, subject,
};
use obvia::tenant::sales::query::{SalesOrderFilterBy, SalesOrderOrderBy};
use obvia::tenant::sales::service::{SecondDate, TaxRule};
use serde_json::{Value, json};
use uuid::Uuid;

pub const ORDER_CHANGED: &str = "A rendelés időközben módosult, töltse be újra";
pub const NOT_CONFIRMED: &str = "Ez csak visszaigazolt rendelésnél lehetséges";
pub const NOTHING_TO_INVOICE: &str = "A rendelésen nincs számlázandó tétel";
pub const NOTHING_TO_DELIVER: &str = "A rendelésen nincs több szállítandó termék";
pub const QUOTE_NOT_CONFIRMABLE: &str = "Csak kiadott vagy elfogadott árajánlat igazolható vissza";
/// A quote with a product quantity in thousandths is not confirmed.
pub const QUOTE_GOODS_DECIMALS: &str =
    "Az árajánlatban egy termék mennyisége több mint 2 tizedesjegy; javítsa az árajánlatot";
pub const ALREADY_ORDERED: &str = "Ebből az árajánlatból már készült rendelés";
pub const CANCEL_DELIVERED: &str =
    "A rendeléshez érvényesített szállítólevél tartozik; előbb azt kell sztornózni";
pub const CANCEL_INVOICED: &str =
    "A rendeléshez számla tartozik; előbb azt kell törölni vagy jóváírni";

pub trait SalesOrdersService {
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<SalesOrderOrderBy, SalesOrderFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<SalesOrderResolved>)>> + Send;
    fn create(
        &self,
        input: &SalesOrderInput,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    fn update(
        &self,
        input: &SalesOrderInput,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn confirm(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    fn cancel(
        &self,
        input: &IdInput,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    /// Confirms a quote: a confirmed order with its lines.
    fn confirm_quote(
        &self,
        input: &IdInput,
    ) -> impl Future<Output = AccountingServiceResult<SalesOrderFull>> + Send;
    fn to_invoice(
        &self,
        input: &IdInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    fn to_delivery(
        &self,
        input: &ToDeliveryInput,
    ) -> impl Future<Output = AccountingServiceResult<DeliveryNoteFull>> + Send;
    /// The PDF and its file name.
    fn print(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<(Vec<u8>, String)>> + Send;
    fn send(&self, input: &SendInput) -> impl Future<Output = AccountingServiceResult<()>> + Send;
}

/// Goods are delivered in hundredths (delivery notes take 2 decimals), so
/// a product line of an order has at most 2: with more, a rest under 0.01
/// would stay open for ever. The line errors as the form shows them.
pub fn goods_decimals(lines: &[SalesLineInput]) -> Option<Value> {
    let errors: Vec<Value> = lines
        .iter()
        .map(|line| {
            if line.product_id.is_some() && line.quantity != line.quantity.round(2) {
                json!({"quantity": QUANTITY_DECIMALS})
            } else {
                Value::Null
            }
        })
        .collect();
    errors
        .iter()
        .any(|e| !e.is_null())
        .then(|| json!({"line_errors": errors}))
}

/// The order confirmation as PDF, with the seller and customer as they
/// are now.
async fn order_pdf<T: AppStateInterface>(
    service: &BaseService<'_, T>,
    order: &SalesOrderFull,
) -> AccountingServiceResult<(Vec<u8>, Value)> {
    let o = &order.order;
    let lang = document_lang(&o.language);
    let (seller, customer) = i18n::scope(lang, async {
        service
            .module()
            .sales_repo(service.active_tenant()?)?
            .parties(o.customer_id, o.language.clone())
            .await
            .map_err(AccountingServiceError::from)
    })
    .await?;
    let lines: Vec<_> = order.lines.iter().map(|l| l.line.clone()).collect();
    let document = print_document(
        PrintSource {
            kind: "sales_order",
            number: o.display_number.as_deref(),
            date: o.order_date,
            second_date: o.delivery_date,
            seller: seller.clone(),
            customer,
            customer_type: &o.customer_type,
            lines: &lines,
            vat_breakdown: &order.vat_breakdown,
            total_net: &o.total_net,
            total_vat: &o.total_vat,
            total: &o.total,
            structured_reference: None,
            credited_number: o.quote_display_number.as_deref(),
            notes: &o.notes,
            currency: CurrencySource::of(
                &o.currency_code,
                &o.company_currency,
                &o.currency_rate,
                o.currency_rate_date,
                None,
            ),
        },
        lang,
    );
    let pdf = i18n::scope(lang, async { render(document) })
        .await
        .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
    Ok((pdf, seller))
}

impl<'a, T> SalesOrdersService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<SalesOrderFull> {
        Ok(self
            .module()
            .sales_orders_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<SalesOrderOrderBy, SalesOrderFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<SalesOrderResolved>)> {
        Ok(self
            .module()
            .sales_orders_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn create(&self, input: &SalesOrderInput) -> AccountingServiceResult<SalesOrderFull> {
        let (draft, _) = self
            .complete_draft(&input.0, SecondDate::SameDay, TaxRule::Usable)
            .await?;
        if let Some(errors) = goods_decimals(&draft.lines) {
            return Err(AccountingServiceError::Fields(errors));
        }
        Ok(self
            .module()
            .sales_orders_repo(self.active_tenant()?)?
            .insert_draft(draft, self.claims()?.sub())
            .await?)
    }

    async fn update(&self, input: &SalesOrderInput) -> AccountingServiceResult<SalesOrderFull> {
        let repo = self.module().sales_orders_repo(self.active_tenant()?)?;
        let Some(id) = input.0.id else {
            return Err(AccountingServiceError::Fields(json!({"id": REQUIRED})));
        };
        if !repo.get_full(id).await?.order.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        let (draft, _) = self
            .complete_draft(&input.0, SecondDate::SameDay, TaxRule::Usable)
            .await?;
        if let Some(errors) = goods_decimals(&draft.lines) {
            return Err(AccountingServiceError::Fields(errors));
        }
        Ok(repo.update_draft(draft).await?)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().sales_orders_repo(self.active_tenant()?)?;
        if !repo.get_full(id).await?.order.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn confirm(&self, input: &VersionInput) -> AccountingServiceResult<SalesOrderFull> {
        let repo = self.module().sales_orders_repo(self.active_tenant()?)?;
        match repo
            .confirm(
                input.id,
                input.updated_at,
                self.today(),
                self.claims()?.sub(),
            )
            .await?
        {
            ConfirmOutcome::Confirmed => Ok(repo.get_full(input.id).await?),
            ConfirmOutcome::NotDraft => Err(AccountingServiceError::Rule(ONLY_DRAFT)),
            ConfirmOutcome::Changed => Err(AccountingServiceError::Conflict(ORDER_CHANGED)),
            ConfirmOutcome::NoLines => Err(AccountingServiceError::Rule(NO_LINES)),
        }
    }

    async fn cancel(&self, input: &IdInput) -> AccountingServiceResult<SalesOrderFull> {
        let repo = self.module().sales_orders_repo(self.active_tenant()?)?;
        match repo.cancel(input.id).await? {
            CancelOutcome::Cancelled => Ok(repo.get_full(input.id).await?),
            CancelOutcome::NotConfirmed => Err(AccountingServiceError::Rule(NOT_CONFIRMED)),
            CancelOutcome::Delivered => Err(AccountingServiceError::Rule(CANCEL_DELIVERED)),
            CancelOutcome::Invoiced => Err(AccountingServiceError::Rule(CANCEL_INVOICED)),
        }
    }

    async fn confirm_quote(&self, input: &IdInput) -> AccountingServiceResult<SalesOrderFull> {
        let repo = self.module().sales_orders_repo(self.active_tenant()?)?;
        match repo
            .confirm_quote(input.id, self.today(), self.claims()?.sub())
            .await?
        {
            ConfirmQuoteOutcome::Created(id) => Ok(repo.get_full(id).await?),
            ConfirmQuoteOutcome::NotConfirmable => {
                Err(AccountingServiceError::Rule(QUOTE_NOT_CONFIRMABLE))
            }
            ConfirmQuoteOutcome::AlreadyOrdered => {
                Err(AccountingServiceError::Rule(ALREADY_ORDERED))
            }
            ConfirmQuoteOutcome::GoodsDecimals => {
                Err(AccountingServiceError::Rule(QUOTE_GOODS_DECIMALS))
            }
        }
    }

    async fn to_invoice(&self, input: &IdInput) -> AccountingServiceResult<InvoiceFull> {
        let tenant = self.active_tenant()?;
        let order = self
            .module()
            .sales_orders_repo(tenant)?
            .get_full(input.id)
            .await?
            .order;
        let customer = self
            .module()
            .sales_repo(tenant)?
            .customer(order.customer_id)
            .await?;
        let settings = self.module().invoicing_settings_repo(tenant)?.get().await?;
        let days = customer
            .and_then(|c| c.payment_days)
            .unwrap_or(settings.payment_days);
        let today = self.today();
        let due = today
            .checked_add_days(Days::new(u64::try_from(days.max(0)).unwrap_or(0)))
            .unwrap_or(today);
        match self
            .module()
            .sales_orders_repo(tenant)?
            .to_invoice(input.id, today, due, self.claims()?.sub())
            .await?
        {
            ToInvoiceOutcome::Created(invoice_id) => Ok(self
                .module()
                .invoices_repo(tenant)?
                .get_full(invoice_id)
                .await?),
            ToInvoiceOutcome::NotConfirmed => Err(AccountingServiceError::Rule(NOT_CONFIRMED)),
            ToInvoiceOutcome::NothingToInvoice => {
                Err(AccountingServiceError::Rule(NOTHING_TO_INVOICE))
            }
        }
    }

    async fn to_delivery(
        &self,
        input: &ToDeliveryInput,
    ) -> AccountingServiceResult<DeliveryNoteFull> {
        let tenant = self.active_tenant()?;
        match self
            .module()
            .sales_orders_repo(tenant)?
            .to_delivery(
                input.id,
                input.warehouse_id,
                self.today(),
                self.claims()?.sub(),
            )
            .await?
        {
            ToDeliveryOutcome::Created(id) => Ok(self
                .module()
                .delivery_notes_repo(tenant)?
                .get_full(id)
                .await?),
            ToDeliveryOutcome::NotConfirmed => Err(AccountingServiceError::Rule(NOT_CONFIRMED)),
            ToDeliveryOutcome::NothingToDeliver => {
                Err(AccountingServiceError::Rule(NOTHING_TO_DELIVER))
            }
        }
    }

    async fn print(&self, id: Uuid) -> AccountingServiceResult<(Vec<u8>, String)> {
        let order = SalesOrdersService::get_full(self, id).await?;
        let (pdf, _) = order_pdf(self, &order).await?;
        Ok((
            pdf,
            file_name("sales_order", order.order.display_number.as_deref()),
        ))
    }

    async fn send(&self, input: &SendInput) -> AccountingServiceResult<()> {
        let order = SalesOrdersService::get_full(self, input.id).await?;
        let Some(number) = order.order.display_number.clone() else {
            return Err(AccountingServiceError::Rule(NOT_ISSUED));
        };
        let (pdf, seller) = order_pdf(self, &order).await?;
        self.send_document(
            &input.to,
            order.order.customer_email.as_deref(),
            &order.order.language,
            &seller,
            || subject("sales_order", &number),
            &file_name("sales_order", Some(&number)),
            pdf,
        )
        .await
    }
}

#[cfg(test)]
mod decimals_tests {
    use super::*;
    use bigdecimal::BigDecimal;
    use obvia::tenant::sales::calc::Discount;
    use std::str::FromStr;

    fn line(product: bool, quantity: &str) -> SalesLineInput {
        SalesLineInput {
            product_id: product.then(Uuid::now_v7),
            service_id: (!product).then(Uuid::now_v7),
            description: "x".to_string(),
            quantity: BigDecimal::from_str(quantity).unwrap(),
            unit_price: BigDecimal::from(1),
            discount: Discount::None,
            discount_value: BigDecimal::from(0),
            tax_id: Uuid::now_v7(),
            net: BigDecimal::from(1),
            sales_order_line_id: None,
            purchase_price: None,
        }
    }

    #[test]
    fn test_goods_take_at_most_two_decimals() {
        assert_eq!(
            goods_decimals(&[line(true, "1.25"), line(false, "1.125")]),
            None
        );
        assert_eq!(
            goods_decimals(&[line(false, "1"), line(true, "1.005")]),
            Some(json!({"line_errors": [null, {"quantity": QUANTITY_DECIMALS}]}))
        );
    }
}
