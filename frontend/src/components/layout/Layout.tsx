/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import type { ReactNode } from "react";
import { Footer } from "./Footer";
import { TopBar } from "./TopBar";
import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Fragment } from "react";
import { Link, useLocation } from "react-router";
import { useAuth } from "@/hooks/use_auth";
import { parentPages } from "./parent_pages";
import { useTranslation } from "react-i18next";
import type { ParseKeys } from "i18next";

export function Layout({ children }: { children: ReactNode }) {
    const { t } = useTranslation();
    const { isLoggedIn } = useAuth();
    // Checked in order: the first path that occurs in the URL wins.
    const breadcrumbMap = {
        "/bejelentkezes": "nav.login",
        "/regisztracio": "nav.register",
        "/vezerlopult": "nav.dashboard",
        "/ajanlatkeres/lista": "nav.rfqs",
        "/beszerzesi-rendeles/letrehozas": "purchase_orders.new",
        "/beszerzesi-rendeles/modositas": "purchase_orders.edit",
        "/beszerzesi-rendeles/lista": "nav.purchase_orders",
        "/beszerzesi-rendeles/reszletek": "purchase_orders.view",
        "/szamlazando-beszerzes": "nav.purchase_to_bill",
        "/szallitoi-ar/lista": "nav.supplier_prices",
        "/beszerzes/beallitasok": "nav.purchase_settings",
        "/bevetelezes/lista": "nav.receipts",
        "/bevetelezes/reszletek": "purchase_orders.receipt_view",
        "/keszletertekeles/beallitasok": "stock_valuation.settings_title",
        "/keszletertekeles": "nav.stock_valuation",
        "/beszerzesi-mellekkoltseg/letrehozas": "landed_costs.new",
        "/beszerzesi-mellekkoltseg/lista": "nav.landed_costs",
        "/beszerzesi-mellekkoltseg/reszletek": "breadcrumb.landed_cost.view",
        "/targyi-eszkoz/letrehozas": "assets.new",
        "/targyi-eszkoz/lista": "nav.assets",
        "/targyi-eszkoz/reszletek": "breadcrumb.asset.view",
        "/eszkozmodell/lista": "nav.asset_models",
        "/penznem/lista": "nav.currencies",
        "/targyi-eszkoz-nyilvantartas": "nav.asset_register",
        "/adatbazis/letrehozas": "breadcrumb.database.create",
        "/adatbazis/modositas": "breadcrumb.database.edit",
        "/adatbazis/lista": "breadcrumb.database.list",
        "/adatbazis/reszletek": "breadcrumb.database.view",
        "/vevo/letrehozas": "breadcrumb.customer.create",
        "/vevo/modositas": "breadcrumb.customer.edit",
        "/vevo/lista": "breadcrumb.customer.list",
        "/vevo/reszletek": "breadcrumb.customer.view",
        "/beszallito/lista": "breadcrumb.supplier.list",
        "/bejovo-szamla/letrehozas": "breadcrumb.purchase_invoice.create",
        "/bejovo-szamla/modositas": "breadcrumb.purchase_invoice.edit",
        "/bejovo-szamla/lista": "breadcrumb.purchase_invoice.list",
        "/bejovo-szamla/reszletek": "breadcrumb.purchase_invoice.view",
        "/vamaru-nyilatkozat/letrehozas":
            "breadcrumb.import_declaration.create",
        "/vamaru-nyilatkozat/modositas": "breadcrumb.import_declaration.view",
        "/vamaru-nyilatkozat/lista": "breadcrumb.import_declaration.list",
        "/vamaru-nyilatkozat/reszletek": "breadcrumb.import_declaration.view",
        "/raktarkeszlet/letrehozas": "breadcrumb.stock.create",
        "/raktarkeszlet/modositas": "breadcrumb.stock.edit",
        "/raktarkeszlet/lista": "breadcrumb.stock.list",
        "/raktarkeszlet/reszletek": "breadcrumb.stock.view",
        "/raktarkeszlet-mozgas/letrehozas": "breadcrumb.stock_movement.create",
        "/raktarkeszlet-mozgas/lista": "breadcrumb.stock_movement.list",
        "/raktarkeszlet-mozgas/reszletek": "breadcrumb.stock_movement.view",
        "/raktarkeszlet-foglalas/letrehozas":
            "breadcrumb.stock_reservation.create",
        "/raktarkeszlet-foglalas/modositas":
            "breadcrumb.stock_reservation.edit",
        "/raktarkeszlet-foglalas/lista": "breadcrumb.stock_reservation.list",
        "/raktarkeszlet-foglalas/reszletek":
            "breadcrumb.stock_reservation.view",
        "/termek/letrehozas": "breadcrumb.product.create",
        "/termek/modositas": "breadcrumb.product.edit",
        "/termek/lista": "breadcrumb.product.list",
        "/termek/reszletek": "breadcrumb.product.view",
        "/projekt/letrehozas": "breadcrumb.project.create",
        "/projekt/modositas": "breadcrumb.project.edit",
        "/projekt/lista": "breadcrumb.project.list",
        "/projekt/reszletek": "breadcrumb.project.view",
        "/cimke/letrehozas": "breadcrumb.tag.create",
        "/cimke/modositas": "breadcrumb.tag.edit",
        "/cimke/lista": "breadcrumb.tag.list",
        "/cimke/reszletek": "breadcrumb.tag.view",
        "/feladat/letrehozas": "breadcrumb.task.create",
        "/feladat/modositas": "breadcrumb.task.edit",
        "/feladat/lista": "breadcrumb.task.list",
        "/feladat/reszletek": "breadcrumb.task.view",
        "/felhasznalo/letrehozas": "breadcrumb.user.create",
        "/felhasznalo/modositas": "breadcrumb.user.edit",
        "/felhasznalo/lista": "breadcrumb.user.list",
        "/felhasznalo/reszletek": "breadcrumb.user.view",
        "/raktar/letrehozas": "breadcrumb.warehouse.create",
        "/raktar/modositas": "breadcrumb.warehouse.edit",
        "/raktar/lista": "breadcrumb.warehouse.list",
        "/raktar/reszletek": "breadcrumb.warehouse.view",
        "/szolgaltatas/letrehozas": "breadcrumb.service.create",
        "/szolgaltatas/modositas": "breadcrumb.service.edit",
        "/szolgaltatas/lista": "breadcrumb.service.list",
        "/szolgaltatas/reszletek": "breadcrumb.service.view",
        "/munkalap/letrehozas": "breadcrumb.worksheet.create",
        "/munkalap/modositas": "breadcrumb.worksheet.edit",
        "/munkalap/lista": "breadcrumb.worksheet.list",
        "/munkalap/reszletek": "breadcrumb.worksheet.view",
        "/atadas-atvetel/letrehozas": "breadcrumb.handover.create",
        "/atadas-atvetel/modositas": "breadcrumb.handover.edit",
        "/atadas-atvetel/lista": "breadcrumb.handover.list",
        "/atadas-atvetel/reszletek": "breadcrumb.handover.view",
        "/ado/letrehozas": "breadcrumb.tax.create",
        "/ado/modositas": "breadcrumb.tax.edit",
        "/ado/lista": "breadcrumb.tax.list",
        "/ado/reszletek": "breadcrumb.tax.view",
        "/fokonyvi-szamla/letrehozas": "breadcrumb.account.create",
        "/fokonyvi-szamla/modositas": "breadcrumb.account.edit",
        "/fokonyvi-szamla/lista": "breadcrumb.account.list",
        "/fokonyvi-szamla/reszletek": "breadcrumb.account.view",
        "/naplo/letrehozas": "breadcrumb.journal.create",
        "/naplo/modositas": "breadcrumb.journal.edit",
        "/naplo/lista": "breadcrumb.journal.list",
        "/uzleti-ev/letrehozas": "breadcrumb.fiscal_year.create",
        "/uzleti-ev/modositas": "breadcrumb.fiscal_year.edit",
        "/uzleti-ev/lista": "breadcrumb.fiscal_year.list",
        "/uzleti-ev/zaras": "breadcrumb.fiscal_year.close",
        "/uzleti-ev/nyitomerleg": "breadcrumb.fiscal_year.opening_balance",
        "/konyveles/letrehozas": "breadcrumb.journal_entry.create",
        "/konyveles/modositas": "breadcrumb.journal_entry.edit",
        "/konyveles/lista": "breadcrumb.journal_entry.list",
        "/konyveles/reszletek": "breadcrumb.journal_entry.view",
        "/arajanlat/letrehozas": "breadcrumb.quote.create",
        "/arajanlat/modositas": "breadcrumb.quote.edit",
        "/arajanlat/lista": "breadcrumb.quote.list",
        "/arajanlat/reszletek": "breadcrumb.quote.view",
        "/szamla/letrehozas": "breadcrumb.invoice.create",
        "/szamla/modositas": "breadcrumb.invoice.edit",
        "/szamla/lista": "breadcrumb.invoice.list",
        "/szamla/reszletek": "breadcrumb.invoice.view",
        "/rendeles/letrehozas": "breadcrumb.order.create",
        "/rendeles/modositas": "breadcrumb.order.edit",
        "/rendeles/lista": "breadcrumb.order.list",
        "/rendeles/reszletek": "breadcrumb.order.view",
        "/szamlazando-rendeles": "breadcrumb.order.to_invoice",
        "/szallitolevel/lista": "breadcrumb.delivery.list",
        "/szallitolevel/reszletek": "breadcrumb.delivery.view",
        "/kifizetes/lista": "breadcrumb.payment.list",
        "/kifizetes-koteg/lista": "breadcrumb.batch_payment.list",
        "/kifizetes-koteg/reszletek": "breadcrumb.batch_payment.view",
        "/bankkivonat/lista": "breadcrumb.bank_statement.list",
        "/bankkivonat/reszletek": "breadcrumb.bank_statement.view",
        "/peppol-postafiok/lista": "breadcrumb.peppol_inbox",
        "/afa-bevallas/lista": "breadcrumb.vat_return.list",
        "/afa-bevallas/reszletek": "breadcrumb.vat_return.view",
        "/afa-lista/ugyfel": "breadcrumb.client_listing",
        "/afa-lista/kozossegi": "breadcrumb.intra_listing",
        "/fiche-28150": "breadcrumb.fiches_28150",
        "/eves-beszamolo": "breadcrumb.annual_accounts",
        "/fokonyvi-kivonat": "nav.trial_balance",
        "/fokonyvi-karton": "nav.general_ledger",
        "/vevo-korosites": "nav.aged_receivable",
        "/szallito-korosites": "nav.aged_payable",
        "/partnerkarton": "nav.partner_ledger",
        "/fizetesi-felszolitas/lista": "breadcrumb.followup.list",
        "/fizetesi-felszolitas/reszletek": "breadcrumb.followup.view",
        "/fizetesi-felszolitas/szintek": "breadcrumb.followup.levels",
        "/felhasznalo/beallitasok": "nav.my_account",
        "/ceg/beallitasok": "nav.company_settings",
        "/tagok": "nav.members",
        "/meghivok": "nav.invitations",
        "/szerepkorok": "nav.roles",
        "/hozzaferesi-naplo": "nav.audit_log",
        "/alkalmazasok": "nav.modules",
        "/meghivas": "access.landing.title",
        "/": "nav.home",
    } as const satisfies Record<string, ParseKeys>;
    const { pathname, search } = useLocation();
    const supplierRole = new URLSearchParams(search).get("role") === "supplier";
    let currentTitle = "";
    const match = (
        Object.keys(breadcrumbMap) as (keyof typeof breadcrumbMap)[]
    ).filter((key) => {
        return pathname.includes(key);
    });
    if (match.length > 0) {
        currentTitle =
            match[0] === "/vevo/letrehozas" && supplierRole
                ? t("breadcrumb.supplier.create")
                : t(breadcrumbMap[match[0]]);
    }
    const trail = parentPages(pathname, isLoggedIn, t, search);
    return (
        <div className="flex min-h-svh flex-col">
            <TopBar />
            {pathname === "/vezerlopult" || pathname === "/" ? null : (
                <Breadcrumb className="border-b px-4 py-2">
                    <BreadcrumbList>
                        {trail.map((page) => (
                            <Fragment key={page.to}>
                                <BreadcrumbItem>
                                    <BreadcrumbLink asChild>
                                        <Link to={page.to}>{page.label}</Link>
                                    </BreadcrumbLink>
                                </BreadcrumbItem>
                                <BreadcrumbSeparator />
                            </Fragment>
                        ))}
                        <BreadcrumbItem>
                            <BreadcrumbPage>{currentTitle}</BreadcrumbPage>
                        </BreadcrumbItem>
                    </BreadcrumbList>
                </Breadcrumb>
            )}
            <div className="flex flex-1 flex-col gap-4 p-4">
                <main className="flex-1 container mx-auto px-4 py-6">
                    {children}
                </main>
                <Footer />
            </div>
        </div>
    );
}
