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

//! The texts of the data import, in Hungarian: they are the keys of the
//! translation catalog (ADR 0003, `obvia::common::i18n`). A row error is
//! stored with its key (and a filled-in `{0}`), and translated when the
//! report is read, in the language of whoever reads it.

// Values.
pub const NUMBER_INVALID: &str = "Érvénytelen szám";
pub const DATE_INVALID: &str = "Hibás dátum";
pub const BOOL_INVALID: &str = "Hibás igen/nem érték";
pub const REQUIRED: &str = obvia::common::value_object::ValueObjectError::REQUIRED;

// Files.
pub const FILE_UNREADABLE: &str = "A fájl nem olvasható (CSV, XLSX, UBL XML vagy ZIP)";
pub const FILE_EMPTY: &str = "A fájl üres";
pub const FILE_TOO_LARGE: &str = "A fájl nagyobb a megengedettnél ({0} MB)";
pub const TOO_MANY_ROWS: &str = "A fájlban több sor van a megengedettnél";
pub const XLSX_TOO_LARGE: &str = "A munkafüzet túl nagy";
pub const FILE_GONE: &str = "Az import fájlja már nincs meg; töltse fel újra";
pub const NO_FILE: &str = "Nincs feltöltött fájl";
pub const WRONG_FORMAT: &str = "Ehhez a célhoz CSV- vagy XLSX-fájl kell";
pub const UBL_FORMAT: &str = "Ehhez a célhoz UBL XML-fájl vagy XML-fájlokat tartalmazó ZIP kell";
pub const ZIP_WITHOUT_XML: &str = "A ZIP-fájlban nincs XML-fájl";
pub const AFTER_COMMIT: &str =
    "Az import megtörtént, de utána egy lépés nem sikerült (a naplóban): {0}";
pub const ZIP_TOO_MANY: &str = "A ZIP-fájlban túl sok fájl van (legfeljebb 1000)";
pub const ZIP_TOO_LARGE: &str = "Az XML-fájl vagy a ZIP kicsomagolt tartalma nagyobb a megengedettnél (fájlonként 20 MB, összesen 200 MB)";

// Jobs.
pub const UNKNOWN_TARGET: &str = "Ismeretlen importálási cél";
pub const TARGET_NOT_BUILT: &str = "Ez az importálási cél ebben a szerverben nem érhető el";
pub const TARGET_MODULE_INACTIVE: &str =
    "Az importálási célhoz szükséges modul nincs bekapcsolva: {0}";
pub const UNKNOWN_SOURCE_SYSTEM: &str = "Ismeretlen forrásrendszer (import vagy odoo)";
pub const JOB_NOT_FOUND: &str = "Az import nem található";
pub const JOB_STATE: &str = "Az import ebben az állapotban erre nem alkalmas";
pub const JOB_RUNNING: &str = "Egy import már folyamatban van";
pub const NOT_TESTED: &str = "Előbb tesztelje az importot hiba nélkül";
pub const INTERRUPTED: &str =
    "Az import megszakadt (a szerver újraindult); semmi sem változott, indítsa újra";
pub const NOTHING_IMPORTED: &str =
    "Hibák miatt semmi sem lett importálva; javítsa a hibákat és próbálja újra";
pub const TOO_MANY_ERRORS: &str = "Túl sok hiba; csak az első {0} látható";
pub const ROW_NOT_SAVED: &str = "A sor nem menthető: {0}";

// Mapping and templates.
pub const UNKNOWN_FIELD: &str = "Ismeretlen mező: {0}";
pub const UNKNOWN_COLUMN: &str = "Ismeretlen oszlop: {0}";
pub const FIELD_NOT_MAPPED: &str = "Kötelező mező nincs hozzárendelve: {0}";
pub const SEPARATOR_INVALID: &str = "Érvénytelen elválasztó";
pub const TEMPLATE_NOT_FOUND: &str = "A sablon nem található";
pub const NAME_REQUIRED: &str = "Adjon meg egy nevet";

