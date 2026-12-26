# Accounting integrity

What Obvia guarantees about amounts, the books and the data the law keeps,
and where each guarantee is tested. Built 26 December 2026 (point 12 of the
production plan, P0). Related: `accounting.md` (the rules), `security.md`
("Accounting integrity", "Rotating secrets"), `ci.md` (where the tests run),
decision 35 in `country-pack.md` (retention, approved by the owner, 26 Dec 2026).

## Exact amounts

| Layer | How | Checked by |
|---|---|---|
| Server | `bigdecimal::BigDecimal` everywhere (also the upstream value objects: quantity, rate, prices, repair limit; `common/types/decimal.rs`); input refuses exponents, `inf`, `NaN` and spaces | `parse_decimal_is_exact_and_strict`; the value-object tests |
| Source | no `f64`/`f32` in the server outside a short list with a reason (HTTP q-values, retry seconds, Excel date serials); the check skips test files (names ending in `tests.rs`, files under a `tests/` directory), not test modules inside other files | `common::utils::tests::no_binary_floats_for_amounts`, `the_float_check_sees_every_form` |
| JSON | `serde_json` with `arbitrary_precision`, explicit in `backend/Cargo.toml`; the Belcotax writer refuses the file when an amount does not read back with the same digits (it wrote 0 before) | `fiches_28150::rules::tests::amounts_are_written_exactly`; the golden files |
| Odoo import | amounts read from the JSON text and summed as decimals, rounded half up to cents; a number Obvia cannot read (unreadable or too large) stops the import with an error instead of counting as 0 | `migration::odoo::fetch::tests::numbers_are_exact` |
| Screens | decimal strings (`frontend/src/lib/decimal.ts`), no `parseFloat`; the wire format is unchanged (amounts as text). Both `1.234,56` and `1,234.56` are read (the last separator is the decimal one, the other must group by three); anything else is sent as typed, so the server refuses it with a field error instead of the value being cleared (`useNumberInput().getApiValue`) | `decimal.test.ts` (with a scan of `src/` for `parseFloat`), `use_number_input.test.ts` |
| API v1 | unchanged | "API v1 against the baseline" in CI |

The library is `bigdecimal` (0.4), not `rust_decimal`: it was already the
type of every fork module and of the `numeric` columns through sqlx.

## Invariants

Property tests run 256 to 512 random cases in CI; more with
`PROPTEST_CASES=4000`.

| Invariant | Where it holds | Tested by |
|---|---|---|
| A posted entry is balanced (at least two lines, debit = credit) | trigger `accounting_entries_guard` | `accounting_proptests::only_balanced_entries_are_postable`, `a_sales_entry_is_balanced`, `a_purchase_entry_is_balanced`; `testing/sql/accounting_triggers.sql` |
| VAT totals: total = net + VAT, net = the sum of the lines, VAT per rate on its base, independent of the line order | `sales::calc` | `accounting_proptests::document_totals_add_up`, `document_totals_do_not_depend_on_the_line_order` |
| Rounding to cents is half away from zero and idempotent | `sales::calc::cents` | `accounting_proptests::cents_rounds_half_away_from_zero_and_is_idempotent` |
| `allocate_cents` keeps every cent and the sign; each share within a cent of its exact part | `common::utils::allocate_cents` | `allocate_proptests::allocations_keep_the_total_and_its_sign` |
| An invoice and its full credit note net to zero per account and customer (sales and purchases) | the entry builders | `accounting_proptests::an_invoice_and_its_credit_note_net_to_zero` |
| FIFO conserves quantity and value through receipts, deliveries and returns | `stock-valuation` engine | `proptests::fifo_layers_sum_to_the_stock_value`, `fifo_returns_conserve_quantity_and_value` (the engine is real; the unit cost of a return is a model of the SQL `repository::return_cost`, which `db_tests::fifo_price_difference_return_negative_stock_and_the_report` tests on the database), `the_stock_value_is_the_booked_movements` |
| Landed-cost shares keep the cost and its sign | `stock-valuation` | `proptests::landed_cost_shares_keep_the_cost_and_its_sign` |
| A depreciation board sums to the depreciable base, never negative | `assets` | `proptests::a_new_board_sums_to_the_depreciable_base`, `a_board_from_a_residual_sums_to_it` |
| The allocation of the result and the opening entry of the next year balance | `year_end::rules` | `year_end::rules::tests::the_allocation_and_the_opening_entry_balance` |
| Bank matches never exceed the open amount of a document; open = total - allocated | `bank_statements::repository` (document locked before the check) | `settlement::db_tests::random_allocations_never_exceed_an_invoice` (database, `PROPTEST_CASES` steps), `concurrent_allocations_never_exceed_the_open_amount` |
| Posted entries, closed years, final documents and audit rows never change or go | row triggers; `TRUNCATE` refused (`20270101090000_retention`) | `retention::db_tests::a_posted_year_keeps_the_company_and_its_tables`; `testing/sql/*.sql` |

