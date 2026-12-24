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

//! Which follow-up level is due, without the database.
//!
//! The rule is that of OCA `account_credit_control` (AGPL-3.0),
//! `credit.control.policy.level._get_level_move_lines`: an overdue item
//! gets only the level right after the last one it was sent (never skips
//! a level), once its due date plus the level's days has passed. As in
//! Odoo (the "next reminder" date moves by the difference of the delays),
//! a later level also waits that difference after the previous reminder,
//! so a reminder sent late does not bring the next one at once. Items with
//! an open amount below the tolerance get no reminder (OCA
//! `credit_control_tolerance`). After the last level the reminder is
//! repeated with that level every [`REPEAT_DAYS`] days, as Odoo does. The
//! history keeps a level by its id and its days, so adding, removing or
//! reordering levels does not move what was sent.

use bigdecimal::BigDecimal;
use chrono::{Days, NaiveDate};
use serde::Serialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

/// A follow-up level (Odoo: follow-up action; OCA: policy level).
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Level {
    pub id: Uuid,
    /// 1, 2, 3: the order of the levels.
    pub sequence: i32,
    /// Days after the due date.
    pub days: i32,
    pub send_email: bool,
    pub print_letter: bool,
    /// Sent by the automatic follow-up (when it is on).
    pub automatic: bool,
    /// Late-payment interest and indemnity on the letter, when the law
    /// of the country allows them.
    pub add_interest: bool,
    /// The name per language (`nl`, `fr`, `en`, `hu`).
    #[schema(value_type = Object)]
    pub names: Value,
    /// The text of the letter per language.
    #[schema(value_type = Object)]
    pub texts: Value,
}

impl Level {
    /// The name in `lang`, else in Dutch, English, or any.
    pub fn name(&self, lang: &str) -> String {
        text_in(&self.names, lang)
    }
    pub fn text(&self, lang: &str) -> String {
        text_in(&self.texts, lang)
    }
}

/// A text of a language map, falling back on another language.
pub fn text_in(map: &Value, lang: &str) -> String {
    for key in [lang, "nl", "en", "fr", "hu"] {
        if let Some(text) = map.get(key).and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            return text.to_string();
        }
    }
    String::new()
}

/// After the last level the reminder is repeated with that level this
/// many days after the previous reminder (Odoo: no next follow-up action,
/// the next reminder date is set 14 days later).
pub const REPEAT_DAYS: i32 = 14;

/// Where an item stands in the follow-up.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemState {
    pub due_date: NaiveDate,
    pub open_amount: BigDecimal,
    /// The last level it reached: the level's id and its days when it was
    /// sent (the level may have changed or gone since); none: no level.
    pub level: Option<(Uuid, i32)>,
    /// When that level was reached.
    pub last_sent: Option<NaiveDate>,
    /// The last reminder of the item, a repeat included.
    pub last_reminder: Option<NaiveDate>,
    /// Disputed or blocked: never in a reminder.
    pub blocked: bool,
}

/// The levels by sequence (their days rise with it).
pub fn sorted(levels: &[Level]) -> Vec<&Level> {
    let mut sorted: Vec<&Level> = levels.iter().collect();
    sorted.sort_by_key(|l| (l.sequence, l.days));
    sorted
}

fn plus(date: NaiveDate, days: i64) -> NaiveDate {
    if days >= 0 {
        date.checked_add_days(Days::new(days.unsigned_abs()))
            .unwrap_or(date)
    } else {
        date.checked_sub_days(Days::new(days.unsigned_abs()))
            .unwrap_or(date)
    }
}

/// The days of the item's last level: those of the level today when it
/// still exists, else those it had when it was sent.
fn current_days(levels: &[&Level], item: &ItemState) -> Option<i32> {
    let (id, days) = item.level?;
    Some(
        levels
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.days)
            .unwrap_or(days),
    )
}

