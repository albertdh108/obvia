# Country packs (phase A)

Design of phase A of `docs/european-standard.md`, as restructured with the
owner on 11 December 2026: the legal rules of each country live as dated data
in a top-level `countries/` folder, in three levels (core, EU, country), and
the company's country chooses them.

Phase A does two things:

- **Belgium and Hungary**: move the existing code and data into the new
  structure. This is a refactor: nothing the user sees changes, and Belgian
  and Hungarian output (screens, PDFs, Intervat XML, listings, Belcotax JSONL,
  NBB XBRL, Peppol UBL) stays byte for byte the same.
- **Netherlands, Germany, France**: folder, README with the legislation that
  matters for ERP software, and basic data (VAT rates, a chart of accounts
  where we may ship one). Their declarations and e-invoicing come in later
  phases.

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
| Menu: VAT returns, listings, 281.50, annual account | `frontend/src/components/apps.tsx` (items with a `report` key) | shown only when the pack has the report |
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

### What is already data

The VAT return (`vat_return/packs/be.json`) and the annual account
(`annual_accounts/packs/be/`) are already data plus an engine. Phase A takes
that pattern, moves the data to `countries/` and puts one registry above it.

## Three levels

| Level | Holds | Where |
|---|---|---|
| Core | what knows no country: double entry, journals, documents, contacts, stock, bank lines, posting, the engines that read the data below | `backend/src` (no country code in it after phase A) |
| EU | what is the same in all member states, stated once | `countries/eu/` (data), `backend/src/countries/eu/` (code) |
| Country | only what is specific to one country | `countries/<cc>/` (data), `backend/src/countries/<cc>/` (code) |

Rule: a fact is written once, at the lowest level where it holds. A country
pack refers to the EU level and does not repeat it (e.g. the EU list of
member states, the EN 16931 categories, the RF reference).

## Folder layout

```
countries/                     data, in English names, read by the server
  README.md                    the three levels, file format, how to change a rule
  eu/
    README.md                  VAT directive, EN 16931, Peppol, SEPA, VIES; sources
    member_states.json         ISO code, VAT prefix (EL for GR, XI), dated (e.g. GB until 2020-12-31)
    vat_categories.json        S, Z, E, AE, K, G, O, L, M (UNCL5305) with their EN 16931 meaning
    identifier_schemes.json    Peppol EAS codes per scheme (0208, 9925, 0106, ...)
  be/
    pack.json                  country, complete yes/no, files of the pack
    README.md                  legislation for ERP software, sources, what Obvia implements
    vat_rates.json             21, 12, 6, 0, dated
    legal_mentions.json        mention per VAT category and language, dated
    chart_mar.json             minimum chart of accounts (today be_mar.json)
    vat_return.json            Intervat grids (today vat_return/packs/be.json)
    parameters.json            281.50 threshold, retention periods, ...
    annual_accounts/           NBB models and mapping (today annual_accounts/packs/be/)
    nis_countries.json         Belcotax country codes
  hu/
    README.md
    vat_rates.json, tax_categories.json (AK, AAM, TAM, ...), address.json
  <cc>/                        an unfinished pack: on its own branch land-<cc>
    README.md, vat_rates.json, chart_*.json where allowed (see below)
```

Code stays in `backend/src`:

```
backend/src/countries/
  mod.rs        registry: pack_for(country) -> &'static dyn CountryPack; dated lookup
  data.rs       include_str! of every file under countries/, parsed once (LazyLock)
  eu/           member states, VIES format check, RF reference, IBAN
  be/  hu/  nl/  de/  fr/
```

The data is embedded at compile time (`include_str!`), as the VAT grids and
NBB models are today; no files are read at run time. Today the Docker build
context is `./backend` (`compose.yml:24`), so it cannot see `countries/`; step
A1 changes the context to the repository root (`dockerfile: backend/Dockerfile`).

Screens do not hold country data. They get it from the server:
`GET /countries` (all packs: address formats, VAT categories, identifier
kinds; small) and `GET /countries/company` (the company's pack: reports in
the menu, VAT rates, legal mentions). The Belgian legal texts now in the
locale files (`taxes.be_legal_text.*`) move to `countries/be/legal_mentions.json`.

## Law as dated data

Every legal parameter is an entry with a validity period and a source. A law
change is one new entry; nothing is edited or deleted, so an old document
keeps the rule of its own date.

