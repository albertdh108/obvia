# Build profiles: what a reduced build saves

Issue #10 part 3 asks what leaving modules out of a build gains, before
another crate is extracted. This page gives the method, the figures of 25
December 2026 and the conclusion. The builds are those of ADR 0017:

| Profile | Server (`obvia-app`) | Screens (`OBVIA_FEATURES`) |
|---|---|---|
| full | default features (`full`) | unset or `full` |
| core | `--no-default-features` | – |
| be (Belgian accounting) | `--no-default-features --features be` | `be` |
| purchase-orders | `--no-default-features --features purchase-orders` | – |

## Method

As in ADR 0017, "Build and size figures": release profile, every server
build from an empty target directory after the dependencies are fetched,
`cargo build --release -p obvia-app <features>`, wall time and the size of
`obvia_server` and `obvia_cli`; the images are `backend/Dockerfile` with
`CARGO_FEATURES` and `frontend/Dockerfile` with `OBVIA_FEATURES`, as
`docker image inspect` reports them. The screens are `vite build
--manifest`, measured by `frontend/scripts/build-size.mjs`: every file in
`dist/assets`, the JavaScript gzipped, and the JavaScript of the first load
(the entry and its static imports).

`backend/testing/builds/build_profiles.sh` runs the server builds one after
the other. The workflow `.github/workflows/build-profiles.yml` runs it on
one GitHub runner (ubuntu-24.04, 4 cores) for the commit before a change
and for the change, then the screens of both and the images of the change,
and writes the table in the run's summary. Start it from Actions > Build
profiles; it also runs when it or its scripts change.

## Screens without purchase orders

`App.tsx` loads every screen lazily, so a screen is a chunk the browser
fetches only when the page opens. What stays in every build is the route
list, the menu and all texts: the language files are part of the first
load.

`OBVIA_FEATURES` (the Cargo features of the server the screens are for)
sets `__OBVIA_PURCHASE_ORDERS__` at build time (`vite.config.ts`). Without
`purchase-orders`:

| Part | How it leaves the build |
|---|---|
| The 9 chunks of the purchase order screens | their routes are made in `purchaseOrderRoutes()` in `App.tsx`, which is never called, so the lazy imports are dropped |
| Their texts in hu, en, nl and fr | in `src/i18n/locales/purchase_orders/`, merged in `src/i18n/index.ts` only with the flag |
| The three-way match on a purchase invoice (`BillMatch`) | behind the flag in `purchases/View.tsx` |
| Menu items and tiles | `moduleActive` is false for a module not in the build, as for a company where it is off |
| The dashboard's "to do" lines of orders, approvals, bills to match and receipts, and their counter (`orderCounts`) | behind the flag in `dashboard/Todo.tsx` (the lines use the permissions, not `moduleActive`, so without the flag they would link to pages that are not there) |
| The API and schemas of purchase orders (`purchase_orders/lib`) | statically imported by the dashboard and the purchase invoice; with the flag off, `vite.config.ts` marks the files of `components/modules/purchase_orders` free of side effects, so an import whose use is behind the flag leaves them out |

A path without a page (a dead link, or a page of a module left out)
shows "This page does not exist" with a link to the start page, not an
empty screen (`NotFound` in `App.tsx`).

Left in: the paths of the breadcrumbs (`Layout.tsx`) and the menu labels
in `nav`. The full build and the tests are as before: in the full
build the menu still follows the apps of each company
(`/api/access`, `inactive_modules`), so switching company switches the
menu without a reload.

CI (Frontend job, "Build with and without purchase orders") builds with
source maps and reads the source files of every chunk, shared chunks
included. `build-size.mjs --with purchase_orders` must find the files of
`components/modules/purchase_orders` and all 38 longer texts of its
language files in the full build (so the search works);
`--without purchase_orders` must find none of them in the build with
`OBVIA_FEATURES=be`.

An earlier version of this check read only the manifest's entries: it
missed `purchase_orders/lib/api.ts` and its schemas (4.8 kB), which the
dashboard's static import kept in a shared chunk; the figures below are
after that fix. `OBVIA_FEATURES` empty counts as unset (the full build).

## Screens without foreign currencies

The same way, `currency` (the Cargo feature of `obvia-currency`, in
`full`) sets `__OBVIA_CURRENCY__`. Without it:

| Part | How it leaves the build |
|---|---|
| The screen Currencies (`/penznem/lista`) | its route is made in `currencyRoutes()` in `App.tsx`, only with the flag |
| Its texts in hu, en, nl and fr | in `src/i18n/locales/currency/`, merged in `src/i18n/index.ts` only with the flag |
| The currency and rate fields of quotes, orders, invoices and purchase invoices, and the currency block of their views | behind the flag in `sales/DocumentForm.tsx`, `sales/DocumentView.tsx`, `sales/OrderView.tsx` and `purchases/Edit.tsx`; `vite.config.ts` marks the files of `components/modules/currency` free of side effects |
| The menu item | `moduleActive` is false for `currency` |