/// The item's last level as it is today: the same level (by id), else
/// the last level with at most its days.
pub fn current_level<'a>(levels: &[&'a Level], item: &ItemState) -> Option<&'a Level> {
    let (id, days) = item.level?;
    levels
        .iter()
        .copied()
        .find(|l| l.id == id)
        .or_else(|| levels.iter().copied().rev().find(|l| l.days <= days))
}

/// The sequence of the item's last level today (0: none).
pub fn current_sequence(levels: &[&Level], item: &ItemState) -> i32 {
    current_level(levels, item).map(|l| l.sequence).unwrap_or(0)
}

/// The next step of an item: a level, or the repeat of the last one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step<'a> {
    pub level: &'a Level,
    /// The last level again (there is no further level).
    pub repeat: bool,
}

/// The level after the item's last one: the first with more days (never
/// the same level); after the last level, that level again.
pub fn next_level<'a>(levels: &[&'a Level], item: &ItemState) -> Option<Step<'a>> {
    let Some(days) = current_days(levels, item) else {
        return levels.first().map(|level| Step {
            level,
            repeat: false,
        });
    };
    let id = item.level.map(|(id, _)| id);
    if let Some(level) = levels
        .iter()
        .copied()
        .find(|l| l.days > days && Some(l.id) != id)
    {
        return Some(Step {
            level,
            repeat: false,
        });
    }
    current_level(levels, item)
        .or(levels.last().copied())
        .map(|level| Step {
            level,
            repeat: true,
        })
}

/// The date the next step of the item is due (whether or not that is
/// today); `None`: no level at all.
pub fn next_date(levels: &[&Level], item: &ItemState) -> Option<NaiveDate> {
    let next = next_level(levels, item)?;
    if next.repeat {
        let last = item.last_reminder.or(item.last_sent)?;
        return Some(plus(last, i64::from(REPEAT_DAYS)));
    }
    let by_due_date = plus(item.due_date, i64::from(next.level.days));
    Some(match (item.last_sent, current_days(levels, item)) {
        (Some(sent), Some(current)) => {
            by_due_date.max(plus(sent, i64::from(next.level.days - current).max(0)))
        }
        _ => by_due_date,
    })
}

/// The step due for the item on `today`: the next level (or the repeat of
/// the last) once its date has passed, for an overdue item that is not
/// blocked and not below the tolerance.
pub fn due_level<'a>(
    levels: &[&'a Level],
    item: &ItemState,
    today: NaiveDate,
    tolerance: &BigDecimal,
) -> Option<Step<'a>> {
    if item.blocked || item.due_date >= today || &item.open_amount < tolerance {
        return None;
    }
    let date = next_date(levels, item)?;
    (date <= today).then(|| next_level(levels, item)).flatten()
}

/// The status of a customer in the follow-up (Odoo: "In need of action",
/// "With overdue invoices", "No action needed"; excluded customers apart).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Action,
    Overdue,
    None,
    Excluded,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Action => "action",
            Status::Overdue => "overdue",
            Status::None => "none",
            Status::Excluded => "excluded",
        }
    }
}

/// What the follow-up of a customer comes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub status: Status,
    /// The highest level sent of his items, by its sequence today (0: none).
    pub level: i32,
    /// The highest level due today: the level of the next reminder.
    pub level_due: Option<i32>,
    /// The next reminder date: today when one is due (unless postponed),
    /// else when the next level falls due; the postponed date when later.
    pub next_reminder: Option<NaiveDate>,
}

