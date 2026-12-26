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

//! The PDFs of purchase orders: the request for quotation (without
//! prices, Odoo's "Request for Quotation" report), the purchase order,
//! and the receipt or return (without prices). Made in the order's
//! language, inside `i18n::scope`.

use crate::model::{OrderFull, ReceiptFull};
use obvia::common::i18n::{Lang, tr, tr_format};
use obvia::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use obvia::tenant::sales::print::{format_date, format_number, format_price, format_quantity};
use serde::Serialize;
use serde_json::Value;

pub const SUBJECT_RFQ: &str = "Ajánlatkérés {0}";
pub const SUBJECT_ORDER: &str = "Beszerzési rendelés {0}";
pub const PAYMENT_DAYS: &str = "{0} nap";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintOrderLine {
    pub description: String,
    pub planned_date: String,
    pub quantity: String,
    pub unit_price: String,
    pub discount: String,
    pub vat_rate: String,
    pub amount: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintVat {
    pub label: String,
    pub base: String,
    pub vat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintOrder {
    /// rfq or order.
    pub kind: String,
    pub cancelled: bool,
    pub number: String,
    pub date: String,
    pub planned_date: String,
    pub vendor_reference: String,
    pub payment_terms: String,
    pub currency: String,
    pub buyer: Value,
    pub supplier: Value,
    pub delivery_address: String,
    pub lines: Vec<PrintOrderLine>,
    pub vat_breakdown: Vec<PrintVat>,
    pub total_net: String,
    pub total_vat: String,
    pub total: String,
    pub notes: String,
}

/// rfq until the order is confirmed (Odoo prints the RFQ report for draft,
/// sent and to approve), then order.
pub fn kind_of(status: &str) -> &'static str {
    if matches!(status, "purchase" | "done") {
        "order"
    } else {
        "rfq"
    }
}

pub fn subject(status: &str, number: &str) -> String {
    tr_format(
        if kind_of(status) == "order" {
            SUBJECT_ORDER
        } else {
            SUBJECT_RFQ
        },
        number,
    )
}

pub fn file_name(status: &str, number: &str) -> String {
    let kind = if kind_of(status) == "order" {
        "purchase-order"
    } else {
        "request-for-quotation"
    };
    format!("{kind}-{}.pdf", number.replace('/', "-"))
}

/// Formats an order for the template in `lang`; run inside the scope of
/// `lang` (the payment term is translated).
pub fn print_order(
    order: &OrderFull,
    buyer: Value,
    supplier: Value,
    delivery_address: String,
    lang: Lang,
) -> PrintOrder {
    let o = &order.order;
    // A request for quotation asks the prices: none go into the template
    // (blank here, not only hidden by it).
    let priced = kind_of(&o.status) == "order";
    let money = |v| {
        if priced {
            format_number(v, 2, lang)
        } else {
            String::new()
        }
    };
    let rate = |r: &Option<bigdecimal::BigDecimal>, label: &str| match r {
        Some(r) => format!("{}%", format_quantity(r, lang)),
        None => label.to_string(),
    };
    PrintOrder {
        kind: kind_of(&o.status).to_string(),
        cancelled: o.status == "cancel",
        number: o.display_number.clone(),
        date: format_date(o.order_date, lang),
        planned_date: format_date(o.planned_date, lang),
        vendor_reference: o.vendor_reference.clone(),
        payment_terms: o
            .payment_days
            .map(|d| tr_format(PAYMENT_DAYS, d.to_string()))
            .unwrap_or_default(),
        currency: o.currency_code.clone(),
        buyer,
        supplier,
        delivery_address,
        lines: order
            .lines
            .iter()
            .map(|l| PrintOrderLine {
                description: l.description.clone(),
                planned_date: format_date(l.planned_date, lang),
                quantity: format_quantity(&l.quantity, lang),
                unit_price: if priced {
                    format_price(&l.unit_price, lang)
                } else {
                    String::new()
                },
                discount: if !priced || l.discount_percent == 0 {
                    String::new()
                } else {
                    format!("{}%", format_quantity(&l.discount_percent, lang))
                },
                vat_rate: rate(&l.vat_rate, &l.tax_label),
                amount: money(&l.net),
            })
            .collect(),
        vat_breakdown: order
            .vat_breakdown
            .iter()
            .filter(|_| priced)
            .map(|v| PrintVat {
                label: if v.description.is_empty() {
                    rate(&v.rate, "")
                } else {
                    v.description.clone()
                },
                base: money(&v.base),
                vat: money(&v.vat),
            })
            .collect(),
        total_net: money(&o.total_net),
        total_vat: money(&o.total_vat),
        total: money(&o.total),
        notes: o.notes.clone(),
    }
}

pub fn render_order(document: PrintOrder) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::PurchaseOrderView, document)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintReceiptLine {
    pub description: String,
    pub ordered: String,
    pub quantity: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintReceipt {
    pub kind: String,
    pub ready: bool,
    pub number: String,
    pub date: String,
    pub order_number: String,
    pub warehouse: String,
    pub buyer: Value,
    pub supplier: Value,
    pub lines: Vec<PrintReceiptLine>,
    pub notes: String,
}

/// Formats a receipt or return for the template; lines without quantity
/// are left out. No prices.
pub fn print_receipt(
    receipt: &ReceiptFull,
    buyer: Value,
    supplier: Value,
    lang: Lang,
) -> PrintReceipt {
    let r = &receipt.receipt;
    PrintReceipt {
        kind: r.kind.clone(),
        ready: r.status == "ready",
        number: r.display_number.clone().unwrap_or_default(),
        date: format_date(r.done_date, lang),
        order_number: r.order_display_number.clone(),
        warehouse: r.warehouse_name.clone().unwrap_or_default(),
        buyer,
        supplier,
        lines: receipt
            .lines
            .iter()
            .filter(|l| l.quantity > 0)
            .map(|l| PrintReceiptLine {
                description: l.description.clone(),
                ordered: format_quantity(&l.ordered, lang),
                quantity: format_quantity(&l.quantity, lang),
            })
            .collect(),
        notes: r.notes.clone(),
    }
}

pub fn render_receipt(document: PrintReceipt) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::PurchaseReceiptView, document)
}

