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

import type { CurrencyTranslation } from "./hu";

/** English texts of foreign currencies (see `./hu.ts`). */
export const currencyEn: CurrencyTranslation = {
    active_title: "Currencies in use",
    code: "Code",
    name: "Name",
    decimals: "Decimals",
    last_rate: "Last rate",
    company: "Company currency",
    add_currency: "Add a currency",
    add: "Add",
    deactivate: "Deactivate",
    deactivated: "The currency is deactivated.",
    activated: "The currency is activated.",
    hint_company:
        "The company currency cannot change once the first entry is posted.",
    hint_deactivate:
        "Documents and rates stay; the currency can no longer be chosen for new documents.",
    rates_title: "Exchange rates",
    hint_rate:
        "A rate is the number of units of the currency for one unit of the company currency (1 EUR = 1.0842 USD).",
    all_currencies: "All currencies",
    rate: "Rate",
    rate_date: "Date",
    source: "Source",
    sources: { ecb: "ECB", manual: "Manual" },
    new_rate: "New rate",
    save_rate: "Save the rate",
    rate_saved: "The rate is saved.",
    delete: "Delete",
    confirm_delete: "Delete this rate? Documents keep the rate they have.",
    nothing_rates: "No rates yet.",
    fetch: "Fetch the ECB rates",
    fetched: "{{count}} rates saved, last day {{date}}.",
    settings_title: "Settings",
    rate_source: "Rate source",
    auto_fetch: "Fetch the ECB rates automatically every working day",
    gain_account: "Exchange gain account",
    loss_account: "Exchange loss account",
    suggested: "Proposal of the country pack: {{code}}",
    last_fetch: "Last fetch: {{date}}",
    last_fetch_failed: "The last fetch failed: {{message}}",
    save: "Save",
    saved: "Saved.",
    document_currency: "Currency",
    document_rate: "Agreed rate",
    rate_placeholder: "Empty: the rate of the table",
    rate_from_table: "Rate of the table: {{rate}} ({{date}})",
    no_rate:
        "No rate on or before this day: type the rate agreed with the customer or add it to the rate table.",
    company_totals: "In company currency ({{currency}})",
};