/// The customer's follow-up from his items, his postponed date (Odoo "Do
/// it later") and whether he is excluded.
pub fn summary(
    levels: &[&Level],
    items: &[ItemState],
    today: NaiveDate,
    tolerance: &BigDecimal,
    postponed: Option<NaiveDate>,
    excluded: bool,
) -> Summary {
    let level = items
        .iter()
        .map(|i| current_sequence(levels, i))
        .max()
        .unwrap_or(0);
    let level_due = items
        .iter()
        .filter_map(|i| due_level(levels, i, today, tolerance))
        .map(|s| s.level.sequence)
        .max();
    let overdue = items
        .iter()
        .any(|i| !i.blocked && i.due_date < today && &i.open_amount >= tolerance);
    let next = if level_due.is_some() {
        Some(today)
    } else {
        items
            .iter()
            .filter(|i| !i.blocked && &i.open_amount >= tolerance)
            .filter_map(|i| next_date(levels, i))
            .min()
    };
    let next_reminder = match (next, postponed) {
        (Some(next), Some(later)) => Some(next.max(later)),
        (next, _) => next,
    };
    let snoozed = postponed.is_some_and(|p| p > today);
    let status = if excluded {
        Status::Excluded
    } else if level_due.is_some() && !snoozed {
        Status::Action
    } else if overdue {
        Status::Overdue
    } else {
        Status::None
    };
    Summary {
        status,
        level,
        level_due,
        next_reminder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn money(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    /// OCA's "3 time policy": 10 days net, 30 days, 10 days after the
    /// previous reminder (here: 40 days).
    fn three_times() -> Vec<Level> {
        [(1, 10), (2, 30), (3, 40)]
            .into_iter()
            .map(|(sequence, days)| Level {
                id: Uuid::from_u128(sequence as u128),
                sequence,
                days,
                send_email: true,
                print_letter: sequence == 3,
                automatic: false,
                add_interest: sequence == 3,
                names: json!({"en": format!("Level {sequence}")}),
                texts: json!({}),
            })
            .collect()
    }

    /// An item that reached level `level` (by sequence of [`three_times`]).
    fn item(due: &str, level: i32, last_sent: Option<&str>) -> ItemState {
        let days = [0, 10, 30, 40];
        ItemState {
            due_date: d(due),
            open_amount: money("500"),
            level: (level > 0).then(|| (Uuid::from_u128(level as u128), days[level as usize])),
            last_sent: last_sent.map(d),
            last_reminder: last_sent.map(d),
            blocked: false,
        }
    }

    fn reached(state: &mut ItemState, step: Step, on: &str) {
        if !step.repeat {
            state.level = Some((step.level.id, step.level.days));
            state.last_sent = Some(d(on));
        }
        state.last_reminder = Some(d(on));
    }

    /// OCA `test_multi_credit_control_run`: three runs months apart give
    /// the three levels one after the other, never two at once.
    #[test]
    fn levels_come_one_after_the_other() {
        let levels = three_times();
        let levels = sorted(&levels);
        let tol = money("0.10");
        let mut state = item("2025-04-24", 0, None);
        // A year late: still the first level first.
        for (run, expected) in [("2025-10-24", 1), ("2026-02-24", 2), ("2026-04-24", 3)] {
            let step = due_level(&levels, &state, d(run), &tol).unwrap();
            assert_eq!(
                (step.level.sequence, step.repeat),
                (expected, false),
                "{run}"
            );
            reached(&mut state, step, run);
        }
        // After the last level: that level again, 14 days after the last
        // reminder (Odoo).
        assert_eq!(next_date(&levels, &state), Some(d("2026-05-08")));
        assert_eq!(due_level(&levels, &state, d("2026-05-07"), &tol), None);
        let step = due_level(&levels, &state, d("2026-05-08"), &tol).unwrap();
        assert_eq!((step.level.sequence, step.repeat), (3, true));
        reached(&mut state, step, "2026-05-08");
        assert_eq!(next_date(&levels, &state), Some(d("2026-05-22")));
    }

    /// The history keeps the level by id and days: a level put in front
    /// after a level-1 reminder does not shift it.
    #[test]
    fn a_new_first_level_does_not_move_the_history() {
        let mut levels = three_times();
        let tol = money("0.10");
        let sent = item("2026-01-01", 1, Some("2026-01-11"));
        // A new first level of 5 days; the others move one place down.
        for level in &mut levels {
            level.sequence += 1;
        }
        let mut first = levels[0].clone();
        first.id = Uuid::from_u128(99);
        first.sequence = 1;
        first.days = 5;
        levels.push(first);
        let levels = sorted(&levels);
        assert_eq!(current_sequence(&levels, &sent), 2);
        let step = due_level(&levels, &sent, d("2026-02-01"), &tol).unwrap();
        assert_eq!(step.level.id, Uuid::from_u128(2));
        assert_eq!(step.level.sequence, 3);
        // The level sent is removed: the history keeps its days (10), the
        // next is the level after them.
        let without: Vec<&Level> = levels
            .iter()
            .copied()
            .filter(|l| l.id != Uuid::from_u128(1))
            .collect();
        assert_eq!(current_sequence(&without, &sent), 1);
        assert_eq!(
            due_level(&without, &sent, d("2026-02-01"), &tol).map(|s| s.level.id),
            Some(Uuid::from_u128(2))
        );
    }

    #[test]
    fn a_level_waits_for_its_days_and_the_gap_after_the_last_reminder() {
        let levels = three_times();
        let levels = sorted(&levels);
        let tol = money("0.10");
        let fresh = item("2026-01-01", 0, None);
        assert_eq!(due_level(&levels, &fresh, d("2026-01-01"), &tol), None);
        assert_eq!(due_level(&levels, &fresh, d("2026-01-10"), &tol), None);
        assert_eq!(
            due_level(&levels, &fresh, d("2026-01-11"), &tol).map(|s| s.level.sequence),
            Some(1)
        );
        // Level 1 sent late, on day 29: level 2 (30 days) waits 20 days
        // after it, not one day.
        let sent = item("2026-01-01", 1, Some("2026-01-30"));
        assert_eq!(next_date(&levels, &sent), Some(d("2026-02-19")));
        assert_eq!(due_level(&levels, &sent, d("2026-02-18"), &tol), None);
        assert_eq!(
            due_level(&levels, &sent, d("2026-02-19"), &tol).map(|s| s.level.sequence),
            Some(2)
        );
    }

    /// OCA: no line below the tolerance (`credit_control_tolerance`, 0.10).
    #[test]
    fn blocked_items_and_small_amounts_get_no_reminder() {
        let levels = three_times();
        let levels = sorted(&levels);
        let tol = money("0.10");
        let mut small = item("2026-01-01", 0, None);
        small.open_amount = money("0.09");
        assert_eq!(due_level(&levels, &small, d("2026-06-01"), &tol), None);
        let mut blocked = item("2026-01-01", 0, None);
        blocked.blocked = true;
        assert_eq!(due_level(&levels, &blocked, d("2026-06-01"), &tol), None);
    }

    #[test]
    fn the_summary_of_a_customer() {
        let levels = three_times();
        let levels = sorted(&levels);
        let tol = money("0.10");
        let today = d("2026-03-01");
        let items = [
            item("2026-01-01", 1, Some("2026-01-11")),
            item("2026-02-25", 0, None),
        ];
        let s = summary(&levels, &items, today, &tol, None, false);
        assert_eq!(s.status, Status::Action);
        assert_eq!(s.level, 1);
        assert_eq!(s.level_due, Some(2));
        assert_eq!(s.next_reminder, Some(today));
        // Postponed (Do it later): overdue, the reminder on that date.
        let s = summary(&levels, &items, today, &tol, Some(d("2026-03-08")), false);
        assert_eq!(s.status, Status::Overdue);
        assert_eq!(s.next_reminder, Some(d("2026-03-08")));
        // Excluded stays excluded.
        let s = summary(&levels, &items, today, &tol, None, true);
        assert_eq!(s.status, Status::Excluded);
        // Nothing overdue yet: no action, the next date is when level 1
        // falls due.
        let s = summary(
            &levels,
            &[item("2026-03-10", 0, None)],
            today,
            &tol,
            None,
            false,
        );
        assert_eq!(s.status, Status::None);
        assert_eq!(s.next_reminder, Some(d("2026-03-20")));
    }

    #[test]
    fn names_fall_back_on_another_language() {
        let level = &three_times()[0];
        assert_eq!(level.name("fr"), "Level 1");
        assert_eq!(text_in(&json!({"nl": " ", "fr": "Rappel"}), "nl"), "Rappel");
    }
}
