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

//! The columns the order and receipt lists can be filtered and ordered
//! on: value objects with a fixed set of names, so they can be put into
//! SQL (the same rule as the core's `sales::query`).

use obvia::common::value_object::*;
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
    OrderFilterBy,
    "Hibás szűrő formátum",
    [
        "supplier_id",
        "supplier_name",
        "status",
        "stage",
        "receipt_status",
        "billing_status",
        "display_number",
        "vendor_reference",
        "order_date",
    ]
);
column_names!(
    OrderOrderBy,
    "Hibás sorrend formátum",
    [
        "order_date",
        "planned_date",
        "display_number",
        "supplier_name",
        "status",
        "billing_status",
        "total",
        "created_at",
    ]
);
column_names!(
    ReceiptFilterBy,
    "Hibás szűrő formátum",
    [
        "purchase_order_id",
        "supplier_id",
        "supplier_name",
        "warehouse_id",
        "kind",
        "status",
        "display_number",
        "order_display_number",
        "agenda",
        "planned_date",
        "done_date",
    ]
);
column_names!(
    ReceiptOrderBy,
    "Hibás sorrend formátum",
    [
        "planned_date",
        "done_date",
        "display_number",
        "order_display_number",
        "supplier_name",
        "warehouse_name",
        "status",
        "created_at",
    ]
);

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the listed columns pass: nothing else reaches the SQL.
    #[test]
    fn only_known_columns() {
        let ok = OrderFilterBy::new("billing_status").unwrap().unwrap();
        assert!(ok.validate().is_ok());
        let bad = OrderOrderBy::new("total; DROP TABLE x").unwrap().unwrap();
        assert!(bad.validate().is_err());
        assert!(ReceiptFilterBy::new(" ").unwrap().is_none());
    }
}
