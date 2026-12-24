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

//! Intervat XML files, after the XSDs of the FPS Finance (NewTVA-in_v0_9,
//! NewLK-in_v0_9 and NewICO-in_v0_9 with IntervatInputCommon_v0_9): the
//! periodic return (`VATConsignment`), the client listing
//! (`ClientListingConsignment`) and the intra-Community listing
//! (`IntraConsignment`). The user uploads them in Intervat.

// The writers are left out without `be-intervat`; the shared parts
// (amounts, periods, errors) stay.
#![cfg_attr(not(feature = "be-intervat"), allow(dead_code, unused_imports))]

use bigdecimal::{BigDecimal, Zero};
use std::collections::BTreeMap;
use std::fmt::Write;

const NS_COMMON: &str = "http://www.minfin.fgov.be/InputCommon";

/// The company as declarant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declarant {
    /// Belgian VAT number: 10 digits, without "BE".
    pub vat_number: String,
    pub name: String,
    pub street: String,
    pub post_code: String,
    pub city: String,
    pub country_code: String,
    pub email: String,
}

/// The period of a return or intra-Community listing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period {
    Month(u32, i32),
    Quarter(u32, i32),
}

/// What prevents writing a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum XmlError {
    /// The company's Belgian VAT number is missing or not 10 digits.
    DeclarantVat,
    /// A grid adds up to less than zero; the form only takes positive
    /// amounts (the grid named).
    NegativeGrid,
    /// The intra-Community listing has no customers.
    Empty,
    /// Not a whole month or quarter.
    Period,
    /// A customer on the intra-Community listing has no VAT number, or
    /// one longer than the XSD takes.
    ClientVat,
    /// The company's pack files no Intervat XML.
    NoFiling,
    /// A grid code is not a grid number of the form.
    GridCode,
    /// The server is built without the Intervat XML (Cargo feature
    /// `be-intervat`, ADR 0017).
    NotInBuild,
    /// A return closed by a server without the Intervat XML: no XML was
    /// stored when it was closed.
    NotStored,
}

impl XmlError {
    /// The message for the user (Hungarian key of the i18n catalog).
    pub fn message(self) -> &'static str {
        match self {
            XmlError::DeclarantVat => {
                "Hiányzik vagy hibás a cég belga adószáma (Beállítások / Saját adatok)"
            }
            XmlError::NegativeGrid => {
                "Egy rovat összege negatív; a bevallásban csak pozitív összeg szerepelhet"
            }
            XmlError::Empty => "A listán nincs ügyfél; nincs mit beadni",
            XmlError::Period => "Az időszak egy teljes hónap vagy negyedév kell legyen",
            XmlError::ClientVat => "Egy ügyfélnek a listán nincs vagy hibás az adószáma",
            XmlError::NoFiling => "A cég országcsomagja nem készít Intervat XML-fájlt",
            XmlError::GridCode => "Egy rovatkód nem rovatszám; az XML nem készíthető el",
            XmlError::NotInBuild => "Ez a szerver Intervat XML nélkül készült",
            XmlError::NotStored => {
                "A bevallást Intervat XML nélküli szerver zárta le; nincs tárolt XML"
            }
        }
    }
}

