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

/**
 * Hungarian texts of approvals (docs/approvals.md), kept apart so a build
 * without the module leaves them out (`OBVIA_FEATURES`,
 * docs/build-profiles.md).
 */
export const approvalsHu = {
    title: "Jóváhagyások",
    intro: "Integrációk kérései, amelyeket a cég szabálya szerint egy személynek jóvá kell hagynia, mielőtt végrehajtják őket. Jóváhagyáskor a kérés az integráció mostani jogaival fut le, pontosan úgy, ahogy beküldték.",
    filter: {
        pending: "Várakozik",
        approved: "Jóváhagyva",
        rejected: "Elutasítva",
        expired: "Lejárt",
        all: "Mind",
    },
    status: {
        pending: "Várakozik",
        executing: "Fut",
        executed: "Végrehajtva",
        failed: "Sikertelen",
        rejected: "Elutasítva",
        expired: "Lejárt",
        cancelled: "Visszavonva",
        unknown: "Ismeretlen kimenet",
    },
    reason: {
        policy: "A cég szabálya",
        amount: "Az összeghatár fölött",
        integration: "Ennél az integrációnál mindig",
    },
    requested_at: "Kérve",
    integration: "Integráció",
    operation: "Művelet",
    what: "Tartalom",
    expires_at: "Lejár",
    empty: "Nincs ilyen kérés.",
    open: "Megnyitás",
    back: "Vissza a listához",
    detail: "Jóváhagyási kérés",
    reason_label: "Ok",
    channel: "Csatorna",
    channel_api: "API",
    channel_mcp: "MCP (AI-asszisztens)",
    idempotency_key: "Idempotencia-kulcs",
    raw_body: "A kérés pontosan úgy, ahogy beküldték",
    raw_hint: "Ez fut le jóváhagyáskor; nem módosítható.",
    hash: "SHA-256",
    decided_by: "Döntött",
    decided_at: "Döntés ideje",
    note: "Megjegyzés",
    note_placeholder: "Nem kötelező; az integráció is látja",
    result: "Eredmény",
    result_status: "HTTP-állapot",
    approve: "Jóváhagyás és végrehajtás",
    reject: "Elutasítás",
    confirm_approve: "A kérés most lefut az integráció nevében. Folytatja?",
    approved: "Jóváhagyva: {{status}}",
    rejected_done: "A kérést elutasította.",
    runs_as:
        "Jóváhagyáskor a kérés az integráció mostani jogaival fut, nem az Önéivel. Nem hagyhatja jóvá, ha nincs joga magára a műveletre.",
    not_found: "A kérés nem található.",
    summary: {
        document: "Dokumentum",
        number: "Szám",
        year: "Év",
        contact: "Partner",
        name: "Név",
        amount_net: "Nettó összeg",
        send_peppol: "Peppolon küldve",
    },
    documents: {
        invoice: "Számla",
        quote: "Árajánlat",
        sales_order: "Rendelés",
        delivery_note: "Szállítólevél",
        purchase_order: "Beszerzési rendelés",
        receipt: "Bevételezés",
        contact: "Partner",
    },
    operations: {
        customers_create: "Partner létrehozása",
        customers_update: "Partner módosítása",
        quotes_create: "Árajánlat létrehozása",
        quotes_issue: "Árajánlat kiállítása",
        sales_orders_create: "Rendelés létrehozása",
        sales_orders_confirm: "Rendelés visszaigazolása",
        delivery_notes_validate: "Szállítólevél érvényesítése",
        invoices_create: "Számla létrehozása",
        invoices_finalize: "Számla véglegesítése",
        invoices_credit: "Jóváíró számla készítése",
        purchase_invoices_create: "Bejövő számla létrehozása",
        purchase_orders_create: "Beszerzési rendelés létrehozása",
        purchase_orders_confirm: "Beszerzési rendelés visszaigazolása",
        purchase_receipts_validate: "Bevételezés érvényesítése",
    },
    todo_pending: "Jóváhagyásra váró kérések: {{count}}",
    policy: {
        title: "Jóváhagyás",
        intro: "Mely kéréseket kell egy személynek jóváhagynia, mielőtt az integráció API-kulcsával (API vagy MCP) lefutnak. Jóváhagyni az a személy tud, akinek a jóváhagyásokhoz és magához a művelethez is van joga; soha nem maga az integráció.",
        expiry_days: "Lejárat (nap)",
        expiry_hint:
            "Egy kérés ennyi nap után lejár, ha senki nem döntött (1-30).",
        required: "Jóváhagyás kell",
        min_amount: "Csak e fölött (nettó)",
        min_amount_hint: "Üresen: mindig. Összeg nélküli dokumentumnál mindig.",
        default_on: "alapértelmezés: igen",
        integrations: "Integrációnként",
        mode: "Mód",
        mode_company: "A cég szabálya",
        mode_always: "Minden írás jóváhagyással",
        save: "Mentés",
        saved: "A jóváhagyási szabály mentve.",
        inactive: "kikapcsolt",
    },
};

/** The shape every language must follow for approvals. */
export type ApprovalsTranslation = typeof approvalsHu;
