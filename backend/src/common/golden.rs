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

//! Golden files: generated output compared byte for byte with a file kept
//! in `backend/testing/golden/`. See the README there.
//!
//! To write the files again on purpose (after a change that should alter
//! the output):
//!
//!   OBVIA_UPDATE_GOLDEN=1 cargo test golden
//!
//! and review the difference with `git diff backend/testing/golden`.

use std::path::PathBuf;

/// The environment variable that writes the files instead of comparing.
pub const UPDATE: &str = "OBVIA_UPDATE_GOLDEN";

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testing/golden")
        .join(name)
}

/// Compare `actual` with the golden file `name` (relative to
/// `backend/testing/golden/`), or write it when `OBVIA_UPDATE_GOLDEN` is set.
pub fn assert_golden(name: &str, actual: &[u8]) {
    let file = path(name);
    if std::env::var_os(UPDATE).is_some() {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, actual).unwrap();
        return;
    }
    let expected = std::fs::read(&file).unwrap_or_else(|_| {
        panic!(
            "golden file {} is missing; write it with {UPDATE}=1 cargo test golden",
            file.display()
        )
    });
    if expected == actual {
        return;
    }
    let (expected, actual) = (
        String::from_utf8_lossy(&expected),
        String::from_utf8_lossy(actual),
    );
    let line = expected
        .lines()
        .zip(actual.lines())
        .position(|(e, a)| e != a)
        .unwrap_or_else(|| expected.lines().count().min(actual.lines().count()));
    panic!(
        "output differs from golden file {} at line {}:\n  expected: {:?}\n  actual:   {:?}\n\
         If the change is intended: {UPDATE}=1 cargo test golden, then review git diff.",
        file.display(),
        line + 1,
        expected.lines().nth(line).unwrap_or("<end of file>"),
        actual.lines().nth(line).unwrap_or("<end of file>"),
    );
}

/// The same for text.
pub fn assert_golden_text(name: &str, actual: &str) {
    assert_golden(name, actual.as_bytes());
}