/// The receipt file name, e.g. `receipt-R2027-00001.pdf`.
pub fn receipt_file_name(kind: &str, number: Option<&str>) -> String {
    match number {
        Some(n) => format!("{kind}-{}.pdf", n.replace('/', "-")),
        None => format!("{kind}-draft.pdf"),
    }
}

/// Keeps the translation of the receipt title used (`tr` is a no-op in
/// Hungarian).
pub fn receipt_title(kind: &str) -> String {
    tr(if kind == "return" {
        "Visszaküldés"
    } else {
        "Bevételezés"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use bigdecimal::BigDecimal;
    use chrono::Utc;
    use uuid::Uuid;

    fn d(t: &str) -> BigDecimal {
        t.parse().unwrap()
    }

    pub fn order(status: &str) -> OrderFull {
        let now = Utc::now();
        OrderFull {
            order: OrderHead {
                id: Uuid::now_v7(),
                number: 1,
                year: 2027,
                display_number: "P2027/00001".into(),
                supplier_id: Uuid::now_v7(),
                supplier_name: "Leverancier BV".into(),
                supplier_email: None,
                order_date: "2027-01-15".parse().unwrap(),
                planned_date: "2027-01-22".parse().unwrap(),
                vendor_reference: "OFF-77".into(),
                payment_days: Some(30),
                currency_code: "EUR".into(),
                currency_rate: BigDecimal::from(1),
                currency_rate_date: None,
                currency_rate_manual: false,
                language: "nl".into(),
                warehouse_id: None,
                warehouse_name: None,
                status: status.into(),
                stage: String::new(),
                receipt_status: None,
                billing_status: "no".into(),
                notes: String::new(),
                confirmed_at: None,
                created_by: String::new(),
                created_at: now,
                updated_at: now,
                total_net: d("70.00"),
                total_vat: d("14.70"),
                total: d("84.70"),
            },
            lines: vec![OrderLine {
                id: Uuid::now_v7(),
                line_no: 1,
                product_id: Some(Uuid::now_v7()),
                description: "Remblokken".into(),
                quantity: d("10"),
                unit_price: d("8"),
                discount_percent: d("12.5"),
                tax_id: Uuid::now_v7(),
                tax_label: "Btw 21%".into(),
                vat_rate: Some(d("21")),
                net: d("70.00"),
                planned_date: "2027-01-22".parse().unwrap(),
                bill_policy: "received".into(),
                received: d("0"),
                billed: d("0"),
                to_bill: d("0"),
            }],
            vat_breakdown: vec![OrderVat {
                tax_id: Uuid::now_v7(),
                description: "Btw 21%".into(),
                rate: Some(d("21")),
                base: d("70.00"),
                vat: d("14.70"),
            }],
            receipts: vec![],
            bills: vec![],
            approval_needed: false,
        }
    }

    /// The request for quotation has no prices; the order has them; both
    /// print in the four languages.
    #[tokio::test]
    async fn rfq_and_order_print_in_every_language() {
        let buyer = serde_json::json!({"name": "Example BV", "address": "Kerkstraat 1, BE-1000 Brussel",
            "vat_number": "BE0123456749", "email": null, "phone_number": null, "website": null});
        let supplier = serde_json::json!({"name": "Leverancier BV", "contact_name": null,
            "address": "Markt 2, BE-9000 Gent", "vat_number": null});
        for (lang, rfq, po) in [
            (Lang::Nl, "Offerteaanvraag", "Inkooporder"),
            (Lang::En, "Request for quotation", "Purchase order"),
            (Lang::Fr, "Demande de prix", "Bon de commande"),
            (Lang::Hu, "Ajánlatkérés", "Beszerzési rendelés"),
        ] {
            for (status, title, priced) in [("sent", rfq, false), ("purchase", po, true)] {
                let o = order(status);
                let pdf = obvia::common::i18n::scope(lang, async {
                    render_order(print_order(
                        &o,
                        buyer.clone(),
                        supplier.clone(),
                        String::new(),
                        lang,
                    ))
                })
                .await
                .unwrap();
                let text = obvia::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
                for expected in [title, "P2027/00001", "Remblokken", "Example BV", "OFF-77"] {
                    assert!(
                        text.contains(expected),
                        "{expected} missing in {lang:?} {status}: {text}"
                    );
                }
                assert_eq!(text.contains("70"), priced, "{lang:?} {status}: {text}");
            }
        }
        assert_eq!(
            file_name("sent", "P2027/00001"),
            "request-for-quotation-P2027-00001.pdf"
        );
        assert_eq!(
            file_name("done", "P2027/00001"),
            "purchase-order-P2027-00001.pdf"
        );
    }

    /// The prices of a request for quotation are blanked before the
    /// template sees them.
    #[tokio::test]
    async fn the_rfq_data_carries_no_prices() {
        let data = obvia::common::i18n::scope(Lang::En, async {
            print_order(
                &order("sent"),
                serde_json::json!({}),
                serde_json::json!({}),
                String::new(),
                Lang::En,
            )
        })
        .await;
        let line = &data.lines[0];
        assert_eq!(
            (
                line.unit_price.as_str(),
                line.discount.as_str(),
                line.amount.as_str()
            ),
            ("", "", "")
        );
        assert!(data.vat_breakdown.is_empty());
        assert_eq!(
            (
                data.total_net.as_str(),
                data.total_vat.as_str(),
                data.total.as_str()
            ),
            ("", "", "")
        );
        assert_eq!(line.quantity, "10");
    }

    #[tokio::test]
    async fn receipt_prints_without_prices() {
        let now = Utc::now();
        let receipt = ReceiptFull {
            receipt: ReceiptHead {
                id: Uuid::now_v7(),
                kind: "receipt".into(),
                display_number: Some("R2027/00001".into()),
                purchase_order_id: Uuid::now_v7(),
                order_display_number: "P2027/00001".into(),
                supplier_id: Uuid::now_v7(),
                supplier_name: "Leverancier BV".into(),
                origin_id: None,
                origin_display_number: None,
                warehouse_id: None,
                warehouse_name: Some("Gent".into()),
                planned_date: "2027-01-22".parse().unwrap(),
                done_date: "2027-01-22".parse().unwrap(),
                status: "done".into(),
                notes: String::new(),
                agenda: "all".into(),
                validated_at: Some(now),
                created_at: now,
                updated_at: now,
            },
            lines: vec![ReceiptLine {
                id: Uuid::now_v7(),
                line_no: 1,
                purchase_order_line_id: Uuid::now_v7(),
                origin_line_id: None,
                product_id: Uuid::now_v7(),
                description: "Remblokken".into(),
                quantity: d("4"),
                ordered: d("10"),
                open: d("10"),
            }],
        };
        for (lang, title) in [
            (Lang::Nl, "Ontvangst"),
            (Lang::En, "Receipt"),
            (Lang::Fr, "Réception"),
            (Lang::Hu, "Bevételezés"),
        ] {
            let pdf = obvia::common::i18n::scope(lang, async {
                render_receipt(print_receipt(
                    &receipt,
                    serde_json::json!({"name": "Example BV"}),
                    serde_json::json!({"name": "Leverancier BV"}),
                    lang,
                ))
            })
            .await
            .unwrap();
            let text = obvia::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
            for expected in [title, "R2027/00001", "P2027/00001", "Remblokken", "Gent"] {
                assert!(
                    text.contains(expected),
                    "{expected} missing in {lang:?}: {text}"
                );
            }
        }
    }
}
