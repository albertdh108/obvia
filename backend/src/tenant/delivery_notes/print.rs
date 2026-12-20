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

//! The PDF of a delivery note: what leaves the warehouse, without prices.
//! Made in the language of the order, inside `i18n::scope`.

use crate::common::i18n::Lang;
use crate::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use crate::tenant::delivery_notes::model::DeliveryNoteFull;
use crate::tenant::sales::print::{format_date, format_quantity};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintDeliveryLine {
    pub description: String,
    pub ordered: String,
    pub quantity: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintDelivery {
    pub draft: bool,
    pub cancelled: bool,
    pub number: String,
    pub date: String,
    pub order_number: String,
    pub warehouse: String,
    pub seller: Value,
    pub customer: Value,
    pub lines: Vec<PrintDeliveryLine>,
    pub notes: String,
}

/// Formats a delivery note for the template in `lang`; lines with nothing
/// delivered are left out.
pub fn print_delivery(
    note: &DeliveryNoteFull,
    seller: Value,
    customer: Value,
    lang: Lang,
) -> PrintDelivery {
    let n = &note.note;
    PrintDelivery {
        draft: n.is_draft(),
        cancelled: n.status == "cancelled",
        number: n.display_number.clone().unwrap_or_default(),
        date: format_date(n.delivery_date, lang),
        order_number: n.order_display_number.clone().unwrap_or_default(),
        warehouse: n.warehouse_name.clone().unwrap_or_default(),
        seller,
        customer,
        lines: note
            .lines
            .iter()
            .filter(|line| line.quantity > 0)
            .map(|line| PrintDeliveryLine {
                description: line.description.clone(),
                ordered: format_quantity(&line.ordered, lang),
                quantity: format_quantity(&line.quantity, lang),
            })
            .collect(),
        notes: n.notes.clone(),
    }
}

pub fn render(document: PrintDelivery) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::DeliveryNoteView, document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::delivery_notes::model::DeliveryNoteLineView;
    use crate::tenant::delivery_notes::model::tests::test_delivery_note;
    use pretty_assertions::assert_eq;
    use uuid::Uuid;

    #[test]
    fn test_print_leaves_out_lines_not_delivered() {
        let mut note = test_delivery_note("validated");
        let line = |description: &str, quantity: &str| DeliveryNoteLineView {
            id: Uuid::now_v7(),
            line_no: 1,
            sales_order_line_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            description: description.to_string(),
            quantity: quantity.parse().unwrap(),
            ordered: "10.000".parse().unwrap(),
            delivered_before: "0".parse().unwrap(),
        };
        note.lines = vec![line("Oil filter", "2.50"), line("Air filter", "0")];
        let print = print_delivery(&note, Value::Null, Value::Null, Lang::Nl);
        assert_eq!(print.lines.len(), 1);
        assert_eq!(print.lines[0].quantity, "2,5");
        assert_eq!(print.lines[0].ordered, "10");
        assert_eq!(print.number, "L2027/00001");
        assert_eq!(print.date, "20/01/2027");
    }

    /// The template prints in the four languages, with the delivered
    /// quantity and the number.
    #[tokio::test]
    async fn test_template_prints_in_every_language() {
        let mut note = test_delivery_note("validated");
        note.lines = vec![DeliveryNoteLineView {
            id: Uuid::now_v7(),
            line_no: 1,
            sales_order_line_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            description: "Oliefilter".to_string(),
            quantity: "3".parse().unwrap(),
            ordered: "5".parse().unwrap(),
            delivered_before: "0".parse().unwrap(),
        }];
        let seller = serde_json::json!({"name": "Example BV", "address": "Kerkstraat 1, BE-1000 Brussel",
            "vat_number": "BE0123456749", "email": null, "phone_number": null, "website": null});
        let customer = serde_json::json!({"name": "Client SA", "contact_name": null,
            "address": "Rue Haute 2, BE-4000 Liege", "vat_number": null});
        for (lang, title) in [
            (Lang::Nl, "Leveringsbon"),
            (Lang::En, "Delivery note"),
            (Lang::Fr, "Bon de livraison"),
            (Lang::Hu, "Szállítólevél"),
        ] {
            let print = print_delivery(&note, seller.clone(), customer.clone(), lang);
            let pdf = crate::common::i18n::scope(lang, async { render(print) })
                .await
                .unwrap();
            let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
            for expected in [title, "L2027/00001", "Oliefilter", "Example BV"] {
                assert!(
                    text.contains(expected),
                    "{expected} missing in {lang:?}: {text}"
                );
            }
        }
    }
}