Left in, as core: `currencies/lib/schemas.ts` (the ISO list of the core,
used by other screens), `formatMoney`, `formatRate` and `currencyName` in
`src/lib/amount.ts`, the optional currency fields of the document schemas
and the texts `nav.currencies` and the access row `currencies`. The same
CI step checks `--with currency` and `--without currency`.

## Figures

### On one runner (GitHub, ubuntu-24.04)

Run [51857991685](https://github.com/albertdh108/obvia/actions/runs/51857991685)
of 26 December 2026 (GitHub ubuntu-24.04 runner, 4 cores, Rust 1.100,
Node 24): before is `f2c12987` (main), after is `627e8785` (this change:
the settlement interface of ADR 0019 and the screens without purchase
orders). MB and kB are 10^6 and 10^3 bytes.

Server, clean release builds:

| Build | Clean build before | after | obvia_server before | after | obvia_cli before | after |
|---|---|---|---|---|---|---|
| full | 396 s | 397 s | 91.41 MB | 91.39 MB | 25.95 MB | 25.94 MB |
| core | 273 s | 275 s | 57.31 MB | 57.35 MB | 20.77 MB | 20.77 MB |
| be | 272 s | 289 s | 60.01 MB | 60.08 MB | 21.31 MB | 21.33 MB |
| purchase-orders | 294 s | 311 s | 64.87 MB | 64.93 MB | 23.73 MB | 23.74 MB |

The build times vary from run to run on these runners: an earlier run of
the same commit before (which failed later, in the workflow itself) took
486 s, 329 s, 339 s and 365 s. Compare builds within one run only.

Screens (`vite build --manifest`):

| Build | Files | All assets | JavaScript, gzip | First load, gzip | Chunks of purchase orders |
|---|---|---|---|---|---|
| before, full and be | 258 | 2,823.0 kB | 741.7 kB | 378.9 kB | 9 (33.8 kB) |
| after, full | 258 | 2,823.8 kB | 742.6 kB | 379.5 kB | 9 (33.8 kB) |
| after, without purchase orders (`OBVIA_FEATURES=be`) | 244 | 2,759.8 kB | 720.7 kB | 375.0 kB | 0 |

(The "after" screens were measured again on the development machine after
the review fix, which also added the not-found page; the build is
deterministic. The runner of the run above measured 2,823.2 kB and
2,764.1 kB before that fix.)

Images of the change (`docker image inspect`, uncompressed; ADR 0017
reported smaller figures for its images, measured on another machine, so
compare only within this table):

| Build | Server image | Image build | Screens image |
|---|---|---|---|
| full | 363.1 MB | 443 s | 120.12 MB |
| be | 327.2 MB | 325 s | 120.06 MB |

### On the development machine

25 December 2026, 24 threads with `CARGO_BUILD_JOBS=6` (so not comparable
with the figures of ADR 0017, built with 24 jobs), Rust 1.100, the commit
of this change:

| Build | Clean build | obvia_server | obvia_cli |
|---|---|---|---|
| full | 187 s | 91.5 MB | 25.9 MB |
| be | 134 s | 60.2 MB | 21.3 MB |

Screens: the figures above.

## Conclusion

| | Full | Belgian accounting (be) | Saving |
|---|---|---|---|
| Clean server build (runner, after) | 397 s | 289 s | 27 % |
| obvia_server | 91.4 MB | 60.1 MB | 34 % |
| Server image | 363.1 MB | 327.2 MB | 10 % |
| Screens, all assets | 2,824 kB | 2,760 kB | 2.3 % |
| Screens, first load gzip | 379.5 kB | 375.0 kB | 1.2 % |
| Screens image | 120.12 MB | 120.06 MB | 0.05 % |

- **The backend change costs nothing and saves nothing in size or time**:
  it moves code inside the core (the differences in size, at most 0.1 %,
  come from code moved between modules; the database tests are not in a
  release build; the times are within the noise of the runner). Its gain is the dependency
  direction (ADR 0019): `bank_statements` is out of the largest cycle.
- **The server profiles keep their gain** (as in ADR 0017): a Belgian
  accounting server is a third smaller and builds about a quarter faster
  from scratch. The core alone takes 275 of the 397 s: most of a clean
  build is the dependencies and the core, which every build needs, so
  extracting another module crate from the core would save little build
  time.
- **The screens gain little**: 64 kB of 2.8 MB (14 files), 4.5 kB gzipped
  on the first load, nothing visible in the image (the httpd base). The
  pilot is clean and small, so it stays, with its CI check; but a flag per
  module costs a define, a route function, a split language file and a
  CI check each, which outweighs a gain of this size. Do it for another
  module only if its screens and texts are much larger, or a build must
  not ship them for another reason.
- **Before another crate is extracted**, its cost is one more reduced
  build in CI (the Reduced builds job takes about 5.5 min for five
  profiles), a Cargo feature, a hook or interface for every call from the
  core, and its own measurement here. A module inside a cycle needs the
  cycle broken first (as here for the bank). Following issue #10, extract
  only for a dependency removed, a useful build profile, or a domain that
  becomes testable alone; size and build time alone do not justify it.
