# VAT return and listings (Belgium)

Design of the periodic VAT return, the annual client listing and the
intra-Community listing, built as the first report definitions of the
Belgian country pack (`docs/european-standard.md`, phases A and C). Builds on
sales (`docs/invoicing.md`), purchases (`docs/purchases.md`) and the
accounting core (`docs/accounting.md`).

## Decisions (owner, 10 Dec 2026)

1. **Monthly or quarterly**, a setting per company.
2. **Settlement entry** at closing a period: 451 (VAT payable) and 411 (VAT
   recoverable) against a current account for VAT; the two accounts (VAT to
   pay, VAT to recover, typically sub-accounts 4512 and 4112) are settings,
   to be agreed with the accountant. Closing is refused while they are empty.
3. **Period lock** after closing: nothing can be posted, made final or
   imported with a date in a closed period. Mistakes are corrected in a later
   return (grids 61/62), as the law provides.
4. **Later** (see `docs/open-points.md`): co-contractor in construction
   (grids 45/87 domestic), import with ET 14000 licence (grid 57), margin
   schemes (grid 00 special regimes).
5. **Advance payment** of December (grid 91) typed in by hand on the return.
6. **XML files** for upload in Intervat by the user; no direct link yet.

## Grids as data

Every posting line that matters for VAT gets one or more grid amounts at
posting time, computed by the country pack. The return is the sum per grid
over the lines dated in the period. Grid amounts are stored, not recomputed,
so a closed return can always be reproduced.

```sql
CREATE TABLE accounting_line_vat_grids (
    line_id  uuid NOT NULL REFERENCES accounting_entry_lines (id) ON DELETE CASCADE,
    grid     varchar(4) NOT NULL,        -- '03', '54', '81', ...
    amount   numeric(15,2) NOT NULL,     -- positive as reported in the grid
    PRIMARY KEY (line_id, grid)
);
```

Immutable with the posted entry (same trigger rule as the lines). A
migration fills the table for entries posted before this section, from their
documents.

