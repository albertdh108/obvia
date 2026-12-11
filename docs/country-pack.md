# Country packs (phase A)

Design of phase A of `docs/european-standard.md`: gather the Belgian and
Hungarian code in country packs behind common interfaces, so that the
company's country chooses the rules and a new country (the Netherlands in
phase D) needs data and a small pack, not edits all over the modules.

Phase A is a **refactor**: no new features, and nothing the user sees may
change. Belgian and Hungarian output (screens, PDFs, Intervat XML, listings,
Belcotax JSONL, NBB XBRL, Peppol UBL) stays byte for byte the same.

## Where we stand

State on 11 December 2026, branch `afsluiting` (d87cc1bb). Line counts
include tests.

### Belgian

| Piece | Where | Size |
|---|---|---|
| Chart of accounts (MAR, 479 accounts) | `backend/src/tenant/accounts/templates/be_mar.json`, loaded by name in `accounts/template.rs:26,50` | 73 kB JSON |
| VAT number check (BE + mod 97 on the KBO number) | `backend/src/common/types/vat_number.rs:57,74` | 148 lines |
| KBO number check, again | `tenant/peppol/identifiers.rs:85` (`belgian_enterprise_number`), `tenant/annual_accounts/xbrl.rs:251` | 3 copies of one rule |
| Structured reference (OGM) | made in `tenant/sales/calc.rs:245`, stored at finalize in `tenant/invoices/repository.rs:584`; read in `tenant/bank_statements/coda.rs:177,193` | 2 copies of the check |
| Legal mentions per VAT category | screen only: `frontend/.../taxes/Edit.tsx:151` (`taxes.be_legal_text.*` in the locales) | small |
| CODA bank statements | `tenant/bank_statements/coda.rs` | 1001 lines |
| VAT return grids (Intervat) | rules in `tenant/vat_return/packs/be.json` + `vat_return/pack.rs` (`Region::Be`, line 41); XML in `vat_return/xml.rs`; pack chosen in `vat_return/record.rs:56` (`pack_on`) | 789 + 531 lines |
| Client listing, intra-Community listing | `tenant/vat_listings/` (`repository.rs:256` strips "BE") | 730 lines |
| Fiches 281.50 (Belcotax JSONL), NRN check, NIS country codes | `tenant/fiches_28150/` (`rules.rs:103,137,275,305`, `nis_countries.json`) | 3400 lines |
| NBB annual account (models, mapping, XBRL) | `tenant/annual_accounts/` and `packs/be/*.json` (`xbrl.rs:227` Belgian postcodes, `dto.rs:191`, `repository.rs:124` default "BE") | 4800 lines + 1.2 MB JSON |
| Opening balance CSV (Windows-1252, BE VAT numbers) | `tenant/opening_balances/csv.rs:77,126` | small part of 331 lines |
| Peppol identifiers (0208 KBO, 9925 BE VAT, VAT schemes of other countries) | `tenant/peppol/identifiers.rs:53-146` | 316 lines |
| Reverse charge default on purchases: "EU VAT number not starting with BE" | `tenant/purchase_invoices/calc.rs:215-229` | assumes the company is Belgian |
| Year-end (69/79, 14, 47x, OPE) | `tenant/year_end/` | account codes are MAR codes |
| Menu: VAT returns, listings, 281.50, annual account | `frontend/src/components/app-sidebar.tsx:340-375` | shown for every company |
| Annual account company form default "BE" | `frontend/.../annual_accounts/Company.tsx:66` | small |

The list of EU country codes exists three times: `purchase_invoices/calc.rs:215`,
`vat_return/pack.rs:174`, `fiches_28150/rules.rs:151`. Only the last one also
holds "GR" next to "EL".

### Hungarian

| Piece | Where | Size |
|---|---|---|
| Address layout (public space type, topographic number, building, stairway, floor, door, PO box) | `tenant/address/model.rs:57` (`HUNGARY`) and `Display` from line 86; required parts in `address/dto/user_input.rs:267` | 3400 lines in `address/` |
| Settlement by postal code | `tenant/address/repository.rs:34-64`, `address/service.rs:92`; screen `frontend/.../address/Address.tsx:204` | small |
| Hungarian VAT categories (AK, AAM, TAM, KBAET, ...) and the country check | `tenant/taxes/types/tax_category.rs:37` (`fits_country`) and `validate` from line 50 | 4200 lines in `taxes/` |
| Default country "HU" on new records | `frontend/src/lib/defaults.ts:46`; seed data in `taxes/service.rs:300`, `address/model.rs:289` | small |
| Address form and view | `frontend/.../address/lib/utils.ts:41`, `Address.tsx`, `AddressView.tsx`, `lib/schemas.ts` | screen |

