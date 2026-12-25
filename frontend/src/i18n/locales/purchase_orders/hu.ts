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
 * Hungarian texts of purchase orders, kept apart so a build without the
 * module leaves them out (`OBVIA_FEATURES`, docs/build-profiles.md).
 */
export const purchaseOrdersHu = {
    add_line: "Sor hozzáadása",
    approval_amount: "Jóváhagyás e fölött (nettó)",
    approval_enabled: "Beszerzési rendelések jóváhagyása",
    approval_hint:
        "Ez az összeg a jóváhagyási határ fölött van: visszaigazolás után a rendelés jóváhagyásra vár.",
    approve: "Jóváhagyás",
    backorder: "Hátralékos bevételezés a most be nem érkezettre",
    bill_control: "Számlaellenőrzés",
    bill_control_hint:
        "Rendelt: a szállító a rendelt mennyiséget számlázza. Beérkezett: csak a beérkezettet (szolgáltatás mindig a rendelt szerint).",
    billed: "Számlázott",
    cancel: "Törlés",
    choose_order: "Válasszon beszerzési rendelést",
    confirm: "Rendelés visszaigazolása",
    create_bill: "Számla készítése",
    currency: "Pénznem",
    date_end: "Érvényes eddig",
    date_start: "Érvényes ettől",
    delay_days: "Szállítási idő (nap)",
    description: "Megnevezés",
    discount: "Kedvezmény %",
    done_date: "Bevételezve",
    draft_number: "Tervezet",
    edit: "Ajánlatkérés módosítása",
    email: "E-mail cím",
    expense_account: "A rendelésből készült számlák ráfordításszámlája",
    link_bill: "Kapcsolás a rendeléshez",
    lock: "Zárolás",
    lock_confirmed: "Visszaigazolt rendelések zárolása",
    match_title: "Háromutas egyeztetés",
    min_qty: "Minimális mennyiség",
    net: "Nettó",
    new: "Új ajánlatkérés",
    no_receipts: "Nincs bevételezés.",
    notes: "Megjegyzés",
    nothing: "Nincs rendelés.",
    not_linked: "Nincs kapcsolva",
    number: "Szám",
    open: "nyitott: {{value}}",
    order: "Beszerzési rendelés",
    order_date: "Rendelés dátuma",
    ordered: "Rendelt",
    order_line: "Rendeléssor",
    order_price: "Rendelési ár",
    origin: "Bevételezés",
    over_received: "Több a számlázott, mint a beérkezett",
    pdf: "PDF",
    planned_date: "Várható érkezés",
    price_off: "Az ár a tűréshatáron kívül",
    difference_failed: "Az árkülönbözet nincs könyvelve",
    unlink_bill: "Leválasztás a rendelésről",
    approval_only_approvers:
        "A jóváhagyást csak az módosíthatja, aki rendelést jóváhagyhat.",
    price_tolerance: "Ártűrés (%)",
    price_tolerance_block: "Tűréshatáron kívüli árú számla elutasítása",
    print: "Nyomtatás",
    product: "Termék",
    quantity: "Mennyiség",
    receive: "Termékek bevételezése",
    received: "Beérkezett",
    remove_line: "Sor törlése",
    return: "Visszaküldés",
    send: "Küldés",
    send_title: "Küldés e-mailben",
    sent: "Elküldve.",
    set_draft: "Vissza ajánlatkérésre",
    supplier: "Szállító",
    supplier_required: "Válasszon szállítót",
    to_receive: "Bevételezendő",
    to_return: "Visszaküldendő",
    total: "Összesen",
    total_net: "Nettó összesen",
    unit_price: "Egységár",
    unlock: "Zárolás feloldása",
    validate: "Érvényesítés",
    validated: "Érvényesítve; a készlet frissült.",
    validity: "Érvényesség",
    vat_rate: "ÁFA-kulcs",
    vendor_code: "Szállítói cikkszám",
    vendor_reference: "Szállítói hivatkozás",
    warehouse: "Raktár",
    view: "Beszerzési rendelés",
    receipt_view: "Bevételezés",
    status: {
        draft: "Ajánlatkérés",
        sent: "Ajánlatkérés elküldve",
        to_approve: "Jóváhagyásra vár",
        purchase: "Beszerzési rendelés",
        done: "Zárolva",
        cancel: "Törölve",
    },
    billing: {
        no: "Nincs számlázandó",
        to_bill: "Számlára vár",
        billed: "Teljesen számlázva",
    },
    receipt: {
        pending: "Nem érkezett be",
        partial: "Részben beérkezett",
        full: "Teljesen beérkezett",
    },
    receipt_state: {
        ready: "Kész",
        done: "Érvényesítve",
    },
    policy: {
        received: "Beérkezett mennyiség szerint",
        ordered: "Rendelt mennyiség szerint",
    },
    document: {
        receipt: "Bevételezés",
        return: "Visszaküldés",
        invoice: "Számla",
        credit_note: "Jóváíró számla",
    },
};

/** The shape every language must follow for purchase orders. */
export type PurchaseOrdersTranslation = typeof purchaseOrdersHu;
