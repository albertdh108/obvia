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

import type { ParseKeys, TFunction } from "i18next";

// The list page of each kind of record, keyed by the first part of its URL.
const LIST_TITLES = {
    adatbazis: "breadcrumb.database.list",
    vevo: "breadcrumb.customer.list",
    raktarkeszlet: "breadcrumb.stock.list",
    "raktarkeszlet-mozgas": "breadcrumb.stock_movement.list",
    "raktarkeszlet-foglalas": "breadcrumb.stock_reservation.list",
    termek: "breadcrumb.product.list",
    projekt: "breadcrumb.project.list",
    cimke: "breadcrumb.tag.list",
    feladat: "breadcrumb.task.list",
    felhasznalo: "breadcrumb.user.list",
    raktar: "breadcrumb.warehouse.list",
    szolgaltatas: "breadcrumb.service.list",
    munkalap: "breadcrumb.worksheet.list",
    "atadas-atvetel": "breadcrumb.handover.list",
    ado: "breadcrumb.tax.list",
    "fokonyvi-szamla": "breadcrumb.account.list",
    naplo: "breadcrumb.journal.list",
    "uzleti-ev": "breadcrumb.fiscal_year.list",
    konyveles: "breadcrumb.journal_entry.list",
    arajanlat: "breadcrumb.quote.list",
    szamla: "breadcrumb.invoice.list",
    rendeles: "breadcrumb.order.list",
    szallitolevel: "breadcrumb.delivery.list",
    "bejovo-szamla": "breadcrumb.purchase_invoice.list",
    "vamaru-nyilatkozat": "breadcrumb.import_declaration.list",
    bankkivonat: "breadcrumb.bank_statement.list",
    kifizetes: "breadcrumb.payment.list",
    "kifizetes-koteg": "breadcrumb.batch_payment.list",
    "peppol-postafiok": "breadcrumb.peppol_inbox",
    "afa-bevallas": "breadcrumb.vat_return.list",
    "fizetesi-felszolitas": "breadcrumb.followup.list",
    "beszerzesi-mellekkoltseg": "breadcrumb.landed_cost.list",
    "beszerzesi-rendeles": "nav.purchase_orders",
    bevetelezes: "nav.receipts",
    "targyi-eszkoz": "breadcrumb.asset.list",
} as const satisfies Record<string, ParseKeys>;

interface ParentPage {
    label: string;
    to: string;
}

/**
 * The pages above the current one, to click back to: the dashboard (or the
 * home page when logged out), then the list a record belongs to.
 */
export function parentPages(
    pathname: string,
    isLoggedIn: boolean,
    t: TFunction,
    search = "",
): ParentPage[] {
    const start: ParentPage = isLoggedIn
        ? { label: t("nav.dashboard"), to: "/vezerlopult" }
        : { label: t("nav.home"), to: "/" };
    if (pathname === start.to || pathname === "/") {
        return [];
    }
    const record =
        /^\/([^/]+)\/(letrehozas|modositas|reszletek|zaras|nyitomerleg)(\/|$)/.exec(
            pathname,
        );
    // A contact created from the supplier list belongs to that list.
    if (
        record?.[1] === "vevo" &&
        new URLSearchParams(search).get("role") === "supplier"
    ) {
        return [
            start,
            { label: t("breadcrumb.supplier.list"), to: "/beszallito/lista" },
        ];
    }
    if (record && record[1] in LIST_TITLES) {
        const base = record[1] as keyof typeof LIST_TITLES;
        return [start, { label: t(LIST_TITLES[base]), to: `/${base}/lista` }];
    }
    // The levels of the follow-up are opened from its list.
    if (pathname.startsWith("/fizetesi-felszolitas/szintek")) {
        return [
            start,
            {
                label: t("breadcrumb.followup.list"),
                to: "/fizetesi-felszolitas/lista",
            },
        ];
    }
    // The valuation settings are opened from the valuation report.
    if (pathname.startsWith("/keszletertekeles/beallitasok")) {
        return [
            start,
            { label: t("nav.stock_valuation"), to: "/keszletertekeles" },
        ];
    }
    // The general ledger card is opened from the trial balance.
    if (pathname.startsWith("/fokonyvi-karton")) {
        return [
            start,
            { label: t("nav.trial_balance"), to: "/fokonyvi-kivonat" },
        ];
    }
    return [start];
}