## Concurrency

Database tests (`backend/testing/db_tests.sh`) with two or more writers at
once on one company database.

| Situation | Guarantee | How | Test |
|---|---|---|---|
| Entries posted at once in one journal | numbers 1..n, unique, no gaps | journal row `FOR UPDATE` before the highest number is read; `UNIQUE (journal_id, fiscal_year_id, number)` | `settlement::db_tests::concurrent_postings_number_without_gaps` |
| The same invoice finalized twice at once; many invoices at once | one final invoice, one entry; invoice and entry numbers gap-free | invoice row `FOR UPDATE`, then the journal | `settlement::db_tests::concurrent_finalizing_numbers_without_gaps` |
| Two bank lines matched to one invoice at once | one is refused (`ExceedsOpen`) | document locked before the open amount is read | `settlement::db_tests::concurrent_allocations_never_exceed_the_open_amount` |
| Deliveries of one product at once, two valuation runs at once | no deadlock, FIFO kept, one layer per movement | inventory row locked first (`20270101100000_inventory_lock_first`); the valuation run takes an advisory transaction lock | `stock-valuation::db_tests::concurrent_deliveries_and_runs_keep_fifo`; `inventory_db_tests::concurrent_*` |
| Two delivery notes or two purchase receipts with the same products in another order (A, B and B, A) validated at once | no deadlock | the stock rows of the document are locked sorted by id before the lines are booked | `sales_orders::tests::notes_of_the_same_products_in_another_order_do_not_deadlock`; `purchase-orders::db_tests::receipts_of_the_same_products_in_another_order_do_not_deadlock` |
| A VAT return closes while an entry in its period is posted | the posting waits, then is refused (OBV01); no deadlock | every path that posts reads the lock date `FOR SHARE` before any other lock: manual post and reversal, generated entries of every kind (`post_generated_entry`), the year-end close and the opening balances (`post_kind_entry`), bank statement post, import, allocate and unallocate, payment reconcile | `vat_returns::tests::posting_while_a_vat_return_closes_waits_and_is_refused` |
| A year-end close while a VAT return closes (both book in the miscellaneous journal) | the year-end close waits, then closes; no deadlock | idem | `year_end::tests::year_end_waits_for_a_closing_vat_return` |
| Two server processes run the same job | one runner per job and company | `common::job_lock`: a session advisory lock in the company database, held on one dedicated connection per database outside the pool (a held lock takes no pool connection, also not during the HTTP calls of Peppol) | `job_lock::db_tests::one_runner_per_job_and_company`, `concurrent_runners_never_overlap`, `held_locks_leave_the_pool_to_the_work` (6 held locks, a pool of 3, a user query still answers); `integrations::webhook_db_tests::two_job_runners_send_every_delivery_once` |

Jobs under the lock: Peppol polling, follow-up, stock valuation, assets,
purchase orders, data import clean-up, data export clean-up, webhook
delivery, VAT grid back-fill. Files the jobs write (`export_dir`,
`upload_dir`) must be on a volume all processes share.

## Retention

