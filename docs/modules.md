# Apps per company

Obvia works like Odoo's Apps menu (ADR 0017): a module that is an app
for the user can be activated or deactivated per company, on the screen
Settings > Apps (`/alkalmazasok`). This page lists the modules, their
defaults and how the state is enforced.

## The modules

| Id | Name | Needs | Country | New company | Built with |
|---|---|---|---|---|---|
| `partner_reports` | Aged balances and partner ledger | – | – | active | feature `partner-reports` (crate `obvia-partner-reports`) |
| `followup` | Payment follow-up | `partner_reports` | – | active | `followup` (crate `obvia-followup`) |
| `payments` | Supplier payments (SEPA) | – | – | active | `payments` (crate `obvia-payments`) |
| `stock_valuation` | Stock valuation and landed costs | – | – | active | `stock-valuation` (crate `obvia-stock-valuation`) |
| `assets` | Fixed assets | – | – | active | `assets` (crate `obvia-assets`, needs `stock-valuation` in the build) |
| `sales_orders` | Sales orders and delivery notes | – | – | active | `sales-orders` (crate `obvia-sales-orders`) |
| `purchase_orders` | Purchase orders, receipts and three-way matching | – | – | active | `purchase-orders` (crate `obvia-purchase-orders`, needs `stock-valuation` in the build; the price difference is booked only when `stock_valuation` is active) |
| `vat_regimes` | Import declarations (VAT regimes) | – | – | active | `vat-regimes` (crate `obvia-vat-regimes`) |
| `integrations` | Integrations: API keys, webhooks (`integrations.md`) | – | – | active | `integrations` (crate `obvia-integrations`; the key layer, version 1, idempotency and the outbox triggers are in the core); when not active, every key is refused (401) and the webhook job skips the company |
| `mcp` | MCP server for AI assistants (`mcp.md`) | `integrations` | – | active | `mcp` (crate `obvia-mcp`, needs `integrations` in the build); when not active, `/mcp` refuses every request (403 `module_inactive`); MCP itself is off per integration until the bedrijfsbeheerder turns it on |
| `approvals` | Approvals of requests of integrations (`approvals.md`) | `integrations` | – | active | `approvals` (crate `obvia-approvals`, needs `integrations` in the build; the core has only the hook `access::layer::AfterPermission`); when not active, no request waits (the gate is off), the stored requests stay, and `/api/approvals/*` and `/api/v1/approvals/get` answer 404 `module_inactive`, so nothing can be approved |
| `data_import` | Data import from files and Odoo (`migration.md`) | – | – | active | `migration` (crate `obvia-migration`; its stock target needs `stock-valuation`, its UBL target `peppol` in the build, and the modules `stock_valuation` and `peppol` active); never reached by an API key |
| `peppol` | Peppol sending and receiving | – | – | active | core feature `peppol` |
| `be_intervat` | Intervat XML (VAT return, listings) | – | BE | active | core feature `be-intervat` |

The list is the catalogue in `backend/src/modules/catalogue.rs`; the
names in nl, en, fr and hu are there too. The default set for a new
company is the column "New company": every module is active, as for the
companies that existed before (decided by the owner, 24 Dec 2026). A
company switches off on this screen what it does not need. A country
module (`be_intervat`) is active too but only takes effect for a company
of its country.

Companies that existed before this change keep every module: the
migration `20261226090000_company_modules` marks all of them active.

## Odoo terms

| Odoo | Obvia |
|---|---|
| Apps menu, Install | Settings > Apps, Activate |
| Uninstall | Deactivate (see the deviation below) |
| `__manifest__.py`: `name`, `depends`, `category`, `summary` | `Manifest` in `backend/src/modules/mod.rs` |
| `data` files loaded at install | the migrations (for every company) and the activation step of the module (`register_install`) |
| `auto_install` | the "New company" default |
| fiscal localization per company | the country pack of the company; a country module (`be_intervat`) is only available for that country |

Activating a module activates the modules it needs first, as Odoo installs
the dependencies, and runs its activation step (which may be run again
without harm).

## Deviation from Odoo

- **Deactivating never deletes data.** Odoo's uninstall drops the
  module's tables and records. Obvia only hides the module: its tables,
  rows and history stay, and activating it again shows everything as
  before. Entries a module posted stay in the ledger in any case.
- **Deactivation is refused while an active module needs it.** Odoo
  uninstalls the dependent apps too; Obvia asks the user to deactivate
  them first (the screen shows "Needed by").
- A module that is not in the server's build is not shown at all; its
  routes do not exist.

## What "not active" means

| Where | Effect |
|---|---|
| Routes | answer 404 with "module not active" (`code: module_inactive`, `module: <id>`), before the permission check; a 404 because, as in Odoo, the route of an uninstalled module does not exist |
| Permissions | the effective permission is the role's permission and the module being active: a permission of an access module owned by an inactive app (e.g. `followup:*`) is refused, also for the bedrijfsbeheerder, and `/api/access` leaves it out (`hidden_modules`) |
| Jobs | the follow-up, stock valuation, fixed assets, Peppol and approval expiry jobs skip the company |
| Hooks | no payment proposals on bank lines, no valuation after a stock movement |
| Screens | menu items, app tiles and "to do" lines of the module are hidden (`frontend/src/components/apps.tsx`, field `module`) |

## Who manages apps

Decision 30 (approved by the owner, 24 Dec 2026): only the
bedrijfsbeheerder manages apps (activates or deactivates modules per
company). The routes `/api/modules/activate` and `/api/modules/deactivate`
need `company:administer`, which no other standard role holds; every
member can read the list (`/api/modules/list`). Every change is recorded
with the user and the time in `company_modules`.

## Adding a module

1. A crate under `backend/crates/` (or a core feature), depending on the
   core only.
2. A line in the catalogue, with the access modules it owns.
3. A migration that inserts its row in `company_modules` for existing
   companies (active when they had it before, else its default).
4. In `obvia-app`: the Cargo feature, the route merge, the API document,
   `register_built`, and its jobs and hooks.
5. Its routes get the module gate (`require_module`) inside `require_auth`;
   its jobs check `obvia::modules::repository::is_active` and run under the
   core job lock (`obvia::common::job_lock::run_locked`, one runner per job
   and company with several server processes).
6. A column it seals with `[secrets]` is registered in its
   `register_hooks` (`obvia::common::secrets::register_sealed_column`), so
   `obvia_cli secrets rotate` reseals it.
7. Its menu items get `module: "<id>"` in `frontend/src/components/apps.tsx`.
8. Optionally, as purchase orders (`build-profiles.md`): a build-time flag
   from `OBVIA_FEATURES`, its routes in a function of `App.tsx` and its
   texts in `src/i18n/locales/<id>/`, so a build without the crate leaves
   its screens out.
