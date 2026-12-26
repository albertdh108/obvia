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

//! The PDF of a quote, invoice or credit note, and the e-mail that carries
//! it. Both are made in the document's language (not the request's): the
//! caller runs them inside `i18n::scope` with [`document_lang`].

use crate::common::config::AppConfig;
use crate::common::i18n::{Lang, tr, tr_format};
use crate::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use crate::tenant::sales::model::{SalesLineView, VatBreakdownView};
use bigdecimal::{BigDecimal, RoundingMode};
use chrono::NaiveDate;
use lettre::Message;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use serde::Serialize;
use serde_json::Value;

pub const SUBJECT_QUOTE: &str = "Árajánlat {0}";
pub const SUBJECT_INVOICE: &str = "Számla {0}";
pub const SUBJECT_CREDIT_NOTE: &str = "Jóváírás {0}";
pub const SUBJECT_SALES_ORDER: &str = "Rendelés-visszaigazolás {0}";
pub const SUBJECT_DELIVERY_NOTE: &str = "Szállítólevél {0}";
pub const MAIL_GREETING: &str = "Tisztelt Ügyfelünk!";
pub const MAIL_ATTACHED: &str = "Mellékelten küldjük: {0}.";
pub const MAIL_REGARDS: &str = "Üdvözlettel:";

/// The language of a document (`hu`, `en`, `nl`, `fr`).
pub fn document_lang(language: &str) -> Lang {
    Lang::from_tag(language).unwrap_or(Lang::Nl)
}

/// The subject of the e-mail, e.g. "Factuur 2027/00001".
pub fn subject(kind: &str, number: &str) -> String {
    let format = match kind {
        "quote" => SUBJECT_QUOTE,
        "credit_note" => SUBJECT_CREDIT_NOTE,
        "sales_order" => SUBJECT_SALES_ORDER,
        "delivery_note" => SUBJECT_DELIVERY_NOTE,
        _ => SUBJECT_INVOICE,
    };
    tr_format(format, number)
}

/// The file name of the PDF, e.g. `invoice-2027-00001.pdf`.
pub fn file_name(kind: &str, number: Option<&str>) -> String {
    let kind = kind.replace('_', "-");
    match number {
        Some(number) => format!("{kind}-{}.pdf", number.replace('/', "-")),
        None => format!("{kind}-draft.pdf"),
    }
}

fn group_thousands(digits: &str, separator: &str) -> String {
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(c);
    }
    out
}

/// `value` with `decimals` decimals in the way of `lang`: 1.234,56 (nl),
/// 1 234,56 (fr, hu), 1,234.56 (en).
pub fn format_number(value: &BigDecimal, decimals: i64, lang: Lang) -> String {
    let text = value
        .with_scale_round(decimals, RoundingMode::HalfUp)
        .to_string();
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest.to_string()),
        None => ("", text),
    };
    // Zero comes back without its decimals ("0"); pad them.
    let (int, frac) = match text.split_once('.') {
        Some((int, frac)) => (int.to_string(), Some(frac.to_string())),
        None if decimals > 0 => (
            text,
            Some("0".repeat(usize::try_from(decimals).unwrap_or(0))),
        ),
        None => (text, None),
    };
    let (thousands, decimal) = match lang {
        Lang::En => (",", "."),
        Lang::Nl => (".", ","),
        Lang::Fr | Lang::Hu => ("\u{202f}", ","),
    };
    let int = group_thousands(&int, thousands);
    match frac {
        Some(frac) => format!("{sign}{int}{decimal}{frac}"),
        None => format!("{sign}{int}"),
    }
}

/// A price: two decimals, or up to four when the price has them.
pub fn format_price(value: &BigDecimal, lang: Lang) -> String {
    let four = value.with_scale_round(4, RoundingMode::HalfUp);
    let decimals = if four.with_scale_round(2, RoundingMode::HalfUp) == four {
        2
    } else if four.with_scale_round(3, RoundingMode::HalfUp) == four {
        3
    } else {
        4
    };
    format_number(value, decimals, lang)
}