```json
{
  "vat_rates": [
    {
      "key": "reduced_6",
      "rate": "6",
      "category": "S",
      "valid_from": "1971-01-01",
      "source": { "law": "WBTW, KB nr. 20, table A", "url": "https://..." }
    },
    {
      "key": "standard",
      "rate": "21",
      "category": "S",
      "valid_from": "1996-01-01",
      "source": { "law": "WBTW art. 37 and KB nr. 20 art. 1", "url": "https://..." }
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `key` | stable name of the parameter within the file; entries with the same key are versions of one rule |
| `valid_from` | first day the entry applies (ISO date, required) |
| `valid_to` | last day, inclusive (optional; open-ended when absent) |
| `source` | `law` (act, article), `url`, optional `note`; required |
| other fields | the value: a rate, an amount, a text per language, a grid table, a chart |

Lookup rule: for a key and a date, the entry with `valid_from <= date` and
(`valid_to` absent or `date <= valid_to`). Exactly one entry may match; a test
over all files fails when versions of a key overlap or leave a gap where the
rule must exist. An entry without `valid_to` ends the day before the next
version's `valid_from` when one is added later, so adding a version does not
require editing the old one.

Which date counts:

| Rule | Date |
|---|---|
| VAT rate, VAT category, legal mention | date of the document (invoice, credit note, purchase invoice) |
| VAT return grids, listings | last day of the period |
| 281.50 threshold and boxes | 31 December of the income year |
| Annual account models | last day of the fiscal year |
| Chart of accounts | the date it is installed; later versions are offered as additions, never replace accounts already used |
| Retention periods | the day of the delete: the rule in force when the data would be destroyed (`countries/<cc>/retention.json`) |

Large generated data that comes in versions from an authority (the NBB
taxonomy, the Belcotax schemas) keeps its own version name, and a small dated
index says which version applies from when.

What exists today changes form only: `be.json` (VAT grids) gets
`valid_from`/`source` around the current table; the 281.50 threshold
(`fiches_28150/rules.rs:38`, 250 euro) becomes an entry in
`be/parameters.json`. Output stays the same.

## READMEs

| README | Content |
|---|---|
| `countries/README.md` | the three levels, the file format and lookup rule above, how to add a law change (one entry, source, a test with a document before and after the date), how to add a country |
| `countries/eu/README.md` | what holds in every member state: VAT directive 2006/112/EC (categories, intra-Community supply, reverse charge), EN 16931 and Peppol BIS 3.0, SEPA and IBAN (ISO 13616), RF reference (ISO 11649), VIES, OSS/IOSS, ViDA (to verify: dates of e-reporting); sources |
| `countries/<cc>/README.md` | legislation that bears on ERP software, sources, status in Obvia (table: rule, source, implemented yes/no/later) |

### Legislation per country (content of the country READMEs)

Facts marked "to verify" are to be checked against the source before the
README is written; no article number is written without a source.

| Country | Relevant to ERP software | Status in Obvia |
|---|---|---|
| BE | retention of books and VAT documents 10 years (WIB 92 art. 315 and WBTW art. 60 §3 since the law of 20 November 2022; the WER asks 7 years, art. III.86 and III.88); entries posted are final (KB 21 Oct 2018 and the gap-free numbering of journals); Peppol e-invoicing B2B compulsory from 1 Jan 2026 (law of 6 Feb 2024, to verify), e-reporting later (to verify: 2028); VAT return via Intervat; client listing; intra-Community listing; 281.50 via Belcotax-on-web; annual account to the NBB (XBRL) | all implemented (sections 3-9); retention enforced 26 Dec 2026 (decision 35, approved by the owner on 26 Dec 2026) |
| HU | NAV Online Számla: real-time invoice reporting to the tax authority (to verify: compulsory for all invoices since 2021); retention 8 years (accounting act sec. 169; the start to verify); Hungarian VAT categories; address layout | categories and addresses implemented (upstream); retention enforced (decision 35, approved by the owner on 26 Dec 2026); no NAV reporting |
| NL | retention 7 years (to verify: AWR art. 52); auditfile XAF (to verify: XML Auditfile Financieel 3.2); OB-aangifte and ICP-opgaaf; RGS chart (Referentie GrootboekSchema); e-invoicing B2G via Peppol, B2B planned (to verify: date) | nothing yet (phase D) |
| DE | GoBD (immutable bookkeeping, procedure documentation, data access for audits); e-invoice reception compulsory since 1 Jan 2025, issuing in phases 2027/2028 (Wachstumschancengesetz, to verify); formats XRechnung and ZUGFeRD/Factur-X; UStVA via ELSTER (ERiC); retention 10 years for books, 8 for invoices (to verify: AO sec. 147 after the Bürokratieentlastungsgesetz IV) | nothing yet |
| FR | FEC file (Fichier des écritures comptables, LPF art. L47 A and A47 A-1, to verify); e-invoicing reform: reception for all from 1 Sep 2026, issuing by size from 2026/2027 via approved platforms (PA, formerly PDP) (to verify: final calendar); CA3 VAT return; Factur-X; retention 10 years for accounting documents (to verify: Code de commerce L123-22) | nothing yet |

### Charts of accounts we may ship

| Country | Chart | Licence | Ship? |
|---|---|---|---|
| BE | MAR (KB 21 Oct 2018, annex 1) | law, public | yes (already) |
| FR | PCG (ANC regulation 2014-03) | law, public | yes |
| NL | RGS (Referentie GrootboekSchema, SBR governance, Taakgroep RGS) | read in step A8: no licence or terms of use published, on the site or in the RGS 3.9 file | no, until the Taakgroep RGS allows redistribution (`countries/nl/README.md` on branch `land-nl`) |
| DE | SKR03 / SKR04 | Germany prescribes no chart of accounts by law; SKR03 and SKR04 are the standard charts of DATEV, with the account numbers German accountants expect. Odoo Community (`l10n_de`, LGPL-3) ships both | yes (decision 9): written by us from public sources in step A8, source noted; Odoo's files are not copied |
| HU | none in Obvia today | – | not in phase A |

## Design of the code

The trait, its data types, registration by a crate and the conformance
kit every pack must pass form the Country Pack SDK (ADR 0017): see
[country-pack-sdk.md](country-pack-sdk.md), with the fictional pack
Freedonia as worked example.

### The company's country chooses the pack

Today the country is derived from the company's VAT number, else its address
(`vat_return/record.rs:44`). After onboarding (below) the country is stored
explicitly with the company; existing companies get the derived country once,
in a migration. One function `countries::pack_for(conn)` replaces `pack_on`
and the scattered `== "BE"` / `== "HU"` checks.

A country without a pack cannot be chosen for a company (decision 1, owner
11 Dec 2026). There is no neutral pack that lets such a company invoice. The
country list shows the message "There is no country pack for <country> yet.
Send us the data (VAT rates, chart of accounts, legal mentions, ...) and we
build the pack, or build it yourself", with a link to `countries/README.md`
(how to add a country). The `eu/` level stays: it is shared data used by the
packs, not a pack of its own.

A pack can be chosen once it is marked complete (`complete: true` in its
`countries/<cc>/pack.json`). After phase A that is BE and HU; NL, DE and FR
then hold basic data and documentation only, each on its own branch
`land-nl`, `land-de`, `land-fr`, and are not selectable yet. `main` holds
only finished packs (`countries/README.md`, "Country packs in progress").

### Existing companies

Today every company works, whatever its country, with the rules that the
code applies by country:

| Company country today | Behaviour today |
|---|---|
| HU, or no owner profile yet (upstream default) | Hungarian address layout, Hungarian tax categories, "HU" defaults on the screens |
| BE | Belgian rules (sections 2-9) |
| any other | international address, EN 16931 categories, OGM on invoices, Belgian reports in the menu |

In practice only HU (upstream) and BE companies exist; the two local
companies on the owner's pc are both BE (checked 11 Dec 2026). The A1
migration stores the derived country. A company whose stored country has no
pack keeps the behaviour of the last row unchanged, through a `legacy`
pack that reproduces today's code exactly. `legacy` is never offered in the
country list. It is removed once no such company exists. A company without a
derived country (no VAT number, no address) gets no stored country: the
server derives it at run time as before (legacy pack while nothing is
known), until the owner chooses it in onboarding (step A7).

Since issue #7 the `legacy` pack is only for a company whose country is not
known at all (no stored country, none derivable: onboarding state
`Legacy`) or whose country without a pack is only derived from the owner
profile, not yet confirmed (it may still be corrected, e.g. a Belgian
company with a foreign address). A company whose country without a pack
(e.g. NL on `main`) is confirmed or chosen gets the `unsupported` pack: no reports, no bank formats, no chart
template, no payment reference, never Belgian rules. `GET
/api/countries/company` names what is missing (`unavailable_reports`, and
`legacy: true` for the legacy pack), so the screens say "not available for
your country" instead of showing a Belgian form. Final invoices of such a
company (and of a Hungarian one, decision 12) have no structured reference;
migration `20261223120100_payment_reference_by_pack` allows that.

A VAT return carries the country of the pack it was made with
(`vat_returns.country`, migration `20261223120000_vat_return_country`; the
returns from before are Belgian, the only grids Obvia had). It is shown,
checked, closed and filed with that pack only: there is no fallback to the
Belgian grids. A Belgian return of a company that is no longer on the
Belgian pack stays viewable with its Belgian grids (list, get, lines need
only `vat_returns:view`), but cannot be made, changed, closed or filed
(those routes need the pack's VAT return).

### Interfaces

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
    fn creditor_reference(&self, text: &str) -> Option<(&'static str, String)>;
}
```