// Contacts and products.
pub const MATCHES_SEVERAL: &str = "Több rekord illik rá: {0}";
pub const ADDRESS_SKIPPED: &str = "A cím hiányos vagy hibás; a partner cím nélkül lett importálva";
pub const COUNTRY_UNKNOWN: &str = "Ismeretlen ország: {0}";
pub const COMPANY_TYPE_INVALID: &str = "Ismeretlen partnertípus (cég vagy magánszemély)";
pub const ACCOUNT_UNKNOWN: &str = "Ismeretlen főkönyvi számla: {0}";
pub const TAX_NOT_FOUND: &str = "Nincs ilyen áfakulcs: {0}";
pub const DUPLICATE_IN_FILE: &str = "Ez a rekord kétszer szerepel a fájlban (az első sor: {0})";

// Accounts.
pub const ACCOUNT_TARGET_MISSING: &str = "A megadott Obvia-számla nem létezik: {0}";
pub const ACCOUNT_NOT_CREATED: &str =
    "A számla nem létezik Obviában, és nincs neve a létrehozáshoz: {0}";

// Opening balance and open items.
pub const NO_OPENING_YEAR: &str = "Nincs nyitott első üzleti év a nyitómérleghez";
pub const OPENING_UNBALANCED: &str =
    "A nyitómérleg az import után nincs egyensúlyban (tartozik mínusz követel): {0}";
pub const OPENING_TOTALS: &str = "A nyitómérleg tervezete még nincs egyensúlyban (tartozik mínusz követel): {0}; importálja a többi számla egyenlegét is";
pub const CONTACT_NOT_FOUND: &str = "A partner nem található: {0}";
pub const AMOUNT_REQUIRED: &str = "Adjon meg tartozik, követel vagy egyenleg összeget";
pub const AMOUNT_ZERO: &str = "Az összeg nem lehet nulla";
pub const SIGN_CONFLICT: &str = "Negatív összeg egy számlánál vagy szállítói jóváírásnál: adjon pozitív összeget vagy jóváírást";
pub const STOCK_ON_HAND: &str = "A terméknek már van készlete a készletértékelés kezdete előtt; a nyitókészletet a készletértékelés képernyőjén állítsa be";
pub const ODOO_KEY_AGAIN: &str =
    "Az Odoo címe, adatbázisa vagy felhasználója megváltozott: adja meg újra az API-kulcsot";
pub const ODOO_TOO_LARGE: &str = "Az Odoo válasza nagyobb a megengedettnél (50 MB)";
pub const KIND_INVALID: &str = "Ismeretlen típus (vevő, szállító, számla vagy jóváírás)";
pub const NO_DEFAULT_ACCOUNT: &str = "Nincs könyvelhető {0} kezdetű számla; adja meg a számlát";

// Stock.
pub const PRODUCT_NOT_FOUND: &str = "A termék nem található: {0}";
pub const WAREHOUSE_NOT_FOUND: &str = "A raktár nem található";
pub const NO_WAREHOUSE: &str = "Nincs raktár; előbb hozzon létre egyet";
pub const QUANTITY_POSITIVE: &str = "A mennyiségnek nagyobbnak kell lennie nullánál";
pub const COST_NOT_NEGATIVE: &str = "Az egységár nem lehet negatív";
pub const STOCK_ALREADY_OTHER: &str =
    "A termék nyitókészlete már fel van víve más mennyiséggel vagy árral; javítsa leltármozgással";
pub const NO_STANDARD_TAX: &str = "Nincs általános áfakulcs a készletmozgáshoz";

// UBL.
pub const UBL_TOTALS: &str =
    "A tervezet fizetendő összege eltér a UBL-számlától (tervezet mínusz UBL): {0}";
pub const UBL_ALREADY: &str = "Ez a számla már be van olvasva";

// Odoo.
pub const ODOO_URL_REFUSED: &str =
    "Az Odoo-cím nem engedélyezett (csak https:// nyilvános címre): {0}";
pub const ODOO_LOGIN_FAILED: &str = "Az Odoo-bejelentkezés nem sikerült: ellenőrizze az adatbázist, a felhasználót és az API-kulcsot";
pub const ODOO_ERROR: &str = "Odoo-hiba: {0}";
pub const ODOO_UNREACHABLE: &str = "Az Odoo-szerver nem érhető el: {0}";
pub const CONNECTION_NOT_FOUND: &str = "Az Odoo-kapcsolat nem található";
pub const CONNECTION_NAME_TAKEN: &str = "Ilyen nevű Odoo-kapcsolat már van";
pub const NOT_FROM_ODOO: &str = "Ez a cél Odoo-ból nem importálható";
pub const API_KEY_REQUIRED: &str = "Adja meg az API-kulcsot";
