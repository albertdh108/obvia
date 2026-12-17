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

//! Reader for ISO 20022 camt.053 bank statements (Bank to Customer
//! Statement), at EU level: version 001.02 (2009) and the later ones such as
//! 001.08 (2019), as the Dutch banks deliver them following the guideline of
//! the Betaalvereniging (based on the CGI guideline). See docs/banking.md.
//!
//! Only booked entries (`Sts` BOOK) count. A batch entry with one
//! transaction detail per payment, whose amounts add up to the entry, is read
//! as one line per payment so each can be matched; otherwise the entry is one
//! line and its details are kept as text. The statement is refused when the
//! opening balance plus the entries is not the closing balance.

use super::coda::{structured_in_text, tidy};
use super::statement_file::{FileLine, FileStatement};
use crate::countries::be::ogm;
use crate::countries::eu::rf_valid;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use roxmltree::{Document, Node};
use std::str::FromStr;

pub const CAMT_NOT_A_STATEMENT: &str = "A fájl nem camt.053-bankkivonat";
pub const CAMT_ELEMENT: &str = "A camt.053-kivonatból hiányzik vagy hibás: {0}";
pub const CAMT_EMPTY: &str = "A fájl nem tartalmaz bankkivonatot";
/// The same message as for CODA.
pub const CAMT_BALANCE: &str = super::coda::CODA_BALANCE;

const NAMESPACE: &str = "urn:iso:std:iso:20022:tech:xsd:camt.053.001.";

/// Why a file is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CamtError {
    /// Not XML, or not a camt.053 message.
    NotAStatement,
    /// A required element is missing or wrong (its path).
    Element(String),
    /// No statement in the file.
    Empty,
    /// Closing balance is not opening balance plus entries (statement id).
    Balance(String),
}

impl CamtError {
    /// The Hungarian message (catalog key) with its value filled in.
    pub fn message(&self) -> String {
        match self {
            CamtError::NotAStatement => CAMT_NOT_A_STATEMENT.to_string(),
            CamtError::Element(path) => CAMT_ELEMENT.replace("{0}", path),
            CamtError::Empty => CAMT_EMPTY.to_string(),
            CamtError::Balance(id) => CAMT_BALANCE.replace("{0}", id),
        }
    }
}

/// Whether the bytes look like XML (the camt.053 reader) rather than a CODA
/// file: the first character after a byte order mark and white space.
pub fn looks_like_xml(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    data.iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|&b| b == b'<')
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i>(node: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn at<'a, 'i>(node: Node<'a, 'i>, path: &[&str]) -> Option<Node<'a, 'i>> {
    path.iter().try_fold(node, |n, name| child(n, name))
}

/// The trimmed text at a path; none when absent or empty.
fn text(node: Node, path: &[&str]) -> Option<String> {
    at(node, path)
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// A date of `Dt` or the date part of `DtTm` under `node`.
fn date(node: Option<Node>) -> Option<NaiveDate> {
    let node = node?;
    let text = text(node, &["Dt"]).or_else(|| text(node, &["DtTm"]))?;
    NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok()
}

/// An amount with the sign of its credit/debit indicator.
fn signed(amount: &str, indicator: Option<&str>) -> Option<BigDecimal> {
    let value = BigDecimal::from_str(amount.trim()).ok()?;
    if value < BigDecimal::zero() {
        return None;
    }
    match indicator {
        Some("CRDT") => Some(value),
        Some("DBIT") => Some(-value),
        _ => None,
    }
}

/// The amount of a balance or entry: `Amt` and `CdtDbtInd` under `node`.
fn amount_of(node: Node) -> Option<BigDecimal> {
    signed(
        &text(node, &["Amt"])?,
        text(node, &["CdtDbtInd"]).as_deref(),
    )
}

/// The status of an entry: `Sts` (001.02) or `Sts/Cd` (later versions).
fn status(entry: Node) -> Option<String> {
    text(entry, &["Sts", "Cd"]).or_else(|| text(entry, &["Sts"]))
}

/// A creditor reference as kept on the line: an RF reference (ISO 11649)
/// without spaces, or the 12 digits of a Belgian structured reference.
/// Anything else (a Dutch betalingskenmerk, a reference of one's own) is
/// no structured reference and stays in the communication.
fn creditor_reference(reference: &str) -> Option<String> {
    let compact: String = reference
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if rf_valid(&compact) {
        return Some(compact);
    }
    let digits_only = compact
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '*' | '/'));
    if digits_only {
        return ogm::digits_if_valid(&compact);
    }
    None
}