| Interface | What it decides | BE | HU |
|---|---|---|---|
| `TaxRules` | category, rate applicable, legal mention, reverse charge default, from: seller country, buyer country, buyer is a business with a VAT number, goods or services, document date | EU categories, Belgian mentions, reverse charge when the supplier is EU outside BE | Hungarian categories |
| `PaymentReference` | make and check the reference on an invoice; find it in a bank line | OGM | none |
| `AddressFormat` | fields, order, required parts, one-line form, postal code lookup | street, number, box | Hungarian layout, settlement lookup |
| `IdentifierKind` | register number, check, Peppol scheme | KBO (0208), VAT (9925) | adószám |
| VAT number check | format and check digits | BE + mod 97 | as today |
| `ChartTemplate` | chart to install | MAR | none |
| `account_reference_scheme` | the scheme of the optional reference code on accounts (`accounting_accounts.reference_code`): the chart template fills it per account (`reference_code` in the template JSON), a user can set it on own accounts, an export reads it (XAF in NL) | none | none |
| `ReportKind` | reports and their routes | VAT return, listings, 281.50, annual account | none |
| `BankStatementFormat` | read a statement file | CODA | none |
| `creditor_reference` | whether a payment communication is a structured creditor reference, and its issuer, for the SEPA file (`docs/payments.md`); default ISO 11649 (RF, issuer ISO) | structured communication (issuer BBA), else RF | RF |
| `late_payment` | the late-payment rules for the follow-up ([followup.md](followup.md)): dated commercial interest rates per half year, the fixed indemnity for enterprises, the consumer waiting period (in working days, with the public holidays of the pack) and damage caps; `None`: no interest or indemnity on letters | `countries/be/late_payment.json` (law of 2 August 2002, WER book XIX) | none (open point) |
| `receivable_prefixes`, `payable_prefixes` | the account codes of trade receivables and payables for the aged balances and the partner ledger, besides the accounts of the invoicing settings | 400, 401 / 440, 441 | none (the settings accounts only) |
| `stock_valuation` | the accounts proposed for a valued product category (stock, input, output) ([stock-valuation.md](stock-valuation.md)); `None`: the user picks them | `countries/be/stock_valuation.json` (340, 6094, 6094) | none |
| `asset_rules` | dated depreciation rules for companies (degressive allowed, its maximum rate, prorata required), gain and loss accounts, suggested asset models ([assets.md](assets.md)); `None`: no check, no suggestions | `countries/be/assets.json` | none |

