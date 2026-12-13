# VAT return and listings (Belgium)

Design of the periodic VAT return, the annual client listing and the
intra-Community listing, built as the first report definitions of the
Belgian country pack (`docs/european-standard.md`, phases A and C). Builds on
sales (`docs/invoicing.md`), purchases (`docs/purchases.md`) and the
accounting core (`docs/accounting.md`).

## Decisions (owner, 10 Dec 2026)

1. **Monthly or quarterly**, a setting per company.
2. **Settlement entry** at closing a period: 451 (VAT payable) and 411 (VAT
   recoverable) against a current account for VAT. The two accounts are
   settings; their default is 4512 "Te betalen btw: rekening-courant btw" and
   4112 "Terug te vorderen btw: rekening-courant btw", as in Belgian practice
   (Odoo Community l10n_be as functional reference). Both are in the MAR
   template and are added to existing companies whose chart has 411 and 451.
   They can be changed; closing is refused while they are empty.
3. **Period lock** after closing: nothing can be posted, made final or
   imported with a date in a closed period. Mistakes are corrected in a later
   return (grids 61/62), as the law provides. Exception (owner, 11 Dec 2026):
   a purchase invoice or credit note received late, dated in a closed
   period, keeps its date but is booked on the first open day, so it counts
   in the next return (the right to deduct arises on receipt, KB nr. 3
   art. 3). Sales documents stay refused.
4. **Later** (see `docs/open-points.md`): co-contractor in construction
   (grids 45/87 domestic), import with ET 14000 licence (grid 57), margin
   schemes (grid 00 special regimes).
5. **Advance payment** of December (grid 91): abolished (law of 2 April
   2021; FPS Finance, Intervat archive, notice of 11 January 2022). Not a
   grid of the returns from October 2021 (the pack version
   `vat_return_grids.json`); the returns before keep it
   (`vat_return_grids_2010.json`), so a stored amount stays visible.
6. **XML files** for upload in Intervat by the user; no direct link yet.

## Grids as data

Every posting line that matters for VAT gets one or more grid amounts at
posting time, computed by the country pack. The return is the sum per grid
over the lines dated in the period. Grid amounts are stored, not recomputed,
so a closed return can always be reproduced.

```sql
CREATE TABLE accounting_line_vat_grids (
    line_id  uuid NOT NULL REFERENCES accounting_entry_lines (id) ON DELETE CASCADE,
    grid     varchar(4) NOT NULL,        -- '03', '54', '81', ... ('1a' in NL)
    amount   numeric(15,2) NOT NULL,     -- signed: negative lowers the grid
    PRIMARY KEY (line_id, grid)
);
```

### Credit notes and signs

A pack says in `credit_notes` how a credit note shows on the return:

| Value | Credit note | Pack |
|---|---|---|
| `own_grids` (default) | in grids of its own (`credit_base`, `credit_vat`, `credit_grid`, `credit_deductible_vat`), positive | Belgium: 49, 64, 85, 63, 48, 84 |
| `negative` | in the grids of an invoice, negative; the `credit_*` fields are not used | the Netherlands: a credit note lowers the same rubriek |

A cost account without a matching `cost_grids` prefix is not reported (the
Belgian rules end with the prefix `""`, grid 82). The grid code is one or two
digits and up to two letters (migration `20261217090000_vat_grid_codes`).
The Belgian pack keeps `own_grids`; its output does not change.

The pack is checked when it is read (`Pack::validate`): with `own_grids`
the purchase and reverse-charge `credit_*` grids are required, with
`negative` every `credit_*` field is refused.

The form grid of a stored code comes from the pack (`Pack::form_grid`):
`form.form_grids` maps a code where it differs; with `form.listing_suffix`
(Belgium) a code of two digits and one capital drops the letter (`46L` in
46); otherwise the code is the form grid. The totals, the drill-down and
the listings use it. `filing: "intervat"` (Belgium) allows the Intervat XML
of the return and the listings; other packs get no file, and a grid code
that is not a number is refused in the XML.

A pack without a filing (`filing: "none"`, the Netherlands) closes its
return without a file: the settlement entry and the period lock as for
Belgium, `vat_returns.xml` stays empty (migration
`20261219090000_vat_return_without_file`) and the XML call refuses. The
listing fields of `form` are optional (empty for a pack without listings).
Other `form` fields for packs other than Belgium:

