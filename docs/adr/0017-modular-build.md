# 0017. Modular build: a Cargo workspace, apps per company, a country pack SDK

| | |
|---|---|
| Status | accepted |
| Date | 24 Dec 2026 |
| Decided by | owner (point 6 of the plan, issue #7 parts 1, 2 and 4) |

## Context

The server was one crate of about 188,000 lines. Every company got every
module, and an operator could not leave out what nobody uses (issue #7:
"one Obvia server with only the modules an operator needs, while each
company enables a subset"). Issue #7 part 3 (no Belgian assumptions in
shared code) is done; parts 1 (functions mapped to code, a pilot optional
crate `be-intervat`), 2 (a small core, explicit dependencies) and 4
(a fictional pack outside the EU) were postponed and are now in scope.

Constraints found in the code:

- The older document modules form cycles (`invoices` and `bank_statements`,
  `invoices` and `purchase_invoices`, `sales` and `invoicing_settings`, see
  `architecture.md`). A crate cannot be in a cycle, so these stay together.
- The newer bounded modules (follow-up, payments, stock valuation, fixed
  assets, orders and delivery notes, partner reports, import declarations)
  are leaves: nothing in the core calls them except the route list, the
  API document, the job start and four call sites (bank matching after a
  statement, stock valuation after a stock movement, a quote confirmed into
  an order, the repository list of the application state).
- The route test (`permissions.txt`), the enforcement test of every role
  against every route and the API contract test need the whole
  application, which only a crate that depends on every module can build.
- Most core tests use the Belgian and Hungarian packs (golden files,
  VAT return, invoices with a structured reference).

Odoo, the functional reference (ADR 0013), calls a module an app when it
is one for the user: it is installed from the Apps menu, installing it
installs its dependencies (`depends` in the manifest) and its data files;
uninstalling it uninstalls the apps that depend on it and deletes their
records. A fiscal localization package (`l10n_xx`) is installed for a
company from its country and brings the chart of accounts, taxes and tax
report.

## Decision

### Crates

```
backend/                      workspace root and package `obvia` (the core)
  Cargo.toml                  [workspace], shared dependency versions
  src/                        core: auth, tenants, access, common, countries
                              (pack registry and SDK), accounting core and the
                              document modules that form cycles
  migrations/                 one migration folder for every crate (below)
  crates/
    app/                      package `obvia-app`: binaries obvia_server and
                              obvia_cli, the route list, the API document, the
                              jobs, the module list; Cargo features
    partner-reports/          obvia-partner-reports   (aged balances, ledger)
    followup/                 obvia-followup          (payment follow-up)
    payments/                 obvia-payments          (supplier payments, SEPA)
    stock-valuation/          obvia-stock-valuation   (FIFO/AVCO/standard, landed costs)
    assets/                   obvia-assets            (fixed assets)
    sales-orders/             obvia-sales-orders      (orders and delivery notes)
    vat-regimes/              obvia-vat-regimes       (import declarations)
    pack-freedonia/           obvia-pack-freedonia    (fictional, test only)
```

Each functional crate depends on the core only (assets also on stock
valuation, follow-up also on partner reports), never the other way. The
core calls a functional crate only through a hook it declares
(`obvia::modules::hooks`): bank matching (payments), "after a stock
movement" (stock valuation). The app registers the hooks of the crates it
is built with; without them the core does nothing at that point, as for a
company where the module is not active.

Country packs: the code of the Belgian and Hungarian packs stays in the
core, behind the Cargo features `be` and `hu` of the core, and the
Belgian Intervat XML (VAT return, client and intra-Community listings)
behind `be-intervat` (needs `be`). Making them crates would mean either
copying every Belgian test out of the core or two copies of the core in one
test build; the SDK (below) is the route for new countries, and the
fictional pack proves a pack can be a crate of its own. Peppol is the
core feature `peppol`. `unsupported` and `legacy` stay in the core.

A pack left out of the build never gets another pack's rules in its
place. A company whose confirmed or derived country has a pack (a complete
country folder) that is not built in gets the `unsupported` pack: no
reports, bank formats, chart or payment reference, and the screens say so.
The `legacy` pack has the Belgian rules, so a build without `be` never
gives it: a company of unknown country gets `unsupported` there as well.
At startup the server logs a warning for each such company, with the
reason, so the operator can build it with the missing pack. In a full
build nothing changes: a derived country without a pack anywhere (e.g.
NL) keeps the legacy pack until it is confirmed, as before.

Features of `obvia-app` (default: all):

| Feature | Brings |
|---|---|
| `be`, `hu` | the pack and its reports |
| `be-intervat` | Intervat XML; without it a Belgian company calculates and views its VAT return, closes it, but gets no XML, and the XML routes and their operations in the API document are left out |
| `peppol` | Peppol sending, receiving and polling |
| `followup`, `payments`, `stock-valuation`, `assets`, `sales-orders`, `partner-reports`, `vat-regimes` | the crate of that name |

`cargo build -p obvia-app --no-default-features` is the core only;
`--no-default-features --features be` a Belgian accounting server. CI
builds both, and `be,be-intervat`, with clippy, and runs the tests of
`obvia-app` in the Belgian build. The application tests check in every
build that the routes and the API document agree: a route in the source
that the document of the build leaves out is not served. The tests that
pin the whole API (`permissions.txt`, the API contract, the screens of
every role) run in the full build (`obvia-app` feature `full`, the
default).

### Migrations

One migration folder stays, applied by the core to every company database,
whatever the build. Splitting it per crate would mean a second sqlx
migrator per crate with its own version table, or moving released
migrations to other folders; sqlx refuses to start when an applied
migration is missing from the source, so a reduced build that left out a
crate's migrations would refuse every existing company database that has
them. Keeping one folder means a reduced build creates tables it never
uses, which is harmless, and an operator can add a crate later without a
migration gap. No released migration is moved, reordered or changed.

Two migrations are new. `tenant/20261226090000_company_modules`
creates `company_modules` (module id, active, changed at, changed by) and
inserts every module of today as active, so an existing company sees no
change after the upgrade. A new company then gets the default set
(`docs/modules.md`) when it is created: every module, as the existing
companies (decided by the owner, 24 Dec 2026). The down migration drops the
table; the modules' own tables are untouched either way.

`tenant/20261226100000_vat_return_xml_optional` lets a VAT return close
without its Intervat XML: a company with `be_intervat` inactive, or a
build without `be-intervat`, closes the return without a file. The check
that a closed return has its XML is replaced by one that it has its
closing time and user. Its down migration restores the old check and fails
while a closed return without XML exists.

Activating and deactivating take `LOCK TABLE company_modules IN SHARE ROW
EXCLUSIVE MODE` first, so two concurrent changes cannot leave an active
module whose dependency is inactive. Activating keeps the changed at and
changed by of a dependency that was already active.

### Apps per company

- A module registry in the core (`obvia::modules`): id, name in nl, en,
  fr and hu, dependencies, the country pack it needs (if any), whether it
  is active for a new company, the access modules it owns and an
  activation step that installs its data. The app registers the modules it
  is built with.
- The state per company is stored in the company database
  (`company_modules`). The migration that creates the table marks every
  module of today active, so existing companies keep all modules. A new
  company gets the default set (`docs/modules.md`): every module
  (decided by the owner, 24 Dec 2026); it switches off later what it does
  not need. A country module only takes effect in its country.
- Activating a module activates its dependencies first (as Odoo installs
  them) and runs its activation step (idempotent). Deactivating is refused
  while an active module depends on it.
- A route of a module that is not active answers 404 with "module not
  active" (as Odoo, where the route of an uninstalled module does not
  exist); a module not in the build has no route at all. Its jobs skip the
  company. The screens hide its menu items, tiles and "to do" lines.
