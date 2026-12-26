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

import React, { Suspense, lazy } from "react";
import { Link, Navigate, Route, Routes, useLocation } from "react-router";
import { useOnboarding } from "@/components/modules/countries/lib/use_onboarding";
import { Layout } from "@/components/layout/Layout";
import { AccessGate } from "@/components/modules/access/AccessGate";
import { TwoFactorGate } from "@/components/modules/two_factor/TwoFactorGate";
import type { RootState } from "./store";
import { useAppSelector } from "./store/hooks";
import { Toaster } from "@/components/ui/toast";
import { useTranslation } from "react-i18next";

const LandingPage = lazy(
    () => import("@/components/modules/landing_page/LandingPage"),
);
const Login = lazy(() => import("@/components/modules/auth/Login"));
const Register = lazy(() => import("@/components/modules/auth/Register"));
const ForgottenPassword = lazy(
    () => import("@/components/modules/auth/ForgottenPassword"),
);
const EmailVerification = lazy(
    () => import("@/components/modules/auth/EmailVerification"),
);
const Dashboard = lazy(
    () => import("@/components/modules/dashboard/Dashboard"),
);
const Settings = lazy(() => import("@/components/modules/settings/Settings"));
const CompanySettings = lazy(
    () => import("@/components/modules/settings/CompanySettings"),
);
const Onboarding = lazy(
    () => import("@/components/modules/countries/Onboarding"),
);

const CustomerEdit = lazy(() => import("@/components/modules/customers/Edit"));
const CustomerList = lazy(() => import("@/components/modules/customers/List"));
const CustomerView = lazy(() => import("@/components/modules/customers/View"));
const PurchaseList = lazy(() => import("@/components/modules/purchases/List"));
const PurchaseEdit = lazy(() => import("@/components/modules/purchases/Edit"));
const PurchaseView = lazy(() => import("@/components/modules/purchases/View"));
const ImportList = lazy(
    () => import("@/components/modules/import_declarations/List"),
);
const ImportEdit = lazy(
    () => import("@/components/modules/import_declarations/Edit"),
);
const BankStatementList = lazy(
    () => import("@/components/modules/bank_statements/List"),
);
const BankStatementView = lazy(
    () => import("@/components/modules/bank_statements/View"),
);
const PaymentList = lazy(() => import("@/components/modules/payments/List"));
const BatchPayments = lazy(
    () => import("@/components/modules/payments/Batches"),
);
const BatchPaymentView = lazy(
    () => import("@/components/modules/payments/BatchView"),
);
const PeppolInbox = lazy(() => import("@/components/modules/peppol/Inbox"));
const VatReturnList = lazy(
    () => import("@/components/modules/vat_returns/List"),
);
const VatReturnView = lazy(
    () => import("@/components/modules/vat_returns/View"),
);
const Fiches28150 = lazy(
    () => import("@/components/modules/fiches_28150/Report"),
);
const AnnualAccounts = lazy(
    () => import("@/components/modules/annual_accounts/AnnualAccounts"),
);
const VatClientListing = lazy(
    () => import("@/components/modules/vat_returns/ClientListing"),
);
const VatIntraListing = lazy(
    () => import("@/components/modules/vat_returns/IntraListing"),
);

const InventoryEdit = lazy(() => import("@/components/modules/inventory/Edit"));
const InventoryList = lazy(() => import("@/components/modules/inventory/List"));
const InventoryView = lazy(() => import("@/components/modules/inventory/View"));

const InventoryMovementsEdit = lazy(
    () => import("@/components/modules/inventory_movements/Edit"),
);
const InventoryMovementsList = lazy(
    () => import("@/components/modules/inventory_movements/List"),
);
const InventoryMovementsView = lazy(
    () => import("@/components/modules/inventory_movements/View"),
);

const InventoryReservationsEdit = lazy(
    () => import("@/components/modules/inventory_reservations/Edit"),
);
const InventoryReservationsList = lazy(
    () => import("@/components/modules/inventory_reservations/List"),
);
const InventoryReservationsView = lazy(
    () => import("@/components/modules/inventory_reservations/View"),
);

const ProductsEdit = lazy(() => import("@/components/modules/products/Edit"));
const ProductsList = lazy(() => import("@/components/modules/products/List"));
const ProductsView = lazy(() => import("@/components/modules/products/View"));

const TasksEdit = lazy(() => import("@/components/modules/tasks/Edit"));
const TasksList = lazy(() => import("@/components/modules/tasks/List"));
const TasksView = lazy(() => import("@/components/modules/tasks/View"));