### Manual fields of the VAT return

The grids typed in by hand are declared by the pack, per dated version of
the VAT return (`countries/<cc>/vat_return_grids*.json`, `form`):

```json
"manual": ["61", "62", "91"],
"not_booked": ["61", "62"],
"manual_fields": [
  { "code": "61", "label": { "nl": "...", "fr": "...", "en": "...", "hu": "..." } },
  { "code": "91", "editable": false, "label": { "nl": "..." } }
]
```

| Key | Meaning | Default |
|---|---|---|
| `manual` | the grids typed in; they count in the totals | required |
| `manual_fields[].code` | one of `manual` (anything else is refused when the pack loads) | |
| `manual_fields[].label` | label per language; the screen falls back to its own | none |
| `manual_fields[].editable` | `false`: kept from an older form, shown and counted as stored, never changed (Belgium: 91 before October 2021) | `true` |
| `manual_fields[].signed` | negative amounts allowed (a correction) | `false` |
| `not_booked` | typed-in grids the settlement entry does not book, left out of the balance compared with the books (Belgium: 61, 62) | none |

A grid of `manual` without an entry in `manual_fields` gets the defaults, so
a pack only lists the grids that need a label or a rule. The server serves
the definition of the return's period as `manual_fields` on every return
(`GET /api/vat_returns/get`), checks `PUT /api/vat_returns/update`
against the same definition (an unknown grid: "Unknown grid"; a read-only
one: "This grid cannot be changed in this return"; the draft is not
touched), and the screen renders its input fields from it. The update takes
`{ id, updated_at, grids: { "<code>": "<amount>" } }`; only the grids named
change, "" clears one. Older clients that send `grid_61` and `grid_62` (or
any `grid_<code>`) are read the same way.

