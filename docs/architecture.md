# Architecture (current state)

Analysis of the code as it stands on 12 December 2026, at commit 00be3bb3
(step A1 of the country packs in progress, on top of section 9). Every
statement below was checked against the source, the migrations and the
tests; file paths are given so it can be checked again. Plans are in
`european-standard.md` and `country-pack.md`; risks and the backlog in
`risks-and-roadmap.md`; decisions in `adr/`.

## Overview

| Part | Technology | Where |
|---|---|---|
| Server | Rust 2024, axum 0.8, sqlx 0.9 (runtime queries, no compile-time macros), tokio, utoipa (OpenAPI, Swagger UI at `/api/swagger-ui`), lettre (SMTP), typst (PDF, external process) | `backend/`: a Cargo workspace since ADR 0017 (core crate `obvia`, functional crates in `backend/crates/`, binaries `obvia_server` and `obvia_cli` in `obvia-app`) |
| Database | PostgreSQL 18 (`uuidv7()`), one main database and one database per company (tenant) | `backend/migrations/main`, `backend/migrations/tenant` |
| Screens | React 19, TypeScript, Vite, Redux Toolkit with redux-persist, react-router 8, zod 4, shadcn/radix, Tailwind 4, react-i18next | `frontend/` |
| Country data | JSON, embedded in the server at compile time (`include_str!`) | `countries/` (new in A1), still also in the modules |
| Deployment | Docker images for server and screens, Traefik in `compose.yml`; the server image is built from the repository root since A1 | `backend/Dockerfile`, `frontend/Dockerfile`, `compose.yml` |

## Server

### Layers

The crate has three top-level areas (`backend/src/lib.rs`):

| Area | Content |
|---|---|
| `common/` | configuration, database pools and migrator, error types, value objects, query parser (paging, sorting, filtering), PDF generator, i18n, Peppol provider clients, OpenAPI, golden-file helper |
| `manager/` | what is not tied to one company: `auth` (register, login, e-mail verification, password reset, refresh tokens, TOTP two-factor), `users`, `tenants` (create a company database, activate a company) |
| `tenant/` | business modules; each request works on the database of the active company |
| `countries/` | country-pack registry (A1, work in progress): `pack_for`, dated-data lookup in `dated.rs` |

Each upstream tenant module follows the same pattern: `routes.rs` (axum
router, `require_auth` layer), `handler.rs`, `service.rs`, `repository.rs`
(trait with a `PgPool` implementation, mocked with `mockall` in handler
tests), `model.rs`, `dto/` (user input parsed into value objects, print
DTOs for PDFs) and `types/` (one value object per field). The fork's modules
keep routes, handler, service, repository and model, but use plain DTOs with
explicit checks instead of one value object per field, and put business rules
in separate files (`rules.rs`, `calc.rs`, `engine.rs`, `xml.rs`, `xbrl.rs`).

Routes are registered in one list in `common/init.rs` (`init_default_app`);
the i18n middleware wraps them all. A background task for Peppol status and
inbox polling is started there too (`tenant/peppol/jobs.rs`).

### Modules

Upstream (17 module folders): `activity_feed`, `address`, `comments`, `currencies`,
`customers`, `handover_and_acceptance`, `inventory`, `inventory_movements`,
`inventory_reservations`, `owner_profile`, `products`, `services`, `tasks`,
`taxes`, `users`, `warehouses`, `worksheets` (plus `manager/*`).

Added by the fork (19 module folders and two shared files; `status.md`
counts 18 and 38 entries in `tenant/`, files included):

| Group | Modules |
|---|---|
| Accounting core | `accounts` (chart, MAR template), `fiscal_years`, `journals`, `journal_entries` (posting, numbering, reversal), `accounting_reports` (trial balance, ledgers), `accounting_error.rs` |
| Sales | `sales` (shared calculation, lines, print), `quotes`, `invoices`, `invoicing_settings` |
| Purchases and bank | `purchase_invoices`, `bank_statements` (CODA reader, matching, posting) |
| E-invoicing | `peppol` (UBL write/read, identifiers, checks, jobs) with provider clients in `common/peppol` (Recommand, local stand-in) |
| Belgian declarations | `vat_return` (grid engine, period lock, Intervat XML, grids in `countries/be/vat_return_grids.json`), `vat_returns` (API), `vat_listings`, `fiches_28150`, `annual_accounts` (NBB models, XBRL) |
| Year end | `year_end`, `opening_balances` |
| Tests | `golden_tests.rs` (A0) |

