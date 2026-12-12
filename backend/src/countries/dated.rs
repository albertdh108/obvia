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

//! Law as dated data (`countries/README.md`): every legal parameter is an
//! entry with a `key`, a validity period and a source. A law change adds an
//! entry; nothing is edited, so an old document keeps the rule of its date.
//!
//! Lookup rule: for a key and a date, the entry with `valid_from <= date`
//! and (`valid_to` absent or `date <= valid_to`). An entry without
//! `valid_to` ends the day before the next version of its key begins.
//! Versions of a key may not overlap and may not leave a gap.

use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Where a rule comes from: the act and article, a link, a note.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub law: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// One version of a rule; `value` holds the other fields of the entry.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Dated<T> {
    pub key: String,
    pub valid_from: NaiveDate,
    #[serde(default)]
    pub valid_to: Option<NaiveDate>,
    pub source: Source,
    #[serde(flatten)]
    pub value: T,
}

/// The versions of the rules of one list, checked and sorted by key and
/// start date.
#[derive(Clone, Debug)]
pub struct DatedList<T> {
    entries: Vec<Dated<T>>,
}

impl<T> DatedList<T> {
    /// Sort and check the entries; the errors name the key and dates.
    pub fn new(mut entries: Vec<Dated<T>>) -> Result<Self, Vec<String>> {
        entries.sort_by(|a, b| (&a.key, a.valid_from).cmp(&(&b.key, b.valid_from)));
        let errors = check(&entries);
        if errors.is_empty() {
            Ok(Self { entries })
        } else {
            Err(errors)
        }
    }

    /// The version of `key` that applies on `date`.
    pub fn at(&self, key: &str, date: NaiveDate) -> Option<&Dated<T>> {
        let found = self
            .entries
            .iter()
            .rfind(|e| e.key == key && e.valid_from <= date)?;
        match found.valid_to {
            Some(to) if date > to => None,
            _ => Some(found),
        }
    }

    /// The value of `key` on `date`.
    pub fn value_at(&self, key: &str, date: NaiveDate) -> Option<&T> {
        self.at(key, date).map(|e| &e.value)
    }

    /// The version of every key that applies on `date`, by key.
    pub fn on(&self, date: NaiveDate) -> impl Iterator<Item = &Dated<T>> {
        let mut keys: Vec<&str> = self.entries.iter().map(|e| e.key.as_str()).collect();
        keys.dedup();
        keys.into_iter().filter_map(move |key| self.at(key, date))
    }

    /// All versions, by key and start date.
    pub fn entries(&self) -> &[Dated<T>] {
        &self.entries
    }
}

impl<T: DeserializeOwned> DatedList<T> {
    /// A JSON array of entries.
    pub fn parse(json: &str) -> Result<Self, Vec<String>> {
        let entries: Vec<Dated<T>> =
            serde_json::from_str(json).map_err(|e| vec![format!("not a list of entries: {e}")])?;
        Self::new(entries)
    }
}

