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

//! The columns a quote or invoice list can be filtered and ordered on. Each
//! is a value object with a fixed set of names, so it can be put into SQL.

use crate::common::value_object::*;
use std::fmt::Display;

macro_rules! column_names {
    ($name:ident, $error:expr, [$($column:literal),+ $(,)?]) => {
        #[derive(Debug, PartialEq, Clone)]
        pub struct $name(String);

        impl ValueObjectData for $name {
            type DataType = String;

            fn new(data: &str) -> ValueObjectResult<Option<Self>> {
                let data_trim = data.trim();
                if data_trim.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(Self(data_trim.to_owned())))
                }
            }

            fn validate(&self) -> Result<(), ValueObjectError> {
                match self.0.as_str() {
                    $($column)|+ => Ok(()),
                    _ => Err(ValueObjectError::InvalidInput($error)),
                }
            }

            fn get_data(&self) -> &Self::DataType {
                &self.0
            }
        }

        impl Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

column_names!(
    QuoteFilterBy,
    "Hibás szűrő formátum",
    [
        "customer_id",
        "customer_name",
        "status",
        "display_number",
        "quote_date",
    ]
);
column_names!(
    QuoteOrderBy,
    "Hibás sorrend formátum",
    [
        "quote_date",
        "display_number",
        "customer_name",
        "status",
        "valid_until",
        "total",
        "created_at",
    ]
);
column_names!(
    InvoiceFilterBy,
    "Hibás szűrő formátum",
    [
        "kind",
        "customer_id",
        "customer_name",
        "status",
        "display_number",
        "invoice_date",
        "payment_status",
        "peppol_problem",
    ]
);
column_names!(
    InvoiceOrderBy,
    "Hibás sorrend formátum",
    [
        "invoice_date",
        "display_number",
        "customer_name",
        "status",
        "due_date",
        "total",
        "open_amount",
        "created_at",
    ]
);

column_names!(
    SalesOrderFilterBy,
    "Hibás szűrő formátum",
    [
        "customer_id",
        "customer_name",
        "status",
        "delivery_status",
        "invoice_status",
        "display_number",
        "order_date",
    ]
);
column_names!(
    SalesOrderOrderBy,
    "Hibás sorrend formátum",
    [
        "order_date",
        "display_number",
        "customer_name",
        "status",
        "delivery_date",
        "total",
        "created_at",
    ]
);
column_names!(
    DeliveryNoteFilterBy,
    "Hibás szűrő formátum",
    [
        "sales_order_id",
        "customer_id",
        "customer_name",
        "warehouse_id",
        "status",
        "display_number",
        "agenda",
        "planned_date",
        "delivery_date",
    ]
);
column_names!(
    DeliveryNoteOrderBy,
    "Hibás sorrend formátum",
    [
        "planned_date",
        "delivery_date",
        "display_number",
        "order_display_number",
        "customer_name",
        "warehouse_name",
        "status",
        "created_at",
    ]
);

column_names!(
    PurchaseInvoiceFilterBy,
    "Hibás szűrő formátum",
    [
        "kind",
        "supplier_id",
        "supplier_name",
        "supplier_number",
        "status",
        "display_number",
        "invoice_date",
        "payment_status",
    ]
);
column_names!(
    PurchaseInvoiceOrderBy,
    "Hibás sorrend formátum",
    [
        "invoice_date",
        "display_number",
        "supplier_name",
        "supplier_number",
        "status",
        "due_date",
        "total",
        "open_amount",
        "created_at",
    ]
);

column_names!(
    BankStatementFilterBy,
    "Hibás szűrő formátum",
    [
        "journal_id",
        "journal_code",
        "status",
        "display_number",
        "new_balance_date",
    ]
);
column_names!(
    BankStatementOrderBy,
    "Hibás sorrend formátum",
    ["new_balance_date", "display_number", "status", "created_at",]
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allowed_names() {
        assert!(
            "kind"
                .parse::<ValueObjectRequired<InvoiceFilterBy>>()
                .is_ok()
        );
        assert!(
            "kind"
                .parse::<ValueObjectRequired<QuoteFilterBy>>()
                .is_err()
        );
        assert!("total".parse::<ValueObjectRequired<QuoteOrderBy>>().is_ok());
        assert!(
            "password"
                .parse::<ValueObjectRequired<InvoiceOrderBy>>()
                .is_err()
        );
    }
}