/// The 10 digits of a Belgian VAT number ("BE 0123.456.789" -> "0123456789"),
/// with a valid check number (modulo 97, `countries::be::kbo`).
pub fn be_vat_digits(text: &str) -> Option<String> {
    use crate::countries::be::kbo;
    kbo::from_text(text).filter(|digits| kbo::valid(digits))
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// An amount with two decimals ("1234.50", "-3.00").
pub fn amount(value: &BigDecimal) -> String {
    value
        .with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
        .to_plain_string()
}

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

fn email_ok(text: &str) -> bool {
    // As the XSD pattern: something@server.domain, no spaces.
    let Some((user, domain)) = text.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !text.contains(char::is_whitespace)
        && domain.split_once('.').is_some_and(|(server, rest)| {
            !server.is_empty() && !rest.is_empty() && !domain.contains('@')
        })
}

fn declarant(out: &mut String, d: &Declarant) -> Result<(), XmlError> {
    let vat = be_vat_digits(&d.vat_number).ok_or(XmlError::DeclarantVat)?;
    out.push_str("<Declarant>");
    let _ = write!(out, "<common:VATNumber>{vat}</common:VATNumber>");
    let mut field = |name: &str, value: String| {
        if !value.is_empty() {
            let _ = write!(out, "<common:{name}>{}</common:{name}>", escape(&value));
        }
    };
    field("Name", cut(&d.name, 200));
    field("Street", cut(&d.street, 200));
    field("PostCode", cut(&d.post_code, 15));
    field("City", cut(&d.city, 184));
    let country = d.country_code.trim().to_uppercase();
    field(
        "CountryCode",
        if country.len() == 2 {
            country
        } else {
            String::new()
        },
    );
    if email_ok(d.email.trim()) {
        field("EmailAddress", d.email.trim().to_string());
    }
    out.push_str("</Declarant>");
    Ok(())
}

fn period(out: &mut String, period: Period) {
    out.push_str("<Period>");
    let _ = match period {
        Period::Month(m, y) => write!(out, "<Month>{m}</Month><Year>{y}</Year>"),
        Period::Quarter(q, y) => write!(out, "<Quarter>{q}</Quarter><Year>{y}</Year>"),
    };
    out.push_str("</Period>");
}

/// The periodic VAT return. `grids` are the form grids with their amounts
/// (zero grids are left out, except 71 which is always written); grids not
/// in `allowed` (the XSD's list) are left out.
#[cfg(feature = "be-intervat")]
pub fn vat_return(
    declarant_facts: &Declarant,
    when: Period,
    grids: &BTreeMap<String, BigDecimal>,
    allowed: &[String],
    client_listing_nihil: bool,
) -> Result<String, XmlError> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = write!(
        out,
        "<VATConsignment xmlns=\"http://www.minfin.fgov.be/VATConsignment\" \
         xmlns:common=\"{NS_COMMON}\" VATDeclarationsNbr=\"1\">"
    );
    out.push_str("<VATDeclaration SequenceNumber=\"1\">");
    declarant(&mut out, declarant_facts)?;
    period(&mut out, when);
    out.push_str("<Data>");
    for (grid, value) in grids {
        if !allowed.contains(grid) || (value.is_zero() && grid != "71") {
            continue;
        }
        if value < &BigDecimal::zero() {
            return Err(XmlError::NegativeGrid);
        }
        let number: u32 = grid.parse().map_err(|_| XmlError::GridCode)?;
        let _ = write!(
            out,
            "<Amount GridNumber=\"{number}\">{}</Amount>",
            amount(value)
        );
    }
    out.push_str("</Data>");
    let _ = write!(
        out,
        "<ClientListingNihil>{}</ClientListingNihil>",
        if client_listing_nihil { "YES" } else { "NO" }
    );
    out.push_str("<Ask Restitution=\"NO\" Payment=\"NO\"/>");
    out.push_str("</VATDeclaration></VATConsignment>\n");
    Ok(out)
}

/// A customer on the client listing.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedClient {
    /// 10 digits.
    pub vat_number: String,
    pub turnover: BigDecimal,
    pub vat: BigDecimal,
}

