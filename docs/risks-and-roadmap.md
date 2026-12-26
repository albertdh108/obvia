# Risks and roadmap

Risks of the fork, acceptance criteria per phase, and a prioritised
technical backlog. State on 12 December 2026. Builds on `architecture.md`
(current state), `upstream-strategy.md`, `european-standard.md` (phases B-F)
and `country-pack.md` (phase A).

## Risks

Likelihood and impact: high, medium, low.

### Legal correctness

| Risk | L | I | Mitigation |
|---|---|---|---|
| A tax or accounting rule is implemented wrongly (VAT grid, reverse charge, 281.50 box, annual-account mapping), and a company files a wrong return | medium | high | every rule has its source in the docs or in the dated data (`CONTRIBUTING.md`); review by an accountant of the open questions in `testplan.md` and `year-end.md`; official validators (Intervat XSD, Belcotax schemas, Arelle with the CBSO rules, Peppol/EN 16931 Schematron) before a release; no claim of legal conformity without that validation |
| Facts marked "to verify" in `country-pack.md` are used before they are verified | medium | high | a fact enters `countries/` only with a source (`source.law` is required by the loader); the A8 READMEs keep "to verify" visible until checked |
| The docs contradict each other on a legal fact: retention 7 years (`accounting-legal.md`, art. III.86 WER and art. 8 KB 2018) and 10 years "to verify" (`country-pack.md`) | low (settled 26 Dec 2026) | medium | both hold: the WER asks 7 years, the tax codes 10 since the law of 20 November 2022; the longer applies (`countries/be/retention.json`, decision 35 approved by the owner on 26 Dec 2026, to confirm by the accountant) |
| Outputs not yet tried with the authorities: Intervat upload, Belcotax-on-web, NBB filing, Peppol live | high | high | `status.md`, "Not yet tested for real"; each is a release gate for that feature |
| A law changes (rate, threshold, form) and old documents are recalculated with the new rule | low after A3 | high | dated data with `valid_from`; overlap and gap test; a test with a document before and after the date |
| A user or service provider presents Obvia as certified or compliant | medium | high | the rule in `CONTRIBUTING.md`; README and pack READMEs state what was validated and how |

### Licences and third-party material

