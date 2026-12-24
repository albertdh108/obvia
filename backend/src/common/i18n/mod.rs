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

//! Translation of the texts the server sends: messages in API responses,
//! labels in PDFs and e-mails.
//!
//! Hungarian is the source language and each Hungarian text is its own key
//! in the catalog, so the existing code keeps its Hungarian texts. The
//! language of a request comes from its `Accept-Language` header and is kept
//! in a task-local while the request is handled. [`middleware`] translates
//! the messages in JSON responses; code that builds PDFs or e-mails calls
//! [`tr`] directly. In Hungarian nothing changes.

mod catalog;

use axum::body::{Body, HttpBody, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A language the server can answer in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Hu,
    En,
    Nl,
    Fr,
}

impl Lang {
    /// The language for a tag such as `nl-BE` or `fr`, if it is offered.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let primary = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "hu" => Some(Lang::Hu),
            "en" => Some(Lang::En),
            "nl" => Some(Lang::Nl),
            "fr" => Some(Lang::Fr),
            _ => None,
        }
    }

    /// The offered language with the highest weight in an `Accept-Language`
    /// header; Hungarian when the header is missing or offers none of them.
    pub fn from_accept_language(value: Option<&HeaderValue>) -> Lang {
        let Some(value) = value.and_then(|v| v.to_str().ok()) else {
            return Lang::default();
        };
        let mut best: Option<(f32, Lang)> = None;
        for part in value.split(',') {
            let mut pieces = part.split(';');
            let Some(lang) = pieces.next().and_then(Lang::from_tag) else {
                continue;
            };
            let weight = pieces
                .find_map(|p| p.trim().strip_prefix("q="))
                .and_then(|q| q.trim().parse::<f32>().ok())
                .unwrap_or(1.0);
            if weight > 0.0 && best.is_none_or(|(w, _)| weight > w) {
                best = Some((weight, lang));
            }
        }
        best.map(|(_, lang)| lang).unwrap_or_default()
    }

    /// Format for dates with time in PDFs; `{tz}` is the time zone name.
    pub fn date_time_format(self, tz: impl std::fmt::Display) -> String {
        match self {
            Lang::Hu => format!("%Y. %m. %d. %H:%M:%S ({tz})"),
            Lang::En | Lang::Nl | Lang::Fr => format!("%d/%m/%Y %H:%M:%S ({tz})"),
        }
    }
}

tokio::task_local! {
    static LANG: Lang;
}

/// The language of the request being handled (Hungarian outside a request).
pub fn current() -> Lang {
    LANG.try_with(|lang| *lang).unwrap_or_default()
}

/// Runs `future` with `lang` as the current language.
pub async fn scope<F: Future>(lang: Lang, future: F) -> F::Output {
    LANG.scope(lang, future).await
}

struct Entry {
    hu: &'static str,
    en: &'static str,
    nl: &'static str,
    fr: &'static str,
}

impl Entry {
    fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Hu => self.hu,
            Lang::En => self.en,
            Lang::Nl => self.nl,
            Lang::Fr => self.fr,
        }
    }
}

/// Messages with a `{0}` in them, such as "Hiba történt ...: {0}", are
/// recognised by the text around the `{0}`. Only texts with a long enough
/// fixed start are used this way, so short formats like "{0} épület" never
/// match an unrelated message.
const MIN_PATTERN_PREFIX: usize = 10;

struct Catalog {
    exact: HashMap<&'static str, &'static Entry>,
    patterns: Vec<(&'static str, &'static str, &'static Entry)>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut exact = HashMap::new();
    let mut patterns = Vec::new();
    for entry in catalog::ENTRIES {
        exact.insert(entry.hu, entry);
        if let Some((prefix, suffix)) = entry.hu.split_once("{0}")
            && prefix.chars().count() >= MIN_PATTERN_PREFIX
        {
            patterns.push((prefix, suffix, entry));
        }
    }
    Catalog { exact, patterns }
});

/// Translates a Hungarian text into the current language.
pub fn tr(text: &str) -> String {
    tr_in(current(), text)
}

/// Translates a Hungarian text into `lang`; unknown texts stay as they are.
pub fn tr_in(lang: Lang, text: &str) -> String {
    if lang == Lang::Hu {
        return text.to_owned();
    }
    if let Some(entry) = CATALOG.exact.get(text) {
        return entry.get(lang).to_owned();
    }
    for (prefix, suffix, entry) in &CATALOG.patterns {
        if let Some(inner) = text
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
        {
            return entry.get(lang).replace("{0}", &tr_in(lang, inner));
        }
    }
    text.to_owned()
}

/// Translates a format such as "{0} épület" and fills in `value`.
pub fn tr_format(format: &str, value: impl std::fmt::Display) -> String {
    tr(format).replace("{0}", &value.to_string())
}

/// Every catalog text in the current language, keyed by its Hungarian text,
/// for the PDF templates. Empty in Hungarian: the templates then keep their
/// own texts.
pub fn labels() -> HashMap<&'static str, &'static str> {
    let lang = current();
    if lang == Lang::Hu {
        return HashMap::new();
    }
    catalog::ENTRIES
        .iter()
        .map(|entry| (entry.hu, entry.get(lang)))
        .collect()
}

