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

//! The opening balance and the open items (Odoo: the opening move and the
//! posted, unpaid invoices of account.move). Both write into the draft
//! opening balance of the company's first fiscal year, through the same
//! line rules as the opening balance screen (`LineInput::parse`,
//! `check_line`) and its repository (`save_on`). Posting stays on that
//! screen, as in Odoo, where the opening move is posted by hand.
//!
//! Lines are merged by key: a balance by (account, contact), an open item
//! by (account, contact, document number); a second run changes the line
//! instead of adding one.

use super::{
    Ctx, Done, Field, Importer, Kind, Outcome, Problem, Problems, Row, db_problem, fill, lookup,
};
use crate::messages::{
    AMOUNT_REQUIRED, AMOUNT_ZERO, DUPLICATE_IN_FILE, KIND_INVALID, NO_DEFAULT_ACCOUNT,
    NO_OPENING_YEAR, OPENING_TOTALS, OPENING_UNBALANCED, SIGN_CONFLICT,
};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Signed, Zero};
use obvia::tenant::opening_balances::dto::{LineData, LineInput};
use obvia::tenant::opening_balances::repository::{SaveOutcome, save_on, state_on};
use obvia::tenant::opening_balances::service::{check_line, receivable_or_payable};
use sqlx::PgConnection;
use uuid::Uuid;

pub const BALANCE_FIELDS: &[Field] = &[
    Field {
        key: "account",
        required: true,
        kind: Kind::Code,
        synonyms: &[
            "account",
            "accountcode",
            "accountid",
            "rekening",
            "compte",
            "szamla",
            "szamlaszam",
            "code",
        ],
        example: "550000",
    },
    Field {
        key: "contact",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "contact",
            "partner",
            "partnerid",
            "relatie",
            "klant",
            "leverancier",
            "tiers",
            "ugyfel",
        ],
        example: "",
    },
    Field {
        key: "debit",
        required: false,
        kind: Kind::Number,
        synonyms: &["debit", "debet", "tartozik"],
        example: "12500,00",
    },
    Field {
        key: "credit",
        required: false,
        kind: Kind::Number,
        synonyms: &["credit", "krediet", "kovetel"],
        example: "",
    },
    Field {
        key: "balance",
        required: false,
        kind: Kind::Number,
        synonyms: &["balance", "saldo", "solde", "egyenleg"],
        example: "",
    },
];