No NAV Online Számla (real-time reporting) exists in the code.

### What is already a pack

The VAT return (`vat_return/packs/be.json`) and the annual account
(`annual_accounts/packs/be/`) are already data plus an engine. Phase A takes
that pattern and puts one registry above all such pieces.

## Design

### The company's country chooses the pack

The country is the one already used by `vat_return/record.rs:44`
(`home_country`): of the company's VAT number, else of its billing address.
One function `country::pack_for(conn)` replaces `pack_on` and the scattered
`== "BE"` / `== "HU"` checks. A company without a VAT number and address gets
the neutral pack.

### Server: `backend/src/country/`

```
country/
  mod.rs          registry: pack_for(country) -> &'static dyn CountryPack
  eu.rs           EU member states (one list), VAT prefix (EL for GR, XI)
  neutral.rs      fallback pack
  reference.rs    RF creditor reference (ISO 11649), shared
  be/             mod.rs, vat_number.rs, ogm.rs, kbo.rs, nrn.rs, coda.rs,
                  legal_text.rs, packs/ (MAR, VAT grids, NBB models, NIS)
  hu/             mod.rs, address.rs, tax_category.rs, settlement lookup
```

```rust
pub trait CountryPack: Send + Sync {
    fn country(&self) -> &'static str;                       // "BE"
    fn tax(&self) -> &dyn TaxRules;
    fn payment_reference(&self) -> &dyn PaymentReference;
    fn address(&self) -> &AddressFormat;
    fn identifiers(&self) -> &[IdentifierKind];
    fn check_vat_number(&self, number: &str) -> Result<String, VatNumberError>;
    fn chart_templates(&self) -> &[ChartTemplate];
    fn reports(&self) -> &[ReportKind];                      // what the menu shows
    fn bank_formats(&self) -> &[&dyn BankStatementFormat];
}
```

| Interface | What it decides | BE | HU | Neutral |
|---|---|---|---|---|
| `TaxRules` | category (EN 16931 S/Z/E/AE/K/G/O or national), rate applicable, legal text, reverse charge default, from: seller country, buyer country, buyer is a business with a VAT number, goods or services | European categories, Belgian legal mentions, reverse charge when the supplier is EU outside BE | Hungarian categories | European categories, no legal text |
| `PaymentReference` | make and check the reference on an invoice; recognise it in a bank line | OGM `+++123/4567/89012+++` | none (free text) | RF reference |
| `AddressFormat` | fields, order, required parts, one-line form, postal code lookup | street, number, box | Hungarian layout, settlement lookup | street, number, box, postcode, place |
| `IdentifierKind` | company register number, check, Peppol scheme | KBO, 0208; VAT 9925 | adószám | VAT scheme of the country |
| VAT number check | format and check digits | BE + mod 97 | as today (none) | format only (prefix + characters) |
| `ChartTemplate` | chart of accounts to load at company creation | `be_mar` | none (as today) | none |
| `ReportKind` | which reports exist and their routes | VAT return, client listing, intra-Community listing, 281.50, annual account | none | none |
| `BankStatementFormat` | read a statement file | CODA (later also camt.053) | none | camt.053 later (EU layer) |

Rules that are the same in every member state (EU list, `EL`/`XI`, IBAN
check, EN 16931 categories, Peppol VAT schemes) go to `country/eu.rs` and
`common/`, not into a pack.

The Belgian modules (`vat_return`, `vat_listings`, `fiches_28150`,
`annual_accounts`, `year_end` MAR codes) stay where they are as modules: they
are large and have their own tables. Their pure Belgian rules move to
`country/be/`; the routes refuse with "not available for this country" when
the company's pack does not list the report. The 1.2 MB NBB JSON and the VAT
grid JSON move to `country/be/packs/` unchanged.

### Screens

- `GET /country/pack` returns the company's pack: country, reports, address
  format (fields, order, required, lookup yes/no), identifier kinds, whether
  a payment reference is shown, VAT category list.