The Belgian screen keeps its own layout of the form (`GRID_SECTIONS` in the
frontend); a return of another pack is shown as a list of its grids with
the typed-in fields from the definition, until the pack brings a layout of
its own.

The Belgian modules (`vat_return`, `vat_listings`, `fiches_28150`,
`annual_accounts`, `year_end`) stay modules with their own tables; their
Belgian rules and data move to `countries/be/` and `backend/src/countries/be/`.
Their routes refuse with "not available for this country" when the
company's pack does not list the report.

## Onboarding

| Step | What happens |
|---|---|
| 1. First start | after creating the company (`manager/tenants`), the owner is sent to a short setup instead of an empty dashboard |
| 2. Country | the owner chooses the company's country among the complete packs; another country shows the message above with the link to `countries/README.md` |
| 3. Pack installs | chart of accounts (where the pack has one), VAT rates valid today, journals (sales, purchases, bank, miscellaneous, opening), the reports in the menu, the legal mentions on the rates; all in one transaction, and only on an empty company |
| 4. Identifiers | the form asks for the identifiers of that country: BE KBO number and VAT number; NL KVK and VAT; DE Steuernummer and USt-IdNr.; FR SIREN/SIRET and VAT; HU adószám; checked with the pack's rules; Peppol identifier derived |
| 5. Company data | name, address in the country's format, IBAN, fiscal year |
| 6. Done | the dashboard; the country cannot be changed once anything is posted |

Existing companies skip onboarding: the migration of step A1 stores their
derived country, and nothing is installed again.

## Steps

Each step is a separate merge; all existing tests stay green without changing
what they expect; the golden files of A0 stay identical.

| Step | Content | Size |
|---|---|---|
| A0 | Golden files: today's output for a fixed test company in BE and in HU, under `backend/testing/golden/`: invoice and quote PDF (text via `pdftotext`; `backend/testing/pdf/snapshots` exists for PDFs), Intervat XML, client and intra-Community listing XML, Belcotax JSONL, NBB XBRL (4 models), Peppol UBL invoice and credit note, address one-liners, tax form data. One test compares. | small |
| A1 | Structure: `countries/` with the three READMEs (top, eu, empty country READMEs), dated-data loader with the lookup rule and the overlap test, `backend/src/countries/` registry, `pack_for` replacing `pack_on`, company country stored (migration from the derived one), `legacy` pack for existing companies without a pack, Docker build context at the repository root | medium |
| A2 | `eu/`: member states (one list replacing the three), VAT categories, identifier schemes, RF reference, IBAN check, VIES format; `eu/README.md` with sources | small |
| A3 | `be/` data: MAR, VAT grids, NBB models and mapping, NIS codes, 281.50 threshold, VAT rates, legal mentions moved to `countries/be/` with `valid_from`/`source`; legal mentions served by the server instead of the locale files | medium |
| A4 | `be/` code: VAT number, KBO (one copy), NRN, OGM (one copy), CODA, reverse charge default from the company's country (`purchase_invoices/calc.rs:229`), reports and menu per pack, routes refused outside BE; `be/README.md` with legislation | medium |
| A5 | Address format interface for BE, HU and legacy; `GET /countries`; address form and view from the format; default country of new records = company's country | large (split server / screens) |
| A6 | `hu/`: Hungarian tax categories, address layout and settlement lookup moved into the HU pack, same behaviour, except that Hungarian invoices no longer get a Belgian structured reference (decision 12; HU golden files regenerated on purpose); `hu/README.md` | medium |
| A7 | Onboarding: choose country, install pack, identifiers per country | medium |
| A8 | `nl/`, `de/`, `fr/`: READMEs with legislation and sources, VAT rates, FR PCG chart, DE SKR03 and SKR04 (own data from public sources), NL RGS only if its terms allow; no declarations or e-invoicing | medium (mostly research) |