const WarehousesEdit = lazy(
    () => import("@/components/modules/warehouses/Edit"),
);
const WarehousesList = lazy(
    () => import("@/components/modules/warehouses/List"),
);
const WarehousesView = lazy(
    () => import("@/components/modules/warehouses/View"),
);

const WorksheetsEdit = lazy(
    () => import("@/components/modules/worksheets/Edit"),
);
const WorksheetsList = lazy(
    () => import("@/components/modules/worksheets/List"),
);
const WorksheetsView = lazy(
    () => import("@/components/modules/worksheets/View"),
);

const TenantsEdit = lazy(() => import("@/components/modules/databases/Edit"));
const TenantsList = lazy(() => import("@/components/modules/databases/List"));
const TenantsView = lazy(() => import("@/components/modules/databases/View"));

const TaxesEdit = lazy(() => import("@/components/modules/taxes/Edit"));
const TaxesList = lazy(() => import("@/components/modules/taxes/List"));
const TaxesView = lazy(() => import("@/components/modules/taxes/View"));

const ServicesEdit = lazy(() => import("@/components/modules/services/Edit"));
const ServicesList = lazy(() => import("@/components/modules/services/List"));
const ServicesView = lazy(() => import("@/components/modules/services/View"));

const HandoverAndAcceptanceEdit = lazy(
    () => import("@/components/modules/handover_and_acceptance/Edit"),
);
const HandoverAndAcceptanceList = lazy(
    () => import("@/components/modules/handover_and_acceptance/List"),
);
const HandoverAndAcceptanceView = lazy(
    () => import("@/components/modules/handover_and_acceptance/View"),
);

const AccountsEdit = lazy(() => import("@/components/modules/accounts/Edit"));
const AccountsList = lazy(() => import("@/components/modules/accounts/List"));
const AccountsView = lazy(() => import("@/components/modules/accounts/View"));
const FiscalYearsEdit = lazy(
    () => import("@/components/modules/fiscal_years/Edit"),
);
const FiscalYearsList = lazy(
    () => import("@/components/modules/fiscal_years/List"),
);
const YearEndClose = lazy(() => import("@/components/modules/year_end/Close"));
const OpeningBalance = lazy(
    () => import("@/components/modules/opening_balances/OpeningBalance"),
);
const JournalsEdit = lazy(() => import("@/components/modules/journals/Edit"));
const JournalsList = lazy(() => import("@/components/modules/journals/List"));
const JournalEntriesEdit = lazy(
    () => import("@/components/modules/journal_entries/Edit"),
);
const JournalEntriesList = lazy(
    () => import("@/components/modules/journal_entries/List"),
);
const JournalEntriesView = lazy(
    () => import("@/components/modules/journal_entries/View"),
);
const QuotesEdit = lazy(() => import("@/components/modules/quotes/Edit"));
const QuotesList = lazy(() => import("@/components/modules/quotes/List"));
const QuotesView = lazy(() => import("@/components/modules/quotes/View"));
const InvoicesEdit = lazy(() => import("@/components/modules/invoices/Edit"));
const InvoicesList = lazy(() => import("@/components/modules/invoices/List"));
const InvoicesView = lazy(() => import("@/components/modules/invoices/View"));
const OrdersEdit = lazy(() => import("@/components/modules/sales_orders/Edit"));
const OrdersList = lazy(() => import("@/components/modules/sales_orders/List"));
const OrdersView = lazy(() => import("@/components/modules/sales_orders/View"));
const OrdersToInvoice = lazy(
    () => import("@/components/modules/sales_orders/ToInvoice"),
);
const DeliveriesList = lazy(
    () => import("@/components/modules/deliveries/List"),
);
const DeliveriesView = lazy(
    () => import("@/components/modules/deliveries/View"),
);
const StockValuationReport = lazy(
    () => import("@/components/modules/stock_valuation/Report"),
);
const StockValuationSettings = lazy(
    () => import("@/components/modules/stock_valuation/Settings"),
);
const LandedCostList = lazy(
    () => import("@/components/modules/stock_valuation/LandedCostList"),
);
const LandedCostEdit = lazy(
    () => import("@/components/modules/stock_valuation/LandedCostEdit"),
);
const AssetList = lazy(() => import("@/components/modules/assets/List"));
const AssetEdit = lazy(() => import("@/components/modules/assets/Edit"));
const AssetModels = lazy(() => import("@/components/modules/assets/Models"));
const AssetRegister = lazy(
    () => import("@/components/modules/assets/Register"),
);
const FollowupList = lazy(() => import("@/components/modules/followup/List"));
const FollowupView = lazy(() => import("@/components/modules/followup/View"));
const FollowupLevels = lazy(
    () => import("@/components/modules/followup/Levels"),
);
const AgedReceivable = lazy(() =>
    import("@/components/modules/accounting_reports/AgedBalance").then((m) => ({
        default: m.AgedReceivable,
    })),
);
const AgedPayable = lazy(() =>
    import("@/components/modules/accounting_reports/AgedBalance").then((m) => ({
        default: m.AgedPayable,
    })),
);
const PartnerLedger = lazy(
    () => import("@/components/modules/accounting_reports/PartnerLedger"),
);
const TrialBalance = lazy(
    () => import("@/components/modules/accounting_reports/TrialBalance"),
);
const GeneralLedger = lazy(
    () => import("@/components/modules/accounting_reports/GeneralLedger"),
);

