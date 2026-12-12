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

//! Chart of accounts templates: the accounts of a template in the user's
//! language. The templates themselves are in the country packs (`be_mar`,
//! the Belgian minimum chart of accounts MAR/PCMN, in `countries/be/`).

use crate::common::i18n::Lang;
use crate::tenant::accounts::dto::user_input::reference_code;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TemplateAccount {
    pub code: String,
    pub name_nl: String,
    pub name_fr: String,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub level: Option<u32>,
    /// The code in the pack's reference scheme
    /// (`CountryPack::account_reference_scheme`).
    #[serde(default)]
    pub reference_code: Option<String>,
}

/// An account to add from a template.
#[derive(Debug, Clone, PartialEq)]
pub struct NewAccount {
    pub code: String,
    pub name: String,
    pub allows_posting: bool,
    pub reference_code: Option<String>,
}

/// Whether some pack has a template of this name; the company's pack gives
/// its text (`CountryPack::chart_template`).
pub fn template_known(name: &str) -> bool {
    crate::countries::packs()
        .iter()
        .any(|pack| pack.chart_templates().contains(&name))
}

/// The accounts of a template with names in `lang` (French in French,
/// English when the template has it, otherwise Dutch). Only accounts with a
/// numeric code are used. An account allows posting when it is a leaf: no
/// other account of the template has a code that starts with its code.
pub fn accounts_for(template: &[TemplateAccount], lang: Lang) -> Vec<NewAccount> {
    let numeric: Vec<&TemplateAccount> = template
        .iter()
        .filter(|a| !a.code.is_empty() && a.code.chars().all(|c| c.is_ascii_digit()))
        .collect();
    numeric
        .iter()
        .map(|account| {
            let name = match lang {
                Lang::Fr => account.name_fr.clone(),
                Lang::En => account
                    .name_en
                    .clone()
                    .unwrap_or_else(|| account.name_nl.clone()),
                Lang::Nl | Lang::Hu => account.name_nl.clone(),
            };
            let allows_posting = !numeric.iter().any(|other| {
                other.code.len() > account.code.len() && other.code.starts_with(&account.code)
            });
            NewAccount {
                code: account.code.clone(),
                name,
                allows_posting,
                // The same check as on the account form; a code that fails
                // it is left out (the test below keeps the packs clean).
                reference_code: account
                    .reference_code
                    .as_deref()
                    .and_then(|code| reference_code(code).ok().flatten()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn account(code: &str) -> TemplateAccount {
        TemplateAccount {
            code: code.to_string(),
            name_nl: format!("nl {code}"),
            name_fr: format!("fr {code}"),
            name_en: None,
            level: None,
            reference_code: None,
        }
    }

    #[test]
    fn test_be_mar_template_parses() {
        let parsed: Vec<TemplateAccount> = serde_json::from_str(
            crate::countries::pack("BE")
                .chart_template("be_mar", crate::countries::eu::today())
                .unwrap(),
        )
        .unwrap();
        assert!(parsed.iter().all(|a| !a.code.is_empty()));
    }

    #[test]
    fn test_leaves_allow_posting() {
        let template = vec![
            account("40"),
            account("400"),
            account("4000"),
            account("41"),
        ];
        let accounts = accounts_for(&template, Lang::Nl);
        let posting: Vec<(&str, bool)> = accounts
            .iter()
            .map(|a| (a.code.as_str(), a.allows_posting))
            .collect();
        assert_eq!(
            posting,
            vec![("40", false), ("400", false), ("4000", true), ("41", true)]
        );
    }

    #[test]
    fn test_names_follow_the_language() {
        let template = vec![account("70")];
        assert_eq!(accounts_for(&template, Lang::Fr)[0].name, "fr 70");
        assert_eq!(accounts_for(&template, Lang::Nl)[0].name, "nl 70");
        assert_eq!(accounts_for(&template, Lang::En)[0].name, "nl 70");
        assert_eq!(accounts_for(&template, Lang::Hu)[0].name, "nl 70");
    }

    #[test]
    fn test_reference_code_is_carried() {
        let mut coded = account("8000");
        coded.reference_code = Some("WOmzNopOlv".into());
        let parsed: Vec<TemplateAccount> =
            serde_json::from_str(r#"[{"code":"70","name_nl":"a","name_fr":"b"}]"#).unwrap();
        let accounts = accounts_for(&[coded, parsed[0].clone()], Lang::Nl);
        assert_eq!(accounts[0].reference_code.as_deref(), Some("WOmzNopOlv"));
        assert_eq!(accounts[1].reference_code, None);
    }

    #[test]
    fn test_template_reference_codes_are_checked() {
        let mut empty = account("70");
        empty.reference_code = Some(" ".into());
        let mut bad = account("71");
        bad.reference_code = Some("a b".into());
        let accounts = accounts_for(&[empty, bad], Lang::Nl);
        assert_eq!(accounts[0].reference_code, None);
        assert_eq!(accounts[1].reference_code, None);
    }

    #[test]
    fn test_shipped_templates_have_valid_reference_codes() {
        let on = crate::countries::eu::today();
        for pack in crate::countries::packs() {
            for name in pack.chart_templates() {
                let text = pack.chart_template(name, on).expect("the template");
                let template: Vec<TemplateAccount> = serde_json::from_str(text).unwrap();
                for account in &template {
                    if let Some(code) = &account.reference_code {
                        assert!(
                            matches!(reference_code(code), Ok(Some(_))),
                            "{name} {}: reference code {code:?}",
                            account.code
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_non_numeric_codes_are_skipped() {
        let template = vec![account("10/11"), account("10")];
        assert_eq!(accounts_for(&template, Lang::Nl).len(), 1);
    }
}
