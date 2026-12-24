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

//! The follow-up report (Odoo: "Follow-up report") of a customer as a PDF
//! and as an e-mail, in the customer's language: every overdue invoice
//! with its due date, open amount and structured communication, the
//! payment details and, when the level asks for them and the law allows
//! them, the interest and indemnity. Run inside `i18n::scope` of the
//! letter's language.

use crate::common::config::AppConfig;
use crate::common::i18n::{tr, tr_format};
use crate::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use crate::tenant::followup::model::Letter;
use crate::tenant::sales::print::{
    MAIL_GREETING, MAIL_REGARDS, document_lang, format_date, format_number,
};
use lettre::Message;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use serde::Serialize;
use serde_json::Value;

pub const SUBJECT: &str = "{0} – fizetési emlékeztető";
pub const PAY_WITH_REFERENCE: &str =
    "Kérjük, minden számlát a saját strukturált közleményével fizessen.";
pub const RATE_MISSING: &str =
    "A késedelmi kamat a hiányzó kamatláb miatt csak eddig a napig számítva: {0}";
pub const CONSUMER_NOTICE: &str = "Ha {0} napon belül nem fizet, a szerződési feltételeink szerint késedelmi kamatot és átalány kártérítést számíthatunk fel.";
pub const CONSUMER_AMOUNTS: &str = "Késedelmi kamat legfeljebb évi {0}%, átalány kártérítés:";
pub const MAIL_TOTAL: &str = "Fizetendő összesen:";
pub const MAIL_ATTACHMENT: &str = "A részletek a mellékelt PDF-ben találhatók.";
pub const CREDITS: &str = "Javára szóló összegek";
pub const CREDIT_NOTE: &str = "Jóváírás";
pub const CREDIT_PAYMENT: &str = "Befizetés számla nélkül";
pub const CREDIT_OPENING: &str = "Nyitó tétel";
pub const CREDIT_OTHER: &str = "Egyéb követel egyenleg";

/// The name of a kind of credit (`Credit::kind`).
pub fn credit_kind(kind: &str) -> &'static str {
    match kind {
        "invoice" => CREDIT_NOTE,
        "payment" => CREDIT_PAYMENT,
        "opening_item" => CREDIT_OPENING,
        _ => CREDIT_OTHER,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintCredit {
    pub kind: String,
    pub number: String,
    pub date: String,
    pub amount: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintItem {
    pub number: String,
    pub date: String,
    pub due_date: String,
    pub days: String,
    pub amount: String,
    pub open_amount: String,
    pub reference: String,
    pub interest: String,
    pub indemnity: String,
    pub interest_note: String,
}

/// What the template prints; every amount is formatted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintFollowup {
    pub title: String,
    pub text: String,
    pub date: String,
    pub seller: Value,
    pub customer: Value,
    pub items: Vec<PrintItem>,
    pub with_charges: bool,
    pub total_open: String,
    pub total_interest: String,
    pub total_indemnity: String,
    pub credits: Vec<PrintCredit>,
    pub total_credits: String,
    pub total: String,
    pub pay_note: String,
    pub notes: Vec<String>,
}

/// The letter formatted in its language.
pub fn print(letter: &Letter) -> PrintFollowup {
    let lang = document_lang(&letter.language);
    let money = |v: &bigdecimal::BigDecimal| format_number(v, 2, lang);
    let mut notes = Vec::new();
    if let Some(date) = letter.rate_missing_from {
        notes.push(tr_format(RATE_MISSING, format_date(date, lang)));
    }
    if let Some(notice) = &letter.consumer_notice {
        notes.push(tr_format(CONSUMER_NOTICE, notice.days));
        notes.push(format!(
            "{} {} EUR",
            tr_format(CONSUMER_AMOUNTS, notice.rate.replace('.', ",")),
            money(&notice.lump_sum)
        ));
    }
    PrintFollowup {
        title: letter.level_name.clone(),
        text: letter.text.clone(),
        date: format_date(letter.date, lang),
        seller: letter.seller.clone(),
        customer: letter.customer.clone(),
        items: letter
            .items
            .iter()
            .map(|i| PrintItem {
                number: i.number.clone(),
                date: format_date(i.date, lang),
                due_date: format_date(i.due_date, lang),
                days: i.days.to_string(),
                amount: money(&i.amount),
                open_amount: money(&i.open_amount),
                reference: i.reference.clone().unwrap_or_default(),
                interest: money(&i.interest),
                indemnity: money(&i.indemnity),
                interest_note: match (i.interest_from, i.rates.is_empty()) {
                    (Some(from), false) => format!(
                        "{} {}%",
                        format_date(from, lang),
                        i.rates.join("% / ").replace('.', ",")
                    ),
                    _ => String::new(),
                },
            })
            .collect(),
        with_charges: letter.with_charges,
        total_open: money(&letter.total_open),
        total_interest: money(&letter.total_interest),
        total_indemnity: money(&letter.total_indemnity),
        credits: letter
            .credits
            .iter()
            .map(|c| PrintCredit {
                kind: tr(credit_kind(&c.kind)),
                number: c.number.clone(),
                date: format_date(c.date, lang),
                amount: money(&c.amount),
            })
            .collect(),
        total_credits: money(&letter.total_credits),
        total: money(&letter.total()),
        pay_note: tr(PAY_WITH_REFERENCE),
        notes,
    }
}

/// The PDF of a letter; run inside `i18n::scope` of its language.
pub fn render(letter: &Letter) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::FollowupView, print(letter))
}

