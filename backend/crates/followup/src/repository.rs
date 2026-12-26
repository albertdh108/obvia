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

//! The follow-up on the company database. Every function works on the
//! caller's connection (a transaction in the handlers and the job), so a
//! step is all or nothing. Recording a follow-up takes a transaction lock,
//! so two users or the job never send the same level twice; the unique
//! indexes on the lines guard it as well. The lock is not held while the
//! mail server is called: an e-mail is committed as `sending` first (the
//! outbox), then marked `sent` or `failed`.

use crate::interest::{self, Charges, Debtor, FirstReminder, Invoiced};
use crate::levels::{self, ItemState, Level, Status, sorted};
use crate::model::*;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use obvia::common::error::RepositoryError;
use obvia::countries::CountryPack;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::invoicing_settings::repository::settings_on;
use obvia::tenant::sales::document::{customer_copy, customer_facts, seller_copy};
use obvia_partner_reports::model::Side;
use obvia_partner_reports::repository as partner_reports;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, PgConnection};
use std::collections::BTreeMap;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

pub const NOTHING_OVERDUE: &str = "Ennek az ügyfélnek nincs lejárt, nyitott számlája";
pub const ALREADY_SENT: &str =
    "Ezt a fizetési emlékeztetőt közben már elküldték; töltse be újra az oldalt";
pub const LEVELS_INVALID: &str =
    "A szintek sorszáma 1-től hézag nélkül következik, és a napok száma szintenként nő";
pub const LEVEL_NAME_REQUIRED: &str = "Adja meg a szint nevét";
pub const DATE_IN_PAST: &str = "A dátum nem lehet korábbi a mai napnál";
pub const NO_CHARGES: &str = "Nincs felszámítható késedelmi kamat vagy kártérítés";
pub use obvia::tenant::sales::document::CUSTOMER_NOT_FOUND;
pub const ITEM_NOT_FOUND: &str = "A tétel nem található";
pub const TOLERANCE_INVALID: &str = "Érvénytelen összeg";

fn rule(message: &'static str) -> E {
    E::Rule(message)
}

/// Who acts: a user, or the automatic follow-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    User(Uuid),
    System,
}

impl Actor {
    fn kind(self) -> &'static str {
        match self {
            Actor::User(_) => "user",
            Actor::System => "system",
        }
    }
    fn user(self) -> Option<Uuid> {
        match self {
            Actor::User(id) => Some(id),
            Actor::System => None,
        }
    }
}

