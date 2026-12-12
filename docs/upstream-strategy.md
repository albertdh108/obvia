# Upstream strategy

How this fork (`albertdh108/obvia`) stays mergeable with upstream
(`kovacsdavid/obvia`, git remote `upstream`), and which of its changes are
generic enough to offer upstream. Facts about the code are in
`architecture.md`; the numbers below were measured on 12 December 2026.

## Where we stand

| | |
|---|---|
| Last upstream merge | 4 December 2026; upstream `main` has not moved since (merge base `84f11139`, 1 December 2026) |
| Fork ahead | 176 commits, 666 files; 176 of the 771 upstream files modified |
| Upstream's answer on the proposal (issue kovacsdavid/obvia#170, 30 November 2026) | no capacity for international operations, accounting and invoicing for now; keep these changes in a fork; bug reports welcome as issues |
| Upstream bug reported from the fork | #169 (server does not start on an empty main database): fixed upstream in `9b59cecb`, merged into the fork |
| Upstream work in progress | branch `more-intuitive-workflow`, 35 commits up to 11 December 2026: repository and print DTO refactor ("row specific and full models"); a test merge conflicts in 25 files (list in `architecture.md`) |

So the fork is a long-lived fork by agreement. Nothing below assumes that
upstream will take any of it; the candidate list is input for a
conversation, not a plan that depends on it.

## How the fork stays mergeable

### 1. Merge upstream often, in small steps

- Fetch `upstream` at least once a week and merge `upstream/main` as soon as
  it moves, so each merge brings few upstream commits.
- Merge on a branch of its own (`upstream-merge-<date>`), in one merge commit
  with the message `Merge upstream main (<short hash>)` and a list of the
  conflicts and how they were solved.
- After the merge, before it goes to `main`: `cargo fmt --check`,
  `cargo clippy`, `cargo test` (golden files included), the four database
  tests and the four SQL trigger scripts on a scratch database, `npm test`,
  `npm run lint`, `npm run build`. A golden file that changes in an upstream
  merge is a finding, not something to rewrite.
- Never rebase the fork on upstream: its history is shared (`origin`) and
  signed off commit by commit.

### 2. Watch upstream branches before they land

Upstream's large refactors happen on branches (now `more-intuitive-workflow`).
A test merge of each active upstream branch shows the conflicts weeks before
they reach `main`, so fork work can avoid the files involved in the
meantime. `git merge-tree --write-tree HEAD upstream/<branch>` does this
without touching the working tree (exit code 1 and a list of files when
there are conflicts).

### 3. Small commits, upstream files touched as little as possible

- One concern per commit, Conventional Commits, signed off (`CONTRIBUTING.md`).
- New behaviour goes in new files and new modules. In an upstream file the
  change is as small as possible: one registration line, one field, one call.
- No reformatting, renaming or reordering inside upstream files, also not
  "while we are there". Formatting follows the upstream tools
  (`cargo fmt`, prettier) so the formatter does not create diffs.
- A change that is needed in an upstream file and is generic (a bug fix, a
  missing hook) goes in a commit of its own, so it can be offered upstream as
  it is.
- Registration lists (`common/init.rs`, `common/api_docs.rs`,
  `tenant/mod.rs`, `App.tsx`, `app-sidebar.tsx`) are the most frequent
  conflicts. Keep the fork's entries in one block at the end of each list,
  marked by a comment, rather than in alphabetical order between upstream's
  entries. A later refactor can move them into one fork registration function
  per list, so upstream lists change by one line only.

### 4. Country code in `countries/`

Phase A (`country-pack.md`) moves every country rule into `countries/`
(data) and `backend/src/countries/` (code). Besides the functional reasons,
this is the main structural lever on merge conflicts: Belgian rules then live
in files upstream never has, and upstream modules only call the pack
interface. Rules:

- No `== "BE"`, `== "HU"` or country data in a module outside
  `countries/`; a review checks this.
- Hungarian behaviour from upstream moves into the HU pack only in step A6,
  in one step, and stays byte for byte the same except where ADR 0010
  (country rules per pack) decides otherwise.
- Upstream changes to Hungarian rules (address, tax categories) are merged
  into the HU pack by hand; the HU golden files show whether behaviour
  changed.

### 5. Migrations compatible with upstream

sqlx applies every migration whose version is not yet in
`_sqlx_migrations`, in version order, and stops at start when an applied
migration was changed (checksum) or is missing. It does not refuse a new
migration with a lower version than one already applied. That gives these
rules:

