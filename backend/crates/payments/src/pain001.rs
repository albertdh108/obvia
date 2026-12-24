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

//! The SEPA credit transfer file: ISO 20022 `pain.001.001.09`, the version
//! of the EPC SCT Customer-to-PSP implementation guidelines (EPC132-08,
//! 2025 v1.0, effective 5 October 2025) and of the Febelfin standard that
//! Belgian banks follow. One payment information block per batch payment
//! (one execution date, one debtor account, batch booking), one transaction
//! per payment. Texts are in the Latin character set (`sepa`); addresses
//! are structured (town and country), never address lines: from 22
//! November 2026 the EPC no longer allows unstructured addresses.

use crate::sepa::{MAX_ID, MAX_NAME, Remittance, amount_text, latin_text};
use bigdecimal::BigDecimal;
use chrono::{NaiveDate, NaiveDateTime};

pub const NAMESPACE: &str = "urn:iso:std:iso:20022:tech:xsd:pain.001.001.09";

/// A structured postal address; without town and country none is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Address {
    pub street: Option<String>,
    pub building: Option<String>,
    pub postal_code: Option<String>,
    pub town: String,
    /// ISO 3166 alpha-2.
    pub country: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Debtor {
    pub name: String,
    pub iban: String,
    pub bic: Option<String>,
    pub address: Option<Address>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transfer {
    /// The payment's reference, traceable on the bank statement.
    pub end_to_end_id: String,
    pub amount: BigDecimal,
    pub creditor_name: String,
    pub creditor_iban: String,
    pub creditor_bic: Option<String>,
    pub creditor_address: Option<Address>,
    pub remittance: Remittance,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CreditTransferFile {
    pub message_id: String,
    pub created_at: NaiveDateTime,
    /// The batch payment's reference.
    pub payment_information_id: String,
    pub execution_date: NaiveDate,
    pub debtor: Debtor,
    pub transfers: Vec<Transfer>,
}

impl CreditTransferFile {
    pub fn control_sum(&self) -> BigDecimal {
        self.transfers
            .iter()
            .fold(BigDecimal::from(0), |sum, t| sum + &t.amount)
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
        .replace('"', "&quot;")
}

struct Xml(String);

impl Xml {
    fn open(&mut self, tag: &str) {
        self.0.push_str(&format!("<{tag}>"));
    }
    fn close(&mut self, tag: &str) {
        self.0.push_str(&format!("</{tag}>"));
    }
    fn leaf(&mut self, tag: &str, text: &str) {
        self.0.push_str(&format!("<{tag}>{}</{tag}>", escape(text)));
    }
    fn address(&mut self, address: &Option<Address>) {
        let Some(a) = address else { return };
        let town = latin_text(&a.town, MAX_ID);
        if town.is_empty() || a.country.len() != 2 {
            return;
        }
        self.open("PstlAdr");
        let text = |v: &Option<String>, max| v.as_deref().map(|v| latin_text(v, max));
        if let Some(street) = text(&a.street, MAX_NAME).filter(|s| !s.is_empty()) {
            self.leaf("StrtNm", &street);
        }
        if let Some(building) = text(&a.building, 16).filter(|s| !s.is_empty()) {
            self.leaf("BldgNb", &building);
        }
        if let Some(code) = text(&a.postal_code, 16).filter(|s| !s.is_empty()) {
            self.leaf("PstCd", &code);
        }
        self.leaf("TwnNm", &town);
        self.leaf("Ctry", &a.country.to_uppercase());
        self.close("PstlAdr");
    }
    fn agent(&mut self, tag: &str, bic: &Option<String>) {
        self.open(tag);
        self.open("FinInstnId");
        match bic {
            Some(bic) => self.leaf("BICFI", bic),
            None => {
                self.open("Othr");
                self.leaf("Id", "NOTPROVIDED");
                self.close("Othr");
            }
        }
        self.close("FinInstnId");
        self.close(tag);
    }
}

/// The XML of the file.
pub fn build(file: &CreditTransferFile) -> String {
    let count = file.transfers.len().to_string();
    let sum = amount_text(&file.control_sum());
    let debtor_name = latin_text(&file.debtor.name, MAX_NAME);
    let mut x = Xml(String::new());
    x.0.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.0.push_str(&format!(
        "<Document xmlns=\"{NAMESPACE}\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">"
    ));
    x.open("CstmrCdtTrfInitn");
    x.open("GrpHdr");
    x.leaf("MsgId", &file.message_id);
    x.leaf(
        "CreDtTm",
        &file.created_at.format("%Y-%m-%dT%H:%M:%S").to_string(),
    );
    x.leaf("NbOfTxs", &count);
    x.leaf("CtrlSum", &sum);
    x.open("InitgPty");
    x.leaf("Nm", &debtor_name);
    x.close("InitgPty");
    x.close("GrpHdr");

    x.open("PmtInf");
    x.leaf("PmtInfId", &file.payment_information_id);
    x.leaf("PmtMtd", "TRF");
    x.leaf("BtchBookg", "true");
    x.leaf("NbOfTxs", &count);
    x.leaf("CtrlSum", &sum);
    x.open("PmtTpInf");
    x.open("SvcLvl");
    x.leaf("Cd", "SEPA");
    x.close("SvcLvl");
    x.close("PmtTpInf");
    x.open("ReqdExctnDt");
    x.leaf("Dt", &file.execution_date.format("%Y-%m-%d").to_string());
    x.close("ReqdExctnDt");
    x.open("Dbtr");
    x.leaf("Nm", &debtor_name);
    x.address(&file.debtor.address);
    x.close("Dbtr");
    x.open("DbtrAcct");
    x.open("Id");
    x.leaf("IBAN", &file.debtor.iban);
    x.close("Id");
    x.close("DbtrAcct");
    x.agent("DbtrAgt", &file.debtor.bic);
    x.leaf("ChrgBr", "SLEV");
    for t in &file.transfers {
        x.open("CdtTrfTxInf");
        x.open("PmtId");
        x.leaf("InstrId", &t.end_to_end_id);
        x.leaf("EndToEndId", &t.end_to_end_id);
        x.close("PmtId");
        x.open("Amt");
        x.0.push_str(&format!(
            "<InstdAmt Ccy=\"EUR\">{}</InstdAmt>",
            amount_text(&t.amount)
        ));
        x.close("Amt");
        if t.creditor_bic.is_some() {
            x.agent("CdtrAgt", &t.creditor_bic);
        }
        x.open("Cdtr");
        x.leaf("Nm", &latin_text(&t.creditor_name, MAX_NAME));
        x.address(&t.creditor_address);
        x.close("Cdtr");
        x.open("CdtrAcct");
        x.open("Id");
        x.leaf("IBAN", &t.creditor_iban);
        x.close("Id");
        x.close("CdtrAcct");
        match &t.remittance {
            Remittance::Structured { issuer, reference } => {
                x.open("RmtInf");
                x.open("Strd");
                x.open("CdtrRefInf");
                x.open("Tp");
                x.open("CdOrPrtry");
                x.leaf("Cd", "SCOR");
                x.close("CdOrPrtry");
                x.leaf("Issr", issuer);
                x.close("Tp");
                x.leaf("Ref", reference);
                x.close("CdtrRefInf");
                x.close("Strd");
                x.close("RmtInf");
            }
            Remittance::Unstructured(text) if !text.is_empty() => {
                x.open("RmtInf");
                x.leaf("Ustrd", text);
                x.close("RmtInf");
            }
            Remittance::Unstructured(_) => {}
        }
        x.close("CdtTrfTxInf");
    }
    x.close("PmtInf");
    x.close("CstmrCdtTrfInitn");
    x.0.push_str("</Document>\n");
    x.0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::path::Path;
    use std::process::Command;

    fn money(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    /// The batch of OCA's `test_sct` (account_banking_sepa_credit_transfer):
    /// Agrolait 42 + 12 - 5 (credit note A1301) = 49 in one transfer, C2C
    /// 11 + 41 = 52; a structured communication and an RF reference added.
    pub(crate) fn sample() -> CreditTransferFile {
        CreditTransferFile {
            message_id: "BATCH/2026/0001-20261223100000".into(),
            created_at: "2026-12-23T10:00:00".parse().unwrap(),
            payment_information_id: "BATCH/2026/0001".into(),
            execution_date: "2026-12-24".parse().unwrap(),
            debtor: Debtor {
                name: "Obvia Démo BV".into(),
                iban: "BE71096123456769".into(),
                bic: Some("GKCCBEBB".into()),
                address: Some(Address {
                    street: Some("Kerkstraat".into()),
                    building: Some("1".into()),
                    postal_code: Some("9000".into()),
                    town: "Gent".into(),
                    country: "BE".into(),
                }),
            },
            transfers: vec![
                Transfer {
                    end_to_end_id: "P/2026/00001".into(),
                    amount: money("49.00"),
                    creditor_name: "Agrolait".into(),
                    creditor_iban: "BE68539007547034".into(),
                    creditor_bic: None,
                    creditor_address: Some(Address {
                        town: "Wavre".into(),
                        country: "BE".into(),
                        ..Address::default()
                    }),
                    remittance: Remittance::Unstructured("F1341 - F1342 - A1301".into()),
                },
                Transfer {
                    end_to_end_id: "P/2026/00002".into(),
                    amount: money("52.00"),
                    creditor_name: "Camptocamp Société".into(),
                    creditor_iban: "FR1420041010050500013M02606".into(),
                    creditor_bic: Some("PSSTFRPPXXX".into()),
                    creditor_address: None,
                    remittance: Remittance::Structured {
                        issuer: "ISO",
                        reference: "RF18539007547034".into(),
                    },
                },
                Transfer {
                    end_to_end_id: "P/2026/00003".into(),
                    amount: money("10.50"),
                    creditor_name: "Leverancier BV".into(),
                    creditor_iban: "BE68539007547034".into(),
                    creditor_bic: None,
                    creditor_address: None,
                    remittance: Remittance::Structured {
                        issuer: "BBA",
                        reference: "090933755493".into(),
                    },
                },
            ],
        }
    }

    fn texts(xml: &str, tag: &str) -> Vec<String> {
        let doc = roxmltree::Document::parse(xml).unwrap();
        doc.descendants()
            .filter(|n| n.tag_name().name() == tag)
            .map(|n| n.text().unwrap_or_default().to_string())
            .collect()
    }

    #[test]
    fn group_header_and_payment_information() {
        let xml = build(&sample());
        assert_eq!(texts(&xml, "NbOfTxs"), ["3", "3"]);
        assert_eq!(texts(&xml, "CtrlSum"), ["111.50", "111.50"]);
        assert_eq!(texts(&xml, "MsgId"), ["BATCH/2026/0001-20261223100000"]);
        assert_eq!(texts(&xml, "CreDtTm"), ["2026-12-23T10:00:00"]);
        assert_eq!(texts(&xml, "PmtMtd"), ["TRF"]);
        assert_eq!(texts(&xml, "BtchBookg"), ["true"]);
        assert_eq!(texts(&xml, "Cd")[0], "SEPA");
        assert_eq!(texts(&xml, "ChrgBr"), ["SLEV"]);
        assert_eq!(texts(&xml, "Dt"), ["2026-12-24"]);
        assert_eq!(
            texts(&xml, "EndToEndId"),
            ["P/2026/00001", "P/2026/00002", "P/2026/00003"]
        );
        assert_eq!(texts(&xml, "InstdAmt"), ["49.00", "52.00", "10.50"]);
        assert_eq!(texts(&xml, "Nm")[0], "Obvia Demo BV");
        assert_eq!(texts(&xml, "Nm")[3], "Camptocamp Societe");
        // A creditor agent only for the payment with a BIC.
        assert_eq!(xml.matches("<CdtrAgt>").count(), 1);
        assert_eq!(texts(&xml, "BICFI"), ["GKCCBEBB", "PSSTFRPPXXX"]);
    }

    /// OCA `test_pain_001_09_minimal_address` / `_hybrid_address`: a town
    /// and a country at least, never an address line.
    #[test]
    fn structured_addresses_only() {
        let xml = build(&sample());
        assert_eq!(texts(&xml, "TwnNm"), ["Gent", "Wavre"]);
        assert_eq!(texts(&xml, "Ctry"), ["BE", "BE"]);
        assert!(texts(&xml, "AdrLine").is_empty());
        let mut file = sample();
        file.debtor.address = Some(Address {
            town: String::new(),
            country: "BE".into(),
            ..Address::default()
        });
        assert_eq!(texts(&build(&file), "TwnNm"), ["Wavre"]);
    }

    #[test]
    fn remittance_structured_or_free() {
        let xml = build(&sample());
        assert_eq!(texts(&xml, "Ustrd"), ["F1341 - F1342 - A1301"]);
        assert_eq!(texts(&xml, "Issr"), ["ISO", "BBA"]);
        assert_eq!(texts(&xml, "Ref"), ["RF18539007547034", "090933755493"]);
        assert!(xml.contains(
            "<CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry><Issr>BBA</Issr></Tp><Ref>090933755493</Ref></CdtrRefInf>"
        ));
        // Without BIC the creditor agent is left out, the debtor agent says
        // NOTPROVIDED.
        assert_eq!(texts(&xml, "BICFI"), ["GKCCBEBB", "PSSTFRPPXXX"]);
        let mut file = sample();
        file.debtor.bic = None;
        assert!(build(&file).contains(
            "<DbtrAgt><FinInstnId><Othr><Id>NOTPROVIDED</Id></Othr></FinInstnId></DbtrAgt>"
        ));
    }

    /// Validates the sample against the official ISO 20022 schema when it
    /// is on this machine: OBVIA_PAIN001_XSD is the path of
    /// pain.001.001.09.xsd (from iso20022.org; not kept in git, see
    /// `backend/testing/xsd/README.md`; CI downloads it). Needs `java` or
    /// `xmllint`. Skipped otherwise.
    #[test]
    fn validates_against_the_official_xsd() {
        let Ok(xsd) = std::env::var("OBVIA_PAIN001_XSD") else {
            eprintln!("OBVIA_PAIN001_XSD not set: XSD validation skipped");
            return;
        };
        let validator = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("testing/xsd/XsdValidate.java");
        let dir = std::env::temp_dir().join(format!("obvia-pain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut without_bic = sample();
        without_bic.debtor.bic = None;
        without_bic.debtor.address = None;
        for (name, file) in [("sample.xml", sample()), ("minimal.xml", without_bic)] {
            let path = dir.join(name);
            std::fs::write(&path, build(&file)).unwrap();
            let status = Command::new("java")
                .arg(&validator)
                .arg(&xsd)
                .arg(&path)
                .status()
                .or_else(|_| {
                    Command::new("xmllint")
                        .arg("--noout")
                        .arg("--schema")
                        .arg(&xsd)
                        .arg(&path)
                        .status()
                })
                .expect("java or xmllint");
            assert!(status.success(), "{name} does not validate against {xsd}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