/// Keeps an event in the history.
pub async fn event(
    conn: &mut PgConnection,
    actor: Actor,
    customer: Option<Uuid>,
    what: &str,
    detail: Value,
) -> R<()> {
    sqlx::query(
        "INSERT INTO followup_events (actor_kind, actor_user_id, customer_id, event, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(actor.kind())
    .bind(actor.user())
    .bind(customer)
    .bind(what)
    .bind(detail)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    Ok(())
}

// ------------------------------------------------------------- settings

#[derive(FromRow)]
struct SettingsRow {
    automatic: bool,
    tolerance: BigDecimal,
    consumer_damages_clause: bool,
}

pub async fn settings(conn: &mut PgConnection) -> R<FollowupSettings> {
    let row = sqlx::query_as::<_, SettingsRow>(
        "SELECT automatic, tolerance, consumer_damages_clause FROM followup_settings",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    let pack = obvia::countries::pack_for(conn).await?;
    Ok(FollowupSettings {
        automatic: row.automatic,
        tolerance: row.tolerance,
        consumer_damages_clause: row.consumer_damages_clause,
        late_payment_rules: pack.late_payment().is_some(),
    })
}

pub async fn save_settings(
    conn: &mut PgConnection,
    automatic: bool,
    tolerance: BigDecimal,
    clause: bool,
    sub: Uuid,
) -> R<FollowupSettings> {
    if tolerance < BigDecimal::zero() || tolerance.fractional_digit_count() > 2 {
        return Err(E::Fields(json!({ "tolerance": TOLERANCE_INVALID })));
    }
    let before = settings(conn).await?;
    sqlx::query(
        "UPDATE followup_settings SET automatic = $1, tolerance = $2,
             consumer_damages_clause = $3, updated_at = now()",
    )
    .bind(automatic)
    .bind(&tolerance)
    .bind(clause)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    event(
        conn,
        Actor::User(sub),
        None,
        "settings_changed",
        json!({
            "automatic": [before.automatic, automatic],
            "tolerance": [before.tolerance.to_string(), tolerance.to_string()],
            "consumer_damages_clause": [before.consumer_damages_clause, clause],
        }),
    )
    .await?;
    settings(conn).await
}

// --------------------------------------------------------------- levels

pub async fn levels(conn: &mut PgConnection) -> R<Vec<Level>> {
    Ok(sqlx::query_as::<_, Level>(
        "SELECT id, sequence, days, send_email, print_letter, automatic, add_interest, names, texts
         FROM followup_levels ORDER BY sequence",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(RepositoryError::from)?)
}

/// A level as the screen sends it; no id: a new level.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelInput {
    pub id: Option<Uuid>,
    pub days: i32,
    pub send_email: bool,
    pub print_letter: bool,
    pub automatic: bool,
    pub add_interest: bool,
    pub names: Value,
    pub texts: Value,
}

/// The levels in order are valid: days rising, a name each.
pub fn check_levels(input: &[LevelInput]) -> Result<(), &'static str> {
    if input.windows(2).any(|w| w[0].days >= w[1].days)
        || input.iter().any(|l| !(-365..=3650).contains(&l.days))
    {
        return Err(LEVELS_INVALID);
    }
    if input
        .iter()
        .any(|l| levels::text_in(&l.names, "nl").trim().is_empty())
    {
        return Err(LEVEL_NAME_REQUIRED);
    }
    Ok(())
}

fn languages_only(map: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(object) = map.as_object() {
        for lang in ["nl", "fr", "en", "hu"] {
            if let Some(text) = object.get(lang).and_then(Value::as_str) {
                out.insert(
                    lang.into(),
                    Value::String(text.chars().take(5000).collect()),
                );
            }
        }
    }
    Value::Object(out)
}

/// Replaces the levels by `input`, in this order (sequence 1, 2, ...);
/// levels left out are removed (the history keeps their sequence and name).
pub async fn save_levels(
    conn: &mut PgConnection,
    input: Vec<LevelInput>,
    sub: Uuid,
) -> R<Vec<Level>> {
    check_levels(&input).map_err(rule)?;
    let before = levels(conn).await?;
    let kept: Vec<Uuid> = input.iter().filter_map(|l| l.id).collect();
    sqlx::query("DELETE FROM followup_levels WHERE NOT (id = ANY($1))")
        .bind(&kept)
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    for (index, level) in input.iter().enumerate() {
        let sequence = i32::try_from(index + 1).unwrap_or(i32::MAX);
        let names = languages_only(&level.names);
        let texts = languages_only(&level.texts);
        let updated = match level.id {
            Some(id) => sqlx::query(
                "UPDATE followup_levels SET sequence = $2, days = $3, send_email = $4,
                     print_letter = $5, automatic = $6, add_interest = $7, names = $8, texts = $9
                 WHERE id = $1",
            )
            .bind(id)
            .bind(sequence)
            .bind(level.days)
            .bind(level.send_email)
            .bind(level.print_letter)
            .bind(level.automatic)
            .bind(level.add_interest)
            .bind(&names)
            .bind(&texts)
            .execute(&mut *conn)
            .await
            .map_err(RepositoryError::from)?
            .rows_affected(),
            None => 0,
        };
        if updated == 0 {
            sqlx::query(
                "INSERT INTO followup_levels (sequence, days, send_email, print_letter, automatic,
                     add_interest, names, texts)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(sequence)
            .bind(level.days)
            .bind(level.send_email)
            .bind(level.print_letter)
            .bind(level.automatic)
            .bind(level.add_interest)
            .bind(&names)
            .bind(&texts)
            .execute(&mut *conn)
            .await
            .map_err(RepositoryError::from)?;
        }
    }
    let after = levels(conn).await?;
    let brief = |list: &[Level]| -> Vec<Value> {
        list.iter()
            .map(|l| {
                json!({"sequence": l.sequence, "days": l.days, "name": l.name("nl"),
                       "email": l.send_email, "letter": l.print_letter,
                       "automatic": l.automatic, "interest": l.add_interest})
            })
            .collect()
    };
    event(
        conn,
        Actor::User(sub),
        None,
        "levels_changed",
        json!({ "before": brief(&before), "after": brief(&after) }),
    )
    .await?;
    Ok(after)
}

// ----------------------------------------------------------- open items

/// The open items of the customers on the receivable accounts (final
/// invoices, opening receivables) with what was sent and invoiced for
/// them. Interest invoices are no items: they would bear interest on
/// interest. Lines of a failed e-mail do not count.
const ITEMS: &str = "
    WITH docs AS (
        SELECT 'invoice' AS target, i.id, i.customer_id,
            i.year || '/' || lpad(i.number::TEXT, greatest(5, length(i.number::TEXT)), '0') AS number,
            i.invoice_date AS date, i.due_date, i.total AS amount, o.open_amount,
            i.structured_reference AS reference
        FROM invoices i JOIN invoice_open_amounts o ON o.id = i.id
        WHERE i.status = 'final' AND i.kind = 'invoice' AND o.open_amount > 0
          -- Reminders and interest are in company currency: documents in
          -- another currency are followed up by hand (docs/currency.md).
          AND i.currency_code = company_currency_code()
          AND NOT EXISTS (SELECT 1 FROM followup_interest_lines f WHERE f.interest_invoice_id = i.id)
        UNION ALL
        SELECT 'opening_item', o.id, o.customer_id, o.document_number, o.document_date, o.due_date,
            o.amount, v.open_amount,
            CASE WHEN o.payment_reference ~ '^[0-9]{12}$'
                 THEN '+++' || substr(o.payment_reference, 1, 3) || '/' || substr(o.payment_reference, 4, 4)
                      || '/' || substr(o.payment_reference, 8, 5) || '+++' END
        FROM opening_items o JOIN opening_item_open_amounts v ON v.id = o.id
        WHERE o.incoming AND v.open_amount > 0 AND o.account_id = ANY($2)
          AND o.amount_currency IS NULL
    )
    SELECT d.target, d.id, d.customer_id, d.number, d.date, d.due_date, d.amount, d.open_amount,
        d.reference, b.id IS NOT NULL AS blocked, coalesce(b.note, '') AS block_note,
        h.level_id, h.level_days, h.last_sent, h.last_reminder, h.first_sent,
        coalesce(h.first_letter, false) AS first_letter,
        v.interest_until, coalesce(v.indemnity, false) AS indemnity_invoiced
    FROM docs d
    LEFT JOIN followup_blocked b
        ON (d.target = 'invoice' AND b.invoice_id = d.id)
        OR (d.target = 'opening_item' AND b.opening_item_id = d.id)
    LEFT JOIN LATERAL (
        SELECT (array_agg(l.level_id ORDER BY c.sent_at DESC) FILTER (WHERE l.advanced))[1] AS level_id,
            (array_agg(l.level_days ORDER BY c.sent_at DESC) FILTER (WHERE l.advanced))[1] AS level_days,
            (array_agg(c.sent_on ORDER BY c.sent_at DESC) FILTER (WHERE l.advanced))[1] AS last_sent,
            max(c.sent_on) AS last_reminder,
            min(c.sent_on) AS first_sent,
            (array_agg(c.channel = 'letter' ORDER BY c.sent_at))[1] AS first_letter
        FROM followup_lines l JOIN followup_communications c ON c.id = l.communication_id
        WHERE NOT l.void
          AND ((d.target = 'invoice' AND l.invoice_id = d.id)
            OR (d.target = 'opening_item' AND l.opening_item_id = d.id))
    ) h ON true
    LEFT JOIN LATERAL (
        SELECT max(f.interest_until) AS interest_until, bool_or(f.indemnity > 0) AS indemnity
        FROM followup_interest_lines f
        WHERE (d.target = 'invoice' AND f.invoice_id = d.id)
           OR (d.target = 'opening_item' AND f.opening_item_id = d.id)
    ) v ON true";

#[derive(Clone, Debug, FromRow)]
pub struct ItemRow {
    pub target: String,
    pub id: Uuid,
    pub customer_id: Uuid,
    pub number: String,
    pub date: NaiveDate,
    pub due_date: NaiveDate,
    pub amount: BigDecimal,
    pub open_amount: BigDecimal,
    pub reference: Option<String>,
    pub blocked: bool,
    pub block_note: String,
    pub level_id: Option<Uuid>,
    pub level_days: Option<i32>,
    pub last_sent: Option<NaiveDate>,
    pub last_reminder: Option<NaiveDate>,
    pub first_sent: Option<NaiveDate>,
    pub first_letter: bool,
    pub interest_until: Option<NaiveDate>,
    pub indemnity_invoiced: bool,
}

impl ItemRow {
    pub fn state(&self) -> ItemState {
        ItemState {
            due_date: self.due_date,
            open_amount: self.open_amount.clone(),
            level: self.level_id.zip(self.level_days),
            last_sent: self.last_sent,
            last_reminder: self.last_reminder,
            blocked: self.blocked,
        }
    }

    fn invoiced(&self) -> Invoiced {
        Invoiced {
            interest_until: self.interest_until,
            indemnity: self.indemnity_invoiced,
        }
    }
}

pub async fn items(conn: &mut PgConnection, customer: Option<Uuid>) -> R<Vec<ItemRow>> {
    let accounts = partner_reports::accounts(conn, Side::Receivable).await?;
    Ok(sqlx::query_as::<_, ItemRow>(AssertSqlSafe(format!(
        "SELECT * FROM ({ITEMS}) x WHERE ($1::uuid IS NULL OR x.customer_id = $1)
         ORDER BY x.due_date, x.number"
    )))
    .bind(customer)
    .bind(&accounts)
    .fetch_all(&mut *conn)
    .await
    .map_err(RepositoryError::from)?)
}

/// The credits of the customers not set off against an invoice: payments
/// booked on the receivable account, credit notes and credit balances
/// (the negative items of the aged receivable on `today`). As in Odoo
/// they are on the letter and lower the total due.
pub async fn credits(
    conn: &mut PgConnection,
    today: NaiveDate,
    customer: Option<Uuid>,
) -> R<BTreeMap<Uuid, Vec<Credit>>> {
    let report = partner_reports::aged(conn, Side::Receivable, today, customer).await?;
    let mut out: BTreeMap<Uuid, Vec<Credit>> = BTreeMap::new();
    for partner in report.partners {
        let Some(id) = partner.customer_id else {
            continue;
        };
        for item in partner.items {
            if item.amount < BigDecimal::zero() {
                out.entry(id).or_default().push(Credit {
                    kind: item.kind,
                    number: item.number,
                    date: item.date,
                    amount: -item.amount,
                });
            }
        }
    }
    Ok(out)
}

fn credit_total(credits: &[Credit]) -> BigDecimal {
    credits.iter().map(|c| &c.amount).sum()
}

#[derive(Clone, Debug, FromRow)]
struct CustomerRow {
    id: Uuid,
    name: String,
    email: Option<String>,
    language: Option<String>,
    customer_type: String,
    vat_number: Option<String>,
    excluded: bool,
    postponed_until: Option<NaiveDate>,
    note: String,
}

/// The customers that are not deleted; callers add `AND ...`.
const CUSTOMERS: &str = "
    SELECT c.id, c.name, c.email, c.language, c.customer_type, c.vat_number,
        coalesce(p.excluded, false) AS excluded, p.postponed_until, coalesce(p.note, '') AS note
    FROM customers c LEFT JOIN followup_partners p ON p.customer_id = c.id
    WHERE c.deleted_at IS NULL";

/// A consumer: a natural person without a VAT number (BE book XIX).
fn debtor(row: &CustomerRow) -> Debtor {
    let vat = row.vat_number.as_deref().map(str::trim).unwrap_or_default();
    if row.customer_type == "natural" && vat.is_empty() {
        Debtor::Consumer
    } else {
        Debtor::Enterprise
    }
}

/// What the follow-up needs at once: settings, levels, the default
/// language and the pack.
struct Context {
    settings: FollowupSettings,
    levels: Vec<Level>,
    language: String,
    pack: &'static dyn CountryPack,
}

async fn context(conn: &mut PgConnection) -> R<Context> {
    let settings = settings(conn).await?;
    let levels = levels(conn).await?;
    let language = settings_on(conn).await?.language;
    let pack = obvia::countries::pack_for(conn).await?;
    Ok(Context {
        settings,
        levels,
        language,
        pack,
    })
}

fn level_name(levels: &[Level], sequence: i32, lang: &str) -> Option<String> {
    levels
        .iter()
        .find(|l| l.sequence == sequence)
        .map(|l| l.name(lang))
}

fn summarize(
    ctx: &Context,
    customer: &CustomerRow,
    rows: &[ItemRow],
    credits: &[Credit],
    today: NaiveDate,
) -> CustomerFollowup {
    let sorted_levels = sorted(&ctx.levels);
    let states: Vec<ItemState> = rows.iter().map(ItemRow::state).collect();
    let s = levels::summary(
        &sorted_levels,
        &states,
        today,
        &ctx.settings.tolerance,
        customer.postponed_until,
        customer.excluded,
    );
    let lang = customer
        .language
        .clone()
        .unwrap_or_else(|| ctx.language.clone());
    let overdue: Vec<&ItemRow> = rows
        .iter()
        .filter(|r| r.due_date < today && !r.blocked)
        .collect();
    CustomerFollowup {
        customer_id: customer.id,
        customer_name: customer.name.clone(),
        email: customer.email.clone().filter(|e| !e.trim().is_empty()),
        status: s.status,
        level: s.level,
        level_name: (s.level > 0)
            .then(|| level_name(&ctx.levels, s.level, &lang))
            .flatten(),
        level_due: s.level_due,
        level_due_name: s.level_due.and_then(|l| level_name(&ctx.levels, l, &lang)),
        next_reminder: s.next_reminder,
        overdue_count: i64::try_from(overdue.len()).unwrap_or(0),
        oldest_due_date: overdue.iter().map(|r| r.due_date).min(),
        total_overdue: overdue.iter().map(|r| &r.open_amount).sum(),
        total_open: rows.iter().map(|r| &r.open_amount).sum(),
        credit: credit_total(credits),
        excluded: customer.excluded,
        postponed_until: customer.postponed_until,
        note: customer.note.clone(),
        language: lang,
    }
}

/// The customers with open items (and the excluded ones), with their
/// follow-up; `status` filters (none: all with something overdue or
/// excluded).
pub async fn overview(
    conn: &mut PgConnection,
    today: NaiveDate,
    status: Option<&str>,
) -> R<Vec<CustomerFollowup>> {
    let ctx = context(conn).await?;
    let rows = items(conn, None).await?;
    let credits = credits(conn, today, None).await?;
    let mut by_customer: BTreeMap<Uuid, Vec<ItemRow>> = BTreeMap::new();
    for row in rows {
        by_customer.entry(row.customer_id).or_default().push(row);
    }
    let ids: Vec<Uuid> = by_customer.keys().copied().collect();
    let customers = sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(format!(
        "{CUSTOMERS} AND (c.id = ANY($1) OR coalesce(p.excluded, false))"
    )))
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    let mut list: Vec<CustomerFollowup> = customers
        .iter()
        .map(|c| {
            let rows = by_customer.get(&c.id).map(Vec::as_slice).unwrap_or(&[]);
            let credits = credits.get(&c.id).map(Vec::as_slice).unwrap_or(&[]);
            summarize(&ctx, c, rows, credits, today)
        })
        .filter(|c| match status {
            Some("all") => true,
            Some(wanted) => c.status.key() == wanted,
            None => c.status != Status::None,
        })
        .collect();
    let rank = |s: Status| match s {
        Status::Action => 0,
        Status::Overdue => 1,
        Status::None => 2,
        Status::Excluded => 3,
    };
    list.sort_by(|a, b| {
        (rank(a.status), a.next_reminder, &a.customer_name).cmp(&(
            rank(b.status),
            b.next_reminder,
            &b.customer_name,
        ))
    });
    Ok(list)
}

/// The customers a reminder is due for today (the "To do" of the start
/// page).
pub async fn count_due(conn: &mut PgConnection, today: NaiveDate) -> R<i64> {
    let list = overview(conn, today, Some("action")).await?;
    Ok(i64::try_from(list.len()).unwrap_or(0))
}

async fn customer_row(conn: &mut PgConnection, id: Uuid) -> R<CustomerRow> {
    sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(format!("{CUSTOMERS} AND c.id = $1")))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(RepositoryError::from)?
        .ok_or(rule(CUSTOMER_NOT_FOUND))
}

