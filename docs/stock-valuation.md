# Stock valuation

Point 5 of the plan, first half: the value of the stock (FIFO, average cost,
standard price), the entries it makes, landed costs, and the Stock Valuation
report. Built on 24 December 2026 (branch `assets`). The fixed assets are in
[assets.md](assets.md).

The flow and the names follow Odoo 18 Community, modules `stock_account` and
`stock_landed_costs` (LGPL-3.0). Their logic and test cases were read and
rebuilt in Rust; no code is copied or translated (`THIRD_PARTY_NOTICES.md`).
The Belgian accounts come from the country pack
(`countries/be/stock_valuation.json`).

## Screens

| Screen | Where | Path |
|---|---|---|
| Voorraadwaardering (report at a date, layers per product, CSV, PDF, closing entry) | Voorraad > Waardering; Rapporten > Waardering | `/keszletertekeles` |
| Instellingen (start date, journal, categories, products, opening stock) | from the report | `/keszletertekeles/beallitasok` |
| Bijkomende kosten (landed costs) | Voorraad > Waardering | `/beszerzesi-mellekkoltseg/lista` |
| "Voorraadbewegingen die wachten op waardering of boeking: n" | Te doen (dashboard), with stock_valuation.view | |

## Odoo and Obvia

| Odoo | Obvia |
|---|---|
| Product category: costing method Standard Price, First In First Out (FIFO), Average Cost (AVCO) | `stock_valuation_categories.cost_method`: `standard`, `fifo`, `average`; one category is the default for products without one |
| Inventory valuation: Manual, Automated | `valuation`: `periodic` (manual: no entry per movement, a closing entry from the report) and `perpetual` (automated: an entry per layer); default periodic |
| Stock Valuation Account, Stock Input Account, Stock Output Account | per category; the pack proposes 340, 6094, 6094 |
| Stock Journal "Inventory Valuation" | the journal of the settings (a miscellaneous journal) |
| `stock.valuation.layer`: quantity, unit cost, value, remaining quantity and value | `stock_valuation_layers`, one per valued movement; value-only layers (quantity 0) for a price difference, a landed cost, the correction of negative stock |
| Cost (`standard_price`) | `stock_valuation_products.cost`: set by hand for standard, computed for FIFO and AVCO |
| Internal transfer: no layer | a transfer between warehouses gets no layer |
| Return of a delivery valued at its origin move | a return on a delivery note comes back at the value it went out at |
| Negative stock: out at the last FIFO cost, corrected at the next receipt | the same (ported test `test_fifo_perpetual_1`) |
| Price difference on a vendor bill linked to a receipt | automatic for a bill linked to a purchase order: when the bill is made final, the receipt layers of the order line get the difference, the part still in stock to the layer, the part sold to the output account ([purchase-orders.md](purchase-orders.md)); for a receipt without an order an action on its layer, as before |
| Landed costs: Equal, By Quantity, By Current Cost, By Weight, By Volume; Validate; valuation adjustments | `landed_costs` with lines, receipts and adjustments; the same five split methods; Draft, Posted, Cancelled |
| Inventory > Reporting > Stock Valuation, at a date | the report: per product the sum of its layers up to the date, per warehouse, per category, and the stock accounts against the books |

A movement is valued once: a job (every 10 minutes, and right after a
stock movement) values the movements not valued yet in the order they were
made, under one lock per company; repeating it does nothing
(`stock_valuation_movements`). An incoming movement is valued at its unit
price, or the product's cost when it has none. A valued movement can no
longer be deleted.

Each movement and each entry is done in its own savepoint: one that fails
(for example a movement whose stock item is in another currency; receipts of purchase orders in another currency come converted at the order rate, `currency.md`) is stored in
`stock_valuation_failures` (or `entry_error` on the layer) and tried again
at each run; the later movements of that product wait, the other products
go on. The report and the dashboard show the failures.

A movement's day is its date in the company's time zone (the pack's
`time_zone`, Europe/Brussels for Belgium), for the layers, the report and
the opening.

## Starting

Nothing changes for a company until it sets a start date in the settings:
only movements from that date on are valued. The stock already on hand on
that day comes in through the opening stock screen (proposed per product
with the quantity on hand, the unit cost filled in by the user): one layer
per product on the start date. For automated categories the opening is
booked only when asked: usually the stock account already holds the
balance. Nothing is back-filled automatically. The opening is done once
per product: a product with an opening layer is refused.

## Entries

| Event | Automated (perpetual) | Manual (periodic) |
|---|---|---|
| Receipt | Dr stock (340), Cr input (6094) | none |
| Delivery | Dr output (6094), Cr stock (340) | none |
| Price difference | Dr/Cr stock for the part in stock, output for the part sold, against the input account | the layer only |
| Landed cost (validate) | Dr stock, Cr the account of each cost line (or the input account); the part already delivered on to output | the layers only |
| Closing at a date | not needed | one entry per stock account: report value minus book balance, against the stock variation account (kind `stock_closing`), under the valuation lock |