/// A quantity without needless decimals: 2, 1,5.
pub fn format_quantity(value: &BigDecimal, lang: Lang) -> String {
    let normalized = value.normalized();
    let decimals = normalized.fractional_digit_count().max(0);
    format_number(value, decimals, lang)
}

/// A date: 15/01/2027, or 2027.01.15 in Hungarian.
pub fn format_date(date: NaiveDate, lang: Lang) -> String {
    match lang {
        Lang::Hu => date.format("%Y.%m.%d.").to_string(),
        _ => date.format("%d/%m/%Y").to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintLine {
    pub description: String,
    pub quantity: String,
    pub unit_price: String,
    pub discount: String,
    pub vat_rate: String,
    pub amount: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintVat {
    pub label: String,
    pub rate: String,
    pub base: String,
    pub vat: String,
    pub legal_text: String,
}

/// What the templates print. Every amount is already formatted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintDocument {
    /// quote, sales_order, invoice or credit_note.
    pub kind: String,
    pub draft: bool,
    pub number: String,
    pub date: String,
    /// The valid-until date of a quote, the delivery date of an order, the
    /// due date of an invoice.
    pub second_date: String,
    pub seller: Value,
    pub customer: Value,
    /// Prices incl. VAT (private customer) or excl. VAT.
    pub incl_vat: bool,
    pub lines: Vec<PrintLine>,
    pub vat_breakdown: Vec<PrintVat>,
    pub total_net: String,
    pub total_vat: String,
    pub total: String,
    pub structured_reference: String,
    pub credited_number: String,
    pub notes: String,
    /// A document in another currency than the company's: its currency,
    /// the rate and, on invoices, the VAT and total in company currency
    /// (KB nr. 1 art. 5: the VAT in euro). Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<PrintCurrency>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintCurrency {
    pub code: String,
    pub company_code: String,
    /// `1 EUR = 1,10 USD`.
    pub rate: String,
    /// The date of the rate; empty for a rate agreed on the document.
    pub rate_date: String,
    /// Empty on quotes and orders (their rate is indicative).
    pub total_net_company: String,
    pub total_vat_company: String,
    pub total_company: String,
}

/// The currency of a printed document (see [`PrintCurrency`]).
pub struct CurrencySource<'a> {
    pub code: &'a str,
    pub company_code: &'a str,
    pub rate: &'a BigDecimal,
    pub rate_date: Option<NaiveDate>,
    /// Net, VAT and total in company currency.
    pub company_totals: Option<(&'a BigDecimal, &'a BigDecimal, &'a BigDecimal)>,
}

impl<'a> CurrencySource<'a> {
    /// Some when `code` is not the company currency.
    pub fn of(
        code: &'a str,
        company_code: &'a str,
        rate: &'a BigDecimal,
        rate_date: Option<NaiveDate>,
        company_totals: Option<(&'a BigDecimal, &'a BigDecimal, &'a BigDecimal)>,
    ) -> Option<Self> {
        (!company_code.is_empty() && code != company_code).then_some(Self {
            code,
            company_code,
            rate,
            rate_date,
            company_totals,
        })
    }
}

/// The parts of a document that are printed.
pub struct PrintSource<'a> {
    pub kind: &'a str,
    pub number: Option<&'a str>,
    pub date: NaiveDate,
    pub second_date: NaiveDate,
    pub seller: Value,
    pub customer: Value,
    pub customer_type: &'a str,
    pub lines: &'a [SalesLineView],
    pub vat_breakdown: &'a [VatBreakdownView],
    pub total_net: &'a BigDecimal,
    pub total_vat: &'a BigDecimal,
    pub total: &'a BigDecimal,
    pub structured_reference: Option<&'a str>,
    pub credited_number: Option<&'a str>,
    pub notes: &'a str,
    pub currency: Option<CurrencySource<'a>>,
}

/// Formats a document for the templates in `lang`.
pub fn print_document(source: PrintSource, lang: Lang) -> PrintDocument {
    let incl_vat = source.customer_type == "natural";
    let money = |value: &BigDecimal| format_number(value, 2, lang);
    let rate = |rate: &Option<BigDecimal>| match rate {
        Some(rate) => format!("{}%", format_quantity(rate, lang)),
        None => String::new(),
    };
    PrintDocument {
        kind: source.kind.to_string(),
        draft: source.number.is_none(),
        number: source.number.unwrap_or_default().to_string(),
        date: format_date(source.date, lang),
        second_date: format_date(source.second_date, lang),
        seller: source.seller,
        customer: source.customer,
        incl_vat,
        lines: source
            .lines
            .iter()
            .map(|line| PrintLine {
                description: line.description.clone(),
                quantity: format_quantity(&line.quantity, lang),
                unit_price: format_price(
                    if incl_vat {
                        &line.unit_price_incl
                    } else {
                        &line.unit_price
                    },
                    lang,
                ),
                discount: match line.discount_type.as_str() {
                    "percent" => format!("{}%", format_quantity(&line.discount_value, lang)),
                    "amount" => money(if incl_vat {
                        &line.discount_value_incl
                    } else {
                        &line.discount_value
                    }),
                    _ => String::new(),
                },
                vat_rate: if line.vat_rate.is_some() {
                    rate(&line.vat_rate)
                } else {
                    line.tax_label.clone()
                },
                amount: money(if incl_vat { &line.net_incl } else { &line.net }),
            })
            .collect(),
        vat_breakdown: source
            .vat_breakdown
            .iter()
            .map(|vat| PrintVat {
                label: vat.description.clone(),
                rate: rate(&vat.rate),
                base: money(&vat.base),
                vat: money(&vat.vat),
                legal_text: vat.legal_text.clone(),
            })
            .collect(),
        total_net: money(source.total_net),
        total_vat: money(source.total_vat),
        total: money(source.total),
        structured_reference: source.structured_reference.unwrap_or_default().to_string(),
        credited_number: source.credited_number.unwrap_or_default().to_string(),
        notes: source.notes.to_string(),
        currency: source.currency.map(|c| {
            let (net, vat, total) = match c.company_totals {
                Some((net, vat, total)) => (money(net), money(vat), money(total)),
                None => Default::default(),
            };
            PrintCurrency {
                code: c.code.to_string(),
                company_code: c.company_code.to_string(),
                rate: format!(
                    "1 {} = {} {}",
                    c.company_code,
                    format_quantity(c.rate, lang),
                    c.code
                ),
                rate_date: c
                    .rate_date
                    .map(|d| format_date(d, lang))
                    .unwrap_or_default(),
                total_net_company: net,
                total_vat_company: vat,
                total_company: total,
            }
        }),
    }
}

/// The PDF of a document; run inside `i18n::scope` of its language.
pub fn render(document: PrintDocument) -> Result<Vec<u8>, PdfGenError> {
    let template = match document.kind.as_str() {
        "quote" => PdfTemplates::QuoteView,
        "sales_order" => PdfTemplates::SalesOrderView,
        _ => PdfTemplates::InvoiceView,
    };
    PdfGenerator::gen_pdf_temporary(&template, document)
}

/// The e-mail with the PDF attached; run inside `i18n::scope` of the
/// document's language. `None` when an address cannot be used.
pub fn message(
    config: &AppConfig,
    to: &str,
    seller: &Value,
    subject_line: &str,
    pdf_name: &str,
    pdf: Vec<u8>,
) -> Option<Message> {
    let seller_name = seller["name"].as_str().unwrap_or_default().to_string();
    let from_name = if seller_name.is_empty() {
        config.mail().default_from_name().to_string()
    } else {
        seller_name.clone()
    };
    let mut builder = Message::builder()
        .from(Mailbox::new(
            Some(from_name),
            config.mail().default_from().parse().ok()?,
        ))
        .to(Mailbox::new(None, to.parse().ok()?))
        .subject(subject_line);
    if let Some(reply_to) = seller["email"].as_str().and_then(|e| e.parse().ok()) {
        builder = builder.reply_to(Mailbox::new(None, reply_to));
    }
    let body = format!(
        "{}\n\n{}\n\n{}\n{}\n",
        tr(MAIL_GREETING),
        tr_format(MAIL_ATTACHED, subject_line),
        tr(MAIL_REGARDS),
        seller_name
    );
    builder
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(body))
                .singlepart(
                    Attachment::new(pdf_name.to_string())
                        .body(pdf, ContentType::parse("application/pdf").ok()?),
                ),
        )
        .ok()
}