fn charges_of(ctx: &Context, debtor: Debtor, row: &ItemRow, today: NaiveDate) -> Option<Charges> {
    let rules = ctx.pack.late_payment()?;
    let first = row.first_sent.map(|sent| FirstReminder {
        sent,
        letter: row.first_letter,
    });
    let item = interest::Item {
        due_date: row.due_date,
        open_amount: &row.open_amount,
        first,
        invoiced: row.invoiced(),
    };
    Some(interest::charges(
        rules,
        debtor,
        &item,
        today,
        ctx.settings.consumer_damages_clause,
    ))
}

/// The level the next letter goes with, and whether it is due: the
/// highest step due (a level, or the last level again), else the last
/// level sent, else the first.
fn letter_level<'a>(
    ctx: &'a Context,
    rows: &[ItemRow],
    today: NaiveDate,
) -> Option<(&'a Level, bool)> {
    let sorted_levels = sorted(&ctx.levels);
    let due = rows
        .iter()
        .filter_map(|r| {
            levels::due_level(&sorted_levels, &r.state(), today, &ctx.settings.tolerance)
        })
        .max_by_key(|s| (s.level.days, s.level.sequence));
    if let Some(step) = due {
        return Some((step.level, true));
    }
    rows.iter()
        .filter_map(|r| levels::current_level(&sorted_levels, &r.state()))
        .max_by_key(|l| (l.days, l.sequence))
        .or(sorted_levels.first().copied())
        .map(|l| (l, false))
}