const Members = lazy(() => import("@/components/modules/access/admin/Members"));
const Invitations = lazy(
    () => import("@/components/modules/access/admin/Invitations"),
);
const Roles = lazy(() => import("@/components/modules/access/admin/Roles"));
const Apps = lazy(() => import("@/components/modules/apps_admin/Apps"));
const Integrations = lazy(
    () => import("@/components/modules/integrations/Integrations"),
);
const DataExport = lazy(
    () => import("@/components/modules/integrations/DataExport"),
);
const DataImport = lazy(
    () => import("@/components/modules/data_import/DataImport"),
);
const AuditLog = lazy(
    () => import("@/components/modules/access/admin/AuditLog"),
);
const InvitationLanding = lazy(
    () => import("@/components/modules/access/admin/InvitationLanding"),
);

type RouteComponent = React.ComponentType<object>;

interface RouteConfig {
    path: string;
    element: RouteComponent;
    isPrivate?: boolean;
}

/**
 * The pages of approvals (docs/approvals.md); left out of a build without
 * the feature `approvals`, like {@link purchaseOrderRoutes}.
 */
function approvalRoutes(): RouteConfig[] {
    const ApprovalList = lazy(
        () => import("@/components/modules/approvals/ApprovalList"),
    );
    const ApprovalView = lazy(
        () => import("@/components/modules/approvals/ApprovalView"),
    );
    return [
        { path: "/jovahagyas/lista", element: ApprovalList, isPrivate: true },
        {
            path: "/jovahagyas/reszletek/:id",
            element: ApprovalView,
            isPrivate: true,
        },
    ];
}

/**
 * The pages of purchase orders. A build for a server without the feature
 * `purchase-orders` (`OBVIA_FEATURES`, docs/build-profiles.md) never calls
 * this, so its screens are not in the build; in the full build the menu
 * still follows the company's apps (ADR 0017).
 */
function purchaseOrderRoutes(): RouteConfig[] {
    const PurchaseRfqList = lazy(
        () => import("@/components/modules/purchase_orders/RfqList"),
    );
    const PurchaseOrderList = lazy(
        () => import("@/components/modules/purchase_orders/PurchaseOrderList"),
    );
    const PurchaseToBill = lazy(
        () => import("@/components/modules/purchase_orders/ToBill"),
    );
    const PurchaseOrderEdit = lazy(
        () => import("@/components/modules/purchase_orders/Edit"),
    );
    const PurchaseOrderView = lazy(
        () => import("@/components/modules/purchase_orders/View"),
    );
    const SupplierPrices = lazy(
        () => import("@/components/modules/purchase_orders/SupplierPrices"),
    );
    const PurchaseSettings = lazy(
        () => import("@/components/modules/purchase_orders/Settings"),
    );
    const ReceiptList = lazy(
        () => import("@/components/modules/purchase_orders/ReceiptList"),
    );
    const ReceiptView = lazy(
        () => import("@/components/modules/purchase_orders/ReceiptView"),
    );
    return [
        {
            path: "/ajanlatkeres/lista",
            element: PurchaseRfqList,
            isPrivate: true,
        },
        {
            path: "/beszerzesi-rendeles/lista",
            element: PurchaseOrderList,
            isPrivate: true,
        },
        {
            path: "/beszerzesi-rendeles/letrehozas",
            element: PurchaseOrderEdit,
            isPrivate: true,
        },
        {
            path: "/beszerzesi-rendeles/modositas/:id",
            element: PurchaseOrderEdit,
            isPrivate: true,
        },
        {
            path: "/beszerzesi-rendeles/reszletek/:id",
            element: PurchaseOrderView,
            isPrivate: true,
        },
        {
            path: "/szamlazando-beszerzes",
            element: PurchaseToBill,
            isPrivate: true,
        },
        {
            path: "/szallitoi-ar/lista",
            element: SupplierPrices,
            isPrivate: true,
        },
        {
            path: "/beszerzes/beallitasok",
            element: PurchaseSettings,
            isPrivate: true,
        },
        { path: "/bevetelezes/lista", element: ReceiptList, isPrivate: true },
        {
            path: "/bevetelezes/reszletek/:id",
            element: ReceiptView,
            isPrivate: true,
        },
    ];
}