Order: A0 first (no refactor without the safety net), then A1-A8 in order.

A1 is built (12 Dec 2026): `countries/` with `pack.json` and README per
folder; `backend/src/countries/` with the dated-data loader (`dated.rs`), the
registry (BE and HU as shells, `legacy` for the rest) and the company
country; table `company_country`, filled once by migration
20261216090000 from the owner profile; `vat_return::record::pack_on` now
asks the company's pack. The Docker build context is the repository root;
`.dockerignore` there lets in only `backend/` (without `target`, local
scripts, tests and `backend/config/*.toml` except the examples, nor any
`.env*` or `*.pem` file) and `countries/`.
The stored country covers only companies that had an owner profile when
the migration ran; for the others (and every company made since) the
country is derived at run time until A7 writes the table at onboarding.
Column `derived` (true when the migration derived it, false when the owner
chose it) is not read yet; A7 uses it to ask the owner to confirm a
derived country. Performance (review of 12 Dec 2026): `pack_for` reads the
country on every call (one small query per request on the refused routes
and per posted entry); left as is, to cache when it shows.

A2 is built (12 Dec 2026): `countries/eu/` holds the member states (with
GB until 2020 and XI apart), the VAT categories and the Peppol identifier
schemes as dated data; `backend/src/countries/eu.rs` reads them and holds
the IBAN check and the RF reference. The three EU lists of the server are
gone; each caller gets the same answer as before (tested against the old
lists). Callers without a document date look up today's list; passing the
document date instead would change the answer only for documents before
2021 (GB, XI) or before July 2013 (HR), is done in step A4 (coordinator, 12 Dec 2026: nothing in real data
predates 2021, so it changes no output).

A8 is built (12 Dec 2026): `countries/nl`, `de` and `fr` have a README
with the legislation and its sources ("to verify" where the source could
not be read, Legifrance among them), dated VAT rates, identifiers and an
address format. FR ships the PCG from the ANC list 2025 (836 accounts);
DE ships SKR 03 and SKR 04 as the same 98 accounts, numbers checked
against DATEV's PDFs 2026, names written by us; NL ships no chart (RGS has
no published licence). The packs stay not complete; each README lists
what is missing. Tests: every chart in a `versions.json` is well formed;
the rates and address formats of the unfinished packs are consistent.
Owner decision (12 Dec 2026): `main` holds only finished work, so the three
packs live on the branches `land-nl`, `land-de` and `land-fr` (each this
branch plus that one country) until they are complete; the table
"Country packs in progress" in `countries/README.md` lists them. The server
finds the country folders by itself (`backend/build.rs`), so a land branch
adds only its own folder.

A7 is built (12 Dec 2026): onboarding. A company without a stored country
is sent to `/elso-inditas` (the database list and the user settings stay
reachable). Step 1: the country, among the complete packs; another one shows
the message with the link. Step 2: what the pack installs, and the language
where the pack has several (BE: nl, fr). Step 3: the identifiers of the
country (`setup.json`: BE VAT number and IBAN, HU adószám), the company and
its address in the country's format. Nothing is sent before the last step:
`POST /api/onboarding` checks everything (complete pack, number and address
of that country, language of the pack, IBAN) and then writes in one
transaction: the chart (MAR for BE, the code of the template loader), the
standard journals (the code of "create defaults") and a bank journal with the
IBAN, the VAT rates of `vat_rates.json` with the pack's legal mentions, the
default accounts and journals of the invoicing settings, the language, the
owner profile and `company_country` (not derived). Every step only adds what
is missing; a second request changes nothing, another country is refused
(409). A company whose country the migration derived (`derived`) only
confirms it once (`POST /api/onboarding/confirm`); nothing is installed. The
default currency of new records is the pack's (`GET /api/countries/company`),
forint while unknown. Tested on a new tenant in the dev environment.
`setup.json` also gives the company's `time_zone` (Europe/Brussels,
Europe/Budapest): the stock valuation and the fixed assets take the day of a
movement and "today" in it; Europe/Brussels when the pack has none.

