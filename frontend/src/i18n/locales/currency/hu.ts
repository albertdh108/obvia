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

/** Hungarian texts of foreign currencies (docs/currency.md). */
export const currencyHu = {
    active_title: "Használt pénznemek",
    code: "Kód",
    name: "Megnevezés",
    decimals: "Tizedesjegyek",
    last_rate: "Utolsó árfolyam",
    company: "Vállalati pénznem",
    add_currency: "Pénznem hozzáadása",
    add: "Hozzáadás",
    deactivate: "Kikapcsolás",
    deactivated: "A pénznem ki van kapcsolva.",
    activated: "A pénznem be van kapcsolva.",
    hint_company:
        "A vállalati pénznem az első könyvelés után nem változtatható.",
    hint_deactivate:
        "A bizonylatok és az árfolyamok megmaradnak; új bizonylathoz a pénznem nem választható.",
    rates_title: "Árfolyamok",
    hint_rate:
        "Az árfolyam a pénznem egységeinek száma a vállalati pénznem egy egységére (1 EUR = 1,0842 USD).",
    all_currencies: "Minden pénznem",
    rate: "Árfolyam",
    rate_date: "Dátum",
    source: "Forrás",
    sources: { ecb: "EKB", manual: "Kézi" },
    new_rate: "Új árfolyam",
    save_rate: "Árfolyam mentése",
    rate_saved: "Az árfolyam el van mentve.",
    delete: "Törlés",
    confirm_delete:
        "Törli ezt az árfolyamot? A bizonylatok megtartják a saját árfolyamukat.",
    nothing_rates: "Még nincs árfolyam.",
    fetch: "EKB-árfolyamok letöltése",
    fetched: "{{count}} árfolyam mentve, utolsó nap: {{date}}.",
    settings_title: "Beállítások",
    rate_source: "Árfolyamforrás",
    auto_fetch: "Az EKB-árfolyamok automatikus letöltése munkanaponként",
    gain_account: "Árfolyamnyereség számla",
    loss_account: "Árfolyamveszteség számla",
    suggested: "Az országcsomag javaslata: {{code}}",
    last_fetch: "Utolsó letöltés: {{date}}",
    last_fetch_failed: "Az utolsó letöltés nem sikerült: {{message}}",
    save: "Mentés",
    saved: "Mentve.",
    document_currency: "Pénznem",
    document_rate: "Egyedi árfolyam",
    rate_placeholder: "Üres: a táblázat árfolyama",
    rate_from_table: "A táblázat árfolyama: {{rate}} ({{date}})",
    no_rate:
        "Erre a napra vagy előtte nincs árfolyam: adja meg a megállapodott árfolyamot, vagy vegye fel az árfolyamtáblába.",
    company_totals: "Vállalati pénznemben ({{currency}})",
};

export type CurrencyTranslation = typeof currencyHu;