| Risk | L | I | Mitigation |
|---|---|---|---|
| Terms of use of the NBB taxonomy not yet read, while derived tables are in git (decision of 11 Dec 2026) | medium | medium | read the terms on nbb.be; record the outcome in `THIRD_PARTY_NOTICES.md`; the generator `testing/nbb/taxonomy.py` allows removing and regenerating the tables locally if needed |
| Official schemas without a redistribution licence end up in git (Intervat XSD, Belcotax schemas, taxonomy zip) | low | medium | they are kept out today (`testing/xsd/README.md`, `testing/belcotax/README.md`, `testing/nbb/README.md`); a review checks new files under `testing/` |
| Charts of accounts with unclear terms are shipped: NL RGS (terms to read), DE SKR03/SKR04 (DATEV's charts, decision 9 of `country-pack.md`) | medium | medium | ship only after reading the terms (RGS) or after checking that the account list may be reproduced (SKR); written from public sources, source noted; never copied from Odoo (ADR 0013) |
| Code or data from Odoo, OCA or another project enters without its licence being respected | low | high | ADR 0013; `THIRD_PARTY_NOTICES.md` register for any reused code; DCO sign-off |
| Code generated with an AI assistant reproduces third-party code | low | medium | review of every change; reused code only with an entry in the register |
| AGPL-3.0 obligations are missed by a party running a modified Obvia as a service (source offer to network users, section 13) | medium | medium | `GOVERNANCE.md` states it for service providers; the footer links to the fork's repository, a modified version must link to its own source |

### Upstream divergence

| Risk | L | I | Mitigation |
|---|---|---|---|
| Merge cost grows until upstream merges stop | high | high | `upstream-strategy.md`: merge weekly, test merges of upstream branches, CI merge check, country code in `countries/` |
| Upstream's repository refactor (`more-intuitive-workflow`) lands: 25 conflicting files and changed model types used by fork modules | high | medium | plan the merge as a task of its own (backlog 3); avoid new fork edits in those files until then |
| A merge compiles and passes but loses behaviour (translation keyed by a changed Hungarian text, an upstream query without a fork column) | medium | medium | golden files, database tests in CI, a catalog-coverage test (backlog 10) |
| Upstream changes its migrations or schema in a way that clashes with fork columns | low | high | migration rules in `upstream-strategy.md`; migrate a copy of a real database before each release |
| The fork and upstream drift apart in design (e.g. two VAT engines) | medium | medium | `european-standard.md` asks to align the tax engine with upstream's plans before building it |

### Data integrity

| Risk | L | I | Mitigation |
|---|---|---|---|
| A change weakens a database trigger and nobody notices, because the trigger scripts and database tests do not run in CI | medium | high | backlog 1 |
| A down migration is run on a company with data and drops it (`year_end` down drops opening balances) | low | high | down migrations are for development only; say so in the release notes; backups before every upgrade |
| Float values in upstream modules round a price or rate | low | medium | done 26 Dec 2026: decimal value objects and inputs, a source check refuses `f64`/`f32` in money code (`integrity.md`) |
| JSON numbers lose decimals if `bigdecimal` stops enabling `serde_json/arbitrary_precision` | low | high | done 26 Dec 2026: the feature is explicit in `backend/Cargo.toml`; the Belcotax writer refuses the file instead of writing 0 |
| Two server processes run the same job at once (webhooks sent twice, two valuation runs) | medium | medium | done 26 Dec 2026: an advisory lock per job and company (`common::job_lock`), tested with two runners |
| A company, its books or its final documents are destroyed within the legal retention period | low | high | done 26 Dec 2026: the delete of a company is refused within the period of its pack, TRUNCATE is refused on kept tables (`integrity.md`, decision 35 approved by the owner on 26 Dec 2026) |
| Two writers at once deadlock or break a rule (numbering, allocation, stock, VAT closing) | low | medium | concurrency tests on a database (`integrity.md`); two deadlocks found and fixed 26 Dec 2026 |
| A company's country is derived wrongly by the A1 migration and the wrong pack applies | low | high | `derived` flag on `company_country`; onboarding (A7) asks the owner to confirm; the country is fixed once something is posted |
| A backup does not restore, or the secrets needed to read it are lost | low | high | `obvia_cli backup create/verify/restore` with a manifest, a restore test in CI, configuration secrets kept apart, a quarterly restore drill (docs/backup.md) |

### Security

| Risk | L | I | Mitigation |
|---|---|---|---|
| Any member of a company can post, close a VAT period or a fiscal year and change accounts (no roles) | high | high | backlog 5 before a company has more than one user |
| Database passwords of all companies are in the main database in plain text; whoever reads the main database can open every company | low | high | restrict access to the main database; consider encrypting the column with a key outside the database (upstream design, offer upstream) |
| Secrets in `backend/config/default.toml` (JWT secret, SMTP, Peppol API key) leak | low | high | the file is not in git (`.example` only); file permissions on the server; one Peppol account per server is a shared secret for all companies |
| Vulnerable dependencies stay unnoticed: no Dependabot or audit job | medium | medium | backlog 12 (`cargo audit`, `npm audit` in CI) |
| A leaked API key or a webhook used against the internal network | low | high | keys narrowed to scopes within the integration's roles, never users, roles, integrations or the export; expiry, IP allowlist, rate limit, revocation; webhooks only to public https addresses checked after DNS resolution (`security.md`, "Integrations") |
| The full data export leaks a company's data | low | high | only the bedrijfsbeheerder and the externe accountant, only the requester downloads, expiring link, audit entry, no secrets in the file (`data-export.md`) |
| Vulnerability reports go to a public issue | low | medium | `SECURITY.md`: private advisories on GitHub |

### Bus factor

| Risk | L | I | Mitigation |
|---|---|---|---|
| The fork has one maintainer; the Belgian rules are known by one person and an accountant | high | high | decisions in ADRs, designs and sources in `docs/`, rules as data with sources; `GOVERNANCE.md` makes room for more maintainers and for maintainers per country pack |
| Much of the code was written with an AI assistant (stated in kovacsdavid/obvia#170); its reasons live in the conversation, not the code | medium | medium | every design is written down first (`docs/*.md`, "As built" sections); tests are the specification |

### Taxonomy and schema changes

| Source | Changes | Risk | Mitigation |
|---|---|---|---|
| NBB CBSO taxonomy (now 26.0.15) | yearly | annual account rejected or with wrong rubrics | generator `taxonomy.py`, version in each file, Arelle test; dated index per version (A3) |
| Belcotax-on-web schemas | final version February 2027 (now pre-production) | file refused | rerun `the_file_follows_the_belcotax_schemas`; `FICHE_SCHEMA_VERSION` |
| Intervat XSD (v0.9) | occasionally | XML refused | XSD test with the current zip before each VAT-related release |
| Peppol BIS Billing 3.0 and EN 16931 code lists | Peppol releases in spring and autumn | invoices refused by the receiving access point | Schematron run on the fixtures (`write_fixtures`) after each Peppol release |
| CODA (Febelfin) | rarely | statement not read | tests with files of each bank used |
| MAR (KB 21 Oct 2018) and VAT rates | by royal decree | outdated chart or rate | dated data; new chart versions only add accounts |

## Acceptance criteria per phase

A phase is done when all its criteria hold. "Golden files unchanged" means
`cargo test golden` passes without `OBVIA_UPDATE_GOLDEN`.

### Phase A: country packs (`country-pack.md`)

General for every step: one merge per step; all existing server and screen
tests pass without changing what they expect; golden files unchanged
(except A6, on purpose); `cargo clippy -D warnings` and the screen lint pass.

| Step | Acceptance criteria |
|---|---|
| A0 golden files | done (11 Dec 2026): 21 files for BE and HU under `backend/testing/golden/`, one test compares them byte for byte, README explains how to rewrite them on purpose |
| A1 structure | `countries/` with the top, EU and country READMEs; `pack_for(conn)` replaces `pack_on`; `company_country` stored for existing companies by migration, behaviour unchanged; `legacy` pack reproduces today's behaviour for a company whose country has no pack; the dated-data loader and `all_dated_data_is_valid` test exist; the Docker image builds from the repository root in `docker-build-tests.yml`; what happens to a company without a derivable country matches `country-pack.md` (today they differ: no row versus HU) |
| A2 EU level | one member-state list (dated, EL/GR, XI, GB until 2020-12-31) replaces the three copies; VAT categories and identifier schemes as data; RF reference (ISO 11649) and IBAN check with tests against the examples of the standards; `eu/README.md` with sources |
| A3 BE data | MAR, VAT grids, NBB models and mapping, NIS codes, 281.50 threshold, VAT rates and legal mentions in `countries/be/` with `valid_from` and `source`; legal mentions served by the server and removed from the locale files; no data file left in the Belgian modules; golden files unchanged |
| A4 BE code | one copy each of the VAT-number, KBO, NRN and OGM checks, in `backend/src/countries/be/`; reverse-charge default from the company's country; reports in the menu and their routes only for a company whose pack lists them (a non-Belgian test company gets "not available for this country"); `grep` finds no `"BE"` comparison outside `countries/`; `be/README.md` with legislation and status |
| A5 address format | `AddressFormat` for BE, HU and legacy; `GET /countries`; address form and view built from the format; default country of new records is the company's; HU and BE address golden files unchanged |
| A6 HU pack | Hungarian categories, address layout and settlement lookup in the HU pack; Hungarian invoices have no Belgian structured reference; HU golden files regenerated in a commit that says why, nothing else changed; `hu/README.md` |
| A7 onboarding | a new company chooses among complete packs only; a country without a pack shows the message with the link to `countries/README.md`; installing a pack is one transaction on an empty company (chart, rates, journals, reports, mentions); identifiers checked per country; country fixed once something is posted; browser test with BE, HU and NL (message) |
| A8 NL, DE, FR | READMEs with legislation and a source for every fact, "to verify" removed or kept visibly; VAT rates as dated data; FR PCG; DE SKR03/SKR04 written from public sources after the terms check; NL RGS only if its terms allow; `complete: false` for all three |

### Phase B: EU layer part 1 (`european-standard.md`)

| Item | Acceptance criteria |
|---|---|
| Peppol | invoices and credit notes sent and received over the Recommand playground, then live after the owner's decision; status follow-up seen in the screens; every sent UBL passes the EN 16931 and Peppol Schematron |
| VIES | a customer's VAT number checked online with the result and date stored; the check never blocks saving when VIES is down |
| RF reference | made and checked per ISO 11649; recognised in bank lines; offered per pack setting (decision 2 of `country-pack.md`: not for BE in phase A) |
| ECB rates | daily rates stored with their date; a foreign-currency invoice uses the rate of its date and posts in euro; requires the currency on documents (backlog 13) |
| camt.053 | a camt.053 file of a real bank is read with the same matching as CODA; tests with anonymised files |
| SEPA payments | pain.001 for selected purchase invoices validates against the ISO 20022 XSD and is accepted by a bank's test upload |

### Phase C: report engine

- A report (VAT return, listings, annual account) is a definition in the
  pack, read by one engine; no report-specific code outside `countries/<cc>/`
  except output formats.
- The BE VAT return and both listings run on the engine with golden files
  unchanged.
- A new report version is a new dated definition, and returns of earlier
  periods keep their own version.

### Phase D: Netherlands

- A Dutch test company can be created, invoices, posts, files the OB-aangifte
  and the ICP-opgaaf, with output checked against the official specification.
- The NL pack adds data and at most format code (XML of the declarations);
  no change in core modules is needed. Any core change found is recorded as
  a gap in the pack design and fixed in the core first.
- `nl/pack.json` (branch `land-nl`) `complete: true`, and the merge into
  `main`, only after the above and a review by a
  Dutch accountant.

### Phase E: upstream

- The owner has discussed the candidates of `upstream-strategy.md` with the
  upstream developer; the outcome is recorded as an ADR, whatever it is.
- If upstream takes the pack design: Hungarian code in an HU pack upstream,
  HU golden files unchanged across the move. If not: the fork keeps merging
  as in `upstream-strategy.md`.

### Phase F: DE, FR, OSS, SAF-T

| Item | Acceptance criteria |
|---|---|
| DE | XRechnung and ZUGFeRD output valid against the official validators (KoSIT); UStVA file accepted in the ELSTER test environment; GoBD procedure documentation written; review by a German tax adviser |
| FR | Factur-X valid; FEC file accepted by the official test tool (Test Compta Demat); connection to an approved platform (PA) for the e-invoicing reform; review by a French expert-comptable |
| OSS | B2C distance sales taxed at the rate of the customer's member state; quarterly OSS return; threshold of 10,000 euro tracked |
| SAF-T | file per country that requires it, valid against that country's XSD |

### Extension modules (later)

General criteria for every new module (manufacturing, CRM, fixed assets,
projects, HR, and others):

- a design in `docs/` with decisions and sources before code, and an ADR for
  each decision that binds other modules;
- country-neutral: country rules only through the pack interface;
- posts to the accounting core only through the posting functions, never by
  writing entries directly; its documents are immutable once final, enforced
  by triggers with a SQL test script;
- amounts in `numeric` and `BigDecimal`, integer cents in the screens;
- texts in all four languages;
- tests at the level of the existing fork modules, and a browser test.

| Module | Specific criteria |
|---|---|
| Fixed assets and depreciation | asset register, linear and degressive depreciation per Belgian rules with sources, depreciation entries at year end, link with the annual account rubrics |
| Manufacturing | bill of materials, production orders consuming and producing stock via the existing inventory movements, cost of production posted |
| CRM | leads and opportunities built on the contact list without changing its meaning for invoicing; to align with upstream, which named CRM features as its own priority (#170) |
| Stock valuation | link between purchase invoices and stock receipts built with the purchase orders (25 Dec 2026); valuation method per company |
| Purchase orders | built 25 Dec 2026 (`purchase-orders.md`) |

## Technical backlog

Priority 1: before more features or before a second company uses the fork.
Priority 2: within phase A or soon after. Priority 3: later.

| Nr | Prio | Item | Done when |
|---|---|---|---|
| 1 | 1 | PostgreSQL in CI: migrate an empty database, run the 4 `#[ignore]` database tests and the 4 scripts in `backend/testing/sql/` | a broken trigger fails the build |
| 2 | 1 | CI merge check with `upstream/main` and upstream branches (sketch in `upstream-strategy.md`) | a scheduled job reports conflicts |
| 3 | 1 | Merge plan for upstream's `more-intuitive-workflow` refactor | merged into the fork, golden files unchanged |
| 4 | 1 | Migration rule: real timestamps for new migrations; CI migrates from scratch and from the previous release | documented and checked in review; CI part done 24 Dec 2026 (`ci.md`, "Migration", from v0.37.0-beta) |
| 5 | 1 | Roles inside a company (at least: who may post, close periods and years, change accounts and settings) | design, ADR, enforcement in the server, tests |
| 6 | 1 | Phase A steps A1 to A8 | criteria above |
| 7 | 1 | Settle retention (7 or 10 years) and the other contradictions in the docs (entry number width, `company_country` without derivable country) | one value with its source; retention: 10 years for Belgium in `countries/be/retention.json` (WIB 92 art. 315, WBTW art. 60 since the law of 20 November 2022; the WER asks 7), decision 35 approved by the owner on 26 Dec 2026 |
| 8 | 2 | Make `serde_json/arbitrary_precision` an explicit feature; make the Belcotax number writer fail instead of writing 0 | explicit in `Cargo.toml`, test; done 26 Dec 2026 |
| 9 | 2 | Replace the `f64` value objects of the upstream modules by decimal ones; `parseFloat` out of amount inputs | no `f64` for prices, rates, quantities; offered upstream; done in the fork 26 Dec 2026 (`bigdecimal`, `frontend/src/lib/decimal.ts`, source checks) |
| 10 | 2 | Test that every Hungarian server text has a catalog entry | the test fails on a missing translation |
| 11 | 2 | Break module cycles: a document kernel out of `sales`; bank matching behind an interface used by invoices and purchases | no cycle between the document modules |
| 12 | 2 | Dependency audit in CI (`cargo audit`, `npm audit`) and Dependabot | job present; done 24 Dec 2026 (`cargo deny`, `security.md`, "Supply chain") |
| 13 | 2 | Currency on documents (EUR hard-coded today) | needed for HU invoices in forint and for ECB rates; built 26 Dec 2026 on branch `currency` (`currency.md`, decision 36 proposed) |
| 14 | 2 | Fork image names in `docker-hub-publish.yml` | before the first fork release |
| 15 | 2 | Official validators in CI where the licence allows caching the files (Peppol Schematron from Maven Central; others stay manual) | Schematron run in CI |
| 16 | 3 | Peppol: credentials per company, webhooks, job outside the request server | design first; Obvia's own webhooks to other programs done 25 Dec 2026 (`webhooks.md`) |
| 20 | 2 | Jobs (webhooks, export, sweeps) safe with more than one server process: a lock per company (advisory lock or `FOR UPDATE SKIP LOCKED`) | before a second server process; done 26 Dec 2026 (`common::job_lock`, test with two runners) |
| 21 | 3 | `secrets rotate` also reseals webhook secrets | before the first key rotation on an instance with webhooks; done 26 Dec 2026: also the Odoo API keys, every sealed column a crate registers |
| 17 | 3 | Retention: enforce the periods recorded in the packs (no delete of a company or document within the period) | decision 11 of `country-pack.md`; done 26 Dec 2026 (`integrity.md`, "Retention"; decision 35 approved by the owner on 26 Dec 2026) |
| 18 | 3 | Encrypt the tenant database passwords in the main database | offered upstream; done in the fork 24 Dec 2026 (`security.md`, "Secrets") |
| 19 | 3 | Split the long upstream handler files (2,000+ lines, mostly tests) | upstream's call |