| Field | What |
|---|---|
| `layout` | the form in its order: parts with a title and lines (code, label per language, the form grids of the turnover and VAT columns, or `computed`: `due`, `deductible`, `balance`); the screen and the PDF (`GET /api/vat_returns/pdf?id=`) follow it. Empty for Belgium, whose screen is its own |
| `whole_euros` | the form takes whole euros: the view adds `whole_euros` (every form grid rounded, VAT due down, deductible VAT up, a turnover to the nearest euro; due, deductible and balance from the rounded amounts). The stored amounts and the settlement stay in cents |
| `not_booked` | manual grids the settlement entry does not book, left out of the return balance compared with the books (Belgium: 61, 62) |
| `intra_quarter_limit` | the quarterly amount of goods (codes L and T of `intra_listing`) above which the intra-Community listing is monthly (the Netherlands, 50000.00: Wet OB 1968 art. 37a lid 3); empty: the period is not checked. The Dutch ICP listing reads `intra_listing` like the Belgian one (see `docs/country-nl.md`, ICP-opgaaf) |

Manual grids of such a pack come in `grids` (`{"1d_btw": "10.25"}`) next to
the Belgian `grid_61`, `grid_62`, `grid_91`; only the pack's `form.manual`
codes are taken. A form grid code is letters, digits and `_` (at most 16).

Immutable with the posted entry (same trigger rule as the lines). A
migration fills the table for entries posted before this section, from their
documents.

