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
| Vendor price | choosing a product (or changing the quantity) fills the price, discount and planned date from the vendor pricelist: the price of this vendor with the largest minimum quantity reached, valid on the order date (Odoo `_select_seller`); without one, the product's cost from the stock valuation |
| Send by e-mail / Print | PDF "Request for quotation" (no prices) until confirmed, "Purchase order" (with prices) afterwards, in the order's language (nl, en, fr, hu). Sending an RFQ marks it RFQ Sent |
| Confirm order | the RFQ becomes a Purchase Order; with approval on and the total (excl. VAT) at or above the amount, a user without `purchase_orders.approve` puts it in To Approve. With the lock setting the order is Locked at once. The receipt of its goods lines is made in the only active warehouse (or the order's) |
| Approve | `purchase_orders.approve`: To Approve becomes Purchase Order (or Locked) and the receipt is made |
| Receive products | the warehouse sets the received quantities and validates; the stock goes up (`inventory_movements` in, reference `purchase_receipts`) at the order price after discount. What is not received goes to a backorder, unless "no backorder" is chosen. Numbers `R2027/00001` |
| Return | on a validated receipt: a return of what is still returnable; validating it takes the goods out (`RR2027/00001`) |
| Create bill | a draft vendor bill of what is to bill: under the policy on received quantities received minus billed, on ordered quantities ordered minus billed; each bill line keeps `purchase_order_line_id` |
| Link a bill | a bill typed in or received over Peppol: on its draft, choose a confirmed order of the same vendor and the order line of each bill line |
| Three-way match | the bill shows per line ordered, received, order price, "more billed than received" and "price outside the tolerance"; when it is made final, the price difference is booked (below) |
| Lock / Unlock | Locked (Odoo done) is a status only: confirmed lines cannot change anyway |
| Cancel / Set to draft | an order with a validated receipt or a bill that is not cancelled cannot be cancelled (as Odoo); a Locked order is unlocked first. A cancelled order can be set back to RFQ or deleted |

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
equals the report. Standard cost products and manual (periodic) valuation
get no difference (as Odoo: the difference goes to the price difference
account there, see open points). Each match is stored once
(`purchase_price_differences`), so nothing is booked twice. A bill made
before the receipt is matched when the receipt is valued.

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
handler.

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
| Credit note with a price difference (reversed bill) | no automatic price difference on credit notes | rare; the accountant books it by hand |
| Multi-currency orders and vendor prices | only the company currency | later, with foreign currency in the stock valuation (owner, 25 Dec 2026) |
| Purchase agreements (blanket orders, calls for tender) | not built | not for now (owner, 25 Dec 2026) |
| Receipts with routes (2 or 3 steps), lots and serials | one step, no lots | not in Obvia's stock |
| Returns valued at the receipt's cost | at the normal FIFO/AVCO cost out | the stock valuation values every out movement the same way; an open question for the accountant |
| Price difference account for standard cost | no difference booked for standard cost and manual valuation | open question for the accountant |
| One company per database, `purchase_method` per product | one company policy for goods, per line changeable | no product setting yet |
| Bills before receipt: no difference until the receipt | the same, matched by the job when the receipt is valued | |
| Module `purchase_stock` depends on `stock_account` | `purchase_orders` does not need `stock_valuation`; the difference is booked only when the valuation is active and started | a company without valuation can still order |

## Tests

| What | Where |
|---|---|
| Pure rules with ported Odoo cases: flow on received and ordered quantities, return after the bill, seller selection, approval, tolerance, price difference with part delivered and over two bills | `backend/crates/purchase-orders/src/engine.rs` |
| On a database: partial receipt, backorder, bill on received quantities, second receipt, the rest billed, statuses; the ordered policy without backorder; over-billing refused and the tolerance (warn and refuse); a typed bill linked later; the price difference with part of the stock sold (stock 340, cost of goods sold 6094, stock input 604 at zero); returns before and after the bill; approval and lock; vendor prices; the job skips an inactive module | `backend/crates/purchase-orders/src/db_tests.rs` |
| PDFs in four languages (RFQ without prices, order, receipt without prices) | `print.rs` |
| Receipts carry no price, cost, amount or total | `model.rs` |
| Every role against every route, the screens of aankoper, magazijnmedewerker and boekhouder, the magazijnmedewerker reaches only receipts, an inactive module answers 404 | `backend/crates/app/src/tests/enforce.rs`, `testing/permissions.txt` |
| Screens: menus, filters, buttons per status, line amounts | `frontend/src/components/modules/purchase_orders/lib/helpers.test.ts` |

## Migration

`20261227090000_purchase_orders`: new tables only, plus two nullable link
columns on `purchase_invoices` and `purchase_invoice_lines` and the widening
of `inventory_movements.unit_price` to four decimals (the order price has
four; `total_price` is recomputed, existing values unchanged). Safe on
companies with data; the down migration removes everything again and keeps
the stock movements.

## Decided (owner, 25 Dec 2026)

| Question | Decision |
|---|---|
| Rights | decision 31 approved ([access-control.md](access-control.md)) |
| Change a confirmed order (raise a quantity, add a line) | no: a confirmed order stays as it is; cancel it and make a new one |
| Purchase agreements (blanket orders, calls for tender) | not for now |
| Orders and vendor prices in another currency | later, together with foreign currency in the stock valuation |
| Price tolerance | 2 % by default, set per company in the purchase settings (warn or refuse) |

## Open points

| Point | For |
|---|---|
| A product setting for the control policy (Odoo `purchase_method` per product) | owner, when needed |
| Price difference on credit notes and for standard cost; value of a return (receipt cost or FIFO) | accountant |