pub async fn history(conn: &mut PgConnection, customer: Uuid) -> R<Vec<HistoryEntry>> {
    #[derive(FromRow)]
    struct Row {
        at: chrono::DateTime<chrono::Utc>,
        kind: String,
        what: String,
        level_sequence: Option<i32>,
        level_name: Option<String>,
        by: Option<String>,
        communication_id: Option<Uuid>,
        email_to: Option<String>,
        total_open: Option<BigDecimal>,
        status: Option<String>,
        detail: Value,
    }
    let user_name =
        "nullif(trim(coalesce(u.first_name, '') || ' ' || coalesce(u.last_name, '')), '')";
    let rows = sqlx::query_as::<_, Row>(AssertSqlSafe(format!(
        "SELECT c.sent_at AS at, 'communication' AS kind, c.channel AS what,
             c.level_sequence, c.level_name, coalesce({user_name}, u.email) AS by,
             c.id AS communication_id, c.email_to, c.total_open, c.status,
             jsonb_build_object('items', (SELECT count(*) FROM followup_lines l WHERE l.communication_id = c.id),
                                'charges', c.total_charges::TEXT) AS detail
         FROM followup_communications c LEFT JOIN users u ON u.id = c.sent_by_id
         WHERE c.customer_id = $1
         UNION ALL
         SELECT e.at, 'event', e.event, NULL, NULL, coalesce({user_name}, u.email), NULL, NULL, NULL,
             NULL, e.detail
         FROM followup_events e LEFT JOIN users u ON u.id = e.actor_user_id
         WHERE e.customer_id = $1
         ORDER BY 1 DESC"
    )))
    .bind(customer)
    .fetch_all(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    Ok(rows
        .into_iter()
        .map(|r| HistoryEntry {
            at: r.at,
            kind: r.kind,
            what: r.what,
            level_sequence: r.level_sequence,
            level_name: r.level_name,
            by: r.by,
            communication_id: r.communication_id,
            email_to: r.email_to,
            total_open: r.total_open.map(|t| {
                t.with_scale_round(2, bigdecimal::RoundingMode::HalfUp)
                    .to_string()
            }),
            status: r.status,
            detail: r.detail,
        })
        .collect())
}

/// The follow-up of one customer: his items, their levels and charges,
/// his credits, the level of the next letter and the history.
pub async fn customer(conn: &mut PgConnection, id: Uuid, today: NaiveDate) -> R<CustomerDetail> {
    let ctx = context(conn).await?;
    let customer = customer_row(conn, id).await?;
    let rows = items(conn, Some(id)).await?;
    let credits = credits(conn, today, Some(id))
        .await?
        .remove(&id)
        .unwrap_or_default();
    let summary = summarize(&ctx, &customer, &rows, &credits, today);
    let debtor = debtor(&customer);
    let sorted_levels = sorted(&ctx.levels);
    let items = rows
        .iter()
        .map(|r| {
            let state = r.state();
            let due = levels::due_level(&sorted_levels, &state, today, &ctx.settings.tolerance);
            FollowupItem {
                target: r.target.clone(),
                id: r.id,
                number: r.number.clone(),
                date: r.date,
                due_date: r.due_date,
                days_overdue: (today - r.due_date).num_days().max(0),
                amount: r.amount.clone(),
                open_amount: r.open_amount.clone(),
                reference: r.reference.clone(),
                blocked: r.blocked,
                block_note: r.block_note.clone(),
                level: levels::current_sequence(&sorted_levels, &state),
                level_due: due.map(|s| s.level.sequence),
                repeat: due.is_some_and(|s| s.repeat),
                next_date: levels::next_date(&sorted_levels, &state),
                charges: charges_of(&ctx, debtor, r, today),
            }
        })
        .collect();
    let letter = letter_level(&ctx, &rows, today);
    Ok(CustomerDetail {
        summary,
        debtor: match debtor {
            Debtor::Enterprise => "enterprise",
            Debtor::Consumer => "consumer",
        }
        .into(),
        items,
        credits,
        letter_level: letter.map(|(l, _)| l.sequence),
        letter_with_charges: letter.is_some_and(|(l, _)| l.add_interest)
            && ctx.pack.late_payment().is_some(),
        levels: ctx.levels.clone(),
        history: history(conn, id).await?,
    })
}

// -------------------------------------------------------------- sending

/// How a follow-up goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Email,
    Letter,
}