The mapping is a data file of the Belgian pack
(`countries/be/vat_return_grids.json`): rules keyed on document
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
- Grids 61 and 62 (corrections) are typed in on the return; all others are
  computed and read-only. Grid 91 is no longer taken (see above); saving
  61 and 62 keeps a grid 91 stored earlier (merged, not replaced).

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
    manual_grids     jsonb NOT NULL DEFAULT '{}',   -- 61, 62 (91 before October 2021)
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
  VAT number and a turnover excl. VAT of more than 250 euro in the calendar
  year (sales grids 00–03, 45, 47 minus credit notes, per customer), with its
  VAT amount. XML `ClientListingConsignment`; "nihil" when empty is not
  needed (nothing is filed then).
  - Which numbers are Belgian (`vat_listings::repository::belgian_number`):
    with a country prefix, only BE. Without one, the address country
    decides: BE is Belgian; no address country is Belgian only when the
    number looks Belgian (10 digits, or 9 of an old number), otherwise the
    customer is shown as a warning "country unknown"; a foreign address with
    a number that looks Belgian is shown as a warning "looks Belgian,
    foreign address". Warnings (`warning`) are not in the total nor in the
    XML and do not block it.
  - A Belgian number is read with `countries::be::kbo::from_vat_number` (an old 9-digit
    number gets its leading 0) and must pass the check number (97 − the
    first eight digits modulo 97, `kbo::valid`). One that does not is not
    left out: the customer is listed apart with `invalid`, its turnover and
    VAT, the screen shows it, and the XML is refused naming the customer
    and the number until it is corrected (issue #6). Numbers of other
    countries and parties without a number stay off the listing.
  - The declarant's own number is checked the same way
    (`xml::be_vat_digits`).
- **Intra-Community listing** (per period of the return): per EU customer
  VAT number and code L, T or S, the net of grids 46 (L, T) and 44 (S) minus
  credit notes 48. XML `IntraConsignment`. Corrections of earlier periods
  are out of scope (later).
  - The number is never cut or changed (only GR is written EL). Before the
    XML each one is checked (`vat_listings::repository::intra_number`): the
    prefix a member state other than Belgium on the first day of the period
    (EL, and XI for Northern Ireland, as the XSD `MSCountryCodeExclBE`), the
    format of that state (`countries::eu::vat_number_format_ok`), at most 12
    characters after the prefix (XSD); XI (Northern Ireland, EU VAT rules
    for goods only, `goods_only` in `countries/eu/member_states.json`) is
    refused for code S. A number that fails, or a missing one, refuses the
    XML with a message per customer (name and number), one per line; the
    rows carry the reason (`problem`) so the screen shows them before the
    download.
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
  its lines; fields for 61 and 62 while draft (grid 91 shown read-only on
  any return that has an amount stored in it, with the note that it is
  abolished since December 2021 and does not count); "XML downloaden";
  "Afsluiten" with a confirmation that names the lock date.
- **Listings**: "Klantenlisting" (year) and "Intracommunautaire opgave"
  (period) with a table and "XML downloaden"; on the client listing the
  customers with an invalid Belgian number are shown apart (not in the
  total) and the download is off until they are corrected; customers whose
  country is in doubt are listed as warnings without blocking. On the
  intra-Community listing the rows that cannot be filed are shown apart
  with their reason and the download is off.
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

## As built (10 Dec 2026, review fixes 11 Dec 2026)

### Official sources

| Source | Used for |
|---|---|
| FPS Finance, "Toelichting bij het invullen van de periodieke btw-aangiften" (form 625, https://financien.belgium.be/sites/default/files/downloads/165-625-richtlijnen-2019.pdf, linked from https://financien.belgium.be/nl/ondernemingen/btw/aangifte/periodieke-aangifte) | every grid rule below (Kader II-VII) |
| FPS Finance, "Richtlijnen jaarlijkse listing klanten" 2025 (form 725, .../165-725-richtlijnen-2026.pdf) | client listing; footnote 11: a credit note of an operation of an earlier year is always listed, also below 250 euro or negative |
| FPS Finance, "Richtlijnen intracommunautaire opgave" (form 723, .../165-723-richtlijnen-intracommunautaire-opgave-2024.pdf) | intra-Community listing |
| Intervat technical documentation (https://financien.belgium.be/nl/E-services/Intervat/technische-documentatie): NewTVA-in_v0_9 (version 2023-12-31, current), NewLK-in_v0_9, NewICO-in_v0_9, IntervatInputCommon_v0_9 (2024-07-03), IntervatIsoTypes_v0_9 (2024-08-06), commontypes_v1, isotypes_v1 | the three XML files |
| Odoo Community 18 `l10n_be/data/template/account.tax-be.csv` (LGPL), functional reference only, no code taken | cross-check of credit-note grids |

The XSDs carry no licence that allows redistribution, so they are not in
git; `backend/testing/xsd/README.md` says how to fetch them and run the
validation (`OBVIA_INTERVAT_XSD_DIR`, JDK validator `XsdValidate.java` or
xmllint). With them present the three files validate; a return closed on a
scratch database validated too.

### Rules per grid (pack `countries/be/vat_return_grids.json`)

| Rule | Grids | Source (form 625 unless stated) |
|---|---|---|
| Sales S 6 / 12 / 21 % | 01 / 02 / 03, VAT 54; credit note 49, VAT 64 | Kader II B; IV A (54); G (49); V C (64) |
| Sales Z (0 %) | 00; credit note 49 | Kader II A |
| Sales E (exempt, art. 44) | **00**; credit note 49 | Kader II A: art. 44 exemptions without deduction go to 00, not 47 |
| Sales E with supply kind `exempt_other` (art. 39-42, 44bis, with right to deduct) | 47; credit note 49 | Kader II F |
| Sales K goods / triangular | 46 (code L / T); credit note 48 | Kader II E, G; form 723 |
| Sales AE to an EU customer | 44 (code S), goods 46 L; credit note 48 | Kader II C, G |
| Sales AE to a Belgian customer (co-contractor) | 45; credit note 49 | Kader II D |
| Sales AE outside the EU, G export | 47; credit note 49 | Kader II F |
| Sales O | none | outside the scope |
| Purchases, cost per expense account | 81 (60), 83 (class 2), 82 (rest), **including the non-deductible VAT** | Kader III A: "aftrekbare btw niet inbegrepen" |
| Deductible VAT | 59; on a credit note 63 | Kader V A; IV D |
| Purchase credit note | **85 only** (net plus non-deductible VAT); 81-83 not lowered | Kader III B (85: "de andere ontvangen creditnota's") |
| Reverse charge, EU supplier, goods / services | 86 / 88 (plus 81-83), VAT due 55 | Kader III C, E; IV A |
| Reverse charge, other supplier | 87, VAT due 56 | Kader III D; IV A |
| Reverse-charge credit note | 84 for those of 86/88, 85 for those of 87; 81-83 and 86-88 not lowered; VAT: due part 64, deducted part 63 | Kader III B (84: "met betrekking tot de handelingen ingeschreven in de roosters [86] en [88]"); IV D; V C (see open questions) |
| XX, YY, 71/72 | XX = 54+55+56+57+61+63, YY = 59+62+64; 71 = XX-YY or 72 = YY-XX; 71 = 0.00 when nothing | Kader IV-VI |
| Goods or services (purchases) | tax supply kind; else K = goods; else account 60 or class 2 = goods | design |

### Deviations from the design above

- **E goes to grid 00**, not 47 (form 625 Kader II A / F).
- **Grid amounts** are stored on the document's contact line
  (receivable/payable, which carries the customer), with the listing code
  in the grid (46L, 46T, 48L, 48T, 48S); the return sums by the first two
  digits. Since the review (11 Dec) credit notes received go only to 85/84
  with their VAT in 63 (Kader III B): the earlier version lowered 81-83 and
  86-88 (reading the III A heading as netting), which could make a grid
  negative and the XML impossible. Grids stored under the old rule are
  recomputed once at the next start (open periods only; closed returns
  keep their frozen grids).
- **Non-deductible VAT** is reported in the base grid (81/82/83), as the
  form says, not left out.
- **Grid 91** is abolished (December advance; law of 2 April 2021): not a
  grid of the returns from October 2021 and not taken any more; a stored
  amount is kept and shown read-only on any return, never counted. It was never in the current XSD
  (NewTVA-in_v0_9 of 2023-12-31) nor written to the XML (issue #6).
- **Client listing threshold**: more than 250 euro (form 725: "meer dan
  250,00 euro"), not "at least".
- **Triangular** (`supply_kind = triangular`) only for category K.
- **Lock and race**: the lock date is read with a share lock on the
  settings row (`lock.rs`, the two triggers of migration 20261211090000),
  and closing updates that row: a posting and a closing wait for each
  other. Postings in a closed period are refused by the database (SQLSTATE
  OBV01, translated message).
- **Bank statements**: a statement with a movement in a closed period is
  refused, checked per statement after the duplicate and order checks (a
  statement imported before is reported as a duplicate).
- **Late purchases**: dated in a closed period, booked on the day after
  `vat_locked_until` (`booking_date` on the purchase view, "Geboekt op"),
  in the fiscal year of that day; refused with its own message when that
  year does not exist or is closed. Purchase documents are numbered in
  booking order and in the booking year. Peppol documents dated in a closed
  period are imported as drafts like any other.
- **Entries without grids**: table `accounting_entry_vat_done` marks the
  sales and purchase entries whose grids are computed (also when they have
  none, e.g. category O); a posted entry never changes, so a table rather
  than a column. The back-fill at server start does the entries not
  marked, in open periods. A return shows `entries_without_grids` and the
  list (`without_grids`); opening and closing a draft retry them (after a
  tax was fixed), and closing is refused while any are left. The first
  return starts at the earliest posted sales or purchase entry.
- **Ledger check**: the return shows the balance of the VAT accounts up to
  the period end (without its own settlement entry), the return balance
  without 61/62 and the difference; the screen warns and the close
  confirmation repeats it. The settlement entry is unchanged: it books the
  account balances. Causes: manual entries on VAT accounts, balances from
  before the first return, grids 61/62.
- **Reversal** of the entry of an invoice, credit note or purchase
  document is refused (correct with a credit note), and also of the
  settlement entry of a return.
- **Listings** take name and VAT number from the copy frozen on the
  document (`invoices.customer`), not from the contact today, and group by
  the normalised VAT number. Intra-Community numbers: country letters from
  the number (GR written EL), else from the address, then the number
  without letters. Purchases take the supplier's country from the frozen
  copy (`country_code` added to it; older copies fall back on the address).
- Settlement entry: the balances up to the period end of the VAT accounts
  (settings VAT and deductible VAT accounts and the accounts of the tax
  rates) move to 4512 or 4112, in the active miscellaneous journal (code DIV
  first), dated at the period end. Grids 61/62 are not booked by it.
- Only the last return can be deleted (draft only); a new return is always
  the period after the last one; earlier drafts must be closed first.

### API as built

| Call | Input | Output (`data`) |
|---|---|---|
| GET `/api/vat_returns/list` | | list of returns (fields as `get`) |
| GET `/api/vat_returns/get?uuid=` | | `id, period_start, period_end, status, grids {"00": "0.00", ...}, manual_grids {"61": ...}, total_due (71), total_refund (72), total_xx, total_yy, ledger_balance, return_balance, balance_difference (text, positive: to pay), entries_without_grids (number), country, filing (intervat, none), manual_codes, layout, whole_euros {grids, due, deductible, balance} (null for Belgium), settlement_entry_id, settlement_entry_display_number, closed_at, created_at, updated_at` |
| POST `/api/vat_returns/create` | `{period_start: ""}` (empty: next period) | the return (201) |
| PUT `/api/vat_returns/update` | `{id, updated_at, grid_61, grid_62}` text, or `grids {code: text}` for a pack with a form layout (every grid of the form, empty ones as "" to remove them) | the return; 409 when `updated_at` differs |
| POST `/api/vat_returns/close` | `{id, updated_at}` | the closed return |
| GET `/api/vat_returns/lines?id=&grid=` | grid "03", "46", ... | `entry_id, entry_display_number, entry_date, document_kind (invoice, credit_note, purchase_invoice, purchase_credit_note), document_id, document_display_number, contact_name, amount` |
| GET `/api/vat_returns/without_grids?id=` | | as `lines`, amount "0.00": the posted documents of the period without grids |
| GET `/api/vat_returns/xml?id=` | | XML file (frozen once closed); refused for a pack without a filing |
| GET `/api/vat_returns/pdf?id=` | | PDF of a return with a form layout (the Netherlands), in whole euros |
| DELETE `/api/vat_returns/delete?uuid=` | | message |
| GET `/api/vat_listings/clients?year=` | | `customer_id, name, vat_number, turnover, vat, invalid, warning` |
| GET `/api/vat_listings/clients_xml?year=` | | XML file |
| GET `/api/vat_listings/intra?period_start=&period_end=` | | `customer_id, name, vat_number, code, amount, problem` |
| GET `/api/vat_listings/intra_xml?period_start=&period_end=` | whole month or quarter | XML file |
| GET `/api/icp/view?period_start=&period_end=` | month, quarter or its first two months (report `icp`, the Netherlands) | `period_start, period_end, period (month, two_months, quarter), deadline, rows [customer_id, name, country, vat_number, goods, services, triangular (whole euros, "" for none), problem (no_vat_number, not_eu or null)], total, return_3b, difference`; 422 for a period the rules refuse, or under the KOR |
| GET `/api/icp/pdf?period_start=&period_end=` | as `view` | PDF of the listing to type over |
| `/api/invoicing_settings` | `vat_period` (month, quarter; empty keeps), `vat_settlement_payable_account_id`, `vat_settlement_recoverable_account_id` (null or "" empty) | also `vat_settlement_*_account` names and read-only `vat_locked_until` |
| `/api/taxes` | `supply_kind`: goods, services (K, AE), triangular (K), exempt_other (E) | `supply_kind` |
| `/api/purchase_invoices/get` | | also `booking_date` (date of the entry) |

### Tests

- Pack rules per grid (sales and purchases, invoice and credit note,
  BE/EU/non-EU, non-deductible share), totals 71/72, periods, XML shape.
- XSD validation of the three files (when the XSDs are present).
- `vat_return_on_a_database` (ignored; scratch database): grids at
  posting, back-fill equal to new postings, return sums and drill-down,
  listings, XML, closing with the settlement entry, lock on finalize and on
  posting, next period, delete rules; since the review also: recompute of
  done entries, entries without grids (listed, close refused, fixed),
  ledger difference (manual entry and an earlier-year balance), refused
  reversals (document and settlement), frozen customer copy on the
  listing, credit note of an earlier-year invoice on the client listing,
  late purchase invoice and credit note (booked 1 April), a period with
  only a purchase credit note, late purchase without fiscal year; since
  issue #6: a Belgian number with a wrong check number listed apart and its
  XML refused, an intra-Community number too long for the XSD refused, not
  cut.
- Issue #6 also: the check number (0123456749 and 1123456770 valid,
  0123456748, 1123456749, 2123456749 not), intra-Community numbers per
  prefix and format (NL123456789B019 and …B018 refused, NL123456789B01
  kept), grid 91 per period (kept before October 2021, not after).

### Open questions (for the accountant)

1. Reverse-charge credit notes: VAT in 64 (due part) and 63 (deducted part)
   keeps both totals right; some software leaves it out. Confirm.
2. Bank statements in a closed period are refused although they carry no
   VAT; the owner decided "nothing"; confirm for bank journals.
3. Northern Ireland (XI) counts as EU for goods only; services to XI are
   still mapped as EU (44), but the intra-Community listing refuses an XI
   number with code S (issue #6).
4. Grid 00 also takes Z (0 %) sales; the client listing counts 00, 01-03,
   45 and 47 minus 49. Customers that only do art. 44 exempt operations
   must be left off (form 725, 1.1); Obvia cannot know this.
5. Purchase credit notes in 85 include the non-deductible VAT, like 81-83.
