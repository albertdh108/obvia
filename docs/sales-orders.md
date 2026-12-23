# Sales orders and deliveries

Built 19 Dec 2026 (branch `orders`). The flow follows the usual sales cycle
of an ERP (quote, order, delivery, invoice), with our own code and texts.

## Flow

| Step | What happens |
|---|---|
| Quote | issued as before (`O2027/00001`) |
| Confirm the quote (`Bevestigen`) | `POST /api/quotes/confirm`: a confirmed order with the quote's lines; the quote becomes accepted and links to the order. A quote with an order cannot be invoiced directly (only through the order) |
| Order made directly | `Orders > Nieuw`: a draft, editable until confirmed |
| Confirm the order | number per year `B2027/00001`, given at confirmation (gap-free counter `sales_order`); only draft orders are editable |
| Delivery note | made automatically at confirmation for the goods lines, planned on the delivery date of the order (or today when that is past), in the only active warehouse if there is one. `Levering maken` on the order makes one by hand when no draft note is open (e.g. after a draft was deleted) |
| Partial delivery | the warehouse lowers the quantities and validates; what is left goes to a new draft note (backorder) on the same planned day |
| Validate | numbers the note `L2027/00001` (year of the validation day), dates it, and lowers the stock with `inventory_movements` of type out (reference `delivery_notes`); refused without a warehouse, without stock in it or with too little available stock |
| Cancel a delivery | puts the goods back (movements of type in); refused when more is invoiced than would stay delivered; the reopened quantity goes to a draft note |
| Invoice | `Factuur maken` on the order (or on `Te factureren`) makes a draft invoice through the invoices module; each invoice line keeps `sales_order_line_id` |

Service lines and free-text lines need no delivery.

## Statuses

Stored: draft, confirmed, cancelled. Computed (list and detail, same rules
in SQL and in `sales_orders/progress.rs`):

| | Values |
|---|---|
| Order | draft, confirmed, done (everything delivered and invoiced), cancelled |
| Delivery | none (no goods), to_deliver, partial, delivered |
| Invoicing | nothing, to_invoice, partial, invoiced |
| Delivery note | draft (ready to ship), validated, cancelled |

The order list shows the three; `Te factureren` is the list filtered on
`invoice_status = to_invoice`. An order is cancelled only without validated
deliveries and invoices; its draft notes are deleted.

## Invoice policy

- Goods (a line with a product): invoiced as delivered. Services and free
  text: invoiced as ordered.
- Invoiced quantity per order line = invoice lines (draft or final) minus
  final credit-note lines linked to it (view `sales_order_line_quantities`).
  So a draft invoice already counts (nothing is invoiced twice) and a final
  credit note gives the quantity back; it can then be invoiced again.
- An amount discount is shared in proportion on a partial invoice (in cents).
- The link survives saving a draft invoice again (the screen keeps it).
  The server checks it on every save: the order line belongs to the order
  of the invoice (a new invoice has no order, so no links), the order is
  locked and a line holds at most what is still to invoice besides other
  documents; a credit note line at most what the credited invoice line
  holds. The customer of an invoice from an order does not change.
- Product lines of an order take at most 2 decimals (delivery notes count
  in hundredths), checked in the form, at quote confirmation and in the
  database.

## Agenda of the warehouse

`Voorraad > Leveringen`: the open notes by planned day, with the choices
today (or late), this week (or late), all open, and all. The planned day,
the warehouse, the notes and the quantities are edited on the draft note.
The note shows the customer, the delivery address, the lines and the
quantities, without prices; so does its PDF.

## Rights

Decision 26 in `access-control.md`: verkoper makes orders and invoices them,
sees deliveries; magazijnmedewerker works the delivery notes without seeing
orders; boekhouder everything except users.

## Stock movements

Validating a note makes `out` movements (reference `delivery_notes`),
cancelling makes `in` movements for the same stock record; without that
record the cancel is refused and nothing changes. These movements cannot
be changed or deleted on their own (only through the note). Changes lock
the order first, then the note. Rolling the migration back removes the
numbering of orders and notes but keeps the movements: the stock they
changed is real.

## Why not the reservations

`inventory_reservations` is not used for orders: the warehouse is chosen at
delivery, not at confirmation; its check `quantity_available >= 0` would
refuse to confirm an order beyond stock (no backorders); and reservations
are not linked to a document line. Validation checks the available stock
instead.

## PDFs

Order confirmation (`sales_order_view.typ`) and delivery note
(`delivery_note_view.typ`) in nl, en, fr and hu, as the quotes.

## Open points

| Point | Note |
|---|---|
| Delivery address | the customer's billing address; no separate delivery address per order or contact yet |
| Cent differences | an amount discount shared over several partial invoices can differ by a cent from the order |
| Draft credit notes | only final credit notes reduce the invoiced quantity |
| Order changes after confirmation | not possible; cancel and make a new order (only before delivery and invoicing) |
| Stock reservation at confirmation | not done (see above) |
| Agenda dates | "today" and "this week" use the date of the database server (UTC) |
| Several warehouses | without a single active warehouse the note starts without one; the warehouse chooses it |
| Two-factor for the boekhouder | advisable with his rights (decision 26); not changed |
