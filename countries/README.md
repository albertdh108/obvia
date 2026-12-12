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
| other `.json` files | dated data: VAT rates, legal mentions, chart of accounts, return grids, parameters |

A country without a complete pack cannot be chosen for a new company. The
screen then says: "There is no country pack for <country> yet. Send us the
data (VAT rates, chart of accounts, legal mentions, ...) and we build the
pack, or build it yourself", with a link to this file.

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
mentions; the last day of the period for VAT returns and listings; 31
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

1. Make the folder `countries/<cc>/` with `pack.json` (`"complete": false`)
   and a `README.md` with the legislation and its sources.
2. Add the folder to `PACK_FILES` in `backend/src/countries/mod.rs`.
3. Add the data (VAT rates, chart of accounts, legal mentions) and the code
   of the pack in `backend/src/countries/`.
4. Set `"complete": true` once a company can work with it: invoices, VAT
   return, the reports the law asks for.

Send the data or a pull request to the project if you want us to build it.
