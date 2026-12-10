# Year-end closing, opening balances, 281.50 and the annual account (Belgium)

Design of section 9. Builds on the accounting core (`docs/accounting.md`),
purchases (`docs/purchases.md`), bank (`docs/banking.md`) and the VAT return
(`docs/vat-return.md`). The Belgian rules belong to the Belgian country pack
(`docs/european-standard.md`), like the VAT grids.

## Decisions (owner, 10 Dec 2026)

1. **Annual account models**: micro and abbreviated, for companies without
   capital (BV, CommV, CV) and with capital (NV). Not the full model.
2. **281.50**: a flag on the supplier ("281.50") and, per expense account,
   the box it goes to (commissions, fees, benefits in kind, expenses).
3. **Depreciation and fixed assets**: later, as a separate module (Odoo/OCA:
   asset management). Until then depreciation is booked by hand.
4. **Fiscal years up to 24 months** (a first or extended year). Already
   allowed by the accounting core.
5. Odoo Community and OCA may be used as functional reference ("if something
   falls short it can be improved later"). Never Odoo Enterprise.

## Parts and order

| Part | Content | Build |
|---|---|---|
| 9a | Result of the year, allocation of the result, closing, opening entry of the next year, provisional opening balances | first |
| 9b | Opening balance from earlier software, with open items per customer and supplier | with 9a |
| 9c | Fiches 281.50 as a Belcotax-on-web file | second |
| 9d | Annual account for the National Bank: screen, PDF and XBRL | third |

Each part gets its own review and browser test, like the earlier sections.

## 9a Closing a fiscal year

### Belgian mechanics (MAR, KB 21 Oct 2018, annex 1)

- The result of the year is class 7 minus class 6, without the allocation
  accounts 69 and 79.
- The result to allocate is that result plus the profit (790) or minus the
  loss (690) carried forward from the previous year, i.e. the balance of
  account 14 at the start of the year.
- The allocation is decided by the general meeting and booked with the
  accounts 69/79 on the last day of the year:

| Account | Meaning | Counter account |
|---|---|---|
| 690 / 790 | loss / profit carried forward from the previous year | 14 |
| 691 / 791 | addition to / withdrawal from the contribution (capital) | 10-11 |
| 6920, 6921 / 792 | addition to / withdrawal from the reserves | 130, 131, 133 |
| 693 / 793 | profit / loss to carry forward | 14 |
| 694 | remuneration of the contribution (dividend) | 471 |
| 695 | directors | 472 |
| 696 | employees | 473 or 45x (choice) |
| 697 | other beneficiaries | 473 |
| 794 | partners' contribution to the loss | 416 |

- After this entry the classes 6 and 7 together are zero. They are not
  carried forward; the next year starts at zero for them.
- Classes 1 to 5 are carried forward with an opening entry in the next year.

### Flow on the screen (Fiscal years > Close)

1. **Checks**, shown as a list; red ones block:
   - drafts dated in the year (entries, invoices, purchase invoices, bank
     statements): block;
   - the next fiscal year must exist (it receives the opening entry): block;
   - VAT returns covering the year not all closed: warning only (the last
     return is often filed in the next month);
   - bank lines on the suspense account (499): warning.
2. **Result**: result of the year, carried forward from last year, result to
   allocate.
3. **Allocation form**: amounts for legal reserve, other reserves,
   dividend, directors, employees, other beneficiaries, partners'
   contribution. The remainder goes to "profit/loss to carry forward"
   (693/793). The form refuses amounts that do not add up.
4. **Preview** of the two entries (allocation and opening) with all lines.
5. **Close**: in one transaction
   - the allocation entry in the closing journal, dated the last day of the
     year (only if there is something to allocate);
   - the year is closed (existing `/close`, final);
   - the opening entry in the opening journal, dated the first day of the
     next year.

### Opening entry

- One line per account of classes 1 to 5 with a balance.
- Customer and supplier accounts (the receivable and payable accounts in the
  settings, and any account with contact lines) get one line per contact, so
  the balance per customer and supplier carries over.
- Invoices and purchase invoices keep their open amount and payment status:
  those come from payments, not from account balances, so matching a
  payment next year against an old invoice keeps working.
- Journals: a new journal type `opening` (code OPE in the template) so the
  opening entry is OPE/2028/00001 and does not disturb the numbering of DIV.
  The allocation goes to DIV (setting).

### Provisional opening balances

The general meeting decides up to six months after the year end, so the
next year runs for months without an opening entry. Until it exists:

- the trial balance, the general ledger and the account cards of a year
  whose previous year is still open show the opening balances computed from
  the earlier years, marked "provisional";
- the result of an unclosed previous year shows as a single line "result of
  the previous year, not yet allocated" (account 14 in the computation).

Nothing is booked for this; it disappears when the opening entry exists.

### Settings

| Setting | Default |
|---|---|
| Closing journal (allocation) | DIV |
| Opening journal | OPE (new, type `opening`) |
| Carried-forward account | 14 |
| Reserve accounts | 130, 133 |
| Dividend / directors / other payable | 471 / 472 / 473 |

Existing companies get the OPE journal when they upgrade, if absent.

### Reopening

Not possible: a closed year is final (accounting core). Mistakes in the
allocation are corrected with an entry in the next year, as accountants do.

## 9b Opening balance from earlier software

For the first fiscal year in Obvia (no closed year before it).

- A screen "Opening balance" on the first fiscal year: a table of lines with
  account, contact (for customer and supplier accounts), debit, credit, and
  for open items: document number, document date, due date, structured
  reference.
- Import from a CSV file with the same columns (UTF-8, `;` or `,`); errors
  per line before anything is saved.
- Saved as a draft; "Post" books it as the opening entry in OPE, dated the
  first day of the year. It must balance.
- Lines with a document number become **open items**: they appear in bank
  matching (by structured reference, amount and IBAN, like invoices) and in
  the open amount per customer and supplier, and get a payment status.
- Only one opening balance per company; once posted it cannot change
  (corrections with an entry).

## 9c Fiches 281.50 (Belcotax-on-web)

### Rules

- Per calendar year of **payment** (not the fiscal year): the part of the
  invoices paid in that year, without VAT.
- Boxes: 2060 commissions, 2061 fees (erelonen), 2062 benefits in kind,
  2063 expenses; 2064 is their sum.
- A fiche only for a beneficiary with more than 250 euro in the year; from
  250.01 euro the whole amount.
- No fiche for a beneficiary registered for VAT in the EU who issued an
  invoice under the VAT rules.
- Beneficiary data: natural person with national register number, or with
  birth date and birth place if there is none; first and last name
  separate; company with its enterprise number; foreign beneficiaries with
  the country code of the FPS (NIS).

### Format

From income year 2026 Belcotax-on-web only accepts **JSON Lines (JSONL)**,
no XML. The FPS Finance publishes the JSON schemas and a brochure
(pre-production October 2026: `161-schemas-preproduction-bow.zip`,
`161-brochure-preopening-belcotax-on-web.pdf`). The application opens in
February 2027; the deadline for 281.50 is the end of June. Like the Intervat
XSDs, the schemas are not kept in git; a test validates against them when a
folder is given (`OBVIA_BELCOTAX_SCHEMA_DIR`).

### In Obvia

| What | Where |
|---|---|
| Flag "281.50" | supplier (contact) |
| Box per expense account | chart of accounts, field "281.50 box" (2060-2063 or empty) |
| National register number, first name, last name, birth date and place | contact, only shown for natural persons with the 281.50 flag; the national register number is personal data: only on the contact and in the file |
| Report | Accounting > Fiches 281.50: year, list per beneficiary with the boxes, warnings for missing data, JSONL download |

The paid part comes from the payments of section 6 (bank matching and
manual payments) dated in the calendar year, pro rata per invoice over its
expense lines.

## 9d Annual account (National Bank)

### Models

Taxonomy "Modellen 2021" of the CBSO, version 26.0 in 2026
(`nbb-cbso-26.0.15.zip`, from nbb.be > technical information and taxonomy).

| Model | Code |
|---|---|
| Micro, without capital (BV) | m87-f |
| Micro, with capital (NV) | m07-f |
| Abbreviated, without capital | m81-f |
| Abbreviated, with capital | m01-f |

Build m87-f and m81-f first, then m07-f and m01-f (they differ mainly in the
equity rubrics). The company chooses the model per fiscal year; Obvia
does not decide whether it is small or micro.

### Content

| Part | Source |
|---|---|
| Identification: name, legal form, address, enterprise number, dates of the year and of the general meeting | company data and the closing screen |
| Directors and auditors (name, function, mandate) | new list on the company, copied to each annual account |
| Balance sheet and income statement, this year and last year | account balances, mapped to rubric codes (e.g. 21, 22/27, 40/41, 9904) by a table per model in the country pack |
| Allocation of the result | accounts 69/79 |
| Note on fixed assets (acquisition, depreciation, movements) | ledger of classes 20-28; the MAR template gets the sub-accounts for acquisition value (...0), revaluation (...8) and depreciation (...9) where missing |
| Statement of debts (8912, 8913), social balance, other notes not in the books | typed in on the annual account screen, with last year's figures next to them |
| Last year's figures | the previous year in Obvia, otherwise read from last year's XBRL filing (public at the CBSO, the user uploads the file) |

### Output

- Screen and PDF (typst) in the layout of the model.
- XBRL file for upload in the filing application of the National Bank by the
  user. No direct filing yet.
- Validation in tests with Arelle and the official taxonomy when a folder is
  given (`OBVIA_NBB_TAXONOMY_DIR`); the taxonomy is not kept in git.
- The mapping table (rubric code to XBRL concept and dimensions) is
  generated from the taxonomy by a tool in `backend/testing/`, and the
  resulting table is committed as country-pack data. Open question: confirm
  the terms of use of the taxonomy for that.

## Open questions

| Nr | Question | Proposal |
|---|---|---|
| 1 | Taxonomy of the National Bank: may a derived table of concept names be in git? | yes as interoperability data; check the terms on nbb.be |
| 2 | Employees' share of the profit (696): payable on 473 or 45x? | 473, changeable |
| 3 | Closing with VAT returns of the year still open: warn or block? | warn |
| 4 | 281.50 for payments in cash or by offsetting? | all payments recorded in Obvia count |

## Tests

- Closing with profit, with loss, with a carried-forward loss, with nothing
  to allocate; the allocation entry and the opening entry per contact; the
  year is closed; a second close is refused.
- Provisional opening balances in the trial balance and ledger of the next
  year, gone once the opening entry exists.
- Opening balance from CSV: errors per line, balance check, open items
  matched by a bank line.
- 281.50: threshold, paid part across two years, EU VAT-registered
  beneficiary excluded, missing data warnings, JSONL against the schemas.
- Annual account: balance sheet balances, rubrics against the model rules
  (Arelle), last year's figures, PDF.

## Sources

- KB 21 October 2018, annex 1 (minimum chart of accounts): classes 1-7,
  accounts 69/79, 14, 47.
- WVV (company code) art. 3:1-3:12 and KB 29 April 2019 (models of the
  annual account).
- CBSO (National Bank): taxonomy 26.0 and the "XBRL technical guide"
  (schemaRef table of the models).
- FPS Finance: Belcotax-on-web brochure and JSON schemas (pre-production,
  October 2026).
- OCA `account-closing` / `account_fiscal_year_closing` (functional
  reference for closing and opening entries per partner).