function crudRoutes(
    basePath: string,
    Edit: RouteComponent,
    List: RouteComponent,
    View: RouteComponent,
): RouteConfig[] {
    return [
        { path: `/${basePath}/letrehozas`, element: Edit, isPrivate: true },
        { path: `/${basePath}/modositas/:id`, element: Edit, isPrivate: true },
        { path: `/${basePath}/lista`, element: List, isPrivate: true },
        { path: `/${basePath}/reszletek/:id`, element: View, isPrivate: true },
    ];
}

const ONBOARDING_PATH = "/elso-inditas";

const ROUTE_CONFIGS: RouteConfig[] = [
    {
        path: "/",
        element: LandingPage,
        isPrivate: false,
    },
    { path: "/bejelentkezes", element: Login, isPrivate: false },
    { path: "/regisztracio", element: Register, isPrivate: false },
    {
        path: "/email_megerosites/:id",
        element: EmailVerification,
        isPrivate: false,
    },
    {
        path: "/elfelejtett_jelszo",
        element: ForgottenPassword,
        isPrivate: false,
    },
    {
        path: "/elfelejtett_jelszo/:id",
        element: ForgottenPassword,
        isPrivate: false,
    },

    // The invitation link: the token is in the fragment (#), public.
    { path: "/meghivas", element: InvitationLanding, isPrivate: false },

    { path: "/felhasznalo/beallitasok", element: Settings, isPrivate: true },
    { path: "/ceg/beallitasok", element: CompanySettings, isPrivate: true },
    { path: "/tagok", element: Members, isPrivate: true },
    { path: "/meghivok", element: Invitations, isPrivate: true },
    { path: "/szerepkorok", element: Roles, isPrivate: true },
    { path: "/hozzaferesi-naplo", element: AuditLog, isPrivate: true },
    { path: "/alkalmazasok", element: Apps, isPrivate: true },
    { path: "/integraciok", element: Integrations, isPrivate: true },
    { path: "/adat-export", element: DataExport, isPrivate: true },
    { path: "/adat-import", element: DataImport, isPrivate: true },
    { path: "/vezerlopult", element: Dashboard, isPrivate: true },
    { path: ONBOARDING_PATH, element: Onboarding, isPrivate: true },

    ...crudRoutes("adatbazis", TenantsEdit, TenantsList, TenantsView),
    ...crudRoutes("vevo", CustomerEdit, CustomerList, CustomerView),
    {
        path: "/beszallito/lista",
        element: () => <CustomerList role="supplier" />,
        isPrivate: true,
    },
    ...crudRoutes("bejovo-szamla", PurchaseEdit, PurchaseList, PurchaseView),
    ...crudRoutes("vamaru-nyilatkozat", ImportEdit, ImportList, ImportEdit),
    ...crudRoutes("raktarkeszlet", InventoryEdit, InventoryList, InventoryView),
    ...crudRoutes("termek", ProductsEdit, ProductsList, ProductsView),
    ...crudRoutes("feladat", TasksEdit, TasksList, TasksView),
    ...crudRoutes("raktar", WarehousesEdit, WarehousesList, WarehousesView),
    ...crudRoutes("munkalap", WorksheetsEdit, WorksheetsList, WorksheetsView),
    ...crudRoutes("ado", TaxesEdit, TaxesList, TaxesView),
    ...crudRoutes("fokonyvi-szamla", AccountsEdit, AccountsList, AccountsView),
    ...crudRoutes(
        "konyveles",
        JournalEntriesEdit,
        JournalEntriesList,
        JournalEntriesView,
    ),
    ...crudRoutes("arajanlat", QuotesEdit, QuotesList, QuotesView),
    ...crudRoutes("szamla", InvoicesEdit, InvoicesList, InvoicesView),
    ...crudRoutes("rendeles", OrdersEdit, OrdersList, OrdersView),
    {
        path: "/szamlazando-rendeles",
        element: OrdersToInvoice,
        isPrivate: true,
    },
    { path: "/szallitolevel/lista", element: DeliveriesList, isPrivate: true },
    {
        path: "/szallitolevel/reszletek/:id",
        element: DeliveriesView,
        isPrivate: true,
    },
    { path: "/naplo/letrehozas", element: JournalsEdit, isPrivate: true },
    { path: "/naplo/modositas/:id", element: JournalsEdit, isPrivate: true },
    { path: "/naplo/lista", element: JournalsList, isPrivate: true },
    { path: "/bankkivonat/lista", element: BankStatementList, isPrivate: true },
    { path: "/kifizetes/lista", element: PaymentList, isPrivate: true },
    { path: "/kifizetes-koteg/lista", element: BatchPayments, isPrivate: true },
    {
        path: "/kifizetes-koteg/reszletek/:id",
        element: BatchPaymentView,
        isPrivate: true,
    },
    { path: "/peppol-postafiok/lista", element: PeppolInbox, isPrivate: true },
    { path: "/afa-bevallas/lista", element: VatReturnList, isPrivate: true },
    {
        path: "/afa-bevallas/reszletek/:id",
        element: VatReturnView,
        isPrivate: true,
    },
    { path: "/afa-lista/ugyfel", element: VatClientListing, isPrivate: true },
    { path: "/fiche-28150", element: Fiches28150, isPrivate: true },
    { path: "/eves-beszamolo", element: AnnualAccounts, isPrivate: true },
    { path: "/afa-lista/kozossegi", element: VatIntraListing, isPrivate: true },
    {
        path: "/bankkivonat/reszletek/:id",
        element: BankStatementView,
        isPrivate: true,
    },
    {
        path: "/uzleti-ev/letrehozas",
        element: FiscalYearsEdit,
        isPrivate: true,
    },
    {
        path: "/uzleti-ev/modositas/:id",
        element: FiscalYearsEdit,
        isPrivate: true,
    },
    { path: "/uzleti-ev/lista", element: FiscalYearsList, isPrivate: true },
    { path: "/uzleti-ev/zaras/:id", element: YearEndClose, isPrivate: true },
    {
        path: "/uzleti-ev/nyitomerleg/:id",
        element: OpeningBalance,
        isPrivate: true,
    },
    { path: "/fokonyvi-kivonat", element: TrialBalance, isPrivate: true },
    { path: "/vevo-korosites", element: AgedReceivable, isPrivate: true },
    { path: "/szallito-korosites", element: AgedPayable, isPrivate: true },
    { path: "/partnerkarton", element: PartnerLedger, isPrivate: true },
    {
        path: "/fizetesi-felszolitas/lista",
        element: FollowupList,
        isPrivate: true,
    },
    {
        path: "/fizetesi-felszolitas/reszletek/:id",
        element: FollowupView,
        isPrivate: true,
    },
    {
        path: "/fizetesi-felszolitas/szintek",
        element: FollowupLevels,
        isPrivate: true,
    },
    { path: "/fokonyvi-karton", element: GeneralLedger, isPrivate: true },
    ...(__OBVIA_PURCHASE_ORDERS__ ? purchaseOrderRoutes() : []),
    ...(__OBVIA_APPROVALS__ ? approvalRoutes() : []),
    {
        path: "/keszletertekeles",
        element: StockValuationReport,
        isPrivate: true,
    },
    {
        path: "/keszletertekeles/beallitasok",
        element: StockValuationSettings,
        isPrivate: true,
    },
    {
        path: "/beszerzesi-mellekkoltseg/lista",
        element: LandedCostList,
        isPrivate: true,
    },
    {
        path: "/beszerzesi-mellekkoltseg/letrehozas",
        element: LandedCostEdit,
        isPrivate: true,
    },
    {
        path: "/beszerzesi-mellekkoltseg/reszletek/:id",
        element: LandedCostEdit,
        isPrivate: true,
    },
    { path: "/targyi-eszkoz/lista", element: AssetList, isPrivate: true },
    { path: "/targyi-eszkoz/letrehozas", element: AssetEdit, isPrivate: true },
    {
        path: "/targyi-eszkoz/reszletek/:id",
        element: AssetEdit,
        isPrivate: true,
    },
    { path: "/eszkozmodell/lista", element: AssetModels, isPrivate: true },
    {
        path: "/targyi-eszkoz-nyilvantartas",
        element: AssetRegister,
        isPrivate: true,
    },
    ...crudRoutes("szolgaltatas", ServicesEdit, ServicesList, ServicesView),
    ...crudRoutes(
        "atadas-atvetel",
        HandoverAndAcceptanceEdit,
        HandoverAndAcceptanceList,
        HandoverAndAcceptanceView,
    ),

    {
        path: "/raktarkeszlet-mozgas/letrehozas",
        element: InventoryMovementsEdit,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-mozgas/letrehozas/:inventoryId",
        element: InventoryMovementsEdit,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-mozgas/lista/:inventoryId",
        element: InventoryMovementsList,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-mozgas/reszletek/:id",
        element: InventoryMovementsView,
        isPrivate: true,
    },

    {
        path: "/raktarkeszlet-foglalas/letrehozas",
        element: InventoryReservationsEdit,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-foglalas/letrehozas/:inventoryId",
        element: InventoryReservationsEdit,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-foglalas/modositas/:id",
        element: InventoryReservationsEdit,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-foglalas/lista/:inventoryId",
        element: InventoryReservationsList,
        isPrivate: true,
    },
    {
        path: "/raktarkeszlet-foglalas/reszletek/:id",
        element: InventoryReservationsView,
        isPrivate: true,
    },

    {
        path: "/munkalap/:referenceId/feladat/letrehozas",
        element: () => <TasksEdit />,
        isPrivate: true,
    },

    {
        path: "/munkalap/:referenceId/raktarkeszlet-mozgas/letrehozas",
        element: () => <InventoryMovementsEdit referenceType="worksheets" />,
        isPrivate: true,
    },
];

