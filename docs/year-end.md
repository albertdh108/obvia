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

The paid part comes from the payments of section 6 (bank matching)
dated in the calendar year, pro rata per invoice over its expense lines.

### As built (9c)

| Point | As built |
|---|---|
| Beneficiary data | Own table `fiche_28150_beneficiaries` (one row per flagged supplier; unsetting the flag deletes the row and its data). Fields: first name, last name (50 each, as the schema), national register number (11 digits, check digits 97 - n mod 97, with a "2" in front for births from 2000, and the schema pattern), birth date (not in the future), birth place, profession (box 2107). Only suppliers can be flagged. For a contact that is not a natural person the server keeps only the profession: number, names and birth data are cleared. A foreign tax number (`i.tin` of the person resource) is not supported yet. |
| API | `GET /api/fiches_28150/beneficiary?customer_id=&full=`, `PUT /api/fiches_28150/beneficiary` (fields as text), `POST /api/fiches_28150/beneficiary/check` (same body, the contact id may be empty: checks only), `GET /api/fiches_28150/report?year=`, `GET /api/fiches_28150/jsonl?year=&email=&phone=` (file `fiches-28150-<year>.jsonl`). The handlers log no arguments (`skip_all`); `Debug` of the input and data hides the number. |
| National register number | Full only with `full=true` (the edit form), in the PUT answer and in the file; otherwise masked (`**.**.**-***.CC`): contact page, report. |
| Payments counted | Bank allocations to purchase invoices and credit notes on **posted** bank statements, by the date of the bank line. A draft statement does not count. Only documents dated on or before 31/12 of the year: an invoice of next year paid in advance is in neither year (open question 11). Open items of the opening balance (9b) do not count: they have no expense lines. |
| Amount per beneficiary | Per invoice with its credit notes: share = (payments - refunds in the year) / (invoice - credit notes, total or net with reverse charge), at most 1; box = sum of the net of the lines on accounts with that box (credit notes negative) x share. Lines on accounts without a box are left out. Rounded per box (half up); 2064 = sum of the rounded boxes. A negative box (more refunded than paid in the year) becomes 0 with a warning. A payment or refund on an invoice credited in full (nothing left to pay) cannot be shared out: warning "check by hand". |
| EU VAT exclusion | Per invoice: the VAT number on the final invoice (frozen supplier copy) has an EU prefix and the invoice had VAT on a line or reverse charge. Such amounts show in the column "invoices with VAT", not on the fiche. A Belgian exempt small business (0 % on all lines) counts. |
| Threshold | Fiche when 2064 > 250.00. Rows below show in the report, without problems; status `excluded` when the row has only invoices with VAT of an EU VAT number. |
| Problems (block the file) | Debtor: no Belgian enterprise number (from the owner's VAT number, first digit 0 or 1), no street, postcode, city, or a country without NIS code. Person without national register number: first name, last name and full address with house number required (brochure 3.5). Belgian company without enterprise number. Foreign company without full address. Country without NIS code. Year before 2026. Contact e-mail missing or invalid, phone not convertible to `+<9-15 digits>` ("+32 (0)470 ..." drops the 0). |
| Warnings | Person without national register number (mandatory from 1 Jan 2028), person with number but without first name, negative box, payment on an invoice credited in full. |
| File | Line 1 contact (`k` "contact-<enterprise number>", the user's name, e-mail, phone; `m` for +324..., else `l`; `l` = nl, fr for a French-speaking user), line 2 debtor organisation (`k` "debtor-<enterprise number>"; keys are unique per sender), then one resource per beneficiary (`k` "beneficiary-<uuid>", person with `ssin` or organisation with `cbein`, or `vat` for a foreign EU company) and the fiches (`$s` `urn:f:d:<year>:50:2`, `k` "28150-<year>-<uuid>", 2010 = sequence, boxes, 2064, 2107). Keys stay the same, so sending the file again replaces the fiches. Names in the language of the file (nl or fr). Amounts as JSON numbers with two decimals. |
| Address | `s` street (name and type of public space), `n` house number, `b` door, else mailbox, `p` postcode, `c` city, `l` NIS code of the country. |
| NIS codes | `backend/src/tenant/fiches_28150/nis_countries.json`: ISO 3166 to NIS, 236 countries, from the Statbel country table (Geobel 2007, M000.05N). Greece as `GR` and `EL`. |
| Schema check | `the_file_follows_the_belcotax_schemas` validates a file with a person, a Belgian and a foreign company, a person without number, in nl and fr, against the pre-production schemas (passes, Dec 2026). The schemas name their own meta-schemas (belcotax.be, not online): the test drops `$schema` and validates with JSON Schema 2020-12. See `backend/testing/belcotax/README.md`. |
| Screens | Account form: 281.50 box. Contact form: section "Fiche 281.50" for suppliers. Saving is all or nothing: the 281.50 part is checked in the browser (check digits, lengths, birth date) and by `/beneficiary/check` before the contact is saved, then saved after it. Contact page: flag, masked number, profession. Accounting > Fiches 281.50: year, debtor, rows (column "Beneficiary") with boxes, "invoices with VAT", status, problems and warnings per row, contact e-mail and phone (filled from the user), download; the figures of another year are never shown under the year asked. |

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
  generated from the taxonomy by a tool in `backend/testing/nbb/`, and the
  resulting table is committed as country-pack data with the note "Derived
  from the CBSO taxonomy 26.0.15, source: National Bank of Belgium" (owner,
  11 Dec 2026).

### API (9d): `/api/annual_accounts`

| Method and path | In | Out |
|---|---|---|
| `GET /company` | | company data (name, enterprise number, address from the owner profile; legal form, court, last deed date), officers, and the lists `legal_forms`, `courts`, `functions` (code and label nl/fr/de/en) |
| `PUT /company` | `legal_form`, `court`, `last_deed_date`, `officers[]` (`kind` person/company, `name`, `first_name`, `enterprise_number`, `function`, `mandate_start`, `mandate_end`, address, `country` ISO) | as `GET /company`; field errors `legal_form`, `officers.<n>.<field>` |
| `GET /get?fiscal_year_id=&model=` | `model` optional: show another model than the saved one (nothing saved) | the annual account (below) |
| `PUT /save` | `fiscal_year_id`, `model` (`m87-f`, `m81-f`, `m07-f`, `m01-f`), `meeting_date`, `no_employees`, `current` and `previous` (rubric code to value, only the cells typed in), `previous_start`, `previous_end` (last year's dates when typed in), `previous_identical` (`true`/`false`, `null` = default) | the annual account; field errors `model`, `meeting_date`, `previous_start`, `previous_end`, `current.<code>`, `previous.<code>` |
| `POST /previous_filing` | `fiscal_year_id`, `model` (used only before the first save; otherwise the saved model), `file_name`, `content` (the XBRL file as text) | the annual account with last year from the file; 422 when the file is not XBRL or has nothing of the model |
| `DELETE /previous_filing?fiscal_year_id=` | | the annual account without the file |
| `GET /xbrl?fiscal_year_id=` | | `<enterprise number>-<end date>-<model>.xbrl`; 422 while the checks have an error |
| `GET /pdf?fiscal_year_id=` | | `annual-account-<end date>.pdf` |

The annual account: `fiscal_year`, `saved`, `provisional`, `model` (default
m87-f), `meeting_date`, `no_employees` (default true), `previous_source`
(`books`, `filing` or `none`), `previous_year`, `previous_start` and
`previous_end` (none without figures of last year), `previous_dates_editable`,
`previous_identical` (as filed) and `previous_identical_chosen` (as saved,
`null` = default), `previous_filing_name`, the company and officers as
filed, `tables` (per table of the model: `section`, `title` (readable, may
be null), `part` balance_sheet/income_statement/allocation/notes/social;
without social tables when `no_employees`), columns, rows
with `code`, `label` in the user's language, `depth`, and cells with
`code`, `period`, `kind` amount/decimal/number/text, `value`, `source`
books/manual/filing/last_year/none, `editable`), `checks` (`code`, `level`
error/warning, `message`), `unmapped` (accounts with a balance that go into
no rubric), `taxonomy`.

### As built (9d)

| Point | As built |
|---|---|
| Country pack | `backend/src/tenant/annual_accounts/packs/be/`: one JSON per model (cells generated from the taxonomy), `lists.json` (legal forms, courts, functions, countries, postcodes; generated), `mapping.json` (by hand: MAR accounts per rubric, with overrides for m07-f and m01-f). The models are those of `fws/26.0` in the package (regenerated 11 Dec 2026; before, m07-f and m01-f came from 19.5 by mistake). |
| Equity with capital (m07-f, m01-f) | 10 = 100 − 101; 11 = 1100/10 (accounts 1100, 1110) + 1109/19 (other 11); 10/11 = 10 + 11; 130/1 = 130 + 1311 + 1312 + 1313 + 1319 (other 131). |
| Figures | Classes 1-5: balance at the end of the year (opening balance and opening entry included); classes 6-7: movements of the year. Results of earlier years go to 14. Credit institutions 550, 551, 552 and 553 are netted per group (issued cheques 5501 with the current account 5500) and go to the assets (54/58) or, when credit, to the debts (430/8); other 55 accounts by their own sign; 499 to 490/1 or 492/3 by sign. Several banks under 550 are netted together. |
| Open year | Allowed, with the warning "provisional". The year's result goes into 14, and the allocation rubrics 690/790 and 693/793 are filled so that the allocation table adds up. |
| Previous year | The fiscal year ending the day before the start, when it has posted entries; else the uploaded XBRL filing; else the figures typed in. A filing of another year gives a warning. Values of the filing go through the same check as typed values; those that do not fit are left out with a warning. Last year's dates: from Obvia, else from the filing (its start and end date facts), else typed in; figures of last year without dates are an error. "Identical to the published amounts": saved choice, default yes only for a filing. |
| Model | The model select shows the tables of the chosen model at once (`/get?model=`), keeping what is typed; saving sends only the cells of that model, errors on other cells come as one message. The upload reads the filing in the saved model (the button waits for the save when the model was changed). |
| Typed in | Every cell not computed from the books is editable (debts 8912/8913, social balance, notes without accounts); values are checked by metric (two decimals, not negative or not positive where the taxonomy says so, whole numbers, one decimal for FTE). |
| Fixed-asset note | From classes 20-28: the digit after the MAR group says acquisition value (0), revaluation (8) or depreciation (9), or uncalled (1 under 280/282/284). Increases and decreases are the debit and credit movements of the year; write-backs and transfers are not split out. |
| MAR template | 39 accounts added (2100 ... 279: acquisition value, revaluation, depreciation per group), names in nl and fr. The migration `20261215090000_annual_accounts_review` adds them to existing companies where the parent account exists and the account does not (name in the language of the invoicing settings); an added account does not take postings when the company already has longer accounts under it (e.g. 230000 under 230). |
| Company data | Legal form, court and last deed date in `company_legal_data`, officers in `company_officers`. Saving an annual account copies the company data and officers into it; a later change of the company data shows in that annual account only after it is saved again. |
| Checks (errors) | Assets differ from liabilities; negative amount in a rubric that cannot be negative; accounts with a balance in no rubric; 8912 + 8913 differ from 17; legal form, enterprise number (10 digits), address, last deed date or officers missing. Last year's figures without its dates. Officers: two with the same name and kind are refused (names identify them in the XBRL file). Warnings: provisional, meeting date missing, previous year missing, filing of another year, filing values left out. |
| XBRL | Identification (s.01, s.02, officers) written by hand in `xbrl.rs`; postcode from the list when in Belgium; officer address type atc:m001 ("address of the registered office or domicile"); facts 20/58 and 10/49 always present. Duplicate facts (same concept and dimensions in two tables) are written once. |
| Screens | Accounting > Annual account (`/eves-beszamolo`): fiscal year (most recent first), model, meeting date, "no employees" (hides the social balance at once), save, PDF, XBRL (disabled while there are errors, before the first save or with an unsaved model), checks, unmapped accounts, last year (upload or remove a filing when the previous year is not in Obvia; last year's dates when typed in; "identical to the published amounts"), the tables per part with a readable title and inputs for the editable cells and their field errors (a value from last year's filing or annual account shows grey until typed over), and the company data with the officers editor. Reloads after an upload, a removal or saving the company data keep what is typed and not saved (model, dates, values). The PDF prints the first row of a table when it has a code (17/49, 9906). |
| Arelle (26.0.15) | All four models: 0 errors, 0 warnings (sample year 2026). |

## API (9a and 9b)

All amounts are strings with two decimals, in and out; dates `YYYY-MM-DD`;
empty strings count as empty. Hungarian messages are translated by the
server like everywhere else.

### Year-end closing: `/api/year_end`

`GET /preview?fiscal_year_id=`

```json
{
  "fiscal_year": { "id", "name", "start_date", "end_date", "status", "updated_at" },
  "next_fiscal_year": { "id", "name", "start_date" } | null,
  "checks": [ { "code", "level": "error" | "warning", "message", "count" } ],
  "result_of_year": "1234.56",        // class 7 minus class 6, without 69/79; negative: loss
  "carried_forward": "100.00",        // balance of the carried-forward account (14) in the year; + profit, - loss
  "result_to_allocate": "1334.56",    // result_of_year + carried_forward
  "accounts": {
    "carried_forward":       { "id", "code", "name" } | null,
    "legal_reserve":         ...,     // 130
    "other_reserves":        ...,     // 133
    "contribution":          ...,     // 110, else 100 (additions to / withdrawals from the contribution)
    "dividend":              ...,     // 471
    "directors":             ...,     // 472
    "employees":             ...,     // 473
    "other_beneficiaries":   ...,     // 473
    "partners_contribution": ...      // 416
  }
}
```

Check codes (level): `already_closed` (error), `previous_open` (error: an
earlier fiscal year is still open), `next_missing` (error),
`draft_entries`, `draft_sales`, `draft_purchases`, `draft_bank_statements`
(error, with `count`), `opening_balance_draft` (error: the year has an
opening balance that is not posted), `allocation_accounts_used` (error: 69/79 already
used in the year), `accounts_missing` (error: an allocation account or the
OPE/closing journal is missing; `message` names it), `vat_returns_open`
(warning, `count`), `suspense_lines` (warning: balance on the suspense
account, `count` = lines). `message` is a translated sentence ready to show.

`POST /simulate`

```json
{ "fiscal_year_id": "...",
  "allocation": { "legal_reserve", "other_reserves", "contribution_addition",
                  "contribution_withdrawal", "reserves_withdrawal", "dividend",
                  "directors", "employees", "other_beneficiaries",
                  "partners_contribution" } }
```

Each allocation amount is empty or `>= 0`. Answer:

```json
{
  "carry_forward": "-12.34",          // + profit carried forward (693), - loss carried forward (793)
  "allocation_lines": [ { "account_code", "account_name", "debit", "credit" } ],
  "opening_lines": [ { "account_code", "account_name", "contact_name" | null, "debit", "credit" } ],
  "errors": [ "translated message" ],
  "field_errors": { "dividend": "..." } // per allocation field, like other forms
}
```

`carry_forward = result_to_allocate - legal_reserve - other_reserves -
contribution_addition - dividend - directors - employees -
other_beneficiaries + contribution_withdrawal + reserves_withdrawal +
partners_contribution`. A distribution (dividend, directors, employees,
other beneficiaries) while `carry_forward` would be negative is an error.

`POST /close` with the same body plus `"updated_at"` of the fiscal year
and `"result_to_allocate"` (both from the preview). Answer:

```json
{ "fiscal_year": { ...fiscal year as /fiscal_years/get }, "allocation_entry_id": "..." | null,
  "opening_entry_id": "..." | null }
```

`opening_entry_id` is null only when there is nothing to carry forward.
Refused (422 with the message) while a check has level error; 409 when
`updated_at` changed or the result to allocate is no longer the one sent
(new postings since the preview); the screen then reloads the preview.
Closing goes only through `/year_end/close` (`/fiscal_years/close` is
gone).

### Opening balance: `/api/opening_balances`

`GET /get?fiscal_year_id=`

```json
{
  "id": "..." | null, "status": "draft" | "posted" | null,
  "entry_id": "..." | null, "entry_display_number": "OPE/2027/00001" | null,
  "allowed": true, "reason": null | "translated message",
  "lines": [ { "id", "account_id", "account_code", "account_name",
               "contact_id" | null, "contact_name" | null, "debit", "credit",
               "document_number" | null, "document_date" | null,
               "due_date" | null, "payment_reference" | null } ],
  "total_debit": "0.00", "total_credit": "0.00",
  "updated_at": "..." | null
}
```

`allowed` is false (with `reason`) when the year is not the first fiscal
year, is closed, or the opening balance is posted.

`PUT /save`

```json
{ "fiscal_year_id": "...", "updated_at": "" | "...",
  "lines": [ { "account_code", "contact_id", "debit", "credit", "document_number",
               "document_date", "due_date", "payment_reference" } ] }
```

Saves the draft (replaces all lines); answer as `/get`. Field errors per
line as `{ "lines": { "0": { "account_code": "..." } } }` (index of the
line). A line needs an account that allows posting, debit or credit (not
both). A document number needs a contact; document date and due date are
optional (due date defaults to the document date); the payment reference
is a Belgian structured reference (12 digits, with or without `+++`).

`POST /import`: multipart, field `file` (CSV, UTF-8, separator `;` or `,`,
optional header line). Columns: `account; contact_vat_or_name; debit;
credit; document_number; document_date; due_date; payment_reference`.
Amounts as `1234.56`, `1234,56` or `1.234,56`; dates `YYYY-MM-DD` or
`DD/MM/YYYY`. The contact is found by VAT number, else by exact name.
Nothing is saved:

```json
{ "lines": [ { "account_code", "contact_id", "contact_name", "debit", "credit",
               "document_number", "document_date", "due_date", "payment_reference" } ],
  "errors": [ { "line": 3, "message": "translated message" } ] }
```

`line` is the line number in the file (1 = first line).

`POST /post` `{ "fiscal_year_id", "updated_at" }`: books the draft as entry
in the opening journal (OPE) dated the first day of the year; it must
balance. Lines with a document number become open items. Answer as `/get`.

`DELETE /delete?fiscal_year_id=`: only a draft.

`GET /open_items?customer_id=&open_only=true`: open items of the opening
balance with `{ id, account_code, contact_id, contact_name, document_number,
document_date, due_date, payment_reference, incoming, amount, open_amount,
payment_status }`.

### Open items in bank matching

Open items of a posted opening balance are documents with
`target: "opening_item"` everywhere the bank module lists documents
(`open_documents`, suggestions, allocations; `kind: "opening_item"`,
`display_number` = the document number). They are matched like invoices
(allocate with `target: "opening_item"`): by structured reference with the
exact open amount automatically, by IBAN of the contact as a proposal.
A receivable (debit) is paid by money in, a payable (credit) by money out.
Allocations show `opening_item_id`.

### Reports

`/accounting_reports/trial_balance` and `/general_ledger` of a fiscal year
without an opening entry while an earlier year exists get
`"opening_provisional": true` and:

- trial balance: each row gets `opening_debit` and `opening_credit` (the
  computed opening balance, also included in `debit`/`credit` and the
  totals); results of earlier years not yet allocated are on the
  carried-forward account (14);
- general ledger: `opening_balance` (signed, debit positive); the
  `running_balance` and `closing_balance` start from it.

Otherwise `opening_provisional` is false and the opening fields are zero.

### Settings

`/invoicing_settings` gets, as ids with a label like the other accounts:
`closing_journal_id` (default DIV), `opening_journal_id` (default OPE),
`carried_forward_account_id` (14), `legal_reserve_account_id` (130),
`other_reserves_account_id` (133), `dividend_account_id` (471),
`directors_account_id` (472), `employees_account_id` (473),
`other_beneficiaries_account_id` (473). A field left out of the update
keeps its value; `""` or `null` clears it.

Journal type `opening` is new (code OPE in nl/en, OUV in fr); it is created
for every company that has the standard journals.

### As built (9a and 9b)

What the server does beyond or apart from the contract above:

| Point | As built |
|---|---|
| Closing refused | 422 with one general message ("see the checks"), not the checks themselves; the client reloads the preview. Allocation errors (missing account, distribution with a loss) come as one 422 message. |
| `allocation_accounts_used` | Lines of the allocation entry itself do not count. |
| Preview of a closed year | The year's own allocation entry is left out of the balances: `carried_forward` is the balance of the carried-forward account (14) before the allocation (start of the year plus any ordinary entries on it in the year), `result_to_allocate` stays what was allocated. |
| Carried-forward account | Like the other accounts only when postable and active; otherwise `accounts_missing`. |
| Year-end entries | Allocation, opening entry and opening balance carry `kind` on the entry and cannot be reversed (422); they are not held by the VAT lock. |
| Opening balance `/get` | 404 for an unknown fiscal year. `reason` order: posted, not the first year, closed year. |
| Opening balance lines | Only accounts of the classes 0 to 5 (the screen offers only those). A document number (open item) only on 40, 41, 44 or 45. Also refused: document date, due date or payment reference without a document number; a due date before the document date; a document number over 50 characters. Errors per line under `fields.lines.<index>.<field>`. |
| Posting the opening balance | The accounts are checked again (postable, active, classes 0 to 5). An empty document date of an open item becomes the first day of the year, an empty due date the document date. The journal is the opening journal of the settings, else any active journal of type opening. |
| `/delete` | 404 when there is no draft. |
| `/open_items` | `payment_status` is `open`, `partial` or `paid` (as for invoices); `open_only` is `true` or `1`. |
| CSV import | UTF-8, else read as Windows-1252 (Excel). The first line is a header when its first field does not start with a digit. A contact is found by VAT number (`BE` and punctuation ignored on both sides), else by name (case is ignored); two contacts with that VAT number or name is an error on that line. An empty file: 422 under `fields.file`. |
| Bank suggestions | An open item found by the IBAN of its contact has the new reason `contact_iban` (a proposal, never automatic). By structured reference it is `structured_reference` (automatic with the exact open amount) as for invoices. |
| Trial balance | Accounts with only a provisional opening balance get a row. `opening_provisional` is false when the computed opening has no balances (no banner). |
| General ledger | `total_debit`/`total_credit` are the lines of the year only; `closing_balance` includes `opening_balance`. |
| Open items per contact | The customer/supplier page shows the open items of the opening balance (`/open_items?customer_id=&open_only=true`) with their total still open (receivable or payable). |
| Locking | The closing and the posting of an opening balance lock the fiscal year first and then the journal; an ordinary posting locks its journal first and then reads the year. A posting in the same year at the very moment of a closing can therefore deadlock; PostgreSQL then aborts one of the two with an error and nothing is half done. Accepted: closing is rare; the user retries. |
| Down migration | Restores the schema exactly; meant for a database without year-end data (it fails when open items were matched in the bank, and drops `kind` and the opening balances). |

## Open questions

| Nr | Question | Proposal |
|---|---|---|
| 1 | Taxonomy of the National Bank: may a derived table of concept names be in git? | decided (owner, 11 Dec 2026): yes, with the note "Derived from the CBSO taxonomy 26.0.15, source: National Bank of Belgium"; the terms of use on nbb.be are still to be read |
| 2 | Employees' share of the profit (696): payable on 473 or 45x? | 473, changeable |
| 3 | Closing with VAT returns of the year still open: warn or block? | warn |
| 4 | 281.50 for payments in cash or by offsetting? | all payments recorded in Obvia count |
| 5 | The Belcotax schemas are pre-production (Oct 2026): fiche version `2` for 2026, later years unknown; 2064 is marked `readOnly` but sent (the brochure checks 2064 = 2060+...+2063). | rerun the schema test with the final schemas (Feb 2027); change `FICHE_SCHEMA_VERSION` if needed |
| 6 | Open items of the opening balance paid in the year are not on the fiche (no expense lines). | enter them by hand in Belcotax-on-web if needed, or add a box to the open item later |
| 7 | Cash payments and payments booked by hand (not via a bank statement) do not count. | only bank allocations exist for purchase invoices today |
| 8 | Boxes 2065 (amount actually paid in the year), 2066-2068 and 2031, 2099, 2103 are not filled. | 2065 and 2031 to look at with the final schemas; the rest not needed for LPI |
| 9 | `multipleOf: 0.01` on JSON numbers: the file writes exactly two decimals; validators using floating point may differ. | passes with the Rust validator; check with the FPS test module |
| 10 | Non-deductible VAT is not on the fiche (boxes take the net of the lines). Most such beneficiaries are VAT-registered and excluded anyway. | no change unless a case comes up |
| 11 | An invoice dated next year but paid this year (advance) is in neither year. | rare; enter by hand in Belcotax-on-web |
| 12 | Unflagging a supplier, or a fiche that falls below the threshold after a correction, does not remove a fiche already sent: Obvia makes no delete file (`urn:f:x:1`) yet. | delete it in Belcotax-on-web; a delete file later |
| 13 | m07-f and m01-f (with capital): Arelle errors on 10/11 and 11. | closed (11 Dec 2026): the tool had read the 19.5 models; with the 26.0 models and the new equity mapping, 0 errors |
| 14 | A director that is a company must name a permanent representative; Obvia does not file one yet. | add the representative to the officer |
| 15 | The box "verification by an external accountant" (s.01) is not filled. | ask the accountant whether LPI ticks it |
| 16 | 8912/8913 (debts with more than a year left / guaranteed) are typed in, not split from the books. | keep typed in |
| 17 | Several banks under 550 are netted together (one bank in overdraft, another in credit gives one net amount). The MAR nets per group 550-553; Obvia has no per-bank grouping. | ask the accountant whether banks should be kept apart (e.g. by sub-account) |
| 18 | Unticking "no employees" shows the social balance only after saving. | fine for LPI (no employees) |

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
  October 2026): `161-brochure-preopening-belcotax-on-web.pdf`,
  `161-schemas-preproduction-bow.zip` on financien.belgium.be.
- Statbel: country codes (NIS), Geobel 2007 table M000.05N.
- OCA `account-closing` / `account_fiscal_year_closing` (functional
  reference for closing and opening entries per partner).
