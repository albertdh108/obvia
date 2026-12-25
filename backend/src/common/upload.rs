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

//! What every file upload shares: the messages of a broken or empty upload
//! and the cleaning of the file name the client gives. Used by the purchase
//! invoice attachments, the bank statement upload, the opening balance,
//! Peppol and the data import, so none of them depends on another for it.

/// A multipart upload that cannot be read.
pub const UPLOAD_INVALID: &str = "Hibás feltöltés";
/// An uploaded file without content.
pub const FILE_EMPTY: &str = "A fájl üres";

/// A file name without path, control characters or quotes, at most 255
/// characters.
pub fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(255)
        .collect();
    match clean.trim() {
        "" => "bijlage".to_string(),
        name => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_file_name() {
        assert_eq!(clean_file_name("C:\\scan\\fac\"tuur.pdf"), "factuur.pdf");
        assert_eq!(clean_file_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_file_name("  "), "bijlage");
    }
}