pub fn subject(letter: &Letter) -> String {
    tr_format(SUBJECT, &letter.level_name)
}

pub fn file_name(letter: &Letter) -> String {
    let name: String = letter
        .customer
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("followup-{}-{}.pdf", name.trim_matches('-'), letter.date)
}

/// The text of the e-mail: the level's text, the overdue items and the
/// total; the letter is attached.
pub fn body(letter: &Letter) -> String {
    let p = print(letter);
    let mut out = format!("{}\n\n{}\n\n", tr(MAIL_GREETING), p.text);
    for item in &p.items {
        out.push_str(&format!(
            "- {}  {}  {} EUR",
            item.number, item.due_date, item.open_amount
        ));
        if !item.reference.is_empty() {
            out.push_str(&format!("  {}", item.reference));
        }
        out.push('\n');
    }
    if !p.credits.is_empty() {
        out.push_str(&format!("\n{}\n", tr(CREDITS)));
        for credit in &p.credits {
            out.push_str(&format!(
                "- {} {}  {}  -{} EUR\n",
                credit.kind, credit.number, credit.date, credit.amount
            ));
        }
    }
    out.push_str(&format!("\n{} {} EUR\n", tr(MAIL_TOTAL), p.total));
    if let Some(iban) = letter.seller.get("iban").and_then(Value::as_str) {
        out.push_str(&format!("IBAN {iban}"));
        if let Some(bic) = letter.seller.get("bic").and_then(Value::as_str) {
            out.push_str(&format!(" (BIC {bic})"));
        }
        out.push('\n');
    }
    out.push_str(&format!("{}\n", p.pay_note));
    for note in &p.notes {
        out.push_str(&format!("{note}\n"));
    }
    out.push_str(&format!(
        "\n{}\n\n{}\n{}\n",
        tr(MAIL_ATTACHMENT),
        tr(MAIL_REGARDS),
        letter
            .seller
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
    ));
    out
}

