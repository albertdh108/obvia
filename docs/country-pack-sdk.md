# Country Pack SDK

How to add a country to Obvia as a crate of its own, without changing the
core (ADR 0017). The built-in packs (Belgium, Hungary) and the fictional
pack Freedonia (`backend/crates/pack-freedonia`) follow the same rules;
Freedonia is the worked example of this guide. The rules a pack must
follow in law and in data are in [country-pack.md](country-pack.md).

## What a pack is

A pack is a Rust type that implements `obvia::countries::sdk::CountryPack`.
Every method has a default that means "the country has no such rule", so
a pack only writes what its country has. Everything a pack needs is
re-exported by `obvia::countries::sdk`; a pack crate imports nothing else
from the core.

| Method | What | Data type |
|---|---|---|
| `country` | ISO 3166-1 alpha-2 code | |
| `selectable` | whether a new company may choose the country (only a complete pack) | |
| `vat_rates(on)` | the VAT or GST rates installed for a new company, valid on a date | `Dated<VatRate>` |
| `tax_categories` | national tax categories; `None`: the European ones (UNCL5305) | `NationalTaxCategory` |
| `vat_return(on)` | the return form valid on a date: one version per form change | `VatReturnPack` |
| `vat_return_due_days` | days after the period by which the return is due | |
| `legal_mentions(on)` | the mention per tax category on invoices | `Dated<LegalMention>` |
| `payment_reference`, `creditor_reference` | the reference on own invoices; reading a supplier's (RF is read by default) | |
| `late_payment` | interest rates, fixed indemnity, consumer limits, public holidays | `LatePaymentRules` |
| `chart_templates`, `chart_template(name, on)` | the chart of accounts (JSON: `code`, `name_nl`, `name_fr`, `name_en`) | |
| `setup` | currency, languages, identifiers, default accounts, bank account, time zone of a new company | `Setup` |
| `stock_valuation` | the accounts of stock valuation entries | `StockValuationRules` |
| `asset_rules` | depreciation rules per date, disposal accounts, suggested asset models | `AssetRules` |
| `receivable_prefixes`, `payable_prefixes` | trade receivable and payable accounts | |
| `address_format` | the address form | `AddressFormat` |
| `reports`, `bank_formats` | country reports and bank formats the core has adapters for | `REPORTS`, `CODA` |

Dated data: every rule that changes with the law is a `Dated<T>` with a
`key`, `valid_from`, an optional `valid_to` and its `source` (the law,
a URL, a note). `DatedList::parse` reads a JSON list and refuses overlaps
per key. The core asks for the version valid on the date of the document,
so a rate change or a new return form is a new entry, never an edit.

Optional adapters: e-invoicing (Peppol) and filing (the Belgian Intervat
XML) are Cargo features of the core (`peppol`, `be-intervat`); a filing
adapter for a new country is a crate or feature of its own, built only by
the operators who need it.

## Step by step

1. **Create the crate.** `backend/crates/pack-<name>/Cargo.toml` with
   `obvia = { workspace = true }` (no default features) and `serde_json`,
   `chrono`. The workspace picks it up (`crates/*`).
2. **Put the data in files.** `data/setup.json`, `data/vat_rates.json`,
   one file per version of the return form, `data/chart.json`. Embed them
   with `include_str!` and parse them once (`LazyLock`). Name the source of
   every rule; mark what is still to be verified.
3. **Implement the trait.** Start with `country`, `selectable` (false
   until the pack is complete), `setup`, `vat_rates`, `tax_categories`;
   then the return, the chart and the rest.
4. **Run the conformance kit** in the crate's tests:

   ```rust
   #[test]
   fn conforms() {
       obvia::countries::sdk::conformance::assert_conforms(&MyPack);
   }
   ```

5. **Write tests from the law**: each rate change, each new form, each
   identifier check, with the article in the test name or comment.
6. **Register the pack.** The application (or a test) calls
   `obvia::countries::sdk::register(&MyPack)` once at start. A duplicate
   country code or a code that is not two capital letters is refused. Add
   the crate as an optional dependency and feature of `obvia-app` and call
   `register` in `register_hooks` when the pack is ready for companies.
7. **Make it selectable** only when it is complete (country-pack.md,
   "complete"), and add `countries/<cc>/pack.json` and `README.md` if the
   pack's data lives in the shared `countries/` folder.

## The conformance kit

`obvia::countries::sdk::conformance::check(pack)` returns the problems of a
pack on a set of dates (2010 to 2027); `assert_conforms` panics with them.
Belgium and Hungary pass it in the core's tests
(`countries::sdk::tests::the_built_in_packs_conform`), Freedonia and every
built-in pack again in Freedonia's tests. It checks:

| Area | Rule |
|---|---|
| Identity | an ISO code of two capital letters; not the legacy pack |
| Tax categories | unique codes, group `taxable`, `exempt`, `out_of_scope` or `free_of_charge` |
| Reports, bank formats | only those the core has (`REPORTS`, `CODA`) |
| Setup | required when selectable; ISO 4217-shaped currency; languages with screen translations; known identifiers and account settings; a valid time zone; the chart template offered and holding every default account |
| VAT rates | on every date: valid on that date, a percentage, exactly one default, a known category, a text in every language of the pack; at least one rate when selectable |
| Legal mentions | valid on the date, a known category |
| VAT return | the pack's country, valid (`VatReturnPack::validate`), every grid of the rules on the form, a due date; required when the pack has the report `vat_returns` |
| Chart | valid JSON, unique codes, the stock accounts and receivable/payable prefixes present |
| Late payment | numbers; a Saturday is not a working day |
| Assets | models with years; a numeric degressive factor |
| References | the pack reads back its own payment reference; the RF reference is read |
| Address | a format has fields |

## Freedonia, the worked example

`backend/crates/pack-freedonia` is a fictional country outside the EU
(code XF, from the user-assigned range): the Freedonian dollar (FDD), a
GST of 15 % that becomes 16 % on 1 July 2026, national categories S
(standard), Z (zero-rated exports) and E (exempt), a GST return with two
versions (the second adds a signed adjustment field G9), an RF payment
reference, a chart of 13 accounts and a check of the local GST number
(`gst_number_valid`). It uses only `obvia::countries::sdk`, is never
selectable and is not registered by the server: only its tests register
it. Its data is fictional and says so in every source.

## Limits of the SDK today

- Identifiers are the core's list (`vat_number`, `iban`); a national
  identifier check (Freedonia's GST number) is a function of the pack
  that the screens do not call yet.
- Country reports and bank formats are adapters of the core; a pack
  cannot bring a new report screen.
- Translations of the screens exist for nl, fr, en and hu only.