/// A fixed document for the PDF snapshots (`obvia_cli dev
/// pdf-test-snapshot quotes|invoices`), printed in Dutch.
pub fn snapshot_document(kind: &str) -> PrintDocument {
    let line = |description: &str,
                quantity: &str,
                price: &str,
                discount: &str,
                rate: &str,
                amount: &str| {
        PrintLine {
            description: description.to_string(),
            quantity: quantity.to_string(),
            unit_price: price.to_string(),
            discount: discount.to_string(),
            vat_rate: rate.to_string(),
            amount: amount.to_string(),
        }
    };
    PrintDocument {
        kind: kind.to_string(),
        draft: false,
        number: if kind == "quote" {
            "O2027/00001"
        } else {
            "2027/00001"
        }
        .to_string(),
        date: "15/01/2027".to_string(),
        second_date: "14/02/2027".to_string(),
        seller: serde_json::json!({
            "name": "Example BV", "address": "Kerkstraat 1, BE-1000 Brussel",
            "vat_number": "BE0123456749", "email": "info@example.com", "phone_number": null,
            "website": "https://example.com", "iban": "BE68539007547034", "bic": "GEBABEBB",
        }),
        customer: serde_json::json!({
            "name": "Client SA", "contact_name": "Marie Dupont",
            "address": "Rue Haute 2, BE-4000 Liege", "vat_number": "BE0987654321",
        }),
        incl_vat: false,
        lines: vec![
            line("Consultancy", "2", "50,00", "10%", "21%", "90,00"),
            line("Training", "1,5", "33,3333", "0,50", "21%", "49,50"),
            line("Book", "1", "20,00", "", "Exempt", "20,00"),
        ],
        vat_breakdown: vec![
            PrintVat {
                label: "VAT 21%".to_string(),
                rate: "21%".to_string(),
                base: "139,50".to_string(),
                vat: "29,30".to_string(),
                legal_text: String::new(),
            },
            PrintVat {
                label: "Exempt".to_string(),
                rate: String::new(),
                base: "20,00".to_string(),
                vat: "0,00".to_string(),
                legal_text: "Exempt from VAT, art. 44 VAT Code".to_string(),
            },
        ],
        total_net: "159,50".to_string(),
        total_vat: "29,30".to_string(),
        total: "188,80".to_string(),
        structured_reference: if kind == "quote" {
            ""
        } else {
            "+++202/7000/00122+++"
        }
        .to_string(),
        credited_number: if kind == "credit_note" {
            "2026/00042"
        } else {
            ""
        }
        .to_string(),
        notes: "Thank you for your order.".to_string(),
        currency: None,
    }
}