impl Channel {
    fn key(self) -> &'static str {
        match self {
            Channel::Email => "email",
            Channel::Letter => "letter",
        }
    }
}

/// Who sends: a user (whatever the levels say, see docs/followup.md) or
/// the automatic follow-up (only what is due and allowed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Manual,
    Automatic,
}

/// Why the automatic follow-up skips a customer that has a level due
/// (noted once a day in his history).
pub const SKIP_NO_EMAIL: &str = "no_email";
pub const SKIP_CREDIT: &str = "credit";

/// A follow-up recorded and committed as `sending` (an e-mail) or `sent`
/// (a letter); the e-mail goes out after the commit.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub communication_id: Uuid,
    pub letter: Letter,
    pub email_to: Option<String>,
    /// The customer's language (`nl`, `fr`, `en`, `hu`).
    pub language: String,
    /// A level was reached (else a repeat of the last one).
    pub advanced: bool,
}

/// What preparing a follow-up came to.
#[derive(Clone, Debug)]
pub enum Outcome {
    Ready(Box<Prepared>),
    /// Automatic: a level is due but the customer is skipped (the reason).
    Skipped(&'static str),
    /// Automatic: nothing to send.
    Nothing,
}

/// One follow-up at a time per company: two users or the job never send
/// the same level twice. Only held while recording, never while mailing.
pub async fn lock(conn: &mut PgConnection) -> R<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia_followup'))")
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    Ok(())
}

/// A line of a letter to record.
struct LineDraft {
    target: String,
    id: Uuid,
    level: (Uuid, i32),
    advanced: bool,
    due_date: NaiveDate,
    open_amount: BigDecimal,
    interest: BigDecimal,
    indemnity: BigDecimal,
}

/// A letter not recorded yet.
struct Draft {
    letter: Letter,
    level: Level,
    email_to: Option<String>,
    language: String,
    lines: Vec<LineDraft>,
}

