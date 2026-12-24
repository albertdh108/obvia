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

//! Test only: reads the routes from the source, so the route test also
//! catches a route that is not in the OpenAPI document. Comments and test
//! code are skipped; `.route(` is allowed only in files named `routes.rs`,
//! and every method router in a route counts, whatever its handler.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Method router constructors of axum; `any` and `on` match every method
/// and are reported as `any`, which no OpenAPI operation has.
const METHODS: &[&str] = &[
    "get", "post", "put", "delete", "patch", "head", "options", "trace", "connect", "any", "on",
];

/// Router calls that add a route or a service without a permission.
const FORBIDDEN: &[&str] = &[
    ".route_service(",
    ".nest_service(",
    ".fallback(",
    ".fallback_service(",
];

/// The source with comments blanked (`masked` also blanks the contents of
/// string and char literals); both keep the positions of `original`.
pub struct Source {
    pub original: Vec<char>,
    pub masked: Vec<char>,
}

impl Source {
    pub fn new(text: &str) -> Self {
        let original: Vec<char> = text.chars().collect();
        let mut kept = original.clone();
        let mut masked = original.clone();
        let blank = |v: &mut Vec<char>, from: usize, to: usize| {
            for c in &mut v[from..to] {
                if *c != '\n' {
                    *c = ' ';
                }
            }
        };
        let n = original.len();
        let at = |i: usize| original.get(i).copied().unwrap_or('\0');
        let mut i = 0;
        while i < n {
            let c = original[i];
            if c == '/' && at(i + 1) == '/' {
                let end = (i..n).find(|&j| original[j] == '\n').unwrap_or(n);
                blank(&mut kept, i, end);
                blank(&mut masked, i, end);
                i = end;
            } else if c == '/' && at(i + 1) == '*' {
                let (mut j, mut depth) = (i + 2, 1);
                while j < n && depth > 0 {
                    if at(j) == '/' && at(j + 1) == '*' {
                        depth += 1;
                        j += 2;
                    } else if at(j) == '*' && at(j + 1) == '/' {
                        depth -= 1;
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                blank(&mut kept, i, j);
                blank(&mut masked, i, j);
                i = j;
            } else if c == 'r'
                && (at(i + 1) == '"' || at(i + 1) == '#')
                && !(i > 0 && is_ident(original[i - 1]))
            {
                let hashes = (i + 1..n).take_while(|&j| original[j] == '#').count();
                if at(i + 1 + hashes) != '"' {
                    i += 1;
                    continue;
                }
                let start = i + 2 + hashes;
                let mut j = start;
                while j < n && !(original[j] == '"' && (1..=hashes).all(|h| at(j + h) == '#')) {
                    j += 1;
                }
                blank(&mut masked, start, j);
                i = j + 1 + hashes;
            } else if c == '"' {
                let mut j = i + 1;
                while j < n && original[j] != '"' {
                    j += if original[j] == '\\' { 2 } else { 1 };
                }
                blank(&mut masked, i + 1, j.min(n));
                i = j + 1;
            } else if c == '\'' && at(i + 1) == '\\' {
                let end = (i + 3..n).find(|&j| original[j] == '\'').unwrap_or(n);
                blank(&mut masked, i + 1, end);
                i = end + 1;
            } else if c == '\'' && at(i + 2) == '\'' {
                blank(&mut masked, i + 1, i + 2);
                i += 3;
            } else {
                i += 1;
            }
        }
        Source {
            original: kept,
            masked,
        }
    }

    fn find(&self, needle: &str, from: usize) -> Option<usize> {
        let needle: Vec<char> = needle.chars().collect();
        (from..self.masked.len().saturating_sub(needle.len() - 1))
            .find(|&i| self.masked[i..i + needle.len()] == needle[..])
    }

    /// Blank the items under `#[cfg(test)]`; returns the names of the
    /// modules declared as `#[cfg(test)] mod name;` (their files are test
    /// code too).
    pub fn strip_test_code(&mut self) -> Vec<String> {
        let mut test_modules = Vec::new();
        while let Some(start) = self.find("#[cfg(test)]", 0) {
            let mut j = start + "#[cfg(test)]".len();
            while j < self.masked.len() && !matches!(self.masked[j], '{' | ';') {
                j += 1;
            }
            let end = if self.masked.get(j) == Some(&';') {
                let item: String = self.masked[start + 12..j].iter().collect();
                if let Some(name) = item.split_whitespace().skip_while(|w| *w != "mod").nth(1) {
                    test_modules.push(name.to_string());
                }
                j + 1
            } else {
                let mut depth = 0;
                let mut k = j;
                while k < self.masked.len() {
                    match self.masked[k] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                k + 1
            };
            for i in start..end.min(self.masked.len()) {
                if self.masked[i] != '\n' {
                    self.masked[i] = ' ';
                    self.original[i] = ' ';
                }
            }
        }
        test_modules
    }

    /// Calls that may not appear outside `routes.rs` (`.route(`), or nowhere
    /// (`.route_service(` and the like).
    pub fn forbidden_calls(&self, routes_file: bool) -> Vec<String> {
        let mut found = Vec::new();
        for needle in FORBIDDEN.iter().chain((!routes_file).then_some(&".route(")) {
            let mut from = 0;
            while let Some(at) = self.find(needle, from) {
                let line = self.masked[..at].iter().filter(|c| **c == '\n').count() + 1;
                found.push(format!("{needle} on line {line}"));
                from = at + 1;
            }
        }
        found
    }

    /// The string literal starting at `at` (after spaces), if any.
    fn literal(&self, mut at: usize) -> Option<String> {
        while self.masked.get(at).is_some_and(|c| c.is_whitespace()) {
            at += 1;
        }
        if self.original.get(at) != Some(&'"') {
            return None;
        }
        let end = (at + 1..self.masked.len())
            .find(|&j| self.original[j] == '"' && self.masked[j] == '"')?;
        Some(self.original[at + 1..end].iter().collect())
    }

    /// The method and full path of every method router in `.route(…)`,
    /// under the prefixes of the `.nest(…)` around it.
    pub fn routes(&self, prefix: &str) -> Result<Vec<(String, String)>, String> {
        let mut routes = Vec::new();
        let mut nests: Vec<(String, i32)> = Vec::new();
        let mut depth = 0;
        let mut route: Option<(String, i32)> = None;
        let m = &self.masked;
        let mut i = 0;
        while i < m.len() {
            match m[i] {
                '(' => {
                    depth += 1;
                    let before: String = m[i.saturating_sub(5)..i].iter().collect();
                    let before_route: String = m[i.saturating_sub(6)..i].iter().collect();
                    if before == ".nest" {
                        let literal = self
                            .literal(i + 1)
                            .ok_or_else(|| format!("nest without a literal path at {i}"))?;
                        let rest: String = m[i + 1..m.len().min(i + 200)].iter().collect();
                        let inline = rest
                            .split_once(',')
                            .is_some_and(|(_, r)| r.trim_start().starts_with("Router::new()"));
                        if !inline {
                            return Err(format!(
                                "nest {literal}: build the nested router inline (Router::new()), \
                                 so its routes are read with their prefix"
                            ));
                        }
                        nests.push((literal, depth));
                    } else if before_route == ".route" {
                        if route.is_some() {
                            return Err("a route inside a route".into());
                        }
                        let literal = self
                            .literal(i + 1)
                            .ok_or_else(|| format!("route without a literal path at {i}"))?;
                        route = Some((literal, depth));
                    } else if let Some((path, _)) = &route {
                        let start = (0..i).rev().find(|&j| !is_ident(m[j])).map_or(0, |j| j + 1);
                        let name: String = m[start..i].iter().collect();
                        let name = name.strip_suffix("_service").unwrap_or(&name);
                        let after_path = start == 0 || m[start - 1] != ':';
                        if after_path && METHODS.contains(&name) {
                            let method = if matches!(name, "any" | "on") {
                                "any"
                            } else {
                                name
                            };
                            let mut full = prefix.to_string();
                            for (nest, _) in &nests {
                                full.push_str(nest);
                            }
                            if path != "/" || full.is_empty() {
                                full.push_str(path);
                            }
                            routes.push((method.to_string(), full));
                        }
                    }
                }
                ')' => {
                    if route.as_ref().is_some_and(|(_, d)| *d == depth) {
                        route = None;
                    }
                    while nests.last().is_some_and(|(_, d)| *d == depth) {
                        nests.pop();
                    }
                    depth -= 1;
                }
                _ => {}
            }
            i += 1;
        }
        Ok(routes)
    }
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
}

/// The directory of the modules a file declares.
fn module_dir(file: &Path) -> PathBuf {
    let parent = file.parent().unwrap();
    match file.file_stem().unwrap().to_str().unwrap() {
        "mod" | "lib" | "main" => parent.to_path_buf(),
        stem => parent.join(stem),
    }
}

/// The routes of all non-test source under `src`, with the `/api` prefix of
/// `common::init`, or the problems found.
pub fn routes_in(src: &Path) -> Result<BTreeSet<(String, String)>, Vec<String>> {
    let mut files = Vec::new();
    rust_files(src, &mut files);
    files.sort();
    let mut sources = Vec::new();
    let mut test_paths = Vec::new();
    for file in files {
        let mut source = Source::new(&std::fs::read_to_string(&file).unwrap());
        for name in source.strip_test_code() {
            let dir = module_dir(&file);
            test_paths.push(dir.join(format!("{name}.rs")));
            test_paths.push(dir.join(name));
        }
        sources.push((file, source));
    }
    let mut problems = Vec::new();
    let mut routes = BTreeSet::new();
    for (file, source) in &sources {
        if test_paths.iter().any(|t| file.starts_with(t)) {
            continue;
        }
        let routes_file = file.file_name().is_some_and(|n| n == "routes.rs");
        for call in source.forbidden_calls(routes_file) {
            problems.push(format!("{}: {call}", file.display()));
        }
        if !routes_file {
            continue;
        }
        match source.routes("/api") {
            Ok(found) => {
                for route in found {
                    if !routes.insert(route.clone()) {
                        problems.push(format!("{}: {route:?} twice", file.display()));
                    }
                }
            }
            Err(e) => problems.push(format!("{}: {e}", file.display())),
        }
    }
    if problems.is_empty() {
        Ok(routes)
    } else {
        Err(problems)
    }
}

#[test]
fn reads_methods_paths_and_nests() {
    let source = Source::new(
        r#"
        use handler::foo;
        Router::new().nest("/x", Router::new()
            .route("/a", get(handler::a::<A>).route_layer(p(1)).merge(put(foo).route_layer(p(2))))
            // .route("/old", get(handler::old))
            /* .route("/older", post(handler::older)) */
            .route("/", post(obvia::access::onboarding::c::<A>).layer(DefaultBodyLimit::max(5)))
            .route("/b", delete(handler::delete::<A>).route_layer(permission(Module::Bank, Action::Delete))))
        .nest("/y", Router::new().route("/z", any(foo)))
        .route("/top", get(foo))
        "#,
    );
    assert_eq!(
        source.routes("/api").unwrap(),
        [
            ("get", "/api/x/a"),
            ("put", "/api/x/a"),
            ("post", "/api/x"),
            ("delete", "/api/x/b"),
            ("any", "/api/y/z"),
            ("get", "/api/top"),
        ]
        .map(|(m, p)| (m.to_string(), p.to_string()))
    );
}

#[test]
fn finds_routes_outside_routes_files_and_skips_test_code() {
    let mut source = Source::new(
        r#"
        let s = ".route(\"/in_a_string\", get(x))";
        let c = '"';
        app.merge(x).route("/live", get(foo));
        #[cfg(test)]
        mod tests {
            fn t() { Router::new().route("/test", get(foo)); }
        }
        #[cfg(test)]
        mod more_tests;
        "#,
    );
    assert_eq!(source.strip_test_code(), ["more_tests"]);
    assert_eq!(source.forbidden_calls(false), [".route( on line 4"]);
    assert_eq!(source.forbidden_calls(true), Vec::<String>::new());
}