/// The e-mail with the letter attached; `None` when an address cannot be
/// used. Run inside `i18n::scope` of the letter's language.
pub fn message(config: &AppConfig, to: &str, letter: &Letter, pdf: Vec<u8>) -> Option<Message> {
    let seller_name = letter
        .seller
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let from_name = if seller_name.is_empty() {
        config.mail().default_from_name().to_string()
    } else {
        seller_name
    };
    let mut builder = Message::builder()
        .from(Mailbox::new(
            Some(from_name),
            config.mail().default_from().parse().ok()?,
        ))
        .to(Mailbox::new(None, to.parse().ok()?))
        .subject(subject(letter));
    if let Some(reply_to) = letter
        .seller
        .get("email")
        .and_then(Value::as_str)
        .and_then(|e| e.parse().ok())
    {
        builder = builder.reply_to(Mailbox::new(None, reply_to));
    }
    builder
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(body(letter)))
                .singlepart(
                    Attachment::new(file_name(letter))
                        .body(pdf, ContentType::parse("application/pdf").ok()?),
                ),
        )
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::{Lang, scope};
    use crate::tenant::followup::model::{ConsumerNotice, LetterItem};
    use bigdecimal::BigDecimal;
    use serde_json::json;

    fn m(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    pub fn letter(lang: &str) -> Letter {
        Letter {
            level_sequence: 3,
            level_name: "Ingebrekestelling".into(),
            text: "Ondanks onze herinneringen blijven de onderstaande facturen onbetaald.".into(),
            language: lang.into(),
            date: "2026-12-23".parse().unwrap(),
            seller: json!({"name": "Obvia Test BV", "address": "Kerkstraat 1, 9000 Gent",
                           "iban": "BE71 0961 2345 6769", "bic": "GKCCBEBB", "email": "info@example.com"}),
            customer: json!({"name": "Klant BV", "address": "Markt 2, 3400 Landen"}),
            items: vec![LetterItem {
                number: "2026/00001".into(),
                date: "2026-10-01".parse().unwrap(),
                due_date: "2026-10-31".parse().unwrap(),
                days: 53,
                amount: m("1210"),
                open_amount: m("1000"),
                reference: Some("+++090/9337/55493+++".into()),
                interest: m("15.25"),
                indemnity: m("40"),
                interest_from: Some("2026-11-01".parse().unwrap()),
                rates: vec!["10.5".into()],
            }],
            with_charges: true,
            total_open: m("1000"),
            total_interest: m("15.25"),
            total_indemnity: m("40"),
            consumer_notice: None,
            rate_missing_from: None,
            credits: Vec::new(),
            total_credits: m("0"),
        }
    }

    /// A payment of 55.25 on account, not set off against the invoice.
    fn with_credit(lang: &str) -> Letter {
        let mut l = letter(lang);
        l.credits = vec![crate::tenant::followup::model::Credit {
            kind: "payment".into(),
            number: String::new(),
            date: "2026-12-01".parse().unwrap(),
            amount: m("55.25"),
        }];
        l.total_credits = m("55.25");
        l
    }

    /// As in Odoo the credits are on the letter and lower the total.
    #[tokio::test]
    async fn credits_lower_the_total_due() {
        let l = with_credit("nl");
        let p = print(&l);
        assert_eq!(p.total, "1.000,00");
        assert_eq!(p.total_credits, "55,25");
        let text = scope(Lang::Nl, async { body(&l) }).await;
        assert!(text.contains("-55,25 EUR"), "{text}");
        assert!(text.contains("1.000,00 EUR"), "{text}");
        let pdf = scope(Lang::Nl, async { render(&l) }).await.unwrap();
        let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
        assert!(text.contains("55,25"), "{text}");
        // A letter stored before credits existed still reads.
        let mut stored = serde_json::to_value(letter("nl")).unwrap();
        stored.as_object_mut().unwrap().remove("credits");
        stored.as_object_mut().unwrap().remove("total_credits");
        let read: Letter = serde_json::from_value(stored).unwrap();
        assert_eq!(read.total(), m("1055.25"));
    }

    #[test]
    fn the_letter_is_formatted_in_its_language() {
        let p = print(&letter("nl"));
        assert_eq!(p.total, "1.055,25");
        assert_eq!(p.items[0].due_date, "31/10/2026");
        assert_eq!(p.items[0].interest_note, "01/11/2026 10,5%");
        let p = print(&letter("en"));
        assert_eq!(p.total, "1,055.25");
    }

    #[tokio::test]
    async fn the_mail_lists_the_items_with_their_communication() {
        let mut l = letter("nl");
        l.consumer_notice = Some(ConsumerNotice {
            lump_sum: m("55"),
            rate: "10.5".into(),
            days: 14,
        });
        let text = scope(Lang::Nl, async { body(&l) }).await;
        assert!(text.contains("2026/00001"), "{text}");
        assert!(text.contains("+++090/9337/55493+++"), "{text}");
        assert!(text.contains("1.055,25 EUR"), "{text}");
        assert!(text.contains("IBAN BE71 0961 2345 6769"), "{text}");
        assert!(text.contains("14"), "{text}");
        let subject = scope(Lang::Nl, async { subject(&l) }).await;
        assert!(subject.starts_with("Ingebrekestelling"), "{subject}");
    }

    #[tokio::test]
    async fn the_letter_prints_in_every_language() {
        for (lang, tag) in [
            (Lang::Nl, "nl"),
            (Lang::Fr, "fr"),
            (Lang::En, "en"),
            (Lang::Hu, "hu"),
        ] {
            let pdf = scope(lang, async { render(&letter(tag)) }).await.unwrap();
            let text = crate::common::pdf::tests::extract_pdf_text(&pdf).unwrap();
            assert!(text.contains("2026/00001"), "{tag}: {text}");
            assert!(text.contains("Klant BV"), "{tag}");
        }
    }
}