### Dependencies between modules

Derived from the `crate::tenant::*` imports in each module:

| Module | Uses |
|---|---|
| `journal_entries` | `accounts`, `fiscal_years`, `journals` |
| `sales` | `address`, `invoicing_settings` |
| `invoices` | `sales`, `journal_entries`, `journals`, `invoicing_settings`, `settlement`, `peppol`, `vat_return` |
| `purchase_invoices` | `accounts`, `customers`, `invoices`, `sales`, `journal_entries`, `journals`, `invoicing_settings`, `settlement`, `vat_return` |
| `bank_statements` | `journal_entries`, `journals`, `invoicing_settings`, `sales`, `vat_return` |
| `settlement` | none (issue #10 part 3, ADR 0019) |
| `vat_return` | `countries`, `invoicing_settings`, `purchase_invoices`, `sales` |
| `vat_returns`, `vat_listings` | `vat_return`, `invoices`, `purchase_invoices`, `sales`, `journal_entries` |
| `year_end` | `accounting_reports`, `bank_statements`, `fiscal_years`, `journal_entries`, `opening_balances`, `sales` |
| `annual_accounts` | `fiches_28150`, `sales`, `vat_returns` |
| `countries` | `vat_return` (A1 reuses its Belgian pack) |
| upstream `customers`, `products` | `sales`, `invoicing_settings` (fork fields on upstream modules) |

Cycles exist (the table above lists the documents and the bank as of 25
December 2026; the other rows are from 12 December). Rust allows this
inside one crate, but it means the modules cannot be split or offered
upstream one by one. `sales` is the de facto shared kernel of the document
modules (contact data, amounts, cents rounding).

### Bank reconciliation and the documents

Traced for issue #10 part 3 (ADR 0019, accepted):

| What | Owner |
|---|---|
| The amount to settle: the receivable or payable line of the posting | the document (`invoices`, `purchase_invoices`); the bank reads the line in SQL |
| The outstanding balance (amount, final credit notes of the group, allocations) | the views `invoice_open_amounts` and `purchase_invoice_open_amounts`, read by the documents and the bank |
| The settlement: a bank allocation, booked with the statement, or from the suspense account in its own entry on a posted statement | `bank_statements` (payments and batches through the hook `BankMatching` of `obvia-payments`) |
| The reversal of a settlement on a posted statement | `bank_statements` (`unallocate`: a reversal entry, then the allocation goes) |
| The payments a document shows | `tenant::settlement` (`payments_on`, `PaymentView`) |

Posting and settlement run in one transaction (`post`, `allocate`,
`unallocate`); the settlement interface takes the caller's connection.

Dependency direction, from the `crate::tenant::*` imports outside tests:

| | Before (`f2c12987`) | After |
|---|---|---|
| `invoices` | uses `bank_statements` (payments of the invoice) | uses `settlement` |
| `purchase_invoices` | uses `bank_statements` (payments) | uses `settlement` |
| `bank_statements` | uses `purchase_invoices` (upload messages, file names) | uses neither document module; the upload helpers are in `common::upload` |
| Reciprocal pairs | `bank_statements`/`purchase_invoices`, `customers`/`invoicing_settings`, `invoices`/`peppol`, `invoicing_settings`/`journals`, `invoicing_settings`/`sales`, `purchase_invoices`/`vat_return`, `vat_listings`/`vat_returns` | the same without `bank_statements`/`purchase_invoices` |
| Largest cycle | `bank_statements`, `invoices`, `journal_entries`, `peppol`, `purchase_invoices`, `vat_return` | the same without `bank_statements` |

The bank imports no document module directly; it reaches them through
the database (their tables, posting lines and open-amount views) and,
transitively, through `vat_return` -> `purchase_invoices` -> `invoices`.
A document module does not import the bank. The next reciprocal pair to take is
`purchase_invoices`/`vat_return` or `invoices`/`peppol`.

### Translation

`common/i18n/mod.rs`: the Hungarian text is the key; `catalog.rs` (4,004
lines) holds the English, Dutch and French text per key, with patterns for
texts with a value. The language comes from `Accept-Language`, is kept in a
tokio task-local while the request runs, and a middleware translates the
`error` and `message` fields of JSON responses up to 256 kB. PDF templates
get all labels as a typst input (`--input labels=...`, `common/pdf.rs`) and
call `tr()`. An unknown text stays Hungarian.

The screens use react-i18next with one file per language
(`frontend/src/i18n/locales/{hu,en,nl,fr}.ts`, about 1,420 lines each;
`hu.ts` defines the type the others must satisfy). The test
`no-hardcoded-text.test.ts` fails on hard-coded text in components.

### PDF

`common/pdf.rs` writes a JSON payload and runs the `typst` binary on a
template in `backend/templates/*.typ`. The fork added `invoice_view`,
`quote_view` and `annual_account_view` and changed all upstream templates to
use `tr()`. Tests need `typst` on the path (`rust.yml` installs 0.15.1 with a
checksum).

## Database

### Main and tenant databases

| Database | Holds | Migrations |
|---|---|---|
| main | users, tenants (connection data of each company database), `user_tenants` (membership with a `role`), e-mail verification, password reset, refresh tokens, account event log (rate limiting), 2FA columns | 8 in `migrations/main`, all upstream |
| one per company | all business data | 39 in `migrations/tenant`: 20 upstream, 19 fork |

A managed company gets its own database `tenant_<uuid>` and its own database
role `tenant_<uuid>` with a generated password, granted to the main role
(`manager/tenants/repository.rs:76-107, 339-370`). A company can also be
"self-hosted": the main database then stores the host, port, user and
password of an outside database. The connection password is stored in the
main database in plain text, because the server needs it to connect.

Migrations run with `sqlx::migrate!` (`common/database.rs:144-170`): the main
database at start, then every tenant database. sqlx applies every migration
whose version is not yet applied, in version order, and refuses to start
when an applied migration is missing from the source or its checksum
changed. After the tenant migrations the server back-fills VAT grids of
entries posted before section 8 (`vat_return::record::backfill`, a no-op once
done).

### Migration naming

Upstream uses real creation timestamps (`20261201111204_add_postal_code_idx_...`).
The fork uses synthetic timestamps, one per section and mostly at 09:00:00:
`20261129130000_add_vat_number`, then `20261201090000_accounting_core` to
`20261216090000_company_country`. These
dates run ahead of the calendar (four are after 12 December 2026), and one
upstream migration (`20261201111204`) sits between two fork migrations. See
`upstream-strategy.md` for the rule that follows from this.

### Multi-tenancy and isolation

| Aspect | How |
|---|---|
| Isolation | physical: one database and one database role per company; no `tenant_id` column, so a missing `WHERE` cannot leak data of another company |
| Choosing the company | the JWT access token carries `active_tenant`; `/tenants/activate` sets it only after checking membership in `user_tenants` (`manager/tenants/service.rs:176`); every tenant handler takes the pool of that tenant from `PgPoolManager` |
| Membership change | the access token lives 5 minutes by default (`access_token_expiration_mins`); the refresh reads the active company from the database again (`manager/auth/service.rs:766`) |
| Pools | one `PgPool` per company, created at start and when a company is made (`init_tenant_pools`, `add_tenant_pool`) |

### Authentication and authorisation

| Aspect | State |
|---|---|
| Passwords | argon2 |
| Tokens | short JWT access token in the `Authorization` header (`require_auth` in `manager/auth/middleware.rs`); refresh token in a cookie on the `/t` path, with families and revocation (`refresh_tokens` table) |
| Second factor | TOTP (`totp-rs`), optional per user |
| Other programs | API keys of integrations (`Authorization: Bearer obv_...`, `integrations::keys::resolve`), turned into the same `Claims` as a login, narrowed to the key's scopes; `/api/v1` is a frozen subset of the routes (ADR 0018); `integrations.md`. AI assistants use the same keys at `/mcp` (MCP server, crate `obvia-mcp`, ADR 0020), whose tools are dispatched through the routes of `/api/v1`; `mcp.md` |
| Abuse | rate limits from the account event log on authentication events (`rate_limit_by_event_*` in `manager/auth/service.rs`) |
| Authorisation inside a company | none: `user_tenants.role` is stored ("owner", "member") but no handler checks it. Every member of a company can post entries, close a VAT period, close a fiscal year and change settings |

## Accounting architecture

### Rules enforced by the database

The core rules are triggers, so they hold whatever code or SQL client
writes to the tables (`20261201090000_accounting_core.up.sql`, tightened in
`20261202090000_accounting_safeguards.up.sql`):

| Rule | Trigger or constraint |
|---|---|
| Entries are created as drafts; a draft has no number, posting date or poster | `accounting_entries_guard`, `accounting_entries_posting_fields_check` |
| A posted entry and its lines never change or disappear | `accounting_entries_guard`, `accounting_entry_lines_guard` |
| Posting needs two lines, debit = credit, active accounts that allow posting, a date in an open fiscal year | `accounting_entries_guard` (accounts and year locked `FOR SHARE`) |
| A line is debit or credit, positive, never both | `CHECK` on `accounting_entry_lines` |
| A reversal is not dated before the original; one reversal per entry | guard and `UNIQUE (reversal_of_id)` |
| A closed fiscal year cannot change; its dates cannot move once it has entries | `accounting_fiscal_years_guard` |
| Journal code and fiscal-year name are fixed once used (they are part of the entry number) | `accounting_journals_guard`, fiscal-year guard |

The same pattern protects final sales invoices and their lines
(`invoices_guard`, `invoice_lines_guard`, issued quotes), final purchase
invoices, their lines and attachments, bank statements and matches,
closed VAT periods (`20261210090000_vat_return.up.sql`) and year-end data.
Each has a SQL test script in `backend/testing/sql/` that tries every
forbidden change on a scratch database.

### Numbering

| Series | Format | How it stays gap-free |
|---|---|---|
| Journal entries | `{journal}/{fiscal year}/{00001}` per journal and fiscal year | the number is given at posting, in the posting transaction, after locking the journal row `FOR UPDATE`, as `max(number) + 1` (`journal_entries/repository.rs:178-210`); `UNIQUE (journal_id, fiscal_year_id, number)` |
| Sales invoices and credit notes | one series per calendar year, `2027/00001` | row in `document_counters` locked in the transaction that makes the invoice final and posts its entry (`invoices/repository.rs:519`); the trigger checks that numbers of a year follow the dates |
| Quotes | `O2027/00001` | same counter mechanism, own series |
| Purchase invoices | `{journal code}/2027/00001` | `document_counters` (`purchase_invoice`) in the posting transaction |

A failed transaction rolls back the number too, so no gap arises. Drafts
carry no number.

### Money

| Layer | Representation | Float? |
|---|---|---|
| SQL | `numeric(15,2)` for amounts, `numeric(15,4)` for unit and sale prices, `numeric(15,3)` for quantities on documents, `numeric(5,2)` for rates; no `real`, `double precision` or `money` column anywhere | no |
| Rust, fork modules | `bigdecimal::BigDecimal` with explicit rounding (`sales/calc.rs`: cents, half away from zero); no `f64` in any fork module | no |
| JSON | BigDecimal is serialised as a string; JSON numbers in generated files (Belcotax) keep their decimals because `serde_json/arbitrary_precision` is switched on, indirectly, by the `serde-json` feature of `bigdecimal` | no, but see below |
| Screens, fork modules | amounts as integer cents (`frontend/src/lib/amount.ts`) or `bigint` (`sales/lib/calc.ts`), sent to the server as text `"1234.50"` | no |
| Rust, upstream modules | value objects on `f64`: `services` default price, `tasks` price and quantity, `handover_and_acceptance` repair limit, `inventory_movements` unit price and quantity, `inventory_reservations` quantity, `taxes` rate (`common/types/float64.rs`, `quantity.rs`, `services/types/service/default_price.rs`, `tasks/types/task/price.rs`, `taxes/types/rate.rs`, `handover_and_acceptance/types/.../repair_limit.rs`) | **yes** |
| Screens, upstream modules | `parseFloat` in `lib/utils.ts` (`parseNumber`, `formatNumber`) used by the number inputs; `inventory_movements/Edit.tsx:116` multiplies quantity by unit price as floats for display | **yes** |

Float use for amounts is therefore limited to upstream modules, and the
values end in `numeric` columns, so the database rounds them. Two of these
values reach accounting: a service's default price and a tax rate are read
back as text and copied into a sales line. Typed values with at most 15
significant digits survive the f64 round trip, so no wrong amount is known,
but the path is not decimal-safe by construction. The implicit
`arbitrary_precision` is a second weak point: if the `bigdecimal` features
change, the Belcotax amounts (`fiches_28150/rules.rs:526`) would pass through
`f64`, and that function falls back to `0` silently on a parse error.

Currency: sales and Peppol documents are in euro only; `"EUR"` is written in
`peppol/build.rs:224` and there is no currency column on invoices. The
upstream `currencies` table is not used by the fork's documents.

## Screens

`frontend/src/components/modules/<module>/` per module, each with
`List.tsx`, `View.tsx`, `Edit.tsx` and `lib/` (`service.ts` for the API,
`slice.ts` for Redux, `schemas.ts` for zod). Shared code: `src/lib/api`
(request with token refresh and `Accept-Language`, `api_thunk.ts` added by
the fork), `src/lib/amount.ts`, `src/hooks`, `src/components/ui` (shadcn),
`src/components/layout` (top bar, breadcrumbs), `apps.tsx` (the apps and
their menus).
The fork added 18 module folders, among them `sales` as the shared form, list
and view of quotes, invoices and credit notes.

Country data in the screens today: Hungarian defaults in `lib/defaults.ts`
and the address form, Belgian legal mentions in the locale files, and the
Belgian reports in the menu for every company. Phase A moves this to the
server (`GET /countries`).

## Tests and CI

### Tests

| Kind | Where | Count | Runs in CI |
|---|---|---|---|
| Server unit and handler tests (mocked repositories) | `#[test]` / `#[tokio::test]` in `backend/src` | about 1,270 functions (`status.md`: 1,242 tests in the last full run) | yes (`cargo test -r`) |
| Golden files (A0) | `tenant/golden_tests.rs`, `backend/testing/golden/{be,hu}` | 21 files | yes |
| PDF snapshots | `backend/testing/pdf/snapshots`, compared in the handler tests (e.g. `worksheets/handler.rs:2220`); `snapshot_all.sh` rewrites them | 12 | yes, with typst |
| Database tests (whole flows on a real database) | `#[ignore]` tests in `vat_returns`, `year_end`, `fiches_28150`, `annual_accounts`, needing `OBVIA_TEST_DATABASE_URL` | 4 | **no** |
| Trigger tests | `backend/testing/sql/*.sql` (accounting, invoicing, purchases, bank) | 4 scripts | **no**, by hand on a scratch database |
| Official validators | Intervat XSD (`OBVIA_INTERVAT_XSD_DIR`), Belcotax schemas (`OBVIA_BELCOTAX_SCHEMA_DIR`), Arelle with the NBB taxonomy (`OBVIA_NBB_TAXONOMY_DIR`), Peppol/EN 16931 Schematron (by hand with Saxon) | 4 | **no**: without the variable the test passes without checking |
| Screen tests | vitest with happy-dom, 131 test files in `frontend/src` (`status.md`: 986 tests) | | yes |

Per server module the number of test functions is high for the upstream
modules (40-80 each, mostly handler tests) and lower for the fork's
document modules (`quotes` 5, `invoicing_settings` 4, `accounting_reports`
4, `vat_returns` 3, `vat_listings` 1), whose rules are tested in the shared
`sales`, `vat_return` and the database tests instead. The four screens
`quotes`, `invoices`, `journals`, `fiscal_years` have no test file of their
own; `quotes` and `invoices` are covered through `sales`.

### CI (`.github/workflows`)

| Workflow | Trigger | Does |
|---|---|---|
| `rust.yml` | push and PR to `main`, paths `backend/**`, `countries/**` | `cargo build`, `cargo fmt --check`, `cargo clippy -D warnings`, installs typst, `cargo test -r` |
| `node.js.yml` | push and PR to `main`, path `frontend/**` | Node 22/24/26: `npm ci`, prettier check, build, lint, `vitest` |
| `docker-build-tests.yml` | PR and push to `main` on Docker files and `countries/**` | builds both images for amd64 and arm64 |
| `docker-hub-publish.yml` | release published | pushes images to upstream's Docker Hub names (`kvcsdav/obvia-*`) with upstream's secrets |

Gaps: no PostgreSQL service in CI, so the triggers and database tests never
run automatically; section branches only get CI through a PR to `main`; no
job compares the fork with `upstream/main`; `docker-hub-publish.yml` still
names upstream's image repositories.

## Comparison with upstream

Merge base `84f11139` (upstream main of 1 December 2026, merged into the fork
on 4 December). Upstream `main` has nothing newer, so the fork is fully up
to date with it.

| | |
|---|---|
| Fork commits not in upstream | 176 (159 without merges) |
| Files changed against the merge base | 666: 489 added, 176 modified, 1 deleted |
| Lines | +163,987 / −1,789; without the generated NBB data (50,722 lines) and the lock files: about +112,600 |
| Upstream files in the tree | 771, of which 176 (23 %) modified by the fork |

### Upstream files the fork changed

Ordered by where conflicts are most likely on the next upstream merge:

| Area | Files | Why they conflict |
|---|---|---|
| Registration lists | `backend/src/common/init.rs` (routes), `common/mod.rs`, `common/api_docs.rs`, `tenant/mod.rs`, `lib.rs`, `frontend/src/App.tsx`, `components/apps.tsx` | every new module, upstream or fork, adds a line at the same place |
| Every upstream screen | 84 files under `frontend/src/components/modules/*` (List, View, Edit, Status, auth, settings, landing page) | Hungarian text replaced by `t("...")`; any upstream change near a text conflicts |
| PDF templates | all 11 upstream `backend/templates/*.typ` | texts wrapped in `tr()` |
| Print DTOs | `tenant/*/dto/print.rs` of 12 modules | translated labels |
| Shared models touched by fork features | `customers` (handler +268, repository, model, dto: supplier, language, VAT number, Peppol), `products` (sale price), `taxes` (EU categories, supply kind), `address/model.rs` (international layout), `owner_profile` (VAT number) | fork columns in upstream queries |
| Dependencies | `backend/Cargo.toml`, `Cargo.lock`, `frontend/package.json`, `package-lock.json` | lock files conflict on almost every dependency bump |
| Build and CI | `backend/Dockerfile`, `compose.yml`, `.dockerignore`, the four workflows | build context moved to the repository root in A1 |
| Docs | `README.md` (fork section) | small |

A test merge of upstream's active branch `more-intuitive-workflow` (35
commits up to 11 December 2026, a "row specific and full models" refactor of
the repositories and print DTOs) with `git merge-tree` gives content
conflicts in 25 files: `common/error.rs`, `address/model.rs`, the models
and repositories of `customers`, `products` and `owner_profile`, the
repository of `taxes`, the print DTOs of 11 modules, and five screens
(`app-sidebar.tsx`, `Dashboard.tsx` and three `View.tsx`). Beyond the text
conflicts, the fork's modules that read upstream models (`customers` from
`sales`, `invoicing_settings`, `peppol`) will need to follow the new model
types.