The periods are data of the country pack (`countries/<cc>/retention.json`,
`CountryPack::retention`, checked by the conformance kit); the core
(`backend/src/retention/`) applies them. Decision 35 in `country-pack.md`
(approved by the owner, 26 Dec 2026; the accountant still to confirm the
Belgian change from 7 to 10 years and the Hungarian start).

| Country | Books (from 1 January after the fiscal year) | Documents (from 1 January after the document date) | Source |
|---|---|---|---|
| BE | 10 years | 10 years | WIB 92 art. 315 and WBTW art. 60 §3, both as changed by the law of 20 November 2022 (B.S. 30/11/2022); the WER (art. III.86, III.88) asks 7 years. IBR technical note "Bewaartermijn van archieven" |
| HU | 8 years | 8 years | 2000. évi C. törvény (Szt.) 169. § (1) and (2); the start to verify |
| other | the longest period of the packs in the build | idem | decision 35 |

| What | Kept how |
|---|---|
| A company | the delete is refused (409, `retained_until`) until the period of its last fiscal year with a posted entry and its last final invoice, credit note or purchase invoice has ended; audit rows alone do not keep it. Every path that deletes a company (today the company screen; the instance-admin delete when it comes, R7) goes through `TenantsService::delete` |
| Posted entries and lines, closed fiscal years, final invoices and purchase invoices with lines and attachments, closed VAT returns | never deleted or changed (row triggers since the first migrations); `TRUNCATE` refused while such rows exist |
| Audit rows (`access_audit`, `instance_audit`, `payment_events`, `followup_events`) | append-only, `TRUNCATE` refused |

A company whose database cannot be reached is not deleted (the period
cannot be checked). When its database no longer exists at all, the
instance admin deletes it with `obvia_cli access delete-company-without-database
--tenant <id>`: it refuses when the database still exists (reachable or
not) and for a self-hosted company, and writes the audit row
`company_deleted_no_database` (main migration
`20270101110000_company_deleted_no_database`). Tested by
`retention::db_tests::a_company_without_database_can_be_deleted_by_the_cli`.

## Secrets in the company databases

`obvia_cli secrets rotate` reseals every column a crate registers
(`common::secrets::register_sealed_column`): the webhook secrets
(`integrations`) and the Odoo API keys (`migration`). Tested by
`app::tests::secrets::rotate_reseals_webhook_secrets_and_odoo_keys` and
`the_crates_register_their_sealed_columns`.

## Module choices

Everything here is a core invariant, so it is in the core crate and not
behind a feature: the decimal types, the job lock, the sealed-column
registry and the retention policy. The country values come from the packs.
Each crate registers its own sealed columns in its `register_hooks` and
runs its jobs under the core job lock; no crate depends on another for it
(ADR 0019).

## Bugs found and fixed (26 Dec 2026)

| Bug | Fix |
|---|---|
| `NaN` accepted as a price, default price, task price or quantity, and stored (the check `>= 0` passes `NaN`); exponents and `inf` accepted | decimal value objects, strict parsing |
| The Belcotax writer wrote 0 for an amount it could not write | the file is refused |
| Odoo import amounts summed as `f64` (a cent off; 2.675 written as 2.67) | decimals |
| Screens: a stock movement total of `0,30000000000000004`; long numbers lost digits | decimal strings |
| Two server processes delivered every webhook twice | job lock |
| Two stock movements of one product at once deadlocked (one aborted) | inventory row locked first |
| A manual posting or reversal in the journal of a VAT settlement while the return closed deadlocked | lock date read first |
| Two delivery notes or purchase receipts with the same products in another order could deadlock | stock rows locked sorted by id |
| The stock, reservation, service and task screens cleared a number they could not read (e.g. `1.234,56`) and saved it empty | both separators read; an unreadable value is refused with a field error |
| The Odoo import counted a number it could not read as 0 | refused with an error |
| Each job run opened a database connection for its lock and held a pool connection for the whole job (pool of 3 by default) | one dedicated lock connection per database |