enum Built {
    Draft(Box<Draft>),
    Skipped(&'static str),
    Nothing,
}

/// Builds the follow-up letter of a customer without recording it: all
/// his overdue items (not blocked, not below the tolerance), each going
/// to its next level when that is due, and his credits. Reads only.
async fn build(
    conn: &mut PgConnection,
    customer_id: Uuid,
    channel: Channel,
    email_to: Option<String>,
    today: NaiveDate,
    mode: Mode,
) -> R<Built> {
    let ctx = context(conn).await?;
    let automatic = mode == Mode::Automatic;
    if automatic && !ctx.settings.automatic {
        return Ok(Built::Nothing);
    }
    let customer = customer_row(conn, customer_id).await?;
    if automatic && (customer.excluded || customer.postponed_until.is_some_and(|p| p > today)) {
        return Ok(Built::Nothing);
    }
    let rows = items(conn, Some(customer_id)).await?;
    let tolerance = &ctx.settings.tolerance;
    let overdue: Vec<&ItemRow> = rows
        .iter()
        .filter(|r| r.due_date < today && !r.blocked && &r.open_amount >= tolerance)
        .collect();
    if overdue.is_empty() {
        return if automatic {
            Ok(Built::Nothing)
        } else {
            Err(rule(NOTHING_OVERDUE))
        };
    }
    let Some((level, due)) = letter_level(&ctx, &rows, today) else {
        return if automatic {
            Ok(Built::Nothing)
        } else {
            Err(rule(NOTHING_OVERDUE))
        };
    };
    if automatic && !(due && level.automatic && level.send_email) {
        return Ok(Built::Nothing);
    }
    let credits = credits(conn, today, Some(customer_id))
        .await?
        .remove(&customer_id)
        .unwrap_or_default();
    if automatic {
        // Never twice by itself: not after a failure today (tomorrow
        // again), never while an e-mail is still `sending`.
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM followup_communications
                 WHERE customer_id = $1 AND (status = 'sending' OR (status = 'failed' AND sent_on = $2)))",
        )
        .bind(customer_id)
        .bind(today)
        .fetch_one(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
        if blocked {
            return Ok(Built::Nothing);
        }
        if !credits.is_empty() {
            return Ok(Built::Skipped(SKIP_CREDIT));
        }
        if customer
            .email
            .as_deref()
            .is_none_or(|e| e.trim().is_empty())
        {
            return Ok(Built::Skipped(SKIP_NO_EMAIL));
        }
    }
    let level = level.clone();
    let lang = customer
        .language
        .clone()
        .filter(|l| ["nl", "fr", "en", "hu"].contains(&l.as_str()))
        .unwrap_or_else(|| ctx.language.clone());
    let debtor = debtor(&customer);
    let rules = ctx.pack.late_payment();
    let with_charges = level.add_interest && rules.is_some();
    let sorted_levels = sorted(&ctx.levels);
    let mut letter_items = Vec::new();
    let mut lines = Vec::new();
    let mut rate_missing_from = None;
    for row in &overdue {
        let charges = if with_charges {
            charges_of(&ctx, debtor, row, today)
        } else {
            None
        };
        let (interest, indemnity, from, rates) = match &charges {
            Some(c) => {
                if c.rate_missing_from.is_some() {
                    rate_missing_from = c.rate_missing_from;
                }
                (
                    c.interest.clone(),
                    c.indemnity.clone(),
                    c.interest_from,
                    c.rates.clone(),
                )
            }
            None => (BigDecimal::zero(), BigDecimal::zero(), None, Vec::new()),
        };
        let state = row.state();
        let step = levels::due_level(&sorted_levels, &state, today, tolerance);
        let line_level = match step {
            Some(step) => step.level,
            None => levels::current_level(&sorted_levels, &state).unwrap_or(&level),
        };
        lines.push(LineDraft {
            target: row.target.clone(),
            id: row.id,
            level: (line_level.id, line_level.days),
            advanced: step.is_some_and(|s| !s.repeat),
            due_date: row.due_date,
            open_amount: row.open_amount.clone(),
            interest: interest.clone(),
            indemnity: indemnity.clone(),
        });
        letter_items.push(LetterItem {
            number: row.number.clone(),
            date: row.date,
            due_date: row.due_date,
            days: (today - row.due_date).num_days(),
            amount: row.amount.clone(),
            open_amount: row.open_amount.clone(),
            reference: row.reference.clone(),
            interest,
            indemnity,
            interest_from: from,
            rates,
        });
    }
    let total_open: BigDecimal = letter_items.iter().map(|i| &i.open_amount).sum();
    let total_interest: BigDecimal = letter_items.iter().map(|i| &i.interest).sum();
    let total_indemnity: BigDecimal = letter_items.iter().map(|i| &i.indemnity).sum();
    // A consumer is told what may follow the waiting period (book XIX),
    // as long as nothing is charged yet.
    let consumer_notice = match (debtor, rules) {
        (Debtor::Consumer, Some(rules))
            if ctx.settings.consumer_damages_clause
                && total_interest.is_zero()
                && total_indemnity.is_zero() =>
        {
            interest::consumer_notice(rules, &total_open, today).map(|(lump_sum, rate, days)| {
                ConsumerNotice {
                    lump_sum,
                    rate,
                    days,
                }
            })
        }
        _ => None,
    };
    let invoicing = settings_on(conn).await?;
    let seller = seller_copy(conn, &invoicing).await?;
    let facts = customer_facts(conn, customer_id)
        .await?
        .ok_or(rule(CUSTOMER_NOT_FOUND))?;
    let customer_value = customer_copy(conn, &facts, &lang).await?;
    let total_credits = credit_total(&credits);
    let letter = Letter {
        level_sequence: level.sequence,
        level_name: level.name(&lang),
        text: level.text(&lang),
        language: lang.clone(),
        date: today,
        seller,
        customer: customer_value,
        items: letter_items,
        with_charges,
        total_open,
        total_interest,
        total_indemnity,
        consumer_notice,
        rate_missing_from,
        credits,
        total_credits,
    };
    let email_to = match channel {
        Channel::Email => Some(
            email_to
                .map(|e| e.trim().to_string())
                .filter(|e| !e.is_empty())
                .or(customer.email.clone().filter(|e| !e.trim().is_empty()))
                .ok_or(E::Fields(
                    json!({ "to": obvia::tenant::sales::lines::REQUIRED }),
                ))?,
        ),
        Channel::Letter => None,
    };
    if let Some(to) = &email_to
        && to.parse::<lettre::Address>().is_err()
    {
        return Err(E::Fields(
            json!({ "to": obvia::tenant::sales::document::EMAIL_INVALID }),
        ));
    }
    Ok(Built::Draft(Box::new(Draft {
        letter,
        level,
        email_to,
        language: lang,
        lines,
    })))
}

