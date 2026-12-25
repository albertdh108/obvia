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

import type { PurchaseOrdersTranslation } from "./hu";

/** Dutch texts of purchase orders (see `./hu.ts`). */
export const purchaseOrdersNl: PurchaseOrdersTranslation = {
    add_line: "Lijn toevoegen",
    approval_amount: "Goedkeuren boven (excl. btw)",
    approval_enabled: "Inkooporders goedkeuren",
    approval_hint:
        "Dit bedrag ligt boven de goedkeuringsgrens: na het bevestigen wacht het order op goedkeuring.",
    approve: "Goedkeuren",
    backorder: "Backorder maken voor wat nu niet ontvangen is",
    bill_control: "Factuurcontrole",
    bill_control_hint:
        "Besteld: de leverancier factureert de bestelde hoeveelheid. Ontvangen: alleen wat ontvangen is (diensten altijd zoals besteld).",
    billed: "Gefactureerd",
    cancel: "Annuleren",
    choose_order: "Kies een inkooporder",
    confirm: "Order bevestigen",
    create_bill: "Factuur aanmaken",
    currency: "Munt",
    date_end: "Geldig tot",
    date_start: "Geldig vanaf",
    delay_days: "Levertijd (dagen)",
    description: "Omschrijving",
    discount: "Korting %",
    done_date: "Ontvangen op",
    draft_number: "Concept",
    edit: "Offerteaanvraag wijzigen",
    email: "E-mailadres",
    expense_account: "Kostenrekening van facturen uit orders",
    link_bill: "Aan het order koppelen",
    lock: "Vergrendelen",
    lock_confirmed: "Bevestigde orders vergrendelen",
    match_title: "Driewegcontrole",
    min_qty: "Minimum aantal",
    net: "Netto",
    new: "Nieuwe offerteaanvraag",
    no_receipts: "Geen ontvangsten.",
    notes: "Opmerkingen",
    nothing: "Geen orders.",
    not_linked: "Niet gekoppeld",
    number: "Nummer",
    open: "open: {{value}}",
    order: "Inkooporder",
    order_date: "Besteldatum",
    ordered: "Besteld",
    order_line: "Orderlijn",
    order_price: "Orderprijs",
    origin: "Ontvangst van",
    over_received: "Meer gefactureerd dan ontvangen",
    pdf: "PDF",
    planned_date: "Verwachte aankomst",
    price_off: "Prijs buiten de tolerantie",
    difference_failed: "Prijsverschil niet geboekt",
    unlink_bill: "Loskoppelen van het order",
    approval_only_approvers:
        "Alleen wie orders mag goedkeuren, kan de goedkeuring wijzigen.",
    price_tolerance: "Prijstolerantie (%)",
    price_tolerance_block:
        "Factuur met een prijs buiten de tolerantie weigeren",
    print: "Afdrukken",
    product: "Product",
    quantity: "Aantal",
    receive: "Producten ontvangen",
    received: "Ontvangen",
    remove_line: "Lijn verwijderen",
    return: "Retour",
    send: "Versturen",
    send_title: "Per e-mail versturen",
    sent: "Verstuurd.",
    set_draft: "Terug naar offerteaanvraag",
    supplier: "Leverancier",
    supplier_required: "Kies een leverancier",
    to_receive: "Te ontvangen",
    to_return: "Te retourneren",
    total: "Totaal",
    total_net: "Totaal (excl. btw)",
    unit_price: "Eenheidsprijs",
    unlock: "Ontgrendelen",
    validate: "Valideren",
    validated: "Gevalideerd; de voorraad is bijgewerkt.",
    validity: "Geldigheid",
    vat_rate: "Btw-tarief",
    vendor_code: "Code leverancier",
    vendor_reference: "Referentie leverancier",
    warehouse: "Magazijn",
    view: "Inkooporder",
    receipt_view: "Ontvangst",
    status: {
        draft: "Offerteaanvraag",
        sent: "Offerteaanvraag verstuurd",
        to_approve: "Te keuren",
        purchase: "Inkooporder",
        done: "Vergrendeld",
        cancel: "Geannuleerd",
    },
    billing: {
        no: "Niets te factureren",
        to_bill: "Wacht op factuur",
        billed: "Volledig gefactureerd",
    },
    receipt: {
        pending: "Niet ontvangen",
        partial: "Gedeeltelijk ontvangen",
        full: "Volledig ontvangen",
    },
    receipt_state: {
        ready: "Klaar",
        done: "Gevalideerd",
    },
    policy: {
        received: "Op ontvangen hoeveelheden",
        ordered: "Op bestelde hoeveelheden",
    },
    document: {
        receipt: "Ontvangst",
        return: "Retour",
        invoice: "Factuur",
        credit_note: "Creditnota",
    },
};