/// The annual client listing.
#[cfg(feature = "be-intervat")]
pub fn client_listing(
    declarant_facts: &Declarant,
    year: i32,
    clients: &[ListedClient],
) -> Result<String, XmlError> {
    let turnover: BigDecimal = clients.iter().map(|c| c.turnover.clone()).sum();
    let vat: BigDecimal = clients.iter().map(|c| c.vat.clone()).sum();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = write!(
        out,
        "<ClientListingConsignment xmlns=\"http://www.minfin.fgov.be/ClientListingConsignment\" \
         xmlns:common=\"{NS_COMMON}\" ClientListingsNbr=\"1\">"
    );
    let _ = write!(
        out,
        "<ClientListing SequenceNumber=\"1\" ClientsNbr=\"{}\" TurnOverSum=\"{}\" VATAmountSum=\"{}\">",
        clients.len(),
        amount(&turnover),
        amount(&vat)
    );
    declarant(&mut out, declarant_facts)?;
    let _ = write!(out, "<Period>{year}</Period>");
    for (i, client) in clients.iter().enumerate() {
        let _ = write!(
            out,
            "<Client SequenceNumber=\"{}\"><CompanyVATNumber issuedBy=\"BE\">{}</CompanyVATNumber>\
             <TurnOver>{}</TurnOver><VATAmount>{}</VATAmount></Client>",
            i + 1,
            escape(&client.vat_number),
            amount(&client.turnover),
            amount(&client.vat)
        );
    }
    out.push_str("</ClientListing></ClientListingConsignment>\n");
    Ok(out)
}

/// A customer and code on the intra-Community listing.
#[derive(Clone, Debug, PartialEq)]
pub struct IntraClient {
    /// Two letters (EL for Greece, XI for Northern Ireland).
    pub country: String,
    /// The number without the country letters.
    pub vat_number: String,
    /// L, T or S.
    pub code: String,
    pub amount: BigDecimal,
}

/// The intra-Community listing of a month or quarter.
#[cfg(feature = "be-intervat")]
pub fn intra_listing(
    declarant_facts: &Declarant,
    when: Period,
    clients: &[IntraClient],
) -> Result<String, XmlError> {
    if clients.is_empty() {
        return Err(XmlError::Empty);
    }
    // Never cut a number to fit (issue #6): the XSD takes at most 12
    // characters after the country letters; the caller checks the format.
    if clients
        .iter()
        .any(|c| c.vat_number.is_empty() || c.vat_number.chars().count() > 12)
    {
        return Err(XmlError::ClientVat);
    }
    let sum: BigDecimal = clients.iter().map(|c| c.amount.clone()).sum();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = write!(
        out,
        "<IntraConsignment xmlns=\"http://www.minfin.fgov.be/IntraConsignment\" \
         xmlns:common=\"{NS_COMMON}\" IntraListingsNbr=\"1\">"
    );
    let _ = write!(
        out,
        "<IntraListing SequenceNumber=\"1\" ClientsNbr=\"{}\" AmountSum=\"{}\">",
        clients.len(),
        amount(&sum)
    );
    declarant(&mut out, declarant_facts)?;
    period(&mut out, when);
    for (i, client) in clients.iter().enumerate() {
        let _ = write!(
            out,
            "<IntraClient SequenceNumber=\"{}\"><CompanyVATNumber issuedBy=\"{}\">{}</CompanyVATNumber>\
             <Code>{}</Code><Amount>{}</Amount></IntraClient>",
            i + 1,
            escape(&client.country),
            escape(&client.vat_number),
            escape(&client.code),
            amount(&client.amount)
        );
    }
    out.push_str("</IntraListing></IntraConsignment>\n");
    Ok(out)
}

/// Without the Intervat XML in the build (ADR 0017): every file is refused,
/// with the same signatures.
#[cfg(not(feature = "be-intervat"))]
pub fn vat_return(
    _declarant_facts: &Declarant,
    _when: Period,
    _grids: &BTreeMap<String, BigDecimal>,
    _allowed: &[String],
    _client_listing_nihil: bool,
) -> Result<String, XmlError> {
    Err(XmlError::NotInBuild)
}

#[cfg(not(feature = "be-intervat"))]
pub fn client_listing(
    _declarant_facts: &Declarant,
    _year: i32,
    _clients: &[ListedClient],
) -> Result<String, XmlError> {
    Err(XmlError::NotInBuild)
}