/// The letter of a customer as it would be sent now (the preview): no
/// lock, nothing recorded.
pub async fn preview(conn: &mut PgConnection, customer_id: Uuid, today: NaiveDate) -> R<Letter> {
    match build(
        conn,
        customer_id,
        Channel::Letter,
        None,
        today,
        Mode::Manual,
    )
    .await?
    {
        Built::Draft(draft) => Ok(draft.letter),
        Built::Skipped(_) | Built::Nothing => Err(rule(NOTHING_OVERDUE)),
    }
}

/// Records the follow-up of a customer under the lock: the letter and its
/// lines, as `sending` for an e-mail (the caller commits, sends, then
/// calls [`mark`]) or `sent` for a letter.
pub async fn prepare(
    conn: &mut PgConnection,
    customer_id: Uuid,
    channel: Channel,
    email_to: Option<String>,
    actor: Actor,
    today: NaiveDate,
    mode: Mode,
) -> R<Outcome> {
    lock(conn).await?;
    let draft = match build(conn, customer_id, channel, email_to, today, mode).await? {
        Built::Draft(draft) => draft,
        Built::Skipped(reason) => return Ok(Outcome::Skipped(reason)),
        Built::Nothing => return Ok(Outcome::Nothing),
    };
    let Draft {
        letter,
        level,
        email_to,
        language,
        lines,
    } = *draft;
    let payload = serde_json::to_value(&letter).map_err(|e| E::Internal(e.to_string()))?;
    let status = match channel {
        Channel::Email => "sending",
        Channel::Letter => "sent",
    };
    let communication_id: Uuid = sqlx::query_scalar(
        "INSERT INTO followup_communications (customer_id, level_id, level_sequence, level_days,
             level_name, channel, email_to, language, actor_kind, sent_by_id, sent_on, total_open,
             total_charges, payload, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) RETURNING id",
    )
    .bind(customer_id)
    .bind(level.id)
    .bind(level.sequence)
    .bind(level.days)
    .bind(level.name(&language).chars().take(255).collect::<String>())
    .bind(channel.key())
    .bind(&email_to)
    .bind(&language)
    .bind(actor.kind())
    .bind(actor.user())
    .bind(today)
    .bind(&letter.total_open)
    .bind(&letter.total_interest + &letter.total_indemnity)
    .bind(&payload)
    .bind(status)
    .fetch_one(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    let advanced = lines.iter().any(|l| l.advanced);
    for line in lines {
        let (invoice, opening) = if line.target == "invoice" {
            (Some(line.id), None)
        } else {
            (None, Some(line.id))
        };
        sqlx::query(
            "INSERT INTO followup_lines (communication_id, invoice_id, opening_item_id,
                 level_id, level_days, advanced, due_date, open_amount, interest, indemnity)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(communication_id)
        .bind(invoice)
        .bind(opening)
        .bind(line.level.0)
        .bind(line.level.1)
        .bind(line.advanced)
        .bind(line.due_date)
        .bind(&line.open_amount)
        .bind(&line.interest)
        .bind(&line.indemnity)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            let e = RepositoryError::from(e);
            if e.is_unique_violation() {
                E::Conflict(ALREADY_SENT)
            } else {
                E::Repository(e)
            }
        })?;
    }
    Ok(Outcome::Ready(Box::new(Prepared {
        communication_id,
        letter,
        email_to,
        language,
        advanced,
    })))
}

/// The outcome of an e-mail recorded as `sending`: `sent`, or `failed`
/// (its lines are voided: the level does not count and can be sent
/// again).
pub async fn mark(conn: &mut PgConnection, communication: Uuid, sent: bool) -> R<()> {
    sqlx::query(
        "UPDATE followup_communications SET status = $2, status_at = now()
         WHERE id = $1 AND status = 'sending'",
    )
    .bind(communication)
    .bind(if sent { "sent" } else { "failed" })
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    if !sent {
        sqlx::query("UPDATE followup_lines SET void = true WHERE communication_id = $1")
            .bind(communication)
            .execute(&mut *conn)
            .await
            .map_err(RepositoryError::from)?;
    }
    Ok(())
}