pub const ITEM_FIELDS: &[Field] = &[
    Field {
        key: "external_id",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "externalid",
            "id",
            "externeid",
            "identifiantexterne",
            "kulsoazonosito",
        ],
        example: "inv-2026-0042",
    },
    Field {
        key: "odoo_id",
        required: false,
        kind: Kind::Code,
        synonyms: &["odooid", "databaseid"],
        example: "",
    },
    Field {
        key: "kind",
        required: false,
        kind: Kind::Text,
        synonyms: &["kind", "type", "movetype", "soort", "typefactuur", "tipus"],
        example: "customer_invoice",
    },
    Field {
        key: "contact",
        required: true,
        kind: Kind::Text,
        synonyms: &[
            "contact",
            "partner",
            "partnerid",
            "commercialpartnerid",
            "relatie",
            "klant",
            "leverancier",
            "client",
            "fournisseur",
            "tiers",
            "ugyfel",
            "partnername",
        ],
        example: "Zonnebloem Proef BV",
    },
    Field {
        key: "document_number",
        required: true,
        kind: Kind::Code,
        synonyms: &[
            "documentnumber",
            "number",
            "name",
            "invoicenumber",
            "factuurnummer",
            "nummer",
            "numero",
            "numerodefacture",
            "szamlaszam",
            "bizonylatszam",
        ],
        example: "VF/2026/0042",
    },
    Field {
        key: "document_date",
        required: false,
        kind: Kind::Date,
        synonyms: &[
            "documentdate",
            "invoicedate",
            "date",
            "factuurdatum",
            "datum",
            "datefacture",
            "kelte",
            "datefacturation",
        ],
        example: "15/11/2026",
    },
    Field {
        key: "due_date",
        required: false,
        kind: Kind::Date,
        synonyms: &[
            "duedate",
            "invoicedatedue",
            "vervaldatum",
            "vervaldag",
            "echeance",
            "dateecheance",
            "hatarido",
            "fizetesihatarido",
        ],
        example: "15/12/2026",
    },
    Field {
        key: "amount",
        required: true,
        kind: Kind::Number,
        synonyms: &[
            "amount",
            "amountresidual",
            "amountresidualsigned",
            "openamount",
            "residual",
            "openstaand",
            "bedrag",
            "openstaandbedrag",
            "montant",
            "montantdu",
            "osszeg",
            "nyitottosszeg",
        ],
        example: "1210,00",
    },
    Field {
        key: "account",
        required: false,
        kind: Kind::Code,
        synonyms: &["account", "accountid", "rekening", "compte", "szamla"],
        example: "400000",
    },
    Field {
        key: "payment_reference",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "paymentreference",
            "reference",
            "communication",
            "mededeling",
            "gestructureerdemededeling",
            "kozlemeny",
        ],
        example: "+++090/9337/55493+++",
    },
    // An open item in another currency (docs/currency.md): the code and
    // the amount still open in it; the amount is its value in company
    // currency.
    Field {
        key: "currency_code",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "currency",
            "currencycode",
            "munt",
            "devise",
            "deviza",
            "penznem",
        ],
        example: "USD",
    },
    Field {
        key: "amount_currency",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "amountcurrency",
            "amountresidualcurrency",
            "bedragvreemdemunt",
            "montantdevise",
        ],
        example: "1210.00",
    },
];

/// The kind of an open item, with Odoo's move types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    CustomerInvoice,
    CustomerCredit,
    SupplierInvoice,
    SupplierCredit,
}

impl ItemKind {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match crate::values::normalize(text).as_str() {
            "customerinvoice" | "outinvoice" | "invoice" | "verkoopfactuur" | "facturevente"
            | "kimenoszamla" => ItemKind::CustomerInvoice,
            "customercredit" | "customercreditnote" | "outrefund" | "creditnota"
            | "verkoopcreditnota" | "avoirclient" => ItemKind::CustomerCredit,
            "supplierinvoice" | "vendorbill" | "ininvoice" | "bill" | "aankoopfactuur"
            | "factureachat" | "bejovoszamla" => ItemKind::SupplierInvoice,
            "suppliercredit" | "suppliercreditnote" | "vendorcredit" | "inrefund"
            | "aankoopcreditnota" | "avoirfournisseur" => ItemKind::SupplierCredit,
            _ => return None,
        })
    }

    fn customer(self) -> bool {
        matches!(self, ItemKind::CustomerInvoice | ItemKind::CustomerCredit)
    }

    /// Whether the open amount is a debit of the account.
    fn debit(self) -> bool {
        matches!(self, ItemKind::CustomerInvoice | ItemKind::SupplierCredit)
    }

    /// Whether a negative amount fits the kind: a signed residual (Odoo
    /// `amount_residual_signed`, debit positive) is negative for a
    /// customer credit note and a supplier invoice, which are credits.
    fn may_be_negative(self) -> bool {
        !self.debit()
    }
}

/// The default account of open items: the first usable receivable (400…)
/// or payable (440…) account.
async fn default_account(
    conn: &mut PgConnection,
    customer: bool,
) -> sqlx::Result<Option<(Uuid, String)>> {
    sqlx::query_as(
        "SELECT id, code FROM accounting_accounts
         WHERE allows_posting AND is_active AND code LIKE $1 ORDER BY code LIMIT 1",
    )
    .bind(if customer { "400%" } else { "440%" })
    .fetch_optional(&mut *conn)
    .await
}

/// The first fiscal year (the only one with an opening balance).
async fn first_year(conn: &mut PgConnection) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT id FROM accounting_fiscal_years ORDER BY start_date LIMIT 1")
        .fetch_optional(&mut *conn)
        .await
}

