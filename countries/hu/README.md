# Hungary

Complete pack: the Hungarian behaviour of upstream Obvia (`docs/country-pack.md`).
Data here, code in `backend/src/countries/hu.rs` and
`backend/src/countries/hu/`.

Facts marked "to verify" are to be checked against the source before they
are relied on.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT categories (AK, AAM, TAM, KBAET, ...) | Áfa tv. (Act CXXVII of 2007; to verify: § 82 and annex 3) | yes, `tax_categories.json` |
| VAT rates 27, 18, 5 % | Áfa tv. § 82 (to verify) | no: entered by the user as tax rates |
| Real-time invoice reporting to the tax authority (NAV Online Számla) | to verify: Áfa tv. and NGM decree 23/2014; compulsory for all invoices since 2021 | no |
| Chart of accounts | to verify: Számviteli tv. (Act C of 2000) and its government decree | no Hungarian chart |
| Retention of accounting documents: 8 years | to verify: Számviteli tv. § 169 | not enforced yet |
| Address layout (public space type, building, stairway, floor, door) | postal practice (to verify: Magyar Posta addressing rules) | yes, `address.json` |
| Payment reference | none prescribed | none: no Belgian structured reference on Hungarian invoices (decision 12) |

## Files

| File | Content | Dated by |
|---|---|---|
| `pack.json` | country, name, complete | – |
| `address.json` | address format: three types (full address, land registry number, PO box), public space name and type, building, stairway, floor, door; postal-code lookup | – |
| `setup.json` | onboarding: forint, Hungarian, adószám asked; no chart, so no default accounts and no bank journal | – |
| `vat_rates.json` | rates installed at onboarding: AK 27, 18, 5 % and AAM (to verify) | entries |
| `tax_categories.json` | the Hungarian VAT categories with their group in the tax form and the section of the act | – |

## What the pack offers

| Part | Where |
|---|---|
| Address line ("HU1132 Budapest, Váci út 1111. A épület, ...") | `backend/src/countries/hu/address.rs` |
| Postal-code lookup: the settlement last saved with the postal code | `backend/src/countries/hu.rs` (`settlement_by_postal_code`) |
| VAT categories: a tax in Hungary takes a Hungarian category, elsewhere a European one | `tax_categories.json`, served in `GET /api/countries` |
| Invoices | no payment reference |
| Reports, bank formats, chart templates | none |

## What is missing

- NAV Online Számla: the real-time reporting of every invoice to the tax
  authority. Without it a Hungarian company cannot invoice lawfully with
  Obvia.
- A Hungarian chart of accounts template.
- The Hungarian VAT return, and the VAT rates as dated data.

The owner will discuss these with the upstream developer (kovacsdavid/obvia),
who wrote the Hungarian part.
