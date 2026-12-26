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

/** Dutch texts of foreign currencies (Belgian usage, see `./hu.ts`). */
export const currencyNl: CurrencyTranslation = {
    active_title: "Gebruikte munten",
    code: "Code",
    name: "Naam",
    decimals: "Decimalen",
    last_rate: "Laatste koers",
    company: "Bedrijfsmunt",
    add_currency: "Munt toevoegen",
    add: "Toevoegen",
    deactivate: "Uitschakelen",
    deactivated: "De munt is uitgeschakeld.",
    activated: "De munt is ingeschakeld.",
    hint_company:
        "De bedrijfsmunt verandert niet meer na de eerste geboekte boeking.",
    hint_deactivate:
        "Documenten en koersen blijven; voor nieuwe documenten kan de munt niet meer gekozen worden.",
    rates_title: "Wisselkoersen",
    hint_rate:
        "Een koers is het aantal eenheden van de munt voor één eenheid van de bedrijfsmunt (1 EUR = 1,0842 USD).",
    all_currencies: "Alle munten",
    rate: "Koers",
    rate_date: "Datum",
    source: "Bron",
    sources: { ecb: "ECB", manual: "Manueel" },
    new_rate: "Nieuwe koers",
    save_rate: "Koers opslaan",
    rate_saved: "De koers is opgeslagen.",
    delete: "Verwijderen",
    confirm_delete:
        "Deze koers verwijderen? Documenten houden hun eigen koers.",
    nothing_rates: "Nog geen koersen.",
    fetch: "ECB-koersen ophalen",
    fetched: "{{count}} koersen opgeslagen, laatste dag {{date}}.",
    settings_title: "Instellingen",
    rate_source: "Bron van de koersen",
    auto_fetch: "De ECB-koersen elke werkdag automatisch ophalen",
    gain_account: "Rekening voor koerswinst",
    loss_account: "Rekening voor koersverlies",
    suggested: "Voorstel van het landenpakket: {{code}}",
    last_fetch: "Laatst opgehaald: {{date}}",
    last_fetch_failed: "Het laatste ophalen mislukte: {{message}}",
    save: "Opslaan",
    saved: "Opgeslagen.",
    document_currency: "Munt",
    document_rate: "Afgesproken koers",
    rate_placeholder: "Leeg: de koers van de tabel",
    rate_from_table: "Koers van de tabel: {{rate}} ({{date}})",
    no_rate:
        "Geen koers op of voor deze dag: typ de koers die met de klant is afgesproken of voeg ze toe aan de koerstabel.",
    company_totals: "In bedrijfsmunt ({{currency}})",
};