/// Largest JSON response that is checked for messages. Larger responses are
/// lists of records, which carry no messages.
const MAX_TRANSLATED_BODY: usize = 256 * 1024;

/// Sets the request language from `Accept-Language` and translates the
/// messages in the JSON response: everything under `error`, and `message`
/// at the top level or in `data`.
pub async fn middleware(request: Request, next: Next) -> Response {
    let lang = Lang::from_accept_language(request.headers().get(header::ACCEPT_LANGUAGE));
    let response = scope(lang, next.run(request)).await;
    if lang == Lang::Hu {
        return response;
    }
    translate_response(lang, response).await
}

async fn translate_response(lang: Lang, response: Response) -> Response {
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    let small = HttpBody::size_hint(response.body())
        .exact()
        .is_some_and(|size| size as usize <= MAX_TRANSLATED_BODY);
    if !is_json || !small {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_TRANSLATED_BODY).await else {
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if !translate_messages(lang, &mut value) {
        return Response::from_parts(parts, Body::from(bytes));
    }
    let Ok(translated) = serde_json::to_vec(&value) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(translated))
}

/// Translates the messages in a response body; true if anything changed.
fn translate_messages(lang: Lang, value: &mut Value) -> bool {
    let mut changed = false;
    if let Some(error) = value.get_mut("error") {
        changed |= translate_strings(lang, error);
    }
    if let Some(message) = value.get_mut("message") {
        changed |= translate_string(lang, message);
    }
    if let Some(message) = value.get_mut("data").and_then(|d| d.get_mut("message")) {
        changed |= translate_string(lang, message);
    }
    changed
}

fn translate_strings(lang: Lang, value: &mut Value) -> bool {
    match value {
        Value::String(_) => translate_string(lang, value),
        Value::Array(items) => items.iter_mut().fold(false, |changed, item| {
            translate_strings(lang, item) | changed
        }),
        Value::Object(map) => map.values_mut().fold(false, |changed, item| {
            translate_strings(lang, item) | changed
        }),
        _ => false,
    }
}