fn same_key(a: &LineData, b: &LineData) -> bool {
    a.account_id == b.account_id
        && a.customer_id == b.customer_id
        && a.document_number == b.document_number
}

/// The field of the import a line rule's field stands for.
fn field_of(rule_field: &str, items: bool) -> &'static str {
    match rule_field {
        "account_code" => "account",
        "contact_id" => "contact",
        "document_number" => "document_number",
        "document_date" => "document_date",
        "due_date" => "due_date",
        "payment_reference" => "payment_reference",
        "currency_code" => "currency_code",
        "amount_currency" => "amount_currency",
        _ if items => "amount",
        "credit" => "credit",
        _ => "debit",
    }
}

fn rule_problems(errors: serde_json::Map<String, serde_json::Value>, items: bool) -> Vec<Problem> {
    errors
        .into_iter()
        .map(|(field, message)| {
            Problem::error(
                Some(field_of(&field, items)),
                message.as_str().unwrap_or_default(),
            )
        })
        .collect()
}

pub struct Opening {
    items: bool,
    year: Uuid,
    lines: Vec<LineData>,
    /// The key of each line this file gave, with its row: a second row
    /// with the same key is refused, not summed or overwritten.
    seen: std::collections::HashMap<(String, Option<Uuid>, Option<String>), usize>,
}

impl Opening {
    pub async fn new(conn: &mut PgConnection, items: bool) -> Result<Self, Problem> {
        let Some(year) = first_year(conn).await.map_err(db_problem)? else {
            return Err(Problem::error(None, NO_OPENING_YEAR));
        };
        let state = state_on(conn, year, true).await.map_err(db_problem)?;
        if let Some(reason) = state.refusal() {
            return Err(Problem::error(None, reason));
        }
        let lines = state
            .lines
            .into_iter()
            .map(|l| LineData {
                currency: l.currency(),
                account_id: l.account_id,
                customer_id: l.contact_id,
                debit: l.debit,
                credit: l.credit,
                document_number: l.document_number,
                document_date: l.document_date,
                due_date: l.due_date,
                payment_reference: l.payment_reference,
            })
            .collect();
        Ok(Opening {
            items,
            year,
            lines,
            seen: Default::default(),
        })
    }

    fn totals(&self) -> (BigDecimal, BigDecimal) {
        self.lines
            .iter()
            .fold((BigDecimal::zero(), BigDecimal::zero()), |(d, c), l| {
                (d + &l.debit, c + &l.credit)
            })
    }

