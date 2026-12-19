# Countries

The legal rules Obvia applies, as data, one folder per country. Design:
`docs/country-pack.md`.

## Three levels

| Level | Holds | Where |
|---|---|---|
| Core | what knows no country: double entry, journals, documents, contacts, stock, bank lines, and the engines that read the data below | `backend/src` |
| EU | what is the same in all member states: VAT directive categories, EN 16931, Peppol, IBAN, RF reference, VIES | `countries/eu/` |
| Country | only what is specific to one country | `countries/<cc>/` (ISO 3166-1 alpha-2, lower case) |

A fact is written once, at the lowest level where it holds. A country folder
refers to `eu/` and does not repeat it.

The server embeds these files at compile time (`include_str!` in
`backend/src/countries/`); nothing is read at run time. The screens get
country data from the server, never from their own copy.

## Country folder

| File | Content |
|---|---|
| `pack.json` | `country` (ISO code), `name`, `complete`: only a complete pack can be chosen for a company |
| `README.md` | the legislation that bears on ERP software, with sources, and what Obvia implements |
| `address.json` | the address format of the country (below) |
| `setup.json` | only for a complete pack: what onboarding installs and asks (currency, languages, chart template, identifiers, default accounts, bank journal account) |
| `vat_rates.json` | only for a complete pack: the VAT rates a new company gets, dated |
| `tax_categories.json` | only for a country with VAT categories of its own (Hungary): code and group in the tax form; without it the European categories apply |
| other `.json` files | dated data: VAT rates, legal mentions, chart of accounts, return grids, parameters |

A country without a complete pack cannot be chosen for a new company. The
screen then says: "There is no country pack for <country> yet. Send us the
data (VAT rates, chart of accounts, legal mentions, ...) and we build the
pack, or build it yourself", with a link to this file.

## Address format

`<cc>/address.json` says how an address is entered and written in the
country; `address.json` in this folder is the international format, used for
an address in a country without a pack (customers and suppliers can be in
any country). The server serves them with `GET /api/countries`; the address
form and the one-line address are built from them.

| Field | Meaning |
|---|---|
| `line_style` | how the address is written on one line: `street_first` ("Kerkstraat 20 bus 3, BE-3400 Landen") or `hungarian` ("HU1132 Budapest, Váci út 1111. ...") |
| `types` | address types the country has: `full_address`, and in Hungary also `topographic_number` and `mailbox`; the first is the default |
| `postal_code_lookup` | the place is filled in from the postal code |
| `fields` | the fields in the order of the form: `field` (column), `label` (key of the screens' language files), `required`, `types` (the address types that have the field; absent: all), `placeholder` or `placeholder_key` |
| `source` | where the layout comes from |

Postal code and place are required in every format.

## Law as dated data

A legal parameter is a list of entries. Each entry is one version of a rule:

```json
{
  "vat_rates": [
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
| `key` | stable name of the rule within the list; entries with the same key are versions of one rule |
| `valid_from` | first day the version applies (ISO date, required) |
| `valid_to` | last day, inclusive (optional) |
| `source` | `law` (act and article, required), `url`, `note` |
| other fields | the value: a rate, an amount, a text per language, a table |

Lookup: for a key and a date, the version with `valid_from <= date` and
(`valid_to` absent or `date <= valid_to`). A version without `valid_to` ends
the day before the next version of its key begins. Versions of a key may not
overlap and may not leave a gap; a test (`countries::tests::all_dated_data_is_valid`)
checks every list under this folder.

Which date counts: the document date for VAT rates, categories and legal
mentions; the entry date for the grids of an entry and the first day of
the period for VAT returns and listings; 31
December of the income year for 281.50; the last day of the fiscal year for
the annual account; the install date for a chart of accounts.

## Change a rule (a law change)

1. Add a new entry with the same `key`, the new value, `valid_from` = the
   day the law applies, and the `source`. Do not edit or delete the old
   entry: documents dated before keep the old rule.
2. Add a test with a document dated before and one after the change.
3. Run `cargo test` in `backend/`. The golden files
   (`backend/testing/golden/`) show what changed in the output; rewrite them
   only on purpose (see the README there).

## Add a country

1. Make the branch `land-<cc>` from `main`, and on it the folder
   `countries/<cc>/` with `pack.json` (`"complete": false`) and a
   `README.md` with the legislation and its sources. The server finds the
   folder by itself (`backend/build.rs`); the tests check the data of every
   unfinished pack.
2. Add the data (VAT rates, chart of accounts, legal mentions) and the code
   of the pack in `backend/src/countries/`.
3. Set `"complete": true` once a company can work with it: invoices, VAT
   return, the reports the law asks for. Then the branch is merged into
   `main`.

Send the data or a pull request to the project if you want us to build it.

## Country packs in progress

`main` holds only finished packs. An unfinished pack lives on its own
branch `land-<cc>` (the branch of the packs work plus that one country) and
is merged into `main` when it is complete. On such a branch the country can
be seen in the list of countries but not chosen for a company.

| Country | Branch | Status | Missing before it is complete |
|---|---|---|---|
| Netherlands | `land-nl` | README with the legislation (Wet OB 1968, AWR), dated VAT rates (21/19 %, 9/6 %, 0 %), address format; design and verification in `docs/country-nl.md` (D0); own chart aligned to RGS 3.9 (244 accounts), `setup.json` and pack code (D1); btw-id and KvK checks, house number addition (D2); invoice mentions, RF reference, KOR with periods, the turnover per line and the previous year (D3, review fixes, issue #4); OB-aangifte and opgaaf ICP (D4, D5); Peppol NL with KvK and OIN (D6); camt.053 (D7); XAF 4.0 (D8); micro and small balance sheet for the KvK (D9) | test company end to end and review by a Dutch accountant (D10), with the open points of `docs/country-nl.md` ("Before D10") |
| Germany | `land-de` | README with the legislation (UStG, AO § 147), dated VAT rates (19/16 %, 7/5 %, 0 % photovoltaics), SKR 03 and SKR 04 (98 accounts each, decision 9), identifiers, address format | verify the "to verify" facts; German in the screens or a decision on the language; pack code and `setup.json`; XRechnung and ZUGFeRD; UStVA and ZM via ELSTER; GoBD export |
| France | `land-fr` | README with the legislation (CGI, LPF, Code de commerce: to verify, Legifrance was not readable), dated VAT rates (20, 10, 5.5, 2.1 %), the PCG (ANC list 2025, 836 accounts), identifiers (SIREN, SIRET, TVA), address format | verify the articles; a chart loader for a chart in French only; number-first address line; pack code and `setup.json`; CA3 and FEC; e-invoicing through an approved platform |

Each country's own `README.md` on its branch has the details and the sources.