/**
 * A company that has not chosen (or confirmed) its country goes to the
 * onboarding first; the database list, the company settings and the
 * user's own settings stay reachable.
 */
function OnboardingGate({ children }: { children: React.JSX.Element }) {
    const status = useOnboarding();
    const { pathname } = useLocation();
    const free =
        pathname === ONBOARDING_PATH ||
        pathname.startsWith("/adatbazis") ||
        pathname.startsWith("/ceg") ||
        pathname.startsWith("/felhasznalo");
    // "legacy": a company with data whose country is unknown works on as
    // before; only a new company or a country to confirm is sent here.
    const asked = status?.state === "needed" || status?.state === "confirm";
    if (asked && !free) {
        return <Navigate to={ONBOARDING_PATH} replace />;
    }
    return children;
}

function PrivateRoute({ children }: { children: React.JSX.Element }) {
    const user = useAppSelector((state: RootState) => state.auth.login.user);
    return user ? (
        <TwoFactorGate>
            <OnboardingGate>
                <AccessGate>{children}</AccessGate>
            </OnboardingGate>
        </TwoFactorGate>
    ) : (
        <Navigate to="/bejelentkezes" replace />
    );
}

function RouteLoader() {
    const { t } = useTranslation();
    return <div>{t("common.loading")}</div>;
}

/**
 * Any path without a page: a link that no longer leads anywhere, or a page
 * of a module left out of this build (docs/build-profiles.md), shows this
 * instead of an empty screen.
 */
function NotFound() {
    const { t } = useTranslation();
    return (
        <div className="space-y-2 p-4">
            <p>{t("common.page_not_found")}</p>
            <Link to="/" className="text-sm underline">
                {t("common.to_start")}
            </Link>
        </div>
    );
}

function createRouteElement(
    Component: RouteComponent,
    isPrivate: boolean,
): React.JSX.Element {
    const element = <Component />;
    return isPrivate ? <PrivateRoute>{element}</PrivateRoute> : element;
}

export default function App() {
    return (
        <Layout>
            <Suspense fallback={<RouteLoader />}>
                <Routes>
                    {ROUTE_CONFIGS.map(
                        ({ path, element: Component, isPrivate = true }) => (
                            <Route
                                key={path}
                                path={path}
                                element={createRouteElement(
                                    Component,
                                    isPrivate,
                                )}
                            />
                        ),
                    )}
                    <Route path="*" element={<NotFound />} />
                </Routes>
            </Suspense>
            <Toaster />
        </Layout>
    );
}
