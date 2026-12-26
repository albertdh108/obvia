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

import type { ApprovalsTranslation } from "./hu";

/** Dutch texts of approvals (see `./hu.ts`). */
export const approvalsNl: ApprovalsTranslation = {
    title: "Goedkeuringen",
    intro: "Verzoeken van integraties die volgens het beleid van het bedrijf eerst door een persoon goedgekeurd moeten worden. Bij goedkeuring loopt het verzoek met de huidige rechten van de integratie, precies zoals het verstuurd is.",
    filter: {
        pending: "Wacht",
        approved: "Goedgekeurd",
        rejected: "Geweigerd",
        expired: "Verlopen",
        all: "Alle",
    },
    status: {
        pending: "Wacht",
        executing: "Loopt",
        executed: "Uitgevoerd",
        failed: "Mislukt",
        rejected: "Geweigerd",
        expired: "Verlopen",
        cancelled: "Geannuleerd",
        unknown: "Uitkomst onbekend",
    },
    reason: {
        policy: "Beleid van het bedrijf",
        amount: "Boven het bedrag",
        integration: "Altijd voor deze integratie",
    },
    requested_at: "Gevraagd",
    integration: "Integratie",
    operation: "Handeling",
    what: "Inhoud",
    expires_at: "Verloopt",
    empty: "Geen verzoeken.",
    open: "Openen",
    back: "Terug naar de lijst",
    detail: "Verzoek tot goedkeuring",
    reason_label: "Reden",
    channel: "Kanaal",
    channel_api: "API",
    channel_mcp: "MCP (AI-assistent)",
    idempotency_key: "Idempotentiesleutel",
    raw_body: "Het verzoek precies zoals verstuurd",
    raw_hint:
        "Dit wordt uitgevoerd bij goedkeuring; het kan niet gewijzigd worden.",
    hash: "SHA-256",
    decided_by: "Beslist door",
    decided_at: "Beslist op",
    note: "Opmerking",
    note_placeholder: "Niet verplicht; de integratie ziet ze ook",
    result: "Resultaat",
    result_status: "HTTP-status",
    approve: "Goedkeuren en uitvoeren",
    reject: "Weigeren",
    confirm_approve:
        "Het verzoek wordt nu uitgevoerd namens de integratie. Doorgaan?",
    approved: "Goedgekeurd: {{status}}",
    rejected_done: "U hebt het verzoek geweigerd.",
    runs_as:
        "Bij goedkeuring loopt het verzoek met de huidige rechten van de integratie, niet met de uwe. Zonder recht op de handeling zelf kunt u het niet goedkeuren.",
    not_found: "Het verzoek is niet gevonden.",
    summary: {
        document: "Document",
        number: "Nummer",
        year: "Jaar",
        contact: "Relatie",
        name: "Naam",
        amount_net: "Bedrag excl. btw",
        send_peppol: "Via Peppol versturen",
    },
    documents: {
        invoice: "Factuur",
        quote: "Offerte",
        sales_order: "Verkooporder",
        delivery_note: "Levering",
        purchase_order: "Inkooporder",
        receipt: "Ontvangst",
        contact: "Relatie",
    },
    operations: {
        customers_create: "Relatie aanmaken",
        customers_update: "Relatie wijzigen",
        quotes_create: "Offerte aanmaken",
        quotes_issue: "Offerte uitgeven",
        sales_orders_create: "Verkooporder aanmaken",
        sales_orders_confirm: "Verkooporder bevestigen",
        delivery_notes_validate: "Levering valideren",
        invoices_create: "Factuur aanmaken",
        invoices_finalize: "Factuur definitief maken",
        invoices_credit: "Creditnota maken",
        purchase_invoices_create: "Aankoopfactuur aanmaken",
        purchase_orders_create: "Inkooporder aanmaken",
        purchase_orders_confirm: "Inkooporder bevestigen",
        purchase_receipts_validate: "Ontvangst valideren",
    },
    todo_pending: "Verzoeken die wachten op goedkeuring: {{count}}",
    policy: {
        title: "Goedkeuring",
        intro: "Welke verzoeken een persoon moet goedkeuren voor ze met de API-sleutel van een integratie (API of MCP) uitgevoerd worden. Goedkeuren doet een persoon met het recht op goedkeuringen en op de handeling zelf; nooit de integratie.",
        expiry_days: "Vervalt na (dagen)",
        expiry_hint:
            "Een verzoek vervalt na zoveel dagen zonder beslissing (1-30).",
        required: "Goedkeuring nodig",
        min_amount: "Alleen boven (excl. btw)",
        min_amount_hint: "Leeg: altijd. Een document zonder bedrag: altijd.",
        default_on: "standaard: ja",
        integrations: "Per integratie",
        mode: "Werking",
        mode_company: "Beleid van het bedrijf",
        mode_always: "Elke schrijfactie met goedkeuring",
        save: "Opslaan",
        saved: "Het goedkeuringsbeleid is opgeslagen.",
        inactive: "inactief",
    },
};