| Rule | Why |
|---|---|
| New fork migrations get the real creation time as version (`sqlx migrate add -r <name>` in `backend/`, UTC), never a chosen or future date | the fork's synthetic versions (`20261201090000` to `20261216090000`) run ahead of the calendar; an upstream migration created on 14 December would get a lower version than fork migrations already applied, and a fresh database would run the two in another order than an existing one |
| Never edit, rename or delete a migration once it is on `main` | checksum and "missing" checks stop the server |
| Change a function or trigger with a new migration using `CREATE OR REPLACE` | as `20261202090000_accounting_safeguards` does |
| Fork migrations create fork tables; on upstream tables they only add nullable columns or columns with a default, indexes and triggers | an upstream migration on the same table keeps working |
| Never drop, rename or change the type of an upstream column; never change upstream data except in a migration that says why (as `20261130090000_customer_status_active_or_inactive` does) | upstream code and migrations assume them |
| The names of fork migrations say what they do, without a section number | they stay readable next to upstream's |
| CI migrates an empty database from scratch and an existing one (the previous `main`) | shows order problems before they reach a company |

Upstream tables the fork changes today (from the fork migrations): `customers`
(customer and supplier flags, IBAN, BIC, language, payment days, VAT number,
Peppol fields, and the status values in `20261130090000`), `products` (sale
price, default tax, revenue account), `taxes` (account, exemption reason
code, supply kind), `owner_profile` (VAT number). These are where
an upstream migration is most likely to meet a fork migration.

### 6. Translation

Translation touches every upstream screen and template, so it is the largest
recurring conflict source. When merging:

- an upstream change to a screen that the fork translated: take upstream's
  logic, keep `t("...")`, add the new texts to the four locale files; the
  test `no-hardcoded-text.test.ts` fails on any Hungarian literal left;
- an upstream change to a server message or PDF label: the Hungarian text is
  the catalog key (`common/i18n/catalog.rs`), so a changed text silently
  loses its translation. Search the catalog for the old text in every merge.
  A test that fails when a Hungarian string in the source has no catalog
  entry would make this automatic (backlog in `risks-and-roadmap.md`).

### 7. Lock files

`Cargo.lock` and `package-lock.json` are never merged by hand: take one
side, then run `cargo update -w` and `npm install` and commit the result.

### 8. Conflict detection in CI

A scheduled workflow that warns before a merge is due. Sketch (not yet in
`.github/workflows`; adding it is backlog item 2 in `risks-and-roadmap.md`):

```yaml
name: Upstream merge check
on:
  schedule:
    - cron: "0 5 * * 1-5"
  workflow_dispatch:
permissions:
  contents: read
jobs:
  merge-check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - name: Test merge with upstream main and active branches
        run: |
          git remote add upstream https://github.com/kovacsdavid/obvia.git
          git fetch upstream
          status=0
          for ref in upstream/main $(git branch -r --list 'upstream/*' \
                       | grep -v -e HEAD -e 'upstream/main$'); do
            ahead=$(git rev-list --count HEAD..$ref)
            [ "$ahead" -eq 0 ] && continue
            echo "== $ref ($ahead commits not in the fork)"
            if ! git merge-tree --write-tree --name-only HEAD "$ref" > out.txt; then
              sed -n '2,$p' out.txt
              [ "$ref" = upstream/main ] && status=1
            fi
          done
          exit $status
```

The job fails only on conflicts with `upstream/main`; conflicts with other
upstream branches are listed in the log as an early warning. A second step
can check out the merged tree when it is clean and run `cargo test` and
`npm test` on it, which catches semantic conflicts (code that merges but
does not compile or pass).

## Generic improvements that could be offered upstream

Input for the owner's conversation with the upstream developer. Size is
measured from the fork's own commits (files, lines added/removed, tests
included). "Relief" says how much the fork's merge burden would drop if
upstream had it.