/// Writes the snapshot PDF of `kind` (quote or invoice) to `path`.
pub async fn write_snapshot(kind: &str, path: &std::path::Path) -> Result<(), PdfGenError> {
    let pdf =
        crate::common::i18n::scope(Lang::Nl, async { render(snapshot_document(kind)) }).await?;
    std::fs::write(path, pdf).map_err(|e| PdfGenError::IOError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn test_format_number() {
        assert_eq!(
            format_number(&d("1234567.891"), 2, Lang::Nl),
            "1.234.567,89"
        );
        assert_eq!(format_number(&d("1234.5"), 2, Lang::En), "1,234.50");
        assert_eq!(
            format_number(&d("-1234.5"), 2, Lang::Fr),
            "-1\u{202f}234,50"
        );
        assert_eq!(format_number(&d("12"), 2, Lang::Nl), "12,00");
        assert_eq!(format_number(&d("0.005"), 2, Lang::Nl), "0,01");
        assert_eq!(format_number(&BigDecimal::from(0), 2, Lang::Fr), "0,00");
        assert_eq!(format_number(&d("0.00"), 2, Lang::En), "0.00");
    }

    #[test]
    fn test_format_price_and_quantity() {
        assert_eq!(format_price(&d("10.5"), Lang::Nl), "10,50");
        assert_eq!(format_price(&d("10.1234"), Lang::Nl), "10,1234");
        assert_eq!(format_quantity(&d("2.000"), Lang::Nl), "2");
        assert_eq!(format_quantity(&d("1.500"), Lang::Nl), "1,5");
        assert_eq!(format_quantity(&d("21.00"), Lang::En), "21");
    }

    /// The templates still print what the snapshots show (regenerate them
    /// with `obvia_cli dev pdf-test-snapshot quotes|invoices`).
    #[tokio::test]
    async fn test_templates_match_the_snapshots() {
        for (kind, file) in [("quote", "quotes"), ("invoice", "invoices")] {
            let result = format!("testing/pdf/test_results/{file}_test.pdf");
            write_snapshot(kind, std::path::Path::new(&result))
                .await
                .unwrap();
            let snapshot = std::fs::read(format!("testing/pdf/snapshots/{file}_test.pdf")).unwrap();
            let text =
                crate::common::pdf::tests::extract_pdf_text(&std::fs::read(&result).unwrap())
                    .unwrap();
            assert_eq!(
                text,
                crate::common::pdf::tests::extract_pdf_text(&snapshot).unwrap()
            );
            for expected in ["Example BV", "188,80"] {
                assert!(text.contains(expected), "{expected} missing in {kind}");
            }
        }
    }

    /// Backlog 13: an invoice in dollars prints its currency, the rate and
    /// the VAT and total in the company currency (KB nr. 1 art. 5).
    #[tokio::test]
    async fn test_a_dollar_invoice_prints_the_vat_in_euro() {
        let mut document = snapshot_document("invoice");
        document.currency = Some(PrintCurrency {
            code: "USD".into(),
            company_code: "EUR".into(),
            rate: "1 EUR = 1,1 USD".into(),
            rate_date: "15/01/2027".into(),
            total_net_company: "144,36".into(),
            total_vat_company: "27,28".into(),
            total_company: "171,64".into(),
        });
        let pdf = crate::common::i18n::scope(Lang::Nl, async { render(document) })
            .await
            .unwrap();
        let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
        for expected in [
            "USD",
            "1 EUR = 1,1 USD",
            "Wisselkoers",
            "27,28",
            "171,64",
            "188,80",
        ] {
            assert!(text.contains(expected), "{expected} missing: {text}");
        }
    }

    /// The order confirmation prints in the four languages.
    #[tokio::test]
    async fn test_order_confirmation_prints_in_every_language() {
        for (lang, title) in [
            (Lang::Nl, "Orderbevestiging"),
            (Lang::En, "Order confirmation"),
            (Lang::Fr, "Confirmation de commande"),
            (Lang::Hu, "Rendelés-visszaigazolás"),
        ] {
            let mut document = snapshot_document("sales_order");
            document.number = "B2027/00001".to_string();
            let pdf = crate::common::i18n::scope(lang, async { render(document) })
                .await
                .unwrap();
            let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
            for expected in [title, "B2027/00001", "188,80", "Consultancy"] {
                assert!(
                    text.contains(expected),
                    "{expected} missing in {lang:?}: {text}"
                );
            }
        }
    }

    #[test]
    fn test_format_date_and_names() {
        let date = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        assert_eq!(format_date(date, Lang::Fr), "15/01/2027");
        assert_eq!(format_date(date, Lang::Hu), "2027.01.15.");
        assert_eq!(
            file_name("credit_note", Some("2027/00002")),
            "credit-note-2027-00002.pdf"
        );
        assert_eq!(file_name("quote", None), "quote-draft.pdf");
        assert_eq!(document_lang("fr"), Lang::Fr);
        assert_eq!(document_lang(""), Lang::Nl);
    }
}