fn translate_string(lang: Lang, value: &mut Value) -> bool {
    let Value::String(text) = value else {
        return false;
    };
    let translated = tr_in(lang, text);
    if translated == *text {
        return false;
    }
    *text = translated;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::http::StatusCode;
    use axum::routing::get;
    use pretty_assertions::assert_eq;
    use serde_json::json;
    use std::collections::HashSet;
    use tower::ServiceExt;

    fn header(value: &str) -> HeaderValue {
        HeaderValue::from_str(value).unwrap()
    }

    #[test]
    fn accept_language_picks_the_best_offered_language() {
        assert_eq!(Lang::from_accept_language(None), Lang::Hu);
        assert_eq!(Lang::from_accept_language(Some(&header("nl-BE"))), Lang::Nl);
        assert_eq!(
            Lang::from_accept_language(Some(&header("de-DE,fr;q=0.8,en;q=0.9"))),
            Lang::En
        );
        assert_eq!(
            Lang::from_accept_language(Some(&header("de, es;q=0.5"))),
            Lang::Hu
        );
        assert_eq!(
            Lang::from_accept_language(Some(&header("fr;q=0, nl;q=0.1"))),
            Lang::Nl
        );
    }

    #[test]
    fn tr_translates_known_texts_and_keeps_the_rest() {
        assert_eq!(
            tr_in(Lang::Nl, "A mező kitöltése kötelező"),
            "Dit veld is verplicht"
        );
        assert_eq!(
            tr_in(Lang::Hu, "A mező kitöltése kötelező"),
            "A mező kitöltése kötelező"
        );
        assert_eq!(tr_in(Lang::Fr, "valami ismeretlen"), "valami ismeretlen");
    }

    #[test]
    fn tr_translates_messages_with_a_placeholder() {
        assert_eq!(
            tr_in(
                Lang::En,
                "Hiba történt az adatok feldolgozása során: Az azonosító megadása kötelező!"
            ),
            "An error occurred while processing the data: The ID is required."
        );
        assert_eq!(
            tr_in(
                Lang::Nl,
                "Túl sok próbálkozás történt. Próbáld újra 5 perc múlva!"
            ),
            "Te veel pogingen. Probeer het over 5 minuten opnieuw."
        );
    }

    #[tokio::test]
    async fn tr_uses_the_language_of_the_request() {
        assert_eq!(tr("Aktív"), "Aktív");
        let inside = scope(Lang::Fr, async {
            (tr("Aktív"), tr_format("{0} épület", "A"))
        })
        .await;
        assert_eq!(inside, ("Actif".to_owned(), "bâtiment A".to_owned()));
    }

    #[test]
    fn catalog_is_complete_and_consistent() {
        let placeholders = |text: &str| {
            let mut found: Vec<String> = text
                .match_indices('{')
                .filter_map(|(i, _)| text[i..].find('}').map(|end| text[i..=i + end].to_owned()))
                .collect();
            found.sort();
            found
        };
        let mut seen = HashSet::new();
        for entry in catalog::ENTRIES {
            assert!(seen.insert(entry.hu), "duplicate: {}", entry.hu);
            for lang in [Lang::En, Lang::Nl, Lang::Fr] {
                let text = entry.get(lang);
                assert!(!text.trim().is_empty(), "empty {lang:?}: {}", entry.hu);
                assert_eq!(
                    placeholders(text),
                    placeholders(entry.hu),
                    "{lang:?}: {}",
                    entry.hu
                );
            }
        }
    }

    /// Every Hungarian text the server can send needs a translation. Scans the
    /// sources (outside test modules) and the PDF templates.
    #[test]
    fn catalog_covers_the_server_texts() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let hungarian = |s: &str| s.chars().any(|c| "áéíóöőúüűÁÉÍÓÖŐÚÜŰ".contains(c));
        // Test data outside a test module (used for PDF snapshots).
        const NOT_USER_FACING: &[&str] = &["10.00 óra"];
        let mut missing = Vec::new();
        let mut check = |text: &str, file: &std::path::Path| {
            if !CATALOG.exact.contains_key(text) && !NOT_USER_FACING.contains(&text) {
                missing.push(format!("{}: {text}", file.display()));
            }
        };
        // The core and every crate of the workspace (ADR 0017): their
        // messages are translated here too.
        let mut stack = vec![root.join("src")];
        for item in std::fs::read_dir(root.join("crates")).unwrap() {
            let src = item.unwrap().path().join("src");
            if src.is_dir() {
                stack.push(src);
            }
        }
        while let Some(dir) = stack.pop() {
            for item in std::fs::read_dir(&dir).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("catalog.rs")
                    // The module catalogue carries its own four languages.
                    && !path.ends_with("modules/catalogue.rs")
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    let code = source.split("#[cfg(test)]").next().unwrap();
                    for literal in string_literals(code) {
                        if hungarian(&literal) && !literal.contains('\n') {
                            check(&literal, &path);
                        }
                    }
                }
            }
        }
        for item in std::fs::read_dir(root.join("templates")).unwrap() {
            let path = item.unwrap().path();
            let source = std::fs::read_to_string(&path).unwrap();
            for (start, _) in source.match_indices("tr(\"") {
                let before = source[..start].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                let rest = &source[start + 4..];
                let text = &rest[..rest.find('"').unwrap()];
                check(text, &path);
            }
        }
        assert!(
            missing.is_empty(),
            "texts without translation:\n{}",
            missing.join("\n")
        );
    }

    fn string_literals(code: &str) -> Vec<String> {
        let mut literals = Vec::new();
        let mut chars = code.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            if c == '/' && code[i..].starts_with("//") {
                while chars.next_if(|(_, c)| *c != '\n').is_some() {}
            } else if c == '\'' {
                // char literal or lifetime: skip `'x'` and `'\''`
                if code[i + 1..].starts_with('\\') {
                    chars.nth(2);
                } else if code[i + c.len_utf8()..].chars().nth(1) == Some('\'') {
                    chars.nth(1);
                }
            } else if c == 'r'
                && code[i + 1..].trim_start_matches('#').starts_with('"')
                && !code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')
            {
                // raw string r#"..."#: skip to the matching end
                let hashes = code[i + 1..].len() - code[i + 1..].trim_start_matches('#').len();
                let start = i + 2 + hashes;
                let end_marker = format!("\"{}", "#".repeat(hashes));
                let end = code[start..]
                    .find(&end_marker)
                    .map_or(code.len(), |e| start + e);
                literals.push(code[start..end].to_owned());
                while chars
                    .next_if(|(j, _)| *j < end + end_marker.len())
                    .is_some()
                {}
            } else if c == '"' {
                let mut text = String::new();
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some((_, escaped)) = chars.next() {
                                text.push(match escaped {
                                    'n' => '\n',
                                    other => other,
                                });
                            }
                        }
                        '"' => break,
                        other => text.push(other),
                    }
                }
                literals.push(text);
            }
        }
        literals
    }

    async fn respond(status: StatusCode, body: Value) -> Response {
        let router = Router::new()
            .route("/", get(move || async move { (status, axum::Json(body)) }))
            .layer(axum::middleware::from_fn(middleware));
        router
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::ACCEPT_LANGUAGE, "nl-BE,nl;q=0.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn body_json(response: Response) -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn middleware_translates_error_messages_and_fields() {
        let response = respond(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error": {
                "message": "Kérjük ellenőrizze a hibás mezőket!",
                "fields": {"name": "A mező kitöltése kötelező", "email": null}
            }}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            body_json(response).await,
            json!({"error": {
                "message": "Controleer de velden met fouten.",
                "fields": {"name": "Dit veld is verplicht", "email": null}
            }})
        );
    }

    #[tokio::test]
    async fn middleware_translates_success_messages_but_not_data() {
        let response = respond(
            StatusCode::OK,
            json!({"data": {"message": "A vevő törlése sikeresen megtörtént", "name": "Aktív"}}),
        )
        .await;
        assert_eq!(
            body_json(response).await,
            json!({"data": {"message": "De klant is verwijderd", "name": "Aktív"}})
        );
    }
}