| Nr | Improvement | Files | Size | Relief | Notes |
|---|---|---|---|---|---|
| 1 | Click in a combobox list inside a dialog selects the option | `frontend/src/components/ui/combobox.tsx`, `ui/dialog.tsx` (`49eb027e`) | 2 files, +13/−1 | small | bug present in upstream `main`; fits upstream's request for bug reports as issues |
| 2 | Send the interface language with every API request (`Accept-Language`) | `frontend/src/lib/api/request.ts`, `request.test.ts` (`a0fba840`) | 2 files, +49 | small | harmless for upstream alone; base for 3 |
| 3 | Server i18n: language per request, translated messages, PDF labels as typst input | `backend/src/common/i18n/` (mod + catalog), `common/pdf.rs`, `common/init.rs` (middleware), 11 templates, 12 print DTOs (`ca6f2808` and follow-ups) | `ca6f2808`: 30 files, +2,668/−292; i18n module now 4,541 lines; templates and `pdf.rs` +250/−202 | **large**: removes most conflicts in templates and print DTOs | could be offered as infrastructure with Hungarian only first; the catalog keyed by Hungarian text is a design upstream may want differently |
| 4 | Screen i18n with react-i18next, one file per language, test against hard-coded text | `frontend/src/i18n/`, about 90 screens (`fa190b70`, `8d9041d3` for the test) | `fa190b70`: 92 files, +4,557/−1,169; `frontend/src/i18n` now 6,164 lines | **largest**: removes the conflicts in 84 screen files | proposed in #170, which upstream answered "not now"; the Hungarian file alone would already remove the conflicts |
| 5 | International address layout (street, number, box) next to the Hungarian one; remembered default country and currency | `tenant/address/model.rs`, `address/dto/user_input.rs`, `frontend/.../address/*`, 5 edit screens (`3f2c8afc`) | 19 files, +547/−156 | medium | will be reshaped by the address-format interface (A5); offer after A5 rather than now |
| 6 | VAT number for the company and customers, with format check | `common/types/vat_number.rs`, `frontend/src/lib/vat_number.ts`, customers and owner profile (`b1929fd9`) | 29 files, +448/−4 | medium | the Belgian mod-97 check belongs to the BE pack; the field and EU prefix check are generic |
| 7 | EU VAT categories (EN 16931 / UNCL5305) for companies outside Hungary | `taxes/types/tax_category.rs`, `taxes/dto/*`, `taxes/Edit.tsx` (`8d9041d3`) | 19 files, +471/−103 | medium | overlaps with the VAT engine upstream mentioned; align before offering |
| 8 | Customers active or inactive; inactive ones leave the pick lists | migration `20261130090000_...`, customers, worksheets, handover screens (`e0db42ae`) | 13 files, +94/−32 | small | changes upstream's lead/prospect statuses: a product choice for upstream, not a fix |
| 9 | Clickable path of parent pages in the title bar | `frontend/src/components/layout/Layout.tsx`, `parent_pages.ts` (`67a17d3e`) | 9 files, +172/−22 | small | generic UI |
| 10 | Screen helpers: one API thunk with token refresh and error message; amounts in integer cents | `frontend/src/lib/api/api_thunk.ts`, `lib/amount.ts` (`8804e1fe`) | 6 files, +309 | small | would also remove `parseFloat` for amounts in upstream screens |
| 11 | Golden-file helper for byte-for-byte output tests | `backend/src/common/golden.rs` | 1 file, 81 lines | none | generic test tool |
| 12 | SQL scripts that prove database rules on a scratch database | `backend/testing/sql/*.sql` | 4 files, 957 lines | none | the method is generic; the scripts are for fork tables |
| 13 | Accounting core: chart, fiscal years, journals, immutable posted entries, gap-free numbering, trial balance, ledgers | 5 modules, 2 migrations, screens, MAR template (`1e8477e2`, `cf7a2be2` and follow-ups) | about 109 files, +19,000 (MAR JSON included) | large, later | upstream postponed accounting on purpose (#170); a reference design when upstream starts it, with the Belgian template moved to the BE pack |
| 14 | Quotes, invoices, credit notes with PDF | `tenant/{sales,quotes,invoices,invoicing_settings}`, templates `quote_view.typ`, `invoice_view.typ` | 57 files, +13,100 | large, later | depends on 13 |
| 15 | Peppol BIS 3.0 with a provider interface | `common/peppol`, `tenant/peppol`, 3 migrations, screens | 35 files, +8,000 | none now | depends on 13-14; Hungary reports invoices through NAV, so less relevant for upstream's market |
| 16 | Country-pack design (`countries/`, dated law data, registry) | `countries/`, `backend/src/countries/` | design + 568 lines of code so far (`backend/src/countries/`) | large, later | decision 3 in `european-standard.md`: proposed once phase A works; includes moving Hungarian rules to an HU pack, which needs upstream's agreement more than any other item |

Not a candidate:

- **The startup fix** (`827d0d3f`, run main migrations before reading the
  tenants): upstream fixed the same bug itself in `9b59cecb` (#169). Nothing
  left to offer.
- Belgian-only work (MAR, CODA, VAT return, listings, 281.50, NBB annual
  account): belongs to the BE country pack, useful upstream only through 16.
- Build changes of A1 (Docker context at the repository root): only needed
  if `countries/` exists upstream.

Order that fits upstream's stated position (bugs as issues now, larger
features later): 1 as an issue now; 2, 9, 10, 11 as small separate pull
requests if upstream wants them; 3 and 4 when upstream is open to
translation; 13 to 16 only after phase A, as a design discussion first.

## Fork-only parts, and keeping them out of upstream files

| Part | Stays in |
|---|---|
| Belgian rules and data | `countries/be/`, `backend/src/countries/be/` (after A3/A4) |
| Fork modules | their own folders under `backend/src/tenant/` and `frontend/src/components/modules/` |
| Fork columns on upstream tables | fork migrations, read by fork code; upstream queries untouched where possible |
| Docs | `docs/`, `countries/*/README.md`, the governance files in the root |
| Release images | the fork's own image names (today `docker-hub-publish.yml` still names upstream's; to change before the first fork release) |
