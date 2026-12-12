# Belgium

Complete pack (`docs/country-pack.md`). Data here, code in
`backend/src/countries/be.rs`.

Facts marked "to verify" are to be checked against the source before they
are relied on.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| Minimum chart of accounts (MAR) | KB 21 October 2018, annex 1 | yes, `be_mar` (479 accounts) |
| Bookkeeping: journals, gap-free numbering, posted entries cannot be changed | WER book III title 3 (to verify: art. III.82-III.89) and KB 21 October 2018 | yes (section 3) |
| Retention of books and documents: 10 years | to verify: WER art. III.86 and WBTW art. 60 | not enforced yet (decision 11) |
| Invoice content, structured reference | WBTW art. 53 and KB nr. 1 art. 5; structured reference: Febelfin standard | yes (section 4) |
| E-invoicing B2B via Peppol, compulsory from 1 January 2026 | law of 6 February 2024 (to verify) | yes (section 7) |
| E-reporting of invoices | to verify: planned from 2028 | no |
| VAT return via Intervat | WBTW art. 53 and KB nr. 1 art. 18 (to verify) | yes (section 8) |
| Client listing, intra-Community listing | KB nr. 23 (to verify), WBTW art. 53sexies | yes (section 8) |
| Fiches 281.50 via Belcotax-on-web | WIB 92 art. 57 and 30bis (to verify); threshold 250 euro per year | yes (section 9) |
| Annual account to the National Bank (XBRL) | WVV art. 3:1-3:12, KB 29 April 2019 | yes (section 9), taxonomy 26.0 |
| Bank statements (CODA) | Febelfin CODA 2.x | yes (section 6) |

## Files

| File | Content | Dated by |
|---|---|---|
| `versions.json` | which file applies from which date: chart of accounts, VAT return grids, NBB taxonomy | its own entries |
| `chart_mar.json` | minimum chart of accounts (479 accounts, nl and fr) | `versions.json`, key `mar` |
| `vat_return_grids.json` | grids of the periodic VAT return (form 625), sources per rule in `docs/vat-return.md` | `versions.json`, key `form_625` |
| `annual_accounts/26.0.15/` | NBB models m87-f, m81-f, m07-f, m01-f and `lists.json`, derived from the CBSO taxonomy 26.0.15 (source: National Bank of Belgium; regenerate with `backend/testing/nbb/taxonomy.py`), and `mapping.json` (MAR accounts to rubrics, by hand) | `versions.json`, key `cbso_taxonomy` |
| `fiche_28150.json` | threshold (250 euro) and boxes 2060-2063 | entries |
| `legal_mentions.json` | mention per VAT category on invoices, in nl, fr, en, hu; served by `GET /api/countries/legal_mentions?country=BE&date=` | entries |
| `nis_countries.json` | Statbel NIS country codes for Belcotax-on-web (a code list, not dated) | – |

The screens still have the legal mentions in their language files
(`taxes.be_legal_text`) until step A5; a test checks that both say the same.
The database checks the 281.50 boxes with its own list (migration
20261213090000); a change of boxes needs a migration too.