- The effective permission is the role's permission and the module being
  active: the access check refuses a permission of an access module owned
  by an inactive app, and `/api/access` leaves it out.
- Decision 30 (approved by the owner, 24 Dec 2026, in
  `access-control.md`): only the bedrijfsbeheerder manages apps
  (activates or deactivates modules per company); the routes need
  `company:administer`.

**Deviation from Odoo.** Deactivating never deletes data. Odoo's uninstall
drops the module's tables and records; Obvia only hides the module and
keeps its tables, rows and migrations, and activating it again shows the
data as before. Accounting entries a module posted stay in the ledger in
any case (ADR 0004).

### Country pack SDK

The existing `CountryPack` trait becomes the documented SDK
(`obvia::countries::sdk`): the trait, its data types, registration of a
pack by a crate (`register`), and a conformance kit every pack must pass.
The guide is `docs/country-pack-sdk.md`.

## Consequences

- Core and functional crates compile and test on their own; a module
  crate cannot reach into another module's internals unseen.
- Tests that need the whole application (routes and permissions, every
  role against every route, the API contract) live in `obvia-app`.
- The core exposes test helpers (mocks, test configuration) under its
  feature `test-support`, used by the crates' tests only.
- The remaining cycles in the core are documented; extracting more needs
  hooks like the two above.
- Figures of the full and reduced builds are below (issue #7 part 4).

## Build and size figures

Measured on 24 Dec 2026 on the development machine (24 threads), Rust
1.100, release profile, each build from an empty target directory
(`cargo build --release -p obvia-app <features>`); the image is
`backend/Dockerfile` with `CARGO_FEATURES`, as `docker image inspect`
reports its size.

| Build | Features | Clean build | obvia_server | obvia_cli | Image |
|---|---|---|---|---|---|
| Full (default) | all | 119 s | 78.1 MB | 23.6 MB | 124.7 MB |
| Core only | `--no-default-features` | 95 s | 54.3 MB | 19.8 MB | 116.4 MB |
| Belgian accounting | `--no-default-features --features be` | 97 s | 57.0 MB | 20.3 MB | 117.3 MB |
| Belgian with Intervat | `--no-default-features --features be,be-intervat` | 99 s | 57.0 MB | 20.3 MB | – |

The core-only server is 30 % smaller and builds 20 % faster from scratch
(the image only 7 %, built with the Dockerfile's own toolchain: the base
image and typst weigh more than the difference; the image builds took
143 s, 111 s and 116 s);
most of the build time is the dependencies (axum, sqlx, utoipa, lettre),
which every build needs. Intervat adds
less than 0.1 MB: its XML writers are small and `roxmltree` comes with
`be` already. The real gain of the split is in incremental work: a change
in a functional crate recompiles that crate and `obvia-app`, not the core.

## Sources

- Issue #7 on the fork and its proposal `obvia-functional-decomposition.md`.
- Odoo 18 documentation (functional reference only, ADR 0013): "Apps and
  modules" (applications/general/apps_modules), "Module manifests"
  (developer/reference/backend/module), "Fiscal localizations"
  (applications/finance/fiscal_localizations).