    /// The line as the screen would take it, from the row's values.
    async fn input(
        &self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
        p: &mut Problems,
    ) -> Result<(LineInput, Option<(Uuid, bool)>), Vec<Problem>> {
        let mut input = LineInput::default();
        let money = |v: BigDecimal| {
            v.abs()
                .with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
                .to_plain_string()
        };
        let mut account_code = row.text("account").map(str::to_string);
        let mut debit_side = true;
        let mut amount = None;
        if self.items {
            let total = p.take(ctx.decimal(row, "amount")).flatten();
            let kind = match row.text("kind") {
                Some(text) => match ItemKind::parse(text) {
                    Some(kind) => Some(kind),
                    None => {
                        p.push(Problem::error(Some("kind"), KIND_INVALID).with_value(text));
                        None
                    }
                },
                None => None,
            };
            if row.text("amount").is_none() {
                p.push(Problem::error(Some("amount"), AMOUNT_REQUIRED));
            }
            if let Some(total) = total {
                if total.is_zero() {
                    p.push(Problem::error(Some("amount"), AMOUNT_ZERO));
                }
                // The account says the side when there is no kind: a
                // receivable is a customer's, else a supplier's.
                let kind = kind.or_else(|| {
                    account_code.as_deref().map(|code| {
                        let customer = code.starts_with("40") || code.starts_with("41");
                        match (customer, total.is_negative()) {
                            (true, false) => ItemKind::CustomerInvoice,
                            (true, true) => ItemKind::CustomerCredit,
                            (false, false) => ItemKind::SupplierInvoice,
                            (false, true) => ItemKind::SupplierCredit,
                        }
                    })
                });
                match kind {
                    None if row.text("kind").is_none() => {
                        p.push(Problem::error(Some("kind"), KIND_INVALID))
                    }
                    None => {}
                    Some(kind) => {
                        // The kind says the side. A negative amount with a
                        // kind is a signed residual (Odoo: debit
                        // positive): negative for a customer credit note or
                        // a supplier invoice; for an invoice of a customer
                        // or a supplier's credit note it contradicts the
                        // kind and is refused.
                        debit_side = kind.debit();
                        if total.is_negative()
                            && row.text("kind").is_some()
                            && !kind.may_be_negative()
                        {
                            p.push(
                                Problem::error(Some("amount"), SIGN_CONFLICT)
                                    .with_value(row.text("amount").unwrap_or_default()),
                            );
                        }
                        if account_code.is_none() {
                            match default_account(conn, kind.customer())
                                .await
                                .map_err(|e| vec![db_problem(e)])?
                            {
                                Some((_, code)) => account_code = Some(code),
                                None => p.push(Problem::error(
                                    Some("account"),
                                    fill(
                                        NO_DEFAULT_ACCOUNT,
                                        &[if kind.customer() { "400" } else { "440" }],
                                    ),
                                )),
                            }
                        }
                    }
                }
                amount = Some(total);
            }
            input.document_number = row.text("document_number").unwrap_or_default().to_string();
            if let Some(date) = p.take(ctx.date(row, "document_date")).flatten() {
                input.document_date = date.format("%Y-%m-%d").to_string();
            }
            if let Some(date) = p.take(ctx.date(row, "due_date")).flatten() {
                input.due_date = date.format("%Y-%m-%d").to_string();
            }
            input.payment_reference = row
                .text("payment_reference")
                .unwrap_or_default()
                .to_string();
            input.currency_code = row.text("currency_code").unwrap_or_default().to_string();
            input.amount_currency = row.text("amount_currency").unwrap_or_default().to_string();
            if let Some(amount) = amount.filter(|a| !a.is_zero()) {
                if debit_side {
                    input.debit = money(amount);
                } else {
                    input.credit = money(amount);
                }
            }
        } else {
            let debit = p
                .take(ctx.decimal(row, "debit"))
                .flatten()
                .unwrap_or_default();
            let credit = p
                .take(ctx.decimal(row, "credit"))
                .flatten()
                .unwrap_or_default();
            let balance = p
                .take(ctx.decimal(row, "balance"))
                .flatten()
                .unwrap_or_default();
            let net = debit - credit + balance;
            if row.text("debit").is_none()
                && row.text("credit").is_none()
                && row.text("balance").is_none()
            {
                p.push(Problem::error(Some("debit"), AMOUNT_REQUIRED));
            } else if net.is_zero() {
                p.push(Problem::error(Some("debit"), AMOUNT_ZERO));
            } else if net.is_positive() {
                input.debit = money(net);
            } else {
                input.credit = money(net);
            }
        }
        if let Some(contact) = row.text("contact") {
            match lookup::contact(conn, &ctx.source, contact, "contact").await {
                Ok(id) => input.contact_id = id.to_string(),
                Err(problem) => p.push(problem),
            }
        } else if self.items {
            p.push(Problem::error(Some("contact"), crate::messages::REQUIRED));
        }
        let mut account = None;
        match account_code {
            None => p.push(Problem::error(Some("account"), crate::messages::REQUIRED)),
            Some(code) => match lookup::account(conn, &ctx.source, &code, "account").await {
                Ok((id, obvia_code, usable)) => {
                    input.account_code = obvia_code;
                    account = Some((id, usable));
                }
                Err(problem) => p.push(problem),
            },
        }
        Ok((input, account))
    }
}