Stock entries carry no VAT (kind `stock_valuation`): they keep their date in
a closed VAT period and need an open fiscal year; without one the layer
waits.

The vendor bill stays on 604 as today. With 340 and 6094 on both sides,
604 + 6094 is the cost of goods sold (the usual Belgian practice of small
companies, which close with 34 / 6094 once a year).

## Deviations from Odoo

| Odoo | Obvia | Why |
|---|---|---|
| Valuation from the first movement | off until a start date; opening stock explicit | existing companies have stock and balances already |
| Value per location (FIFO per location in some versions) | value per warehouse = quantity in the warehouse x the product's average unit value | the layers are per product, as in Odoo 18; enough for the report |
| Price difference automatic when the bill is posted | automatic for bills linked to a purchase order (25 Dec 2026); a manual action, once per receipt, for receipts without an order (refused for a receipt of an order) | a receipt typed in the stock has no bill line to match |
| Landed costs on any receipt | only on FIFO and AVCO receipts | a standard price does not change (Odoo adds landed costs only to FIFO and AVCO products too) |
| Lock dates: the tax lock date blocks only entries with taxes | the VAT lock lets stock entries through (no VAT); a closed fiscal year makes the layer wait | as Odoo's tax lock |
| AVCO with negative stock: Odoo's vacuum corrects it at the next receipt | the same: the part delivered beyond the stock is valued at the average and corrected at the next receipt (`_run_fifo_vacuum`), for FIFO and AVCO; the outgoing layer keeps the part of its estimate not yet corrected (`remaining_value`), and the receipt that covers the rest corrects exactly that | two receipts of half leave nothing at quantity 0 (issue #9) |
| Changing the costing method, valuation or accounts with stock: Odoo books a revaluation and transfer | refused while the category has stock; moving a product with stock to another category is refused too | no automatic transfer entry; empty the stock or ask the accountant |
| A receipt in a foreign currency: converted at the rate of the day | refused (the movement fails and is shown); a company without a pack counts in EUR | no exchange rates in the stock module yet |
| Landed costs: positive amounts | amounts may be negative (a credit note on a cost) but not zero (`CHECK amount <> 0`), and not below the receipt's remaining value | a refund of transport is common |
| Rounding of a landed cost: each share half up, the rest on the last receipt | whole cents by the largest remainder; the stock entry is the sum of the receipt parts | no share has the other sign than the cost (issue #9); the books equal the layers to the cent |
| Reversing a valuation entry in the journal | refused: module entries are corrected in their module (`REVERSE_MODULE_ENTRY`) | keeps the layers and the books equal |
| Anglo-Saxon accounting (stock output to cost of goods sold at invoice time) | not built | the Belgian MAR books the variation on 6094 |
| Lots and serial numbers, consignment, multi-company | not built | not used |

## Tests

| What | Where |
|---|---|
| FIFO, AVCO, standard, negative stock, returns; ported Odoo cases `test_fifo_perpetual_1`, `test_fifo_perpetual_3`, `test_fifo_negative_1`, `test_average_perpetual_1` | `backend/crates/stock-valuation/src/engine.rs` |
| Landed cost split methods, the two-receipt case of Odoo's landed cost tests | `backend/crates/stock-valuation/src/landed.rs` |
| AVCO negative stock (out 5 at 10, in 5 at 12: quantity 0, value 0), out beyond the stock | `backend/crates/stock-valuation/src/engine.rs` |
| End to end on a database: start date, opening (once), receipts and deliveries, entries, price difference, landed cost, report equal to the books, closing, the reversal guard, configuration locked with stock, AVCO negative stock and a receipt in another currency, a negative landed cost | `backend/crates/stock-valuation/src/db_tests.rs` |
| Rights | `access/roles.rs` (`valuation_and_asset_rights`), `enforce_tests`, `testing/permissions.txt` |

## Open questions for the accountant

1. Accounts 340 and 6094 for stock, input and output (Obvia's choice in
   the pack). Other goods (raw materials 300/6091, finished goods 330/71)
   are set per category by hand.
2. Periodic by default, automated by choice. Is the closing entry (report
   minus books against 6094) the entry the accountant makes today?
3. The opening stock is not booked by default (the balance is assumed on
   340 already). Right for a company that starts mid-year?
4. FIFO is the default method. LIFO is not offered (allowed in Belgium,
   KB 30 January 2001 art. 43; to verify).
5. Write-downs of stock (6311/3409) are not built: entered by hand.