/// The letter of a follow-up as it was sent; the customer it belongs to.
pub async fn communication(conn: &mut PgConnection, id: Uuid) -> R<(Letter, Uuid)> {
    let (payload, customer): (Value, Uuid) =
        sqlx::query_as("SELECT payload, customer_id FROM followup_communications WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(RepositoryError::from)?
            .ok_or(rule(ITEM_NOT_FOUND))?;
    let letter = serde_json::from_value(payload).map_err(|e| E::Internal(e.to_string()))?;
    Ok((letter, customer))
}

// --------------------------------------------------- customer and items

async fn partner_row(conn: &mut PgConnection, customer: Uuid) -> R<()> {
    customer_row(conn, customer).await?;
    sqlx::query(
        "INSERT INTO followup_partners (customer_id) VALUES ($1) ON CONFLICT (customer_id) DO NOTHING",
    )
    .bind(customer)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    Ok(())
}

/// "Do it later": the next reminder not before `until` (none: now).
pub async fn postpone(
    conn: &mut PgConnection,
    customer: Uuid,
    until: Option<NaiveDate>,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    if until.is_some_and(|u| u < today) {
        return Err(E::Fields(json!({ "until": DATE_IN_PAST })));
    }
    partner_row(conn, customer).await?;
    sqlx::query(
        "UPDATE followup_partners SET postponed_until = $2, updated_by_id = $3, updated_at = now()
         WHERE customer_id = $1",
    )
    .bind(customer)
    .bind(until)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    event(
        conn,
        Actor::User(sub),
        Some(customer),
        "postponed",
        json!({ "until": until }),
    )
    .await
}

/// Excludes a customer from the follow-up, or takes him in again.
pub async fn exclude(
    conn: &mut PgConnection,
    customer: Uuid,
    excluded: bool,
    note: Option<String>,
    sub: Uuid,
) -> R<()> {
    partner_row(conn, customer).await?;
    sqlx::query(
        "UPDATE followup_partners SET excluded = $2, note = coalesce($3, note),
             updated_by_id = $4, updated_at = now()
         WHERE customer_id = $1",
    )
    .bind(customer)
    .bind(excluded)
    .bind(
        note.clone()
            .map(|n| n.chars().take(2000).collect::<String>()),
    )
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    event(
        conn,
        Actor::User(sub),
        Some(customer),
        if excluded { "excluded" } else { "included" },
        json!({ "note": note }),
    )
    .await
}

/// The note on a customer's follow-up (e.g. a payment promise).
pub async fn set_note(conn: &mut PgConnection, customer: Uuid, note: String, sub: Uuid) -> R<()> {
    partner_row(conn, customer).await?;
    let note: String = note.chars().take(2000).collect();
    sqlx::query(
        "UPDATE followup_partners SET note = $2, updated_by_id = $3, updated_at = now()
         WHERE customer_id = $1",
    )
    .bind(customer)
    .bind(&note)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    event(
        conn,
        Actor::User(sub),
        Some(customer),
        "note_changed",
        json!({ "note": note }),
    )
    .await
}

/// Blocks an item (disputed) or releases it.
pub async fn block(
    conn: &mut PgConnection,
    target: &str,
    id: Uuid,
    blocked: bool,
    note: String,
    sub: Uuid,
) -> R<()> {
    let customer: Option<(Uuid, String)> = match target {
        "invoice" => sqlx::query_as(
            "SELECT customer_id, year || '/' || lpad(number::TEXT, greatest(5, length(number::TEXT)), '0')
             FROM invoices WHERE id = $1 AND status = 'final' AND kind = 'invoice'",
        ),
        "opening_item" => sqlx::query_as(
            "SELECT customer_id, document_number FROM opening_items WHERE id = $1 AND incoming",
        ),
        _ => return Err(E::Fields(json!({ "target": ITEM_NOT_FOUND }))),
    }
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    let Some((customer, number)) = customer else {
        return Err(rule(ITEM_NOT_FOUND));
    };
    let column = if target == "invoice" {
        "invoice_id"
    } else {
        "opening_item_id"
    };
    if blocked {
        sqlx::query(AssertSqlSafe(format!(
            "INSERT INTO followup_blocked ({column}, note, blocked_by_id) VALUES ($1, $2, $3)
             ON CONFLICT ({column}) DO UPDATE SET note = EXCLUDED.note"
        )))
        .bind(id)
        .bind(note.chars().take(2000).collect::<String>())
        .bind(sub)
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    } else {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM followup_blocked WHERE {column} = $1"
        )))
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    }
    event(
        conn,
        Actor::User(sub),
        Some(customer),
        if blocked { "blocked" } else { "unblocked" },
        json!({ "target": target, "id": id, "number": number, "note": note }),
    )
    .await
}

/// The interest and indemnity of an overdue item today, for an interest
/// invoice.
#[derive(Clone, Debug)]
pub struct ItemCharges {
    pub target: String,
    pub id: Uuid,
    pub number: String,
    pub charges: Charges,
}

/// The interest and indemnity of a customer's overdue items today, less
/// what earlier interest invoices charged.
pub async fn charges_now(
    conn: &mut PgConnection,
    customer: Uuid,
    today: NaiveDate,
) -> R<Vec<ItemCharges>> {
    let ctx = context(conn).await?;
    let row = customer_row(conn, customer).await?;
    let debtor = debtor(&row);
    let rows = items(conn, Some(customer)).await?;
    Ok(rows
        .iter()
        .filter(|r| r.due_date < today && !r.blocked)
        .filter_map(|r| {
            charges_of(&ctx, debtor, r, today).map(|charges| ItemCharges {
                target: r.target.clone(),
                id: r.id,
                number: r.number.clone(),
                charges,
            })
        })
        .filter(|c| !c.charges.total().is_zero())
        .collect())
}

/// Records what an interest invoice charged per item: the interest up to
/// `today` (or the day before a missing rate) and the indemnity.
pub async fn record_interest_invoice(
    conn: &mut PgConnection,
    interest_invoice: Uuid,
    charges: &[ItemCharges],
    today: NaiveDate,
) -> R<()> {
    for c in charges {
        let (invoice, opening) = if c.target == "invoice" {
            (Some(c.id), None)
        } else {
            (None, Some(c.id))
        };
        let until = c
            .charges
            .rate_missing_from
            .and_then(|d| d.pred_opt())
            .unwrap_or(today);
        let until = c
            .charges
            .invoiced_until
            .map_or(until, |before| before.max(until));
        sqlx::query(
            "INSERT INTO followup_interest_lines (interest_invoice_id, invoice_id, opening_item_id,
                 interest_from, interest_until, interest, indemnity)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(interest_invoice)
        .bind(invoice)
        .bind(opening)
        .bind(c.charges.interest_from)
        .bind(until)
        .bind(&c.charges.interest)
        .bind(&c.charges.indemnity)
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    }
    Ok(())
}

/// The customers the automatic follow-up may send to today: a level due
/// that is automatic and sent by e-mail. Checked again under the lock
/// when sending ([`prepare`] with [`Mode::Automatic`]).
pub async fn automatic_candidates(conn: &mut PgConnection, today: NaiveDate) -> R<Vec<Uuid>> {
    let ctx = context(conn).await?;
    if !ctx.settings.automatic {
        return Ok(Vec::new());
    }
    let list = overview(conn, today, Some("action")).await?;
    Ok(list
        .into_iter()
        .filter(|c| {
            c.level_due
                .and_then(|seq| ctx.levels.iter().find(|l| l.sequence == seq))
                .is_some_and(|l| l.automatic && l.send_email)
        })
        .map(|c| c.customer_id)
        .collect())
}