/// An RF reference written in free text (e.g. "Factuur RF18 5390 0754
/// 7034"): the longest valid run starting at an "RF" word.
fn rf_in_text(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        if !word.to_uppercase().starts_with("RF") {
            continue;
        }
        let mut best = None;
        let mut candidate = String::new();
        for next in &words[i..] {
            candidate.push_str(&next.to_uppercase());
            if candidate.len() > 25 {
                break;
            }
            if rf_valid(&candidate) {
                best = Some(candidate.clone());
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// What one transaction (or an entry without details) adds to a line.
#[derive(Default)]
struct Detail {
    counterparty_name: String,
    counterparty_iban: Option<String>,
    counterparty_bic: Option<String>,
    communication: String,
    structured_reference: Option<String>,
    bank_reference: Option<String>,
    transaction_code: Option<String>,
    details: Vec<String>,
}

/// The bank transaction code: `Domn/Cd/Fmly/Cd/SubFmlyCd`, else the
/// proprietary code.
fn transaction_code(node: Node) -> Option<String> {
    let code = at(node, &["BkTxCd"])?;
    if let (Some(domain), Some(family), Some(sub)) = (
        text(code, &["Domn", "Cd"]),
        text(code, &["Domn", "Fmly", "Cd"]),
        text(code, &["Domn", "Fmly", "SubFmlyCd"]),
    ) {
        return Some(format!("{domain}/{family}/{sub}"));
    }
    text(code, &["Prtry", "Cd"])
}

/// A party's name: `RltdPties/Dbtr/Nm` (001.02) or `RltdPties/Dbtr/Pty/Nm`
/// (later versions).
fn party_name(parties: Node, role: &str) -> Option<String> {
    text(parties, &[role, "Nm"]).or_else(|| text(parties, &[role, "Pty", "Nm"]))
}

/// The details of one `TxDtls`: the other party is the debtor of money in
/// and the creditor of money out.
fn detail_of(tx: Node, incoming: bool) -> Detail {
    let (party, account, agent) = if incoming {
        ("Dbtr", "DbtrAcct", "DbtrAgt")
    } else {
        ("Cdtr", "CdtrAcct", "CdtrAgt")
    };
    let mut detail = Detail::default();
    if let Some(parties) = at(tx, &["RltdPties"]) {
        detail.counterparty_name = party_name(parties, party).unwrap_or_default();
        detail.counterparty_iban = text(parties, &[account, "Id", "IBAN"])
            .map(|iban| iban.split_whitespace().collect::<String>().to_uppercase());
    }
    if let Some(agents) = at(tx, &["RltdAgts", agent, "FinInstnId"]) {
        detail.counterparty_bic = text(agents, &["BIC"]).or_else(|| text(agents, &["BICFI"]));
    }
    let mut free: Vec<String> = Vec::new();
    if let Some(remittance) = at(tx, &["RmtInf"]) {
        free.extend(children(remittance, "Ustrd").filter_map(|u| text(u, &[])));
        for structured in children(remittance, "Strd") {
            let Some(reference) = text(structured, &["CdtrRefInf", "Ref"]) else {
                continue;
            };
            match creditor_reference(&reference) {
                Some(found) if detail.structured_reference.is_none() => {
                    detail.structured_reference = Some(found)
                }
                _ => free.push(reference),
            }
        }
    }
    detail.communication = tidy(&free.join(" "));
    if detail.structured_reference.is_none() {
        detail.structured_reference =
            rf_in_text(&detail.communication).or_else(|| structured_in_text(&detail.communication));
    }
    detail.bank_reference = text(tx, &["Refs", "AcctSvcrRef"]);
    detail.transaction_code = transaction_code(tx);
    if let Some(end_to_end) = text(tx, &["Refs", "EndToEndId"]).filter(|id| id != "NOTPROVIDED") {
        detail.details.push(format!("EndToEndId {end_to_end}"));
    }
    if let Some(more) = text(tx, &["AddtlTxInf"]) {
        detail.details.push(tidy(&more));
    }
    detail
}

/// The amount of a `TxDtls`: `Amt` (later versions) or `AmtDtls/TxAmt/Amt`
/// (001.02), with its own indicator or the entry's.
fn tx_amount(tx: Node, entry_indicator: Option<&str>) -> Option<BigDecimal> {
    let amount = text(tx, &["Amt"]).or_else(|| text(tx, &["AmtDtls", "TxAmt", "Amt"]))?;
    let indicator = text(tx, &["CdtDbtInd"]);
    signed(&amount, indicator.as_deref().or(entry_indicator))
}

fn line_of(
    detail: Detail,
    amount: BigDecimal,
    entry_date: NaiveDate,
    value_date: Option<NaiveDate>,
    entry_reference: Option<&str>,
    entry_code: Option<&str>,
    mut extra: Vec<String>,
) -> FileLine {
    extra.extend(detail.details);
    FileLine {
        entry_date,
        value_date,
        amount,
        counterparty_name: detail.counterparty_name,
        counterparty_iban: detail.counterparty_iban,
        counterparty_bic: detail.counterparty_bic,
        communication: detail.communication,
        structured_reference: detail.structured_reference,
        bank_reference: detail
            .bank_reference
            .or(entry_reference.map(str::to_string))
            .unwrap_or_default(),
        transaction_code: detail
            .transaction_code
            .or(entry_code.map(str::to_string))
            .unwrap_or_default(),
        details: extra.join("\n"),
    }
}

/// The lines of one booked entry.
fn entry_lines(entry: Node, statement_id: &str) -> Result<Vec<FileLine>, CamtError> {
    let wrong = |what: &str| CamtError::Element(format!("{statement_id}: Ntry/{what}"));
    let indicator = text(entry, &["CdtDbtInd"]);
    let amount = amount_of(entry).ok_or_else(|| wrong("Amt"))?;
    let entry_date = date(at(entry, &["BookgDt"])).ok_or_else(|| wrong("BookgDt"))?;
    let value_date = date(at(entry, &["ValDt"]));
    let reference = text(entry, &["AcctSvcrRef"]);
    let code = transaction_code(entry);
    let mut extra = Vec::new();
    if let Some(info) = text(entry, &["AddtlNtryInf"]) {
        extra.push(tidy(&info));
    }
    let txs: Vec<Node> = children(entry, "NtryDtls")
        .flat_map(|d| children(d, "TxDtls"))
        .collect();
    let batch_size = children(entry, "NtryDtls").find_map(|d| text(d, &["Btch", "NbOfTxs"]));
    // A batch with every payment in it: one line each, when they add up.
    if txs.len() > 1 {
        let amounts: Option<Vec<BigDecimal>> = txs
            .iter()
            .map(|tx| tx_amount(*tx, indicator.as_deref()))
            .collect();
        if let Some(amounts) = amounts
            && amounts.iter().fold(BigDecimal::zero(), |s, a| s + a) == amount
        {
            return Ok(txs
                .iter()
                .zip(amounts)
                .filter(|(_, a)| !a.is_zero())
                .map(|(tx, a)| {
                    let incoming = a > BigDecimal::zero();
                    line_of(
                        detail_of(*tx, incoming),
                        a,
                        entry_date,
                        value_date,
                        reference.as_deref(),
                        code.as_deref(),
                        extra.clone(),
                    )
                })
                .collect());
        }
    }
    if amount.is_zero() {
        return Ok(Vec::new());
    }
    let incoming = amount > BigDecimal::zero();
    let detail = match txs.as_slice() {
        [tx] => detail_of(*tx, incoming),
        _ => {
            // A batch booked as one total: the payments only as text.
            let mut detail = Detail::default();
            let count = batch_size.unwrap_or_else(|| txs.len().to_string());
            if count != "0" && count != "1" {
                detail.details.push(format!("Batch {count}"));
            }
            for tx in &txs {
                let part = detail_of(*tx, incoming);
                let amount = tx_amount(*tx, indicator.as_deref())
                    .map(|a| a.to_string())
                    .unwrap_or_default();
                let reference = part.structured_reference.unwrap_or(part.communication);
                detail.details.push(tidy(&format!(
                    "{amount} {} {} {reference}",
                    part.counterparty_name,
                    part.counterparty_iban.unwrap_or_default()
                )));
            }
            detail.communication = extra.first().cloned().unwrap_or_default();
            detail
        }
    };
    Ok(vec![line_of(
        detail,
        amount,
        entry_date,
        value_date,
        reference.as_deref(),
        code.as_deref(),
        extra,
    )])
}

/// The year and the number of the statement in it. The electronic sequence
/// number (else the legal one): ING counts from 1 each year; Rabobank writes
/// the year and the number of the book date, e.g. 26001, of which the last
/// three digits are taken when the first two are the year of the closing
/// balance or the year before (a statement of 31 December closing on the
/// first day of the next year keeps its own year). Without either, 0: the
/// import gives the next number of the journal (two statements of one day
/// must not share a number), and the same statement is recognised by its
/// `Stmt/Id`.
fn sequence(statement: Node, closing: NaiveDate) -> (i32, i32) {
    let number = text(statement, &["ElctrncSeqNb"])
        .or_else(|| text(statement, &["LglSeqNb"]))
        .and_then(|n| BigDecimal::from_str(&n).ok())
        .and_then(|n| n.to_string().parse::<i64>().ok())
        .filter(|n| *n > 0);
    let year = closing.year();
    let yy = i64::from(year.rem_euclid(100));
    let before = (yy + 99) % 100;
    match number {
        Some(n) if (10_001..=99_999).contains(&n) && n % 1000 > 0 && n / 1000 == yy => {
            (year, (n % 1000) as i32)
        }
        Some(n) if (10_001..=99_999).contains(&n) && n % 1000 > 0 && n / 1000 == before => {
            (year - 1, (n % 1000) as i32)
        }
        Some(n) => (year, i32::try_from(n).unwrap_or(i32::MAX)),
        None => (year, 0),
    }
}

fn statement_of(node: Node) -> Result<FileStatement, CamtError> {
    let id = text(node, &["Id"]).ok_or_else(|| CamtError::Element("Stmt/Id".into()))?;
    let wrong = |what: &str| CamtError::Element(format!("{id}: {what}"));
    let account = text(node, &["Acct", "Id", "IBAN"])
        .or_else(|| text(node, &["Acct", "Id", "Othr", "Id"]))
        .map(|a| a.split_whitespace().collect::<String>().to_uppercase())
        .ok_or_else(|| wrong("Acct/Id"))?;
    let mut opening = None;
    let mut previous = None;
    let mut closing = None;
    let mut balance_currency = None;
    for balance in children(node, "Bal") {
        let code = text(balance, &["Tp", "CdOrPrtry", "Cd"]);
        let amount = amount_of(balance).ok_or_else(|| wrong("Bal/Amt"))?;
        let on = date(at(balance, &["Dt"])).ok_or_else(|| wrong("Bal/Dt"))?;
        balance_currency = balance_currency.or_else(|| {
            at(balance, &["Amt"])
                .and_then(|a| a.attribute("Ccy"))
                .map(str::to_string)
        });
        match code.as_deref() {
            Some("OPBD") => opening = Some((amount, on)),
            Some("PRCD") => previous = Some((amount, on)),
            Some("CLBD") => closing = Some((amount, on)),
            _ => {}
        }
    }
    let (old_balance, old_balance_date) = opening.or(previous).ok_or_else(|| wrong("Bal OPBD"))?;
    let (new_balance, new_balance_date) = closing.ok_or_else(|| wrong("Bal CLBD"))?;
    let currency = text(node, &["Acct", "Ccy"])
        .or(balance_currency)
        .ok_or_else(|| wrong("Acct/Ccy"))?;
    let mut lines = Vec::new();
    let mut booked = BigDecimal::zero();
    for entry in children(node, "Ntry") {
        if status(entry).as_deref() != Some("BOOK") {
            continue;
        }
        booked += amount_of(entry).ok_or_else(|| wrong("Ntry/Amt"))?;
        lines.extend(entry_lines(entry, &id)?);
    }
    if &old_balance + &booked != new_balance {
        return Err(CamtError::Balance(id));
    }
    let (year, sequence) = sequence(node, new_balance_date);
    Ok(FileStatement {
        sequence,
        year,
        bank_id: Some(id),
        account,
        currency,
        old_balance,
        old_balance_date,
        new_balance,
        new_balance_date,
        holder_name: text(node, &["Acct", "Ownr", "Nm"]).unwrap_or_default(),
        lines,
    })
}

/// Reads a camt.053 file: every `Stmt` of the message, in file order.
pub fn parse(data: &[u8]) -> Result<Vec<FileStatement>, CamtError> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let text = std::str::from_utf8(data).map_err(|_| CamtError::NotAStatement)?;
    // roxmltree refuses a DTD, so no entity is ever expanded.
    let document = Document::parse(text).map_err(|_| CamtError::NotAStatement)?;
    let root = document.root_element();
    let is_camt053 = root.tag_name().name() == "Document"
        && root.tag_name().namespace().is_some_and(|ns| {
            ns.strip_prefix(NAMESPACE)
                .is_some_and(|v| v.len() == 2 && v.bytes().all(|b| b.is_ascii_digit()))
        });
    let message = child(root, "BkToCstmrStmt").filter(|_| is_camt053);
    let Some(message) = message else {
        return Err(CamtError::NotAStatement);
    };
    let statements = children(message, "Stmt")
        .map(statement_of)
        .collect::<Result<Vec<_>, _>>()?;
    if statements.is_empty() {
        return Err(CamtError::Empty);
    }
    Ok(statements)
}

#[cfg(test)]
pub mod tests {
    //! Hand-written, fictitious files in the shape of the Dutch bank
    //! descriptions (ING CGI camt.053.001.02, Rabobank 001.02 and 001.08);
    //! no bank sample is copied.
    use super::*;
    use pretty_assertions::assert_eq;

    pub const OWN_IBAN: &str = "NL20INGB0001234567";
    pub const CUSTOMER_IBAN: &str = "NL44RABO0123456789";
    pub const SUPPLIER_IBAN: &str = "NL91ABNA0417164300";

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn balance(code: &str, amount: &str, indicator: &str, date: &str) -> String {
        format!(
            r#"<Bal><Tp><CdOrPrtry><Cd>{code}</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">{amount}</Amt><CdtDbtInd>{indicator}</CdtDbtInd><Dt><Dt>{date}</Dt></Dt></Bal>"#
        )
    }

    /// A version 001.02 document around the statements.
    pub fn v02(statements: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<BkToCstmrStmt><GrpHdr><MsgId>MSG0001</MsgId><CreDtTm>2027-03-02T06:00:00</CreDtTm></GrpHdr>
{statements}
</BkToCstmrStmt></Document>"#
        )
    }

    /// One statement of `OWN_IBAN` on 1 March 2027 with the entries given;
    /// `closing` must be 1000.00 plus the booked entries.
    pub fn statement(id: &str, sequence: &str, closing: &str, entries: &str) -> String {
        format!(
            r#"<Stmt><Id>{id}</Id><ElctrncSeqNb>{sequence}</ElctrncSeqNb><CreDtTm>2027-03-02T06:00:00</CreDtTm>
<Acct><Id><IBAN>{OWN_IBAN}</IBAN></Id><Ccy>EUR</Ccy><Ownr><Nm>Voorbeeld BV</Nm></Ownr></Acct>
{}{}{}{}
{entries}
</Stmt>"#,
            balance("PRCD", "1000.00", "CRDT", "2027-02-26"),
            balance("OPBD", "1000.00", "CRDT", "2027-03-01"),
            balance("CLBD", closing, "CRDT", "2027-03-01"),
            balance("CLAV", closing, "CRDT", "2027-03-01"),
        )
    }

    /// A booked single payment in version 001.02.
    pub fn payment(
        amount: &str,
        indicator: &str,
        party: &str,
        iban: &str,
        remittance: &str,
    ) -> String {
        let (role, account) = if indicator == "CRDT" {
            ("Dbtr", "DbtrAcct")
        } else {
            ("Cdtr", "CdtrAcct")
        };
        format!(
            r#"<Ntry><Amt Ccy="EUR">{amount}</Amt><CdtDbtInd>{indicator}</CdtDbtInd><Sts>BOOK</Sts>
<BookgDt><Dt>2027-03-01</Dt></BookgDt><ValDt><Dt>2027-03-01</Dt></ValDt><AcctSvcrRef>BANKREF-{amount}</AcctSvcrRef>
<BkTxCd><Domn><Cd>PMNT</Cd><Fmly><Cd>RCDT</Cd><SubFmlyCd>ESCT</SubFmlyCd></Fmly></Domn></BkTxCd>
<NtryDtls><TxDtls><Refs><EndToEndId>E2E-{amount}</EndToEndId></Refs>
<AmtDtls><TxAmt><Amt Ccy="EUR">{amount}</Amt></TxAmt></AmtDtls>
<RltdPties><{role}><Nm>{party}</Nm></{role}><{account}><Id><IBAN>{iban}</IBAN></Id></{account}></RltdPties>
<RltdAgts><{role}Agt><FinInstnId><BIC>RABONL2U</BIC></FinInstnId></{role}Agt></RltdAgts>
<RmtInf>{remittance}</RmtInf></TxDtls></NtryDtls></Ntry>"#
        )
    }

    pub fn rf(reference: &str, issuer: &str) -> String {
        format!(
            "<Strd><CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry><Issr>{issuer}</Issr></Tp><Ref>{reference}</Ref></CdtrRefInf></Strd>"
        )
    }

    /// A file with one payment of a customer by RF reference.
    pub fn sample(reference: &str, amount: &str) -> String {
        let closing = (d("1000.00") + d(amount)).with_scale(2).to_string();
        v02(&statement(
            "20270301000001",
            "41",
            &closing,
            &payment(
                amount,
                "CRDT",
                "Klant BV",
                CUSTOMER_IBAN,
                &rf(reference, "ISO"),
            ),
        ))
    }

    #[test]
    fn reads_balances_and_a_payment_by_rf() {
        let statements = parse(sample("RF892027000001", "121.00").as_bytes()).unwrap();
        assert_eq!(statements.len(), 1);
        let s = &statements[0];
        assert_eq!(s.bank_id.as_deref(), Some("20270301000001"));
        assert_eq!(s.account, OWN_IBAN);
        assert_eq!(s.currency, "EUR");
        assert_eq!(s.holder_name, "Voorbeeld BV");
        assert_eq!((s.year, s.sequence), (2027, 41));
        assert_eq!(s.old_balance, d("1000.00"));
        assert_eq!(s.old_balance_date.to_string(), "2027-03-01");
        assert_eq!(s.new_balance, d("1121.00"));
        let line = &s.lines[0];
        assert_eq!(line.amount, d("121.00"));
        assert_eq!(line.entry_date.to_string(), "2027-03-01");
        assert_eq!(line.counterparty_name, "Klant BV");
        assert_eq!(line.counterparty_iban.as_deref(), Some(CUSTOMER_IBAN));
        assert_eq!(line.counterparty_bic.as_deref(), Some("RABONL2U"));
        assert_eq!(line.structured_reference.as_deref(), Some("RF892027000001"));
        assert_eq!(line.communication, "");
        assert_eq!(line.bank_reference, "BANKREF-121.00");
        assert_eq!(line.transaction_code, "PMNT/RCDT/ESCT");
        assert_eq!(line.details, "EndToEndId E2E-121.00");
    }

    #[test]
    fn reads_debits_texts_and_references_in_text() {
        let entries = [
            payment(
                "50.00",
                "DBIT",
                "Leverancier BV",
                SUPPLIER_IBAN,
                "<Ustrd>Factuur 2027-17</Ustrd>",
            ),
            // A Dutch betalingskenmerk is no RF reference: kept as text.
            payment(
                "10.00",
                "CRDT",
                "Klant BV",
                CUSTOMER_IBAN,
                &rf("1234567890123456", "CUR"),
            ),
            // An RF reference typed in the free text, in groups of four.
            payment(
                "20.00",
                "CRDT",
                "Klant BV",
                CUSTOMER_IBAN,
                "<Ustrd>Factuur RF18 5390 0754 7034 dank</Ustrd>",
            ),
            // A Belgian structured reference.
            payment(
                "5.00",
                "CRDT",
                "Client SA",
                CUSTOMER_IBAN,
                &rf("+++090/9337/55493+++", "BBA"),
            ),
        ]
        .concat();
        let file = v02(&statement("S2", "42", "985.00", &entries));
        let lines = &parse(file.as_bytes()).unwrap()[0].lines;
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].amount, d("-50.00"));
        assert_eq!(lines[0].counterparty_name, "Leverancier BV");
        assert_eq!(lines[0].counterparty_iban.as_deref(), Some(SUPPLIER_IBAN));
        assert_eq!(lines[0].communication, "Factuur 2027-17");
        assert_eq!(lines[0].structured_reference, None);
        assert_eq!(lines[1].structured_reference, None);
        assert_eq!(lines[1].communication, "1234567890123456");
        assert_eq!(
            lines[2].structured_reference.as_deref(),
            Some("RF18539007547034")
        );
        assert_eq!(lines[2].communication, "Factuur RF18 5390 0754 7034 dank");
        assert_eq!(
            lines[3].structured_reference.as_deref(),
            Some("090933755493")
        );
    }

    #[test]
    fn splits_a_batch_with_its_payments_and_keeps_a_total_batch_whole() {
        // A collection of two direct debits with details (001.02 amounts).
        let tx = |amount: &str, name: &str, reference: &str| {
            format!(
                r#"<TxDtls><AmtDtls><TxAmt><Amt Ccy="EUR">{amount}</Amt></TxAmt></AmtDtls>
<RltdPties><Dbtr><Nm>{name}</Nm></Dbtr><DbtrAcct><Id><IBAN>{CUSTOMER_IBAN}</IBAN></Id></DbtrAcct></RltdPties>
<RmtInf>{}</RmtInf></TxDtls>"#,
                rf(reference, "ISO")
            )
        };
        let split = format!(
            r#"<Ntry><Amt Ccy="EUR">30.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts>
<BookgDt><Dt>2027-03-01</Dt></BookgDt><AcctSvcrRef>BATCH1</AcctSvcrRef><AddtlNtryInf>Incasso</AddtlNtryInf>
<NtryDtls><Btch><NbOfTxs>2</NbOfTxs></Btch>{}{}</NtryDtls></Ntry>"#,
            tx("10.00", "Klant A", "RF892027000001"),
            tx("20.00", "Klant B", "RF352027000003")
        );
        // A batch of three payments booked as one total, without details.
        let total = r#"<Ntry><Amt Ccy="EUR">75.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts>BOOK</Sts>
<BookgDt><Dt>2027-03-01</Dt></BookgDt><AddtlNtryInf>Verzamelbetaling</AddtlNtryInf>
<NtryDtls><Btch><PmtInfId>PAY-17</PmtInfId><NbOfTxs>3</NbOfTxs></Btch></NtryDtls></Ntry>"#;
        // Not booked: left out, also from the balance.
        let pending = r#"<Ntry><Amt Ccy="EUR">99.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>PDNG</Sts>
<BookgDt><Dt>2027-03-01</Dt></BookgDt></Ntry>"#;
        let file = v02(&statement(
            "S3",
            "43",
            "955.00",
            &[split, total.into(), pending.into()].concat(),
        ));
        let lines = &parse(file.as_bytes()).unwrap()[0].lines;
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines
                .iter()
                .map(|l| (
                    l.amount.to_string(),
                    l.counterparty_name.clone(),
                    l.structured_reference.clone()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "10.00".into(),
                    "Klant A".into(),
                    Some("RF892027000001".into())
                ),
                (
                    "20.00".into(),
                    "Klant B".into(),
                    Some("RF352027000003".into())
                ),
                ("-75.00".into(), String::new(), None),
            ]
        );
        assert_eq!(lines[0].bank_reference, "BATCH1");
        assert_eq!(lines[0].details, "Incasso");
        assert_eq!(lines[2].communication, "Verzamelbetaling");
        assert_eq!(lines[2].details, "Verzamelbetaling\nBatch 3");
    }

    /// The 2019 version as Rabobank offers it: `Sts/Cd`, `Pty/Nm`,
    /// `TxDtls/Amt`, `BICFI`, two accounts, sequence year plus book date.
    #[test]
    fn reads_version_001_08_with_two_accounts() {
        let stmt = |id: &str, iban: &str, closing: &str, entry: &str| {
            format!(
                r#"<Stmt><Id>{id}</Id><ElctrncSeqNb>27060</ElctrncSeqNb><CreDtTm>2027-03-02T06:00:00</CreDtTm>
<Acct><Id><IBAN>{iban}</IBAN></Id><Ccy>EUR</Ccy></Acct>
{}{}{entry}</Stmt>"#,
                balance("OPBD", "0.00", "CRDT", "2027-03-01"),
                balance("CLBD", closing, "DBIT", "2027-03-01"),
            )
        };
        let entry = format!(
            r#"<Ntry><Amt Ccy="EUR">12.50</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts>
<BookgDt><DtTm>2027-03-01T10:00:00</DtTm></BookgDt>
<NtryDtls><TxDtls><Amt Ccy="EUR">12.50</Amt><CdtDbtInd>DBIT</CdtDbtInd>
<RltdPties><Cdtr><Pty><Nm>Leverancier BV</Nm></Pty></Cdtr><CdtrAcct><Id><IBAN>{SUPPLIER_IBAN}</IBAN></Id></CdtrAcct></RltdPties>
<RltdAgts><CdtrAgt><FinInstnId><BICFI>ABNANL2A</BICFI></FinInstnId></CdtrAgt></RltdAgts>
<RmtInf><Ustrd>Order 5</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>"#
        );
        let file = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08"><BkToCstmrStmt>
<GrpHdr><MsgId>M8</MsgId><CreDtTm>2027-03-02T06:00:00</CreDtTm></GrpHdr>{}{}</BkToCstmrStmt></Document>"#,
            stmt(
                "CAMT05300000000012600001",
                "NL39RABO0300065264",
                "12.50",
                &entry
            ),
            stmt("CAMT05300000000012600002", "NL36INGB0007654321", "0.00", ""),
        );
        let statements = parse(file.as_bytes()).unwrap();
        assert_eq!(statements.len(), 2);
        let s = &statements[0];
        assert_eq!((s.year, s.sequence), (2027, 60));
        assert_eq!(s.new_balance, d("-12.50"));
        assert_eq!(s.lines[0].amount, d("-12.50"));
        assert_eq!(s.lines[0].counterparty_name, "Leverancier BV");
        assert_eq!(s.lines[0].counterparty_bic.as_deref(), Some("ABNANL2A"));
        assert_eq!(s.lines[0].communication, "Order 5");
        assert_eq!(statements[1].account, "NL36INGB0007654321");
        assert!(statements[1].lines.is_empty());
    }

    #[test]
    fn leaves_a_statement_without_sequence_to_the_import() {
        let file =
            v02(&statement("S4", "", "1000.00", "")).replace("<ElctrncSeqNb></ElctrncSeqNb>", "");
        let s = &parse(file.as_bytes()).unwrap()[0];
        assert_eq!((s.year, s.sequence), (2027, 0));
        assert_eq!(s.bank_id.as_deref(), Some("S4"));
    }

    #[test]
    fn the_rabobank_number_at_the_turn_of_the_year() {
        let file = |number: &str, closing: &str| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"><BkToCstmrStmt>
<GrpHdr><MsgId>M</MsgId><CreDtTm>2027-01-02T06:00:00</CreDtTm></GrpHdr>
<Stmt><Id>R{number}</Id><ElctrncSeqNb>{number}</ElctrncSeqNb>
<Acct><Id><IBAN>NL39RABO0300065264</IBAN></Id><Ccy>EUR</Ccy></Acct>{}{}</Stmt></BkToCstmrStmt></Document>"#,
                balance("OPBD", "0.00", "CRDT", "2026-12-31"),
                balance("CLBD", "0.00", "CRDT", closing),
            )
        };
        let read = |number: &str, closing: &str| {
            let s = &parse(file(number, closing).as_bytes()).unwrap()[0];
            (s.year, s.sequence)
        };
        // The statement of 31 December closing on 1 January stays in 2026.
        assert_eq!(read("26365", "2027-01-01"), (2026, 365));
        assert_eq!(read("27001", "2027-01-01"), (2027, 1));
        assert_eq!(read("99365", "2100-01-01"), (2099, 365));
        // A plain sequence (ING) is kept as it is.
        assert_eq!(read("41", "2027-01-01"), (2027, 41));
    }

    #[test]
    fn refuses_what_is_not_a_good_statement() {
        let refused = |file: &str| parse(file.as_bytes()).unwrap_err();
        assert_eq!(refused("0000001"), CamtError::NotAStatement);
        assert_eq!(
            refused(
                &sample("RF892027000001", "1.00").replace("camt.053.001.02", "camt.052.001.02")
            ),
            CamtError::NotAStatement
        );
        // No DTD, so no entity can be expanded.
        let with_dtd = sample("RF892027000001", "1.00").replacen(
            "<Document",
            "<!DOCTYPE Document [<!ENTITY a \"aaaa\">]><Document",
            1,
        );
        assert_eq!(refused(&with_dtd), CamtError::NotAStatement);
        assert_eq!(refused(&v02("")), CamtError::Empty);
        let wrong_balance = v02(&statement(
            "S5",
            "1",
            "1100.00",
            &payment("99.00", "CRDT", "Klant BV", CUSTOMER_IBAN, ""),
        ));
        assert_eq!(refused(&wrong_balance), CamtError::Balance("S5".into()));
        assert_eq!(
            refused(&wrong_balance).message(),
            "A kivonat záró egyenlege nem egyezik a mozgásokkal: S5"
        );
        let no_closing =
            v02(&statement("S6", "1", "1000.00", "")).replace("<Cd>CLBD</Cd>", "<Cd>XXXX</Cd>");
        assert_eq!(
            refused(&no_closing),
            CamtError::Element("S6: Bal CLBD".into())
        );
    }

    #[test]
    fn tells_xml_from_coda() {
        assert!(looks_like_xml(b"\xEF\xBB\xBF  \n<?xml version=\"1.0\"?>"));
        assert!(!looks_like_xml(b"0000002032700005"));
        assert!(!looks_like_xml(b""));
    }
}
