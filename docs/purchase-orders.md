# Purchase orders, receipts and three-way matching

Built 25 Dec 2026 (branch `purchase`, point 8 of the plan). The flow, the
statuses and the screen names follow Odoo 18 Purchase (`purchase`,
`purchase_stock`, `stock_account`); the rules are rebuilt in Rust in the
crate `obvia-purchase-orders`, module `purchase_orders` (ADR 0017, active
by default). Code is not translated from Odoo; the test cases are ported
(see Sources).

## Flow

| Step (Odoo name) | What happens in Obvia |
|---|---|
| Request for quotation (RFQ) | `Aankoop > Offerteaanvragen > Nieuw`: vendor, order date, expected arrival, vendor reference, payment term, lines (product or free text, quantity, unit price, discount, tax, planned date). The number `P2027/00001` is given at creation, as in Odoo (gap-free counter `purchase_order`) |
| Vendor price | choosing a product (or changing the quantity) fills the price, discount and planned date from the vendor pricelist: of the prices of this vendor valid on the order date whose minimum quantity is reached, the lowest price after discount, then the sequence (Odoo 18 `_select_seller`, its default `price_discounted` order); without one, the product's cost from the stock valuation |
| Send by e-mail / Print | PDF "Request for quotation" until confirmed (its prices are blanked before the template, so none can show), "Purchase order" (with prices) afterwards, in the order's language (nl, en, fr, hu). Sending an RFQ marks it RFQ Sent |
| Confirm order | the RFQ becomes a Purchase Order; with approval on and the total incl. VAT (Odoo `amount_total`) at or above the amount, a user without `purchase_orders.approve` puts it in To Approve. With the lock setting the order is Locked at once. The receipt of its goods lines is made in the only active warehouse (or the order's) |
| Approve | `purchase_orders.approve`: To Approve becomes Purchase Order (or Locked) and the receipt is made |
| Receive products | the warehouse sets the received quantities (at most what is ordered and not received or on another ready receipt) and validates; the stock goes up (`inventory_movements` in, reference `purchase_receipts`) at the order price after discount. What is not received goes to a backorder, unless "no backorder" is chosen. Numbers `R2027/00001` |
| Return | on a validated receipt: a return of what is still returnable; validating it takes the goods out (`RR2027/00001`) |
| Create bill | a draft vendor bill of what is to bill: under the policy on received quantities received minus billed, on ordered quantities ordered minus billed; each bill line keeps `purchase_order_line_id`. Under perpetual valuation a goods line goes to the stock input account of its product's category (Odoo); services and free text to the supplier's (or the settings') expense account. Saving the draft again keeps the links: the screen sends them back, and a client that leaves the field out keeps the stored link of the line at the same position (an explicit null unlinks the line) |
| Link a bill | a bill typed in or received over Peppol: on its draft, choose a confirmed order of the same vendor and the order line of each bill line. A draft linked to the wrong order is unlinked with "Unlink from the order" (`/purchase_orders/unlink_bill`) |
| Three-way match | the bill shows per line ordered, received, order price, "more billed than received" and "price outside the tolerance"; when it is made final, the price difference is booked (below); one that cannot be booked shows its reason here |
| Lock / Unlock | Locked (Odoo done) is a status only: confirmed lines cannot change anyway |
| Cancel / Set to draft | an order with a validated receipt or a final bill cannot be cancelled (Odoo `button_cancel`: only posted bills block). A draft bill stays linked; it cannot be made final against the cancelled order until it is unlinked (or the order confirmed again). A Locked order is unlocked first. A cancelled order can be set back to RFQ or deleted |

## Statuses

| | Values (Odoo) |
|---|---|
| Order (stored) | draft (RFQ), sent (RFQ Sent), to_approve (To Approve), purchase (Purchase Order), done (Locked), cancel (Cancelled) |
| Receipt status (computed) | none (no goods), pending (Not Received), partial, full (Fully Received) |
| Billing status (computed, Odoo `invoice_status`) | no (Nothing to Bill), to_bill (Waiting Bills), billed (Fully Billed) |
| Receipt or return | ready, done |

Billing status, as Odoo `_get_invoiced`: not confirmed: no; a line with
something to bill (or a negative quantity to bill after a return): to_bill;
else billed when the order has a bill, no otherwise. Received is the sum of
validated receipts minus validated returns; billed is draft and final bills
minus final credit notes (view `purchase_order_line_quantities`).

## Control policy

- Goods (a line with a product): the company setting, received by default
  (Odoo `purchase_method`, default "received quantities"); a line can
  differ.
- Services and free text: always billed as ordered (there is nothing to
  receive).

Over-billing is refused when a bill linked to an order is saved: the bill
line may not hold more than the policy allows (received or ordered, minus
what other bills hold); it is checked again when the bill is made final,
under the lock of the order (a return can have lowered the received
quantity since the draft was saved). A credit note of a bill linked to an
order keeps the links and is limited to the credited bill.

The price tolerance (default 2 %) compares the bill price with the order
price after discount: outside it, the match shows a warning; with
"refuse" on, the bill cannot be made final.

## Stock valuation and the price difference

The receipt's unit cost is the order price after discount, so the stock
valuation values the receipt at the order price (layer and entry stock /
stock input, as before). When a bill line linked to an order line is made
final (and every ten minutes after, for receipts valued later), the job
matches it to the receipt layers of that line, oldest first, each layer at
most for what it received less what went back and what earlier bills
covered (Odoo 18 `_apply_price_difference`):

| Part of the billed quantity | Booked |
|---|---|
| still in stock on the layer | the difference to the layer (value-only layer) and Dr/Cr stock against stock input |
| already gone out (sold) | the difference Dr/Cr stock output (cost of goods sold) against stock input |

With stock input equal to the account of the bills (604), the bill and the
receipt and the difference leave stock input at zero; the stock account
equals the report. A standard cost product gets no difference (Odoo books
it to the price difference account; here it stays on the bill's account,
see open points). Under manual (periodic) valuation the layer gets the
difference and no entry is made, as Odoo (no stock accounting there).
Each match is stored once (`purchase_price_differences`), so nothing is
booked twice. A bill made before the receipt is matched when the receipt
is valued. The two parts split the difference rounded once, in whole
cents (`allocate_cents`), so they always add up to it.

A return goes out at FIFO, so it can take an older layer than the
receipt it comes from. The split then follows this layer's own state: it
never puts more in stock than the layer holds, and the bill's total
difference is right; only which layer carries a part can differ.

A credit note of a bill linked to an order releases, when it is made
final, what it credits: the matches of the credited bill on the same
order line, newest first, are reversed for the credited quantity (the
part still in stock back off the layer, the rest back from cost of goods
sold), and the layer can be matched again. A corrected bill then gives
the layer its price: bill 10 at 12, credit it in full, bill again at 11:
the layer ends at 110. Odoo books the refund's own price difference; the
reversal gives the same layer once the corrected bill is matched and
needs no price on the credit note.

A price difference that cannot be booked (no open fiscal year, no journal
or account for the stock entries) is kept with its reason
(`purchase_price_difference_failures`): the three-way match of the bill
shows it, Te doen counts it ("Price differences not booked"), and the job
tries again every ten minutes; it is logged once, when it first fails. A
bill line that can match no more (no receipt of its order line is ready
and every validated one is valued) is left out of the job
(`purchase_price_match_closed`) until a receipt of that order line is
validated or a credit note releases a layer.

The manual price difference of the stock valuation stays for receipts
without an order; it refuses a receipt that comes from an order.

## Payments

Bills made from an order are ordinary purchase invoices: they go into the
payables, the SEPA batch payments and the bank matching unchanged.

## Rights (decision 31, approved by the owner, 25 Dec 2026)

Two permission modules: `purchase_orders` (orders, vendor prices,
settings) and `receipts` (receipts and returns, no prices). See the table
in [access-control.md](access-control.md). Bills from orders are
`purchase_invoices` rights with `purchase_orders.view` checked in the
handler (also for `/purchase_orders/match`, which runs in the company's
language like the job). The purchase settings need administer; changing
the approval of orders in them (on or off, or the amount) also needs
`purchase_orders.approve`: only the financieel directeur and the
bedrijfsbeheerder (part of decision 31, approved by the owner, 25 Dec
2026). The screen greys these two fields out for the others.

## Screens

| App | Menu | Page |
|---|---|---|
| Aankoop | Offerteaanvragen | RFQs (draft, sent, to approve), New |
| Aankoop | Inkooporders | confirmed and locked orders |
| Aankoop | Te factureren | orders Waiting Bills, with Create bill |
| Aankoop | Leveranciers | (the contacts) |
| Aankoop | Configuratie | Producten (shortcut), Leveranciersprijzen, Aankoopinstellingen |
| Voorraad | Ontvangsten | the agenda of receipts and returns (today, week, open, all) |
| Aankoopfactuur | Driewegcontrole | the match and the link to an order |
| Te doen | | orders to approve, orders waiting bills, receipts ready for today |

## Sources

| Source | Licence | Used for |
|---|---|---|
| Odoo 18 Community `purchase` (`purchase_order.py`, `purchase_order_line.py`, `product.supplierinfo`, `tests/test_purchase_order.py`, `test_purchase_invoice.py`, `test_purchase_order_report.py`) | LGPL-3.0 | states and buttons, `_approval_allowed`, `invoice_status`, `qty_to_invoice`, `_select_seller`; ported cases in `engine.rs` and `db_tests.rs` |
| Odoo 18 Community `purchase_stock` (`purchase_order_line.py`, `stock_move.py`, `account_move_line.py` `_apply_price_difference`, `tests/test_stockvaluation.py`, `test_purchase_order_process.py`) | LGPL-3.0 | receipts and backorders, received quantity, the price difference split between stock and cost of goods sold |
| Odoo 18 Community `stock_account` | LGPL-3.0 | valuation of the receipt at the order price |
| OCA `purchase-workflow` | AGPL-3.0 | consulted for the approval and the vendor reference; no code and no tests taken (the price tolerance is Obvia's own) |

No Odoo Enterprise code is used, and no code is translated: the rules are written anew and the Odoo test cases are ported as cases (same quantities and expected outcomes). Credits in `THIRD_PARTY_NOTICES.md`.

## Deviations from Odoo

| Odoo | Obvia | Why |
|---|---|---|
| Confirmed order lines can be changed (quantities raised, lines added) | lines change only while RFQ; cancel and copy instead | simpler links with receipts and bills; decided by the owner, 25 Dec 2026 |
| Print marks the RFQ sent | only sending does | printing is not sending |
| Over-billing on the received policy is allowed (the bill shows a warning) | refused when the bill is saved and when made final | as our sales orders; the owner asked to warn or block |
| No price tolerance in Community (Enterprise/OCA) | tolerance setting per company, 2 % by default, warn or refuse | asked by the owner; default decided 25 Dec 2026 |
| A refund books its own price difference against the layer | a final credit note reverses the difference of what it releases; the corrected bill books its own | the same layer in the end, and the credit note needs no price of its own |
| Multi-currency orders and vendor prices | only the company currency | later, with foreign currency in the stock valuation (owner, 25 Dec 2026) |
| Purchase agreements (blanket orders, calls for tender) | not built | not for now (owner, 25 Dec 2026) |
| Receipts with routes (2 or 3 steps), lots and serials | one step, no lots | not in Obvia's stock |
| Receiving more than ordered is allowed (with a warning) | a receipt holds at most what is ordered, not received and not on another ready receipt | a new order for the rest |
| Returns valued at the receipt's cost | at the normal FIFO/AVCO cost out | the stock valuation values every out movement the same way; an open question for the accountant |
| Price difference account for standard cost | no difference booked for standard cost (manual valuation: on the layer, no entry, as Odoo) | open question for the accountant |
| One company per database, `purchase_method` per product | one company policy for goods, per line changeable | no product setting yet |
| Bills before receipt: no difference until the receipt | the same, matched by the job when the receipt is valued | |
| Module `purchase_stock` depends on `stock_account` | `purchase_orders` does not need `stock_valuation`; the difference is booked only when the valuation is active and started | a company without valuation can still order |

## Tests

| What | Where |
|---|---|
| Pure rules with ported Odoo cases: flow on received and ordered quantities, return after the bill, seller selection, approval, tolerance, price difference with part delivered and over two bills | `backend/crates/purchase-orders/src/engine.rs` |
| On a database: partial receipt, backorder, bill on received quantities, second receipt, the rest billed, statuses; the ordered policy without backorder; over-billing refused and the tolerance (warn and refuse); a typed bill linked later; the price difference with part of the stock sold (stock 340, cost of goods sold 6094, stock input 604 at zero); returns before and after the bill; approval (with VAT) and lock; vendor prices; the job skips an inactive module; saving a bill of an order again keeps its links (older client, screen, explicit null); a full credit note and a corrected bill (the layer ends at the new price); a price difference that cannot be booked is shown, counted and retried; goods on a bill go to the stock input account; cancel with a draft bill and unlink it | `backend/crates/purchase-orders/src/db_tests.rs` |
| PDFs in four languages (RFQ without prices, order, receipt without prices); the RFQ data carries no prices | `print.rs` |
| Who may change the approval in the settings | `backend/crates/purchase-orders/src/repository.rs`, `backend/crates/app/src/tests/enforce.rs` |
| Receipts carry no price, cost, amount or total | `model.rs` |
| Every role against every route, the screens of aankoper, magazijnmedewerker and boekhouder, the magazijnmedewerker reaches only receipts, an inactive module answers 404 | `backend/crates/app/src/tests/enforce.rs`, `testing/permissions.txt` |
| Screens: menus, filters, buttons per status, line amounts | `frontend/src/components/modules/purchase_orders/lib/helpers.test.ts` |

## Migration

`20261227090000_purchase_orders`: new tables only, plus two nullable link
columns on `purchase_invoices` and `purchase_invoice_lines` and the widening
of `inventory_movements.unit_price` to four decimals (the order price has
four; `total_price` is recomputed, existing values unchanged). The new
tables include `purchase_price_differences` (with `reverses_id` for what a
credit note releases), `purchase_price_difference_failures` and
`purchase_price_match_closed`. Safe on
companies with data; the down migration removes everything again and keeps
the stock movements.

## Decided (owner, 25 Dec 2026)

| Question | Decision |
|---|---|
| Rights | decision 31 approved ([access-control.md](access-control.md)), with the approval in the purchase settings only for the financieel directeur and the bedrijfsbeheerder |
| Change a confirmed order (raise a quantity, add a line) | no: a confirmed order stays as it is; cancel it and make a new one |
| Purchase agreements (blanket orders, calls for tender) | not for now |
| Orders and vendor prices in another currency | built 26 Dec 2026 (`currency.md`): vendor prices per currency, the rate fixed at the confirmation, receipts valued in company currency |
| Price tolerance | 2 % by default, set per company in the purchase settings (warn or refuse) |

## Open points

| Point | For |
|---|---|
| A product setting for the control policy (Odoo `purchase_method` per product) | owner, when needed |
| Price difference for standard cost (now left on the bill's account); value of a return (receipt cost or FIFO); the reversal by a credit note instead of the refund's own difference | accountant |