The mapping is a data file of the Belgian pack
(`backend/src/tenant/vat_return/packs/be.json`): rules keyed on document
kind (sale/purchase, invoice/credit note), tax category, rate, reverse
charge, supplier/customer country (BE / EU / non-EU), supply kind
(goods/services) and expense account class. Rules below; every rule is
checked against the official instructions of the FPS Finance ("Handleiding
periodieke btw-aangifte") and listed with its source in the "As built" part.

### Sales (invoices; credit notes in brackets)

| Line | Base grid | VAT grid |
|---|---|---|
| S 6 % / 12 % / 21 % | 01 / 02 / 03 (49) | 54 (64) |
| Z (0 %) | 00 (49) | – |
| K goods to EU business | 46, listing L (48) | – |
| K triangular (ABC) | 46, listing T (48) | – |
| AE services to EU business | 44, listing S (48) | – |
| G export, E exempt, services outside the EU | 47 (49) | – |
| O outside scope | – | – |

### Purchases (invoices; credit notes in brackets)

| Line | Base grid | VAT grids |
|---|---|---|
| any deductible purchase | 81 (account class 60), 82 (61 and other 6), 83 (class 2) (85) | 59 deductible part (63) |
| reverse charge, EU supplier, goods (account 60 or class 2) | 86 + 81/83 (84) | 55 (63 for the deducted part on the credit note), 59 |
| reverse charge, EU supplier, services (other accounts) | 88 + 82 (84) | 55, 59 |
| reverse charge, supplier outside the EU (services) | 87 + 82 (85) | 56, 59 |
| non-deductible part | base grid as above | – (cost) |

### Totals

- XX = 54 + 55 + 56 + 57 + 61 + 63; YY = 59 + 62 + 64.
- XX > YY: grid 71 = XX − YY; otherwise grid 72 = YY − XX.
- Grids 61, 62 (corrections) and 91 (December advance) are typed in on the
  return; all others are computed and read-only.

### Supply kind

Tax rates of category K and AE get `supply_kind` (`goods`, `services`,
`triangular`), shown on the tax rate form for those categories. A sales line
linked to a product counts as goods, to a service as services; a free text
line takes the kind of its tax rate.

## Returns

```sql
CREATE TABLE vat_returns (
    id               uuid PRIMARY KEY DEFAULT uuidv7(),
    period_start     date NOT NULL,
    period_end       date NOT NULL,
    status           varchar(20) NOT NULL DEFAULT 'draft'
                     CHECK (status IN ('draft', 'closed')),
    grids            jsonb NOT NULL DEFAULT '{}',   -- frozen at closing
    manual_grids     jsonb NOT NULL DEFAULT '{}',   -- 61, 62, 91
    settlement_entry_id uuid REFERENCES accounting_entries (id),
    xml              text,                           -- frozen at closing
    closed_at, closed_by_id, created_by_id, created_at, updated_at,
    UNIQUE (period_start, period_end)
);
ALTER TABLE invoicing_settings
    ADD COLUMN vat_period varchar(10) NOT NULL DEFAULT 'quarter'
        CHECK (vat_period IN ('month', 'quarter')),
    ADD COLUMN vat_settlement_payable_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN vat_settlement_recoverable_account_id uuid REFERENCES accounting_accounts (id),
    ADD COLUMN vat_locked_until date;
```

- A draft return shows the live sums; **closing** (with `{ id, updated_at }`,
  409 on mismatch) freezes grids and XML, posts the settlement entry in the
  miscellaneous journal (451 debit for its balance, 411 credit for its
  balance, rest to the payable or recoverable settings account, dated at the
  period end) and sets `vat_locked_until` to the period end, in one
  transaction.
- Periods are closed in order; the first period is the first with postings.
- **Lock**: posting an entry, making a document final, importing a bank
  statement or a Peppol document with a date on or before
  `vat_locked_until` is refused (server check and a database trigger on
  `accounting_entries`).
- **Drill-down**: per grid the lines behind it (date, document, contact,
  amount), linking to the document.
- **XML**: Intervat `VATConsignment` per the official XSD of the FPS Finance
  (to be fetched and kept with the tests); declarant from the owner profile.
  Validated against the XSD in the tests.

## Listings

- **Client listing** (annual, due by 31 March): every customer with a Belgian
  VAT number and a turnover excl. VAT of at least 250 euro in the calendar
  year (sales grids 00–03, 45, 47 minus credit notes, per customer), with its
  VAT amount. XML `ClientListingConsignment`; "nihil" when empty is not
  needed (nothing is filed then).
- **Intra-Community listing** (per period of the return): per EU customer
  VAT number and code L, T or S, the net of grids 46 (L, T) and 44 (S) minus
  credit notes 48. XML `IntraConsignment`. Corrections of earlier periods
  are out of scope (later).
- Both read from the stored grid amounts and the customer recorded on the
  entry line (`customer_id`).

## Server API

All input fields text.

| Path | Calls |
|---|---|
| `/api/vat_returns` | `list`, `get` (grids with labels, totals, manual grids, status), POST `/create` (`{ period_start }`, next open period by default), `update` (manual grids, draft only), POST `/close` (`{ id, updated_at }`), GET `/lines?id=&grid=` (drill-down), GET `/xml?id=` (file), `delete` (draft only) |
| `/api/vat_listings` | GET `/clients?year=` and `/clients_xml?year=`; GET `/intra?period_start=&period_end=` and `/intra_xml?...` |
| `/api/invoicing_settings` | `vat_period`, `vat_settlement_payable_account_id`, `vat_settlement_recoverable_account_id`; `vat_locked_until` read-only |
| `/api/taxes` | `supply_kind` for K and AE |

## Screens

- **Btw-aangiftes** (menu under accounting): list of periods with status and
  grid 71/72; "Nieuwe aangifte" for the next open period.
- **Return view**: the grids grouped as on the official form (operations,
  incoming operations, VAT due, deductible VAT, balance), each clickable to
  its lines; fields for 61, 62, 91 while draft; "XML downloaden";
  "Afsluiten" with a confirmation that names the lock date.
- **Listings**: "Klantenlisting" (year) and "Intracommunautaire opgave"
  (period) with a table and "XML downloaden".
- **Settings**: VAT period and the two settlement accounts.
- **Tax rate form**: supply kind for K and AE.
- Clear error when an action hits a locked period.

## Tests

- Mapping: one fixture per rule above (sales and purchases, invoice and
  credit note, BE/EU/non-EU, deductible percentage), checked against the
  expected grids; totals 71/72.
- Lock: posting, finalize, bank and Peppol import in a closed period refused.
- XML validated against the official XSDs.
- Back-fill migration on the existing test data gives the same grids as new
  postings.
