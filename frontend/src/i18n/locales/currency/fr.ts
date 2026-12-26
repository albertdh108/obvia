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

/** French texts of foreign currencies (Belgian usage, see `./hu.ts`). */
export const currencyFr: CurrencyTranslation = {
    active_title: "Devises utilisées",
    code: "Code",
    name: "Nom",
    decimals: "Décimales",
    last_rate: "Dernier taux",
    company: "Devise de la société",
    add_currency: "Ajouter une devise",
    add: "Ajouter",
    deactivate: "Désactiver",
    deactivated: "La devise est désactivée.",
    activated: "La devise est activée.",
    hint_company:
        "La devise de la société ne change plus après la première écriture comptabilisée.",
    hint_deactivate:
        "Les documents et les taux restent ; la devise ne peut plus être choisie pour de nouveaux documents.",
    rates_title: "Taux de change",
    hint_rate:
        "Un taux est le nombre d'unités de la devise pour une unité de la devise de la société (1 EUR = 1,0842 USD).",
    all_currencies: "Toutes les devises",
    rate: "Taux",
    rate_date: "Date",
    source: "Source",
    sources: { ecb: "BCE", manual: "Manuel" },
    new_rate: "Nouveau taux",
    save_rate: "Enregistrer le taux",
    rate_saved: "Le taux est enregistré.",
    delete: "Supprimer",
    confirm_delete:
        "Supprimer ce taux ? Les documents gardent leur propre taux.",
    nothing_rates: "Pas encore de taux.",
    fetch: "Récupérer les taux de la BCE",
    fetched: "{{count}} taux enregistrés, dernier jour {{date}}.",
    settings_title: "Paramètres",
    rate_source: "Source des taux",
    auto_fetch:
        "Récupérer automatiquement les taux de la BCE chaque jour ouvrable",
    gain_account: "Compte de gain de change",
    loss_account: "Compte de perte de change",
    suggested: "Proposition du pack pays : {{code}}",
    last_fetch: "Dernière récupération : {{date}}",
    last_fetch_failed: "La dernière récupération a échoué : {{message}}",
    save: "Enregistrer",
    saved: "Enregistré.",
    document_currency: "Devise",
    document_rate: "Taux convenu",
    rate_placeholder: "Vide : le taux de la table",
    rate_from_table: "Taux de la table : {{rate}} ({{date}})",
    no_rate:
        "Pas de taux à cette date ou avant : saisissez le taux convenu avec le client ou ajoutez-le à la table des taux.",
    company_totals: "En devise de la société ({{currency}})",
};