A6 is built (12 Dec 2026): the Hungarian code is in the HU pack
(`backend/src/countries/hu.rs`, `hu/address.rs`, data in `countries/hu/`):
the address line, the postal-code lookup, the VAT categories
(`tax_categories.json`; the pack method `tax_categories`, also in
`GET /api/countries`, from which the tax form builds its list) and the sample
data of the print snapshot and the address test builder. The payment
reference comes from the pack (`payment_reference`): BE and `legacy` give
the structured reference, HU none (decision 12). Only the HU invoice golden
file changed (the reference and its "Közlemény" line are gone); the BE files
are unchanged. While the company is unknown, new records still start in
Hungary and in forint, as upstream. `countries/hu/README.md` lists what is
missing (NAV Online Számla, a Hungarian chart); the owner discusses that
with the upstream developer.

A5 is built (12 Dec 2026): each pack has an address format in
`countries/<cc>/address.json` (fields in order, required parts, label key,
address types, postal-code lookup; read by `backend/src/countries/address.rs`).
BE: street, house number, box, one type, no lookup. HU: the three Hungarian
types, the street type and the lookup. A country without a pack uses the
international format in `countries/address.json`. The server checks the
required parts and the types from the format; the address lines are
unchanged (golden files untouched). `GET /api/countries?date=` lists every
country with its pack status and format, the international format, the EU
member states on that date and the link to `countries/README.md`. The owner
profile refuses a country without a selectable pack ("Ehhez az országhoz még
nincs országcsomag", translated), unless the company is already there; the
screen shows the message with the link. Customers and suppliers can be in
any country. The address form and view are built from the format; new
records start in the company's country. The EU list in the purchase screen
is gone (server data). The tax form takes the legal mentions from
`GET /api/countries/legal_mentions` on today's date; the copy in the
language files and the test keeping both equal are removed. The CODA import
and the MAR button are hidden when the pack lacks them, and shown while the
pack is unknown.

A4 is built (12 Dec 2026): the Belgian rules have one copy each in
`backend/src/countries/be/`: the enterprise number (`kbo.rs`, used by the
VAT number, Peppol, fiche 281.50 and the annual account), the national
register number (`nrn.rs`) and the structured reference (`ogm.rs`, made on
invoices, read in CODA and the opening balance). The pack trait has
`reports`, `bank_formats` and `chart_templates`; BE has all four reports,
CODA and `be_mar`; HU has none; `legacy` has no reports but keeps CODA and
`be_mar`. A middleware refuses the report routes and the CODA import for a
company whose pack lacks them ("Ez a funkció nem érhető el a cég
országában", translated); `GET /api/countries/company` gives the pack and the
menu hides the report items. The reverse-charge default compares the
supplier with the company's country (Belgium when unknown) on the invoice
date. Lookups take the document date: entry date or period start for the
VAT grids and the EU list, the last day of the income year for 281.50. An
entry dated before the first grids gets none. Peppol identifiers and
the NBB taxonomy stay on today: they follow the day of sending or filing.
A Hungarian company cannot load `be_mar` (nor CODA, nor the Belgian
reports): intended, each country follows its own rules (decision 12).
Review fixes (12 Dec 2026): the first VAT grids, the 281.50 rules and the
legal mentions apply from 1 January 2010 (an early date, "to verify" in
their source notes), so older periods are not silently empty; a date
before them gets its own message ("Erre a dátumra az Obviában nincsenek
áfabevallási rovatok", "Erre az évre az Obviában nincsenek 281.50-es
szabályok") and a VAT return is created only when its own period has
grids. There is no grid set fixed at server start: every lookup goes by
date (cached per version). The customer screens show and load the 281.50
data only when the pack has the report; the menu shows the report items
while the pack is unknown and reads the pack again after the owner profile
is saved.

A3 is built (12 Dec 2026): the Belgian data moved to `countries/be/` (files
listed in its README): the MAR chart, the VAT return grids and the NBB
taxonomy files are versioned files behind the dated index `versions.json`;
the 281.50 threshold and boxes and the legal mentions are dated lists.
`backend/src/countries/be.rs` embeds and reads them; the modules ask it
(still with today's date until A4). The legal mentions are served by
`GET /api/countries/legal_mentions?country=BE&date=`. The screens still take
them from their language files; switching the tax form to the endpoint
needs loading state in the form and is done with the other screen changes
in A5. A test keeps the two copies equal until then.

A0 is built (11 Dec 2026): `backend/src/tenant/golden_tests.rs`, files and
how to rewrite them on purpose in `backend/testing/golden/README.md`. It
recorded one surprise: every final invoice gets a Belgian structured
reference, so a Hungarian invoice prints an OGM too. Decision 12: this ends
in step A6, with the HU golden file regenerated on purpose.
A5 and A6 touch the same address code and run one after the other.

## How we check

- Golden files (A0) in `cargo test` for all generated output.
- All existing server and screen tests unchanged.
- Arelle on the XBRL of the four models, the Intervat XSD, the Belcotax
  schemas, the Peppol/EN 16931 rules, as in sections 7 to 9.
- Dated data: the overlap test, and per changed rule a test with a document
  before and after the date.
- Browser test with a test company in BE, one in HU, and the onboarding message for a country without a pack (e.g. NL): onboarding, addresses, tax form, menu, an invoice.

## Decisions for the owner

| Nr | Question | Decision |
|---|---|---|
| 1 | Countries without a full pack get a neutral pack so they can already invoice? | decided (owner, 11 Dec 2026): no. A country without a pack cannot be chosen; the screen asks for the data or points to `countries/README.md` |
| 2 | RF reference (international) also offered for Belgian invoices, next to OGM? | decided (owner, 11 Dec 2026): no in phase A; later as a setting |
| 3 | Hungarian code moved to an HU pack now, same behaviour? | decided (owner, 11 Dec 2026): yes |
| 4 | Belgian reports hidden in the menu for companies outside Belgium? | decided (owner, 11 Dec 2026): yes |
| 5 | Default country of new records: the company's country instead of "HU"? | decided (owner, 11 Dec 2026): yes |
| 6 | Order of the steps: A0 golden files first, then A1-A8 as above? | decided (owner, 11 Dec 2026): yes |
| 7 | Data files in JSON (as today) rather than YAML or TOML? | decided (owner, 11 Dec 2026): JSON: no new parser, same as the existing packs |
| 8 | The company's country stored explicitly and fixed once something is posted? | decided (owner, 11 Dec 2026): yes |
| 9 | Germany: SKR03/SKR04 or a chart of our own? | decided (owner, 11 Dec 2026): the German pack ships SKR03 and SKR04 with their usual account numbers (what German accountants expect; Odoo Community `l10n_de`, LGPL-3, ships them too). No own HGB-based chart. In step A8 we write the data ourselves from public sources, with the source noted, and do not copy Odoo's files |
| 10 | Netherlands: ship RGS only after reading its terms of use; until then no NL chart? | decided (owner, 11 Dec 2026): yes |
| 11 | Retention periods only recorded as data in phase A (no blocking of deletes yet)? | decided (owner, 11 Dec 2026): yes; enforcement later (built 26 Dec 2026, decision 35) |
| 12 | Every final invoice gets an OGM today, also in a Hungarian company. Keep it in the HU pack? | decided (owner, 11 Dec 2026): no. Each country follows its own rules: in step A6 Hungarian invoices get no Belgian structured reference (the payment reference comes from the pack), and the HU golden file is regenerated on purpose |
| 35 | Retention (backlog 17): which periods, from when, and what is kept? | decided (owner, 26 Dec 2026): approved as proposed. Belgium 10 years for the books (WIB 92 art. 315; the WER asks 7) and for the invoices (WBTW art. 60 §3), Hungary 8 years for both (Szt. 169. §), in `countries/<cc>/retention.json`; the period runs from 1 January after the end of the fiscal year (books) or after the document date (documents); the rule of the day of the delete applies. A company is not deleted before the end of the period of its last fiscal year with a posted entry and its last final document; audit rows alone do not keep a company; a company whose pack has no rule (unknown country, a country without a pack) gets the longest period of the packs in the build, and none at all when no pack has one. Posted and final rows were already never deleted; TRUNCATE of them is now refused too. Still to confirm by the accountant: the Belgian transition from 7 to 10 years and the Hungarian start |