#[async_trait]
impl Importer for Opening {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let mut p = Problems::default();
        let (input, account) = self.input(conn, ctx, row, &mut p).await?;
        p.into_result()?;
        let draft = input.parse().map_err(|e| rule_problems(e, self.items))?;
        let line = check_line(draft, account, true).map_err(|e| rule_problems(e, self.items))?;
        if self.items && !receivable_or_payable(&input.account_code) {
            // check_line says so too, on the document number; say it on
            // the account, which is what the row can change.
            return Err(vec![Problem::error(
                Some("account"),
                obvia::tenant::opening_balances::service::DOCUMENT_ON_RECEIVABLE,
            )]);
        }
        let key = (
            line.account_id.to_string(),
            line.customer_id,
            line.document_number.clone(),
        );
        if let Some(first) = self.seen.get(&key) {
            return Err(vec![Problem::error(
                Some(if self.items {
                    "document_number"
                } else {
                    "account"
                }),
                fill(DUPLICATE_IN_FILE, &[&first.to_string()]),
            )]);
        }
        if self.items
            && let Some(ext) = row.text("external_id")
        {
            let header: Option<Uuid> =
                sqlx::query_scalar("SELECT id FROM opening_balances WHERE fiscal_year_id = $1")
                    .bind(self.year)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(|e| vec![db_problem(e)])?;
            if let Some(header) = header {
                lookup::remember(
                    conn,
                    &ctx.source,
                    "account.move",
                    ext,
                    row.odoo_id(),
                    "opening_balances",
                    header,
                    ctx.job,
                )
                .await
                .map_err(|e| vec![db_problem(e)])?;
            }
        }
        // Only now, when nothing can fail any more: the row's savepoint
        // may still be rolled back otherwise.
        self.seen.insert(key, row.number);
        let outcome = match self.lines.iter_mut().find(|l| same_key(l, &line)) {
            Some(existing) if *existing == line => Outcome::Unchanged,
            Some(existing) => {
                *existing = line;
                Outcome::Updated
            }
            None => {
                self.lines.push(line);
                Outcome::Created
            }
        };
        Ok(Done::from(outcome))
    }

    async fn finish(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
    ) -> Result<Vec<Problem>, Vec<Problem>> {
        let (debit, credit) = self.totals();
        let shown = |v: &BigDecimal| {
            v.with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
                .to_plain_string()
        };
        if !self.items && debit != credit {
            return Err(vec![Problem::error(
                None,
                fill(OPENING_UNBALANCED, &[&shown(&(&debit - &credit))]),
            )]);
        }
        match save_on(conn, self.year, None, self.lines.clone(), ctx.user)
            .await
            .map_err(|e| vec![db_problem(e)])?
        {
            SaveOutcome::Saved => {}
            SaveOutcome::NotAllowed(reason) => return Err(vec![Problem::error(None, reason)]),
            SaveOutcome::Changed => unreachable!("not checked"),
        }
        if self.items && debit != credit {
            // Open items alone do not balance: the opening balance of the
            // other accounts comes next.
            return Ok(vec![Problem::warning(
                None,
                fill(OPENING_TOTALS, &[&shown(&(&debit - &credit))]),
            )]);
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_in_odoo_and_plain_words() {
        assert_eq!(
            ItemKind::parse("out_invoice"),
            Some(ItemKind::CustomerInvoice)
        );
        assert_eq!(ItemKind::parse("in_refund"), Some(ItemKind::SupplierCredit));
        assert_eq!(
            ItemKind::parse("Customer invoice"),
            Some(ItemKind::CustomerInvoice)
        );
        assert_eq!(
            ItemKind::parse("vendor bill"),
            Some(ItemKind::SupplierInvoice)
        );
        assert_eq!(ItemKind::parse("x"), None);
        assert!(ItemKind::CustomerInvoice.debit());
        assert!(!ItemKind::SupplierInvoice.debit());
        assert!(ItemKind::SupplierCredit.debit());
    }

    #[test]
    fn rule_fields_become_import_fields() {
        assert_eq!(field_of("account_code", true), "account");
        assert_eq!(field_of("debit", true), "amount");
        assert_eq!(field_of("debit", false), "debit");
        assert_eq!(field_of("contact_id", false), "contact");
    }
}