#[cfg(not(feature = "be-intervat"))]
pub fn intra_listing(
    _declarant_facts: &Declarant,
    _when: Period,
    _clients: &[IntraClient],
) -> Result<String, XmlError> {
    Err(XmlError::NotInBuild)
}

#[cfg(all(test, feature = "be-intervat"))]
pub mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    pub fn test_declarant() -> Declarant {
        Declarant {
            vat_number: "BE 0123.456.749".into(),
            name: "Test & Co".into(),
            street: "Kerkstraat 1".into(),
            post_code: "9000".into(),
            city: "Gent".into(),
            country_code: "BE".into(),
            email: "info@example.com".into(),
        }
    }

    fn allowed() -> Vec<String> {
        crate::tenant::vat_return::pack::be_test_pack()
            .form
            .xml_grids
            .clone()
    }

    fn sample_return() -> String {
        let grids: BTreeMap<String, BigDecimal> = [
            ("00", "10.00"),
            ("03", "1000.00"),
            ("54", "210.00"),
            ("59", "50.00"),
            ("71", "160.00"),
            ("91", "5.00"),
        ]
        .iter()
        .map(|(g, a)| (g.to_string(), d(a)))
        .collect();
        vat_return(
            &test_declarant(),
            Period::Quarter(1, 2027),
            &grids,
            &allowed(),
            false,
        )
        .unwrap()
    }

    #[test]
    fn test_be_vat_digits() {
        assert_eq!(
            be_vat_digits("BE 0123.456.749").as_deref(),
            Some("0123456749")
        );
        // The check number: 97 - (first eight digits mod 97) (issue #6).
        for (number, valid) in [
            ("0123456749", true),
            ("0123456748", false),
            ("1123456749", false),
            ("1123456770", true),
            ("2123456749", false),
            ("123456789", false),
            ("", false),
        ] {
            assert_eq!(
                be_vat_digits(number).as_deref(),
                valid.then_some(number),
                "{number}"
            );
        }
        assert_eq!(be_vat_digits("NL123456789B01"), None);
        assert_eq!(be_vat_digits("BE 2123456749"), None);
    }

    #[test]
    fn test_vat_return_shape() {
        let xml = sample_return();
        assert!(xml.contains("<common:VATNumber>0123456749</common:VATNumber>"));
        assert!(xml.contains("<common:Name>Test &amp; Co</common:Name>"));
        assert!(xml.contains("<Period><Quarter>1</Quarter><Year>2027</Year></Period>"));
        assert!(xml.contains("<Amount GridNumber=\"0\">10.00</Amount>"));
        assert!(xml.contains("<Amount GridNumber=\"3\">1000.00</Amount>"));
        assert!(xml.contains("<Amount GridNumber=\"71\">160.00</Amount>"));
        // Grid 91 is not in the current XSD (NewTVA-in_v0_9, 2023-12-31).
        assert!(!xml.contains("GridNumber=\"91\""));
        assert!(xml.contains("<ClientListingNihil>NO</ClientListingNihil>"));
    }

    #[test]
    fn test_a_grid_code_that_is_no_number_is_refused() {
        let grids: BTreeMap<String, BigDecimal> = [("1a".to_string(), d("1.00"))].into();
        let allowed = vec!["1a".to_string()];
        assert_eq!(
            vat_return(
                &test_declarant(),
                Period::Month(1, 2027),
                &grids,
                &allowed,
                false
            ),
            Err(XmlError::GridCode)
        );
    }

    #[test]
    fn test_negative_grid_and_missing_vat_number_are_refused() {
        let grids: BTreeMap<String, BigDecimal> = [("81".to_string(), d("-1.00"))].into();
        assert_eq!(
            vat_return(
                &test_declarant(),
                Period::Month(1, 2027),
                &grids,
                &allowed(),
                false
            ),
            Err(XmlError::NegativeGrid)
        );
        let mut nobody = test_declarant();
        nobody.vat_number = String::new();
        assert_eq!(
            vat_return(
                &nobody,
                Period::Month(1, 2027),
                &BTreeMap::new(),
                &allowed(),
                false
            ),
            Err(XmlError::DeclarantVat)
        );
        assert_eq!(
            intra_listing(&test_declarant(), Period::Month(1, 2027), &[]),
            Err(XmlError::Empty)
        );
    }

    fn sample_clients() -> String {
        client_listing(
            &test_declarant(),
            2026,
            &[
                ListedClient {
                    vat_number: "0987654321".into(),
                    turnover: d("1250.00"),
                    vat: d("262.50"),
                },
                ListedClient {
                    vat_number: "1987654321".into(),
                    turnover: d("300.00"),
                    vat: d("0.00"),
                },
            ],
        )
        .unwrap()
    }

    fn sample_intra() -> String {
        intra_listing(
            &test_declarant(),
            Period::Quarter(4, 2026),
            &[
                IntraClient {
                    country: "FR".into(),
                    vat_number: "12345678901".into(),
                    code: "L".into(),
                    amount: d("500.00"),
                },
                IntraClient {
                    country: "NL".into(),
                    vat_number: "123456789B01".into(),
                    code: "S".into(),
                    amount: d("-20.00"),
                },
            ],
        )
        .unwrap()
    }

    #[test]
    fn test_listings_shape() {
        let xml = sample_clients();
        assert!(xml.contains("ClientsNbr=\"2\" TurnOverSum=\"1550.00\" VATAmountSum=\"262.50\""));
        assert!(xml.contains("<CompanyVATNumber issuedBy=\"BE\">0987654321</CompanyVATNumber>"));
        let xml = sample_intra();
        assert!(xml.contains("ClientsNbr=\"2\" AmountSum=\"480.00\""));
        assert!(xml.contains("<Code>S</Code><Amount>-20.00</Amount>"));
    }

    /// Validates against the official XSDs when they are on this machine:
    /// set OBVIA_INTERVAT_XSD_DIR to a folder with NewTVA-in_v0_9.xsd,
    /// NewLK-in_v0_9.xsd, NewICO-in_v0_9.xsd, IntervatInputCommon_v0_9.xsd,
    /// IntervatIsoTypes_v0_9.xsd, commontypes_v1.xsd and isotypes_v1.xsd (from
    /// financien.belgium.be, Intervat technical documentation; not kept in
    /// git: their licence does not say they may be redistributed). Needs
    /// `java` (javax.xml.validation) or `xmllint`. Skipped otherwise.
    #[test]
    fn test_xml_validates_against_the_official_xsds() {
        let Ok(dir) = std::env::var("OBVIA_INTERVAT_XSD_DIR") else {
            eprintln!("OBVIA_INTERVAT_XSD_DIR not set: XSD validation skipped");
            return;
        };
        let dir = PathBuf::from(dir);
        let validator = Path::new(env!("CARGO_MANIFEST_DIR")).join("testing/xsd/XsdValidate.java");
        let out_dir = std::env::temp_dir().join(format!("obvia-xsd-{}", std::process::id()));
        std::fs::create_dir_all(&out_dir).unwrap();
        for (name, xml, xsd) in [
            ("return.xml", sample_return(), "NewTVA-in_v0_9.xsd"),
            ("clients.xml", sample_clients(), "NewLK-in_v0_9.xsd"),
            ("intra.xml", sample_intra(), "NewICO-in_v0_9.xsd"),
        ] {
            let file = out_dir.join(name);
            std::fs::write(&file, xml).unwrap();
            let status = Command::new("java")
                .arg(&validator)
                .arg(dir.join(xsd))
                .arg(&file)
                .status()
                .or_else(|_| {
                    Command::new("xmllint")
                        .arg("--noout")
                        .arg("--schema")
                        .arg(dir.join(xsd))
                        .arg(&file)
                        .status()
                })
                .expect("java or xmllint");
            assert!(status.success(), "{name} does not validate against {xsd}");
        }
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}