## Features

Status: **implemented** = in the code with tests, checked in the browser by
the builder (the owner tests at the end, see ADR 0012); **partial** = some
of it in the code; **planned** = designed or agreed, no code.

| Area | Feature | Status | Notes |
|---|---|---|---|
| Base (upstream) | users, registration, 2FA, companies, customers, products, services, warehouses, inventory, reservations, movements, tasks, worksheets, handover and acceptance, comments, activity feed, PDF of records | implemented | upstream |
| Translation | screens, server messages, PDFs in hu, en, nl, fr; language per user and customer | implemented | |
| Belgian basis | Belgian addresses, VAT number check, EU VAT categories | implemented | country checks spread over modules until A4/A5 |
| Accounting | MAR chart, fiscal years up to 24 months, journals, entries, reversal, trial balance, ledgers | implemented | |
| Sales | quotes, invoices, credit notes, PDF, structured reference, posting | implemented | every invoice gets a Belgian structured reference, also in a Hungarian company (ends in A6) |
| Sales | e-mail of invoices | implemented, not tried with a real SMTP account | |
| Purchases | purchase invoices and credit notes, attachments, deductible %, reverse charge | implemented | reverse-charge default assumes a Belgian company |
| Bank | CODA import, matching, posting, payment status | implemented | not tried with files of real banks |
| Bank | CAMT.053, automatic retrieval, SEPA pain.001, cash journal | planned | `open-points.md` |
| Peppol | UBL BIS 3.0 out and in, provider interface, Recommand client, inbox | implemented against the local stand-in | playground and live not tried |
| Peppol | webhooks, Invoice Response, MLR, other providers | planned | |
| VAT | Belgian return, client listing, intra-Community listing, Intervat XML, period lock | implemented | upload in Intervat not tried; special regimes planned |
| Year end | closing, allocation, opening entry, provisional balances, opening balance from CSV | implemented | |
| Year end | fiches 281.50 (Belcotax JSONL) | implemented against pre-production schemas | final schemas February 2027 |
| Year end | NBB annual account, 4 models, PDF and XBRL | implemented | filing not tried |
| Year end | fixed assets and depreciation | planned | |
| Country packs | A0 golden files | implemented | |
| Country packs | A1 structure, registry, company country, Docker context | partial (work in progress) | the migration stores no row when no country can be derived, where `country-pack.md` says HU |
| Country packs | A2-A8, onboarding, NL/DE/FR data | planned | |
| EU layer | VIES, RF reference, ECB rates, OSS, SAF-T, ViDA, GDPR export/erase | planned | |
| Integrations | API keys, `/api/v1` with OpenAPI and breaking-change check, idempotency keys, webhooks from a transactional outbox, full data export | implemented | `integrations.md`, `webhooks.md`, `data-export.md`; decision 32 approved by the owner (25 Dec 2026), ADR 0018 proposed |
| MCP server | `/mcp` for AI assistants: the operations of version 1 as tools, with the integration's key; MCP and write tools per integration | implemented | `mcp.md`; decision 34 and ADR 0020 approved by the owner, 26 Dec 2026 |
| Other | multi-currency documents | planned | EUR only |
| Other | roles and permissions inside a company | planned (not designed) | role column unused |
| Other | retention periods | planned | phase A records them as data, enforcement later |
| Other | Hungarian NAV Online Számla | planned | not in the code |
| Extensions | manufacturing, CRM, HR, projects | planned (not designed) | |