/// The errors of entries sorted by key and start date.
fn check<T>(entries: &[Dated<T>]) -> Vec<String> {
    let mut errors = Vec::new();
    for e in entries {
        if e.key.trim().is_empty() {
            errors.push(format!("entry from {} has no key", e.valid_from));
        }
        if e.source.law.trim().is_empty() {
            errors.push(format!(
                "{} from {}: source.law is empty",
                e.key, e.valid_from
            ));
        }
        if e.valid_to.is_some_and(|to| to < e.valid_from) {
            errors.push(format!(
                "{} from {}: valid_to before valid_from",
                e.key, e.valid_from
            ));
        }
    }
    for pair in entries.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a.key != b.key {
            continue;
        }
        if a.valid_from == b.valid_from {
            errors.push(format!("{}: two versions from {}", a.key, a.valid_from));
            continue;
        }
        if let Some(to) = a.valid_to {
            if to >= b.valid_from {
                errors.push(format!(
                    "{}: version from {} (to {to}) overlaps the version from {}",
                    a.key, a.valid_from, b.valid_from
                ));
            } else if to.succ_opt() != Some(b.valid_from) {
                errors.push(format!("{}: gap between {to} and {}", a.key, b.valid_from));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::Value;

    #[derive(Clone, Debug, Deserialize, PartialEq)]
    struct Rate {
        rate: String,
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    const RATES: &str = r#"[
        {"key": "standard", "rate": "21", "valid_from": "1996-01-01",
         "source": {"law": "WBTW art. 37"}},
        {"key": "reduced", "rate": "6", "valid_from": "1971-01-01", "valid_to": "2026-12-31",
         "source": {"law": "KB nr. 20, table A", "url": "https://example.org"}},
        {"key": "reduced", "rate": "9", "valid_from": "2027-01-01",
         "source": {"law": "made up for the test"}},
        {"key": "standard", "rate": "19", "valid_from": "1992-04-01",
         "source": {"law": "older rate"}}
    ]"#;

    #[test]
    fn lookup_by_key_and_date() {
        let list: DatedList<Rate> = DatedList::parse(RATES).unwrap();
        let rate = |key, d| list.value_at(key, date(d)).map(|r| r.rate.clone());
        assert_eq!(rate("standard", "1992-03-31"), None);
        assert_eq!(rate("standard", "1992-04-01").as_deref(), Some("19"));
        // The open version ends the day before the next one.
        assert_eq!(rate("standard", "1995-12-31").as_deref(), Some("19"));
        assert_eq!(rate("standard", "1996-01-01").as_deref(), Some("21"));
        assert_eq!(rate("standard", "2100-01-01").as_deref(), Some("21"));
        assert_eq!(rate("reduced", "2026-12-31").as_deref(), Some("6"));
        assert_eq!(rate("reduced", "2027-01-01").as_deref(), Some("9"));
        assert_eq!(rate("unknown", "2027-01-01"), None);
        let found = list.at("reduced", date("2000-01-01")).unwrap();
        assert_eq!(found.source.url.as_deref(), Some("https://example.org"));
    }

    #[test]
    fn a_rule_that_ends_has_no_value_after_its_end() {
        let list: DatedList<Rate> = DatedList::parse(
            r#"[{"key": "old", "rate": "1", "valid_from": "2000-01-01", "valid_to": "2009-12-31",
                 "source": {"law": "x"}}]"#,
        )
        .unwrap();
        assert!(list.at("old", date("2009-12-31")).is_some());
        assert!(list.at("old", date("2010-01-01")).is_none());
    }

    #[test]
    fn overlaps_gaps_and_missing_sources_are_refused() {
        let errors = |json: &str| DatedList::<Value>::parse(json).unwrap_err();
        assert_eq!(
            errors(
                r#"[{"key": "a", "valid_from": "2000-01-01", "valid_to": "2010-06-30", "source": {"law": "x"}},
                    {"key": "a", "valid_from": "2010-01-01", "source": {"law": "y"}}]"#
            ),
            vec!["a: version from 2000-01-01 (to 2010-06-30) overlaps the version from 2010-01-01"]
        );
        assert_eq!(
            errors(
                r#"[{"key": "a", "valid_from": "2000-01-01", "valid_to": "2009-12-30", "source": {"law": "x"}},
                    {"key": "a", "valid_from": "2010-01-01", "source": {"law": "y"}}]"#
            ),
            vec!["a: gap between 2009-12-30 and 2010-01-01"]
        );
        assert_eq!(
            errors(
                r#"[{"key": "a", "valid_from": "2000-01-01", "source": {"law": "x"}},
                    {"key": "a", "valid_from": "2000-01-01", "source": {"law": "y"}}]"#
            ),
            vec!["a: two versions from 2000-01-01"]
        );
        assert_eq!(
            errors(r#"[{"key": "a", "valid_from": "2000-01-01", "source": {"law": " "}}]"#),
            vec!["a from 2000-01-01: source.law is empty"]
        );
        assert_eq!(
            errors(
                r#"[{"key": "a", "valid_from": "2000-01-01", "valid_to": "1999-01-01", "source": {"law": "x"}}]"#
            ),
            vec!["a from 2000-01-01: valid_to before valid_from"]
        );
        // No source at all, or an unknown field in it: not even an entry.
        assert!(
            errors(r#"[{"key": "a", "valid_from": "2000-01-01"}]"#)[0]
                .starts_with("not a list of entries")
        );
        assert!(
            errors(
                r#"[{"key": "a", "valid_from": "2000-01-01", "source": {"law": "x", "lwa": "y"}}]"#
            )[0]
            .starts_with("not a list of entries")
        );
    }
}
