# Reuse from ERPForAll

Read-only analysis of [IndoERP/ERPForAll](https://github.com/IndoERP/ERPForAll),
an open-source ERP in Rust, to see what Obvia could take from it. Done on
12 December 2026 on commit `e8e749bfd874554684f14339c183b63932adeab8`
(12 Dec 2026, "Restore the bilingual documentation site..."). Nothing of
ERPForAll was built or run; only files were read and searched. Nothing is
copied into Obvia yet.

Facts marked "to verify" could not be checked from the repository alone.

## Verdict

| Question | Answer |
|---|---|
| Licence | `MIT OR Apache-2.0` (not Apache-2.0 only, as the GitHub sidebar suggests). Both may be included in AGPL-3.0 work |
| Odoo code copied? | No Python ported as such. Five data files are derived from Odoo Community and stay LGPL-3.0 (declared). Some more data and view files follow Odoo Community closely without being declared. The developers worked with the Odoo source open, Enterprise included (see "Odoo provenance") |
| Code we can take as is | Very little: the framework (ORM, macros, own web client) does not fit Obvia's axum/sqlx modules. A few pure functions can be lifted |
| Real value | Data models, algorithms and test scenarios for modules Obvia does not have yet: costing methods, depreciation, MRP netting, finite capacity, lots and serials, analytic dimensions |
| Recommendation | Use it as a reference and a source of test cases. Copy only small, generic, pure functions, with the provenance register below. Take nothing from the modules whose Odoo counterpart is Enterprise without a provenance check |

## The project

| | |
|---|---|
| Repository | github.com/IndoERP/ERPForAll, public since 11 Nov 2026 |
| Status | "early development", tags `v1.0.0-rc.1` to `rc.3` |
| History | 1106 commits in one month; 1059 by one person (Rachmat Aditiya), the rest by 4 others and coding agents. 52 commits are "Sync source tree, revisions X..Y": the code is developed in a private repository and imported in batches, so the history before 11 Nov 2026 is not visible |
| Size | about 1.6 million lines of Rust (outside `vendor/`), 103 addons, 46 core crates, about 12,800 test functions |
| Toolchain | Rust 1.98, edition 2024, PostgreSQL 18 or 19 |
| CI | `.github/workflows/ci.yml`: hosted runners only check format and crate layering; the Rust build and tests run on a self-hosted runner (`scripts/ci-self-hosted.sh`). Results are not public (to verify) |
| Contributions | inbound = outbound under `MIT OR Apache-2.0`, DCO optional (`CONTRIBUTING.md`). Commits co-authored by Claude and by an "ERPForAll Coding Agent"; an external agent kit is referenced in `AGENTS.md` |

## Architecture

ERPForAll is a rewrite of Odoo's architecture in Rust, not a conventional Rust
web application. Model names, field kinds, XML ids, view XML and the RPC style
follow Odoo, so that Odoo users and data feel at home.

| Part | ERPForAll | Obvia |
|---|---|---|
| Layout | Cargo workspace: `crates/erp-*` (framework, layered, checked by `scripts/check-layers.py`), `addons/<name>/` (one crate per addon with `manifest.toml`, `src/`, `views/*.xml`, `data/`, `security/ir.access.csv`, `migrations/`), `web/` (own client "Elang", TypeScript), `wit/` + `crates/erp-wasm-host` (addons as WebAssembly components) | one backend crate, `backend/src/tenant/<module>/` with `handler`, `service`, `repository`, `dto`, `model`, `routes`; React/TS frontend |
| Models | Odoo-style metadata ORM: `#[model(name = "mrp.bom", ...)]` structs with `#[field(many2one, comodel = ...)]`, recordsets, computed fields, onchange, domains (`erp-orm`, `erp-registry`, `erp-fields`, `erp-macros`) | plain structs, hand-written SQL per repository |
| Database | `tokio-postgres` (vendored, patched) + `deadpool-postgres`; schema generated from model metadata, plus SQL in addons (`const ...: &str = "SELECT ..."`); integer ids | `sqlx` 0.9, migrations, UUIDs |
| Multi-tenancy | one database per installation, three PostgreSQL roles (owner, request, node; `docs/install.md`); companies inside one database with company access rules (`company_access=direct(...)`) | one database per tenant |
| Auth | `crates/erp-security`: sessions, password hashing (argon2, pbkdf2), API keys, groups, record rules, throttling | own auth in `backend/src` |
| Money | `rust_decimal::Decimal` (96-bit, 28 digits), re-exported by `erp-fields`; `monetary` fields stored as `numeric`; `erp_sdk::money` has exact ratios and rounding modes. No floats for money | `bigdecimal::BigDecimal` |
| Views | Odoo-like XML (`<record model="ir.ui.view">`, `<form>`, `<list>`, `oe_button_box`), compiled for the own web client | React components |
| Reports | own PDF stack: Typst (`erp-report-typst`), `erp-pdf` (lopdf; PDF/A-3, Factur-X embedding) | own PDF generation |
| Scripting | Luau (`mlua`) for payroll formulas | none |
| Tests | unit tests next to the code, `crates/erp-suite-<domain>` integration suites on throwaway databases (`erp-testkit`), web tests in TypeScript | `cargo test`, golden files, browser tests |
| Localisation | pack format with `pack.toml`, SHA-256 per file, dated records (`docs/addon-guide/localization-packs.md`); only Indonesia ships (payroll: `addons/l10n_id_hr_payroll*`) | `countries/` packs (BE, HU; NL, DE, FR planned) |

Belgian or European content: none for Belgium (no chart, no VAT grids, no
CODA, no OGM, no Peppol/UBL). European: an EU VAT territory and an Intrastat
country group (`addons/account/data/fiscal_country_groups.xml`) and a Factur-X /
ZUGFeRD / XRechnung PDF/A-3 embedder (`crates/erp-pdf/src/einvoice.rs`, 307
lines). No UBL, no CII XML generator found (to verify).

## Classification

Classes: 1 directly reusable code, 2 adaptable to Obvia's architecture,
3 reusable algorithms or data models, 4 reusable tests, 5 functional
inspiration only, 6 better built ourselves. Paths are relative to the
ERPForAll repository. "Ent." means the Odoo counterpart of the module is
Odoo Enterprise (see "Odoo provenance").

| Area | Where | Class | Why |
|---|---|---|---|
| MRP netting (MPS, time-phased requirements, lot sizing, phantom kits, lead times) | `addons/mrp_planning/src/engine.rs` (321 lines), tests in `addons/mrp_planning/src/tests.rs` | 2, 4 | Nearly pure: in-memory `Inputs` to `Proposal`s, uses only `Decimal` and `Error` from `erp_sdk`. Swap the types and it runs in Obvia. Ent. (Odoo MPS) |
| Bills of materials | `addons/mrp/src/models.rs` (`mrp.bom`, `mrp.bom.line`, `mrp.routing.operation`), `addons/mrp/src/engineering.rs` | 3 | Good data model: revisions with draft/published state and non-overlapping effective dates enforced by a PostgreSQL `EXCLUDE` constraint, discrete vs process method, output lines. Code tied to the ORM |
| Production orders, work orders, shop floor | `addons/mrp/src/orders.rs`, `execution.rs`, `shop.rs`; suite `crates/erp-suite-manufacturing/tests/production.rs` | 3, 5 | State machine and material consumption are worth reading; the code is ORM calls. No unit tests in the addon itself |
| Capacity planning (finite) | `addons/mrp_planning/src/capacity.rs` (553 lines), `planning.rs`, `projection.rs` | 3 | Finite scheduling against calendar windows and existing reservations, but written as SQL on their schema (`mrp_capacity_window`, `mrp_workorder`). Ent. |
| Subcontracting, MRP valuation, MRP quality, MRP reporting, barcode | `addons/mrp_subcontracting`, `mrp_valuation`, `mrp_quality`, `mrp_reporting`, `mrp_barcode` | 5 | Small, no tests, depend on the rest of their stack |
| Stock valuation (FIFO, moving average, specific, standard, periodic average) | `addons/valuation/src/costing.rs` (370 lines), tests `addons/valuation/src/costing/tests.rs` (183 lines) | 1-2, 4 | Pure: layers in, allocations and value out, exact ratios, last depletion takes the remaining value. Needs `erp_sdk::money` (`ExactRatio`, `RoundingMode`) or an equivalent, and `Decimal` to `BigDecimal`. Best single candidate |
| Valuation posting, landed costs, reconciliation | `addons/valuation/src/*` (11,000 lines), `addons/stock_landed_costs`, `addons/stock_account` | 3, 5 | Posting profiles and stock/accounting reconciliation ideas; tied to their journal model. Landed costs has no tests |
| Lots and serial numbers, expiry | `addons/stock/src/lot.rs`, `tracking.rs`, `serial_receipt.rs`, `quant_engine.rs`, `reservation.rs`; `addons/product_expiry` | 3, 5 | Rules worth copying as rules: when a product's tracking may change, serial receipt, reservation by lot. Code is part of a 54,000-line stock addon built around Odoo's quant model, which Obvia's inventory does not have |
| Quality control | `addons/quality_control` (one `lib.rs`, 1377 lines, models `quality.point`, `quality.check`, `quality.alert`, `quality.team`), `addons/mrp_quality` | 5 | No tests, thin. Ent. |
| Maintenance | not present | - | No `maintenance.*` model anywhere |
| CRM | `addons/crm` (3400 lines Rust, 1300 lines XML), `sales_team`, `sale_crm`, `crm_grid` | 5 | Lead/pipeline/quota model is standard; nothing Obvia cannot design itself. `sales_team` files follow Odoo Community (see below) |
| Project management | `addons/project` (7300 lines, 4800 lines of tests), `hr_timesheet`, `sale_timesheet` | 5 | Obvia already has tasks and worksheets; their tests describe stage and access behaviour that can serve as a checklist |
| Point of sale | `addons/point_of_sale` (7000 lines), `pos_restaurant`, suite `crates/erp-suite-pos` | 6 | A Belgian POS for food service needs a certified registered cash system (GKS / "witte kassa", to verify scope for LPI's trade). Nothing for that here |
| HR (directory, attendance, leave, recruitment, expenses) | `addons/hr`, `hr_leave`, `hr_recruitment`, `hr_expense` | 5 | Plain models; expenses could inspire a purchase-side flow |
| Payroll | `addons/hr_payroll` (Luau formulas), `l10n_id_hr_payroll*` | 6 | Belgian payroll belongs to the social secretariat; Indonesian rules only. Ent. |
| Fixed assets | `addons/account/src/asset/mod.rs` (`build_depreciation_schedule*`: straight line, declining balance with switch to linear, pro rata temporis), `cip.rs`, `settlement.rs`; tests in `addons/account/tests/asset_history` | 2, 3, 4 | The schedule generator is a pure function inside a 2000-line ORM module and can be lifted. CIP and settlement are data-model inspiration. Belgian rules (pro rata in the first year, degressive limits) must be checked against our own year-end work, not taken from here (to verify). Ent. (Odoo `account_asset`) |
| Analytic accounting | `addons/analytic/src/allocation.rs`, `dimensions.rs` (models `account.analytic.line.dimension`, `account.analytic.combination.rule`) | 3 | Multi-dimension distribution with combination rules is a good model; no tests in the addon |
| Document management, signatures | `addons/documents` (+ 8 `documents_*` bridges), `addons/sign`, suites `erp-suite-documents`, `erp-suite-sign` | 6 | Folder/tag/version/share model; Obvia should keep attachments simple and build signing around Belgian/eIDAS needs. Ent. |
| Accounting core | `addons/account` (72,000 lines, 20,000 lines of tests), `account_reporting`, `account_deferral_scheduler`, `crates/erp-suite-account` | 5 | Obvia's accounting is further along for Belgium. Their test scenarios (bank batch, reconciliation, deferrals) are a checklist |
| EU data | `addons/account/data/fiscal_country_groups.xml` | 3 | EU VAT territory with excluded regions (Canary Islands, Ceuta, Melilla, BES islands) and Intrastat territory incl. `xi`. Useful as a cross-check for `countries/eu/`; facts, written ourselves |
| Factur-X PDF/A-3 | `crates/erp-pdf/src/einvoice.rs`, `xmp.rs`, `attach.rs`; tests `crates/erp-pdf/tests/einvoice.rs` | 2, 4 | Relevant for the France and Germany phases. Depends on their `erp-pdf` crate (lopdf 0.45); adaptable if Obvia uses lopdf, otherwise inspiration |
| Localisation pack format | `docs/addon-guide/localization-packs.md`, `crates/erp-modules/src/pack*` | 5 | Same idea as `docs/country-pack.md` (dated data, one release id, SHA-256 per file); confirms the design, nothing to copy |
| Integration suites | `crates/erp-suite-*/tests` (13 suites, about 54,000 lines) | 4 (as specifications) | They need `erp-testkit` and the ORM; we can rewrite scenarios, not run them |

## Licence findings

### ERPForAll itself

| Item | Finding |
|---|---|
| Root | `LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`; `Cargo.toml` `[workspace.package] license = "MIT OR Apache-2.0"`; all 137 crate manifests inherit it or state it |
| File headers | `SPDX-License-Identifier: MIT OR Apache-2.0` in about half of the `.rs` files (1692 of 3350) and in XML files; the rest rely on the root licence |
| Trademark | `NOTICE`: "ERPForAll" and "Elang" are not licensed; "Odoo is a trademark of Odoo S.A." |
| Odoo Community data (LGPL-3.0-only, declared) | `addons/base/data/res_country_data.xml`, `res.country.state.csv`, `res.lang.csv`, `res.currency.csv`, `addons/uom/data/uom_data.xml`; notices in `addons/base/NOTICE`, `addons/uom/NOTICE`, texts in `LICENSES/`. Added in commit `545db2f6` (1 Dec 2026), which also replaced the README claim "Clean-room implementation. Zero copied Odoo source code" |
| Vendored crates | `vendor/hyper` (MIT), `vendor/tokio-postgres` and `vendor/html5ever-bounded` (MIT OR Apache-2.0), with patches |
| Fonts and report data | Noto fonts (OFL-1.1) in `addons/report_fonts`; CSL styles of `hayagriva` (CC BY-SA 3.0), hyphenation patterns of `hypher` (LPPL, MPL, MIT, BSD-3), syntax assets of `two-face`. `NOTICE` itself says the attribution for a distributed report engine is incomplete |

### Dependencies

`Cargo.lock` holds 932 crate versions. `deny.toml` allows only MIT, MIT-0,
Apache-2.0 (also with LLVM exception), BSD-2/3, ISC, Zlib, Unicode-3.0,
MPL-2.0, 0BSD, plus CDLA-Permissive-2.0 for `webpki-roots`; GPL, LGPL and AGPL
are denied. We checked the 218 versions present in the local Cargo registry:
all permissive (MIT/Apache/BSD/ISC/Zlib/Unicode/0BSD, one CDLA-Permissive-2.0).
The other 714 were not checked; `cargo deny` is not called in either CI
script, so its policy is a statement, not a verified result (to verify).
MPL-2.0 is file-level copyleft and compatible with AGPL-3.0. None of this
matters unless we take a dependency along with copied code.

### Odoo provenance

ERPForAll is presented as "compatible with the way Odoo works". What we found:

- **No ported Python.** The Rust is written anew; no Odoo copyright headers
  outside the five declared files; `AGENTS.md` rule 4 forbids copying Odoo code.
- **Interface compatibility everywhere.** Model names (`account.move`,
  `stock.quant`, `mrp.bom`, `quality.check`, `documents.document`), field
  names, XML ids and view XML follow Odoo.
- **Written with the Odoo source open.** Comments cite Odoo Community files
  by line, e.g. `addons/sales_team/views/crm_tag_views.xml:3` "fields of
  sales_team/views/crm_tag_views.xml:6-50, laid out anew",
  `addons/sale/src/order.rs:13`, `addons/sales_team/src/team.rs:22`,
  `docs/addon-guide/product.md:242-249`. Many comments describe "what the
  reference does" (e.g. `addons/stock/src/tracking.rs`).
- **Undeclared files close to Odoo Community.** We compared every ERPForAll
  XML/CSV file with the Odoo 18.0 Community file of the same name (Odoo commit
  `6f3438c07f35d88a1c9007e8457e46058f721b69`; ERPForAll also refers to Odoo 20,
  not compared, to verify). Besides the five declared files, the closest were
  `addons/base/data/report_paperformat_data.xml` (same record ids, names and
  structure, different margins), `addons/account/data/account_data.xml`,
  `addons/stock/data/stock_data.xml` and the `addons/sales_team/` views and
  data (40-70 % of non-trivial lines shared, part of it XML boilerplate). These
  carry an MIT/Apache header but may be LGPL-3.0 derived. Do not copy them.
- **Enterprise.** `scripts/check-doc-site.py:57-75` excludes the folders
  `odoo/` and `odoo-enterprise/` and forbids the word "odoo-enterprise" in
  published pages, calling it "the upstream Enterprise tree". The payroll
  benchmark (`scripts/benchmarks/payroll/README.md`) ran against Odoo 16 and
  20 Enterprise payroll at named commits. So an Enterprise source tree was in
  the developers' workspace. Many addons mirror modules that exist only in
  Odoo Enterprise (proprietary, OEEL-1): `helpdesk*`, `documents*`, `sign`,
  `approvals`, `quality_control`, `mrp_quality`, `mrp_planning` (MPS),
  `stock_barcode`, `mrp_barcode`, `hr_payroll*`, `account_reporting`,
  `account_deferral_scheduler`, the asset part of `account`, follow-ups,
  `web_gantt`, `web_grid`, `web_map`. We found no file that cites an
  Enterprise path and no OEEL header, but Enterprise source is not public, so
  copying cannot be excluded (to verify). These modules are excluded from
  copying; reading them for ideas is the limit.

Odoo Community is LGPL-3.0. LGPL-3.0 material may legally be combined into
AGPL-3.0 work (via GPL-3.0), but Obvia's own rule (decision 9 in
`docs/country-pack.md`) is not to copy Odoo files. We keep that rule here too.

### AGPL-3.0 compatibility

Code under `MIT OR Apache-2.0` may be included in Obvia (AGPL-3.0). We would
take it under Apache-2.0 (or MIT) and must:

- keep the copyright line "Copyright 2026 The ERPForAll contributors" and the
  licence text (add `LICENSES/Apache-2.0.txt` or `LICENSES/MIT.txt`);
- mark each changed file as changed (Apache-2.0 section 4(b));
- carry the relevant attribution of ERPForAll's `NOTICE` (section 4(d)) in an
  Obvia `NOTICE` file; the Odoo and font parts of their NOTICE do not apply if
  we take none of those files;
- give copied files a header like
  `SPDX-License-Identifier: AGPL-3.0-or-later AND (MIT OR Apache-2.0)` with a
  line "Derived from ERPForAll <path> at <commit>";
- not use the names ERPForAll or Elang for anything of ours.

## Integration cost

### Technical

| Piece | Effort |
|---|---|
| Pure functions (`valuation/src/costing.rs`, `mrp_planning/src/engine.rs`, `build_depreciation_schedule*`) | Small: replace `rust_decimal::Decimal` by `BigDecimal` (or add `rust_decimal` to Obvia), replace `erp_sdk::prelude::Error` by our error type, bring the few helpers (`ExactRatio`, `RoundingMode`, `add_months`) or rewrite them. Their unit tests come along. About a day per function including review |
| Anything that touches the database | A rewrite: ERPForAll code calls the ORM (`env`, recordsets, `#[model]`), uses integer ids, company rules inside one database and its own schema generation. Obvia uses handler/service/repository with sqlx, UUIDs and a database per tenant. The data model can be re-expressed as Obvia migrations; the code cannot be moved |
| Views | Not reusable: Odoo-style XML for their own client vs React |
| Integration suites | Not runnable: they need `erp-testkit` and the whole framework. Scenarios can be rewritten as Obvia tests |
| Factur-X embedder | Medium: pulls in their `erp-pdf` internals and `lopdf` 0.45 |

### Legal and administrative

1. One provenance register in Obvia, e.g. `docs/provenance.md`, one row per
   copied file: source repository, source path, source commit
   (`e8e749bfd874554684f14339c183b63932adeab8` for this analysis), licence
   chosen (Apache-2.0 or MIT), Obvia path, date, what was changed, who reviewed.
2. A `NOTICE` file at the Obvia root and the licence text under `LICENSES/`.
3. Header in each copied file as above.
4. Before each copy: check that the source file has no Odoo-derived content
   (compare with Odoo Community) and does not come from an Enterprise-mirroring
   addon.
5. AI-generated code: a large share of ERPForAll is written with coding agents;
   whether it carries copyright at all does not change our obligations, but
   keep the attribution anyway (to verify with counsel if it ever matters).

## Risks

| Risk | Weight | Mitigation |
|---|---|---|
| Hidden Odoo Enterprise derivation in modules that mirror Enterprise | high for those modules | Take nothing from them; read only for ideas |
| Undeclared LGPL-3.0 derivation in data and view files | medium | Copy no XML/CSV data; write data from public sources |
| Provenance not auditable: history starts 11 Nov 2026, imported in batches from a private repository | medium | Copy little; record the commit hash of each copy |
| Young project, one main developer, no public test results | medium | Do not depend on it as a library; take copies, not dependencies |
| Mismatch with Obvia's architecture (ORM vs handler/repository, integer ids vs UUID, single database vs database per tenant, `rust_decimal` vs `BigDecimal`) | certain | Limit reuse to pure functions and specifications |
| Domain rules differ from Belgian law (depreciation, POS, payroll) | medium | Belgian rules come from our own sources, not from here |

## Recommendation

1. Do not adopt ERPForAll as a base or a dependency.
2. Top five candidates, in order:

| Nr | What | Class | Note |
|---|---|---|---|
| 1 | Inventory costing methods, `addons/valuation/src/costing.rs` + tests | 1-2, 4 | Generic, pure, exact decimals; Obvia's inventory has no costing yet |
| 2 | Depreciation schedule, `build_depreciation_schedule*` in `addons/account/src/asset/mod.rs` + tests | 2, 4 | Generic maths; Belgian rules checked separately. Module mirrors Enterprise: rewrite from our own spec, use theirs only to compare results |
| 3 | MRP netting engine, `addons/mrp_planning/src/engine.rs` + `tests.rs` | 2, 4 | Only if Obvia gets manufacturing. Mirrors Enterprise MPS: same caution as 2 |
| 4 | BOM revision model with effective dates (`addons/mrp/src/models.rs`) | 3 | Re-express as our own migration with an `EXCLUDE` constraint |
| 5 | Analytic dimensions and combination rules (`addons/analytic/src/`) | 3 | Model only |

   Plus, for later country phases: the EU VAT and Intrastat territories
   (`fiscal_country_groups.xml`, facts) and the Factur-X embedder (class 2/5).
3. For 2 and 3, prefer writing the function ourselves from the textbook rule
   and using ERPForAll's tests as an independent check; that keeps the
   Enterprise question out of Obvia.
4. Any copy goes through the provenance register and the header rule above,
   one commit per copied file, with the owner's approval.