## Technical debt

Ordered by impact; the backlog in `risks-and-roadmap.md` turns these into
work items.

| Nr | Debt | Where | Impact |
|---|---|---|---|
| 1 | Database rules and whole-flow tests do not run in CI | `testing/sql/*.sql`, 4 `#[ignore]` tests, validators behind environment variables | the strongest guarantees (immutability, gap-free numbers, period lock) can break unnoticed |
| 2 | Large surface of changed upstream files (176), with translation touching every screen and template; upstream's repository refactor already conflicts in 25 files | see above | each upstream merge costs more; risk of a silent semantic error in a merge |
| 3 | No authorisation inside a company | `user_tenants.role` unused | any member can close periods, years and change accounts |
| 4 | Country rules spread over modules: 3 copies of the EU country list, 3 of the KBO check, 2 of the structured-reference check; Belgian reports for every company; reverse-charge default assumes BE | listed in `country-pack.md` | wrong rule for a non-Belgian company; phase A addresses it |
| 5 | Float values in upstream modules (prices, rates, quantities) and implicit `arbitrary_precision` | see Money | not decimal-safe by construction |
| 6 | Synthetic, future-dated fork migration timestamps interleaved with upstream ones | `migrations/tenant` | a fresh database runs migrations in another order than an existing one; collision risk with upstream |
| 7 | Module cycles and `sales` as a catch-all shared kernel | see dependencies | hard to split, test or offer upstream in parts |
| 8 | Euro hard-coded on documents | `peppol/build.rs`, sales | blocks the HU pack (forint) and foreign-currency invoices |
| 9 | Translation keyed by Hungarian text, 4,000-line catalog, response-rewriting middleware | `common/i18n` | an upstream text change silently loses its translation; JSON responses up to 256 kB are parsed twice |
| 10 | Documentation drift: entry numbers padded to 4 in `accounting.md` (code: 5); retention 7 years in `accounting-legal.md` and 10 years "to verify" in `country-pack.md`; status figures in `status.md` and `european-standard.md` differ | `docs/` | wrong expectations; legal inconsistency |
| 11 | Peppol credentials are one server-wide account; polling task in the server process | `config/default.toml` `[peppol]`, `peppol/jobs.rs` | one provider account for all companies of a server; no horizontal scaling of the job |
| 12 | Docker publish workflow names upstream's images | `docker-hub-publish.yml` | a release in the fork would try to push to upstream's repositories |