- The menu shows the report items from `reports`. The address form and view
  are built from the address format instead of `HUNGARY` checks. The tax form
  takes the category list and the legal texts from the server.
- An address of a customer abroad uses the format of the customer's country
  (the server sends the formats of all packs plus the neutral one; they are
  small).
- The default country of new records becomes the company's country instead of
  "HU" (`lib/defaults.ts`; the last chosen country stays remembered).

### Neutral pack

For every country without its own pack: EU VAT rules through `TaxRules` with
European categories, no legal texts, RF reference, generic address, VAT
number checked for format only, no chart template, no national reports. With
it, a company in any EU country can already invoice, post and send Peppol.

### Hungarian pack and upstream

The Hungarian code moves to `country/hu/` with the same behaviour, so the
upstream developer can take the pack design without losing anything
(phase E). The Hungarian tax categories and address layout are his; they are
moved, not rewritten.

## Steps

Each step is a separate merge; all existing tests stay green without changing
what they expect.

| Step | Content | Size |
|---|---|---|
| A0 | Golden files: generate today's output for a fixed test company in BE and in HU and store it under `backend/testing/golden/`: invoice and quote PDF (text via `pdftotext`, `backend/testing/pdf/snapshots` already exists for PDFs), Intervat XML, client listing and intra-Community XML, Belcotax JSONL, NBB XBRL (m87-f, m81-f, m07-f, m01-f), Peppol UBL invoice and credit note, address one-liners. One test compares; every later step must keep it green. | small, 1 agent |
| A1 | `country/` skeleton: trait, registry, neutral pack, `eu.rs` (one EU list replacing the three), `pack_for` replacing `pack_on`. No behaviour change. | small |
| A2 | Belgian rules into `country/be/`: VAT number, KBO (one copy), NRN, OGM (one copy for make and read), legal texts on the server, reverse charge default from the company's country (fixes the "BE" assumption in `purchase_invoices/calc.rs:229`). | medium |
| A3 | Payment reference interface: OGM for BE, RF for the neutral pack, none for HU; the invoice keeps storing the reference it was finalized with. | small |
| A4 | Address format interface: BE, HU (Hungarian layout and settlement lookup), neutral; server `Display` and input checks from the format; `GET /country/pack`; address form and view from the format. | large (server + screens) |
| A5 | Tax rules interface: categories per pack (Hungarian list in HU, EN 16931 elsewhere), legal text, `fits_country` gone; tax form from the pack. Prepares the tax engine (align with upstream's VAT engine work first). | medium |
| A6 | Reports and bank formats per pack: menu items from `reports`, routes refuse outside BE, CODA as a `BankStatementFormat`, MAR as a `ChartTemplate` (offered at company creation). | medium |
| A7 | Peppol identifiers via `IdentifierKind` (0208/9925 in BE, VAT scheme elsewhere); default country of new records = company's country. | small |

Order: A0 first (no refactor without the safety net), then A1, then A2-A7
in this order; A4 is the largest and can be split into server and screens
(two agents as in earlier sections).

## How we check

- Golden files (A0) for all generated output; the comparison runs in
  `cargo test`.
- All existing server and screen tests unchanged.
- Arelle on the XBRL of the four models, the Intervat XSD on the XML, the
  Belcotax schemas on the JSONL, the Peppol/EN 16931 rules on the UBL, as in
  sections 7 to 9.
- Browser test with the test company in BE and a second test company in HU
  and in NL (neutral pack): addresses, tax form, menu, an invoice.

## Decisions for the owner

| Nr | Question | Proposal |
|---|---|---|
| 1 | Countries without a pack (e.g. the Netherlands before phase D): neutral pack so they can already invoice? | yes |
| 2 | RF reference (international) also offered for Belgian invoices, as a choice next to OGM? | no in phase A (pure refactor); later as a setting |
| 3 | Hungarian code moved to an HU pack now, or left in place? | move now, same behaviour; good for upstream |
| 4 | Belgian reports (VAT return, listings, 281.50, annual account) hidden in the menu for companies outside Belgium? | yes |
| 5 | Default country of new records: the company's country instead of "HU"? | yes |
| 6 | Order of the steps: A0 golden files first, then A1 to A7 as above? | yes |
