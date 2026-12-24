# Belgium

Complete pack (`docs/country-pack.md`). Data here, code in
`backend/src/countries/be.rs` and `backend/src/countries/be/`.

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
| Enterprise number (KBO/BCE): 10 digits, check digits 97 minus the first 8 modulo 97 | WER art. III.17 (to verify) | yes, `be/kbo.rs` |
| National register number: 11 digits, check digits 97 minus the first 9 modulo 97, with a 2 in front for births from 2000 | law of 8 August 1983 (to verify) | yes, `be/nrn.rs` (fiche 281.50) |
| Late-payment interest between enterprises: ECB rate plus 8 points, per half year; fixed indemnity of 40 euro per invoice | law of 2 August 2002, art. 5 and 6; rates from the FPS Finance notices in the Belgian Official Gazette | yes, `late_payment.json` (follow-up, `docs/followup.md`); the 2026 rates to verify |
| Consumer debts: first reminder free, waiting period of 14 calendar days from the working day after an e-mail or the third working day after a letter, damage caps (20 / 30 + 10 % / 65 + 5 %, at most 2 000 euro), interest at most the legal rate of art. 5 | WER book XIX, art. XIX.2-XIX.4 (law of 4 May 2023, in force 1 September 2023) | yes, `late_payment.json`, only when the contract has the damages clause (follow-up setting) |
| Public holidays (working days): 1 January, Easter Monday, 1 May, Ascension, Whit Monday, 21 July, 15 August, 1 November, 11 November, 25 December | law of 4 January 1974 on public holidays, art. 1 | yes, `backend/src/countries/be/holidays.rs` (Easter computed), for the waiting period of book XIX |
| Depreciation of fixed assets by companies: from 1 January 2020 prorata temporis in the first year and no degressive method; before, degressive at most twice the linear rate and at most 40 % | WIB 92 art. 196 § 2 and art. 64, law of 25 December 2017 (to verify against the coordinated text) | yes, `assets.json` (`docs/assets.md`), checked when an asset is confirmed |
| Stock and asset accounts: 340 / 6094 for goods, 7630 / 6630 for gains and losses on realisation | KB 21 October 2018, annex 1 (MAR) | yes, `stock_valuation.json`, `assets.json`; to confirm by the accountant |

## Files

| File | Content | Dated by |
|---|---|---|
| `versions.json` | which file applies from which date: chart of accounts, VAT return grids, NBB taxonomy | its own entries |
| `chart_mar.json` | minimum chart of accounts (479 accounts, nl and fr) | `versions.json`, key `mar` |
| `vat_return_grids.json` | grids of the periodic VAT return (form 625) from October 2021, sources per rule in `docs/vat-return.md` | `versions.json`, key `form_625` |
| `vat_return_grids_2010.json` | the same grids before October 2021, with grid 91 (December advance, abolished) | `versions.json`, key `form_625` |
| `annual_accounts/26.0.15/` | NBB models m87-f, m81-f, m07-f, m01-f and `lists.json`, derived from the CBSO taxonomy 26.0.15 (source: National Bank of Belgium; regenerate with `backend/testing/nbb/taxonomy.py`), and `mapping.json` (MAR accounts to rubrics, by hand) | `versions.json`, key `cbso_taxonomy` |
| `fiche_28150.json` | threshold (250 euro) and boxes 2060-2063 | entries |
| `legal_mentions.json` | mention per VAT category on invoices, in nl, fr, en, hu; served by `GET /api/countries/legal_mentions?country=BE&date=` | entries |
| `setup.json` | onboarding: euro, nl and fr, MAR, VAT number and IBAN asked, default accounts (400, 700, 4510, 440, 4110, 499), bank journal on 5500, time zone Europe/Brussels | – |
| `vat_rates.json` | rates installed at onboarding: 21, 12, 6, 0 % and the categories K, AE, G, E with their VATEX code | entries |
| `address.json` | address format: street, house number, box; four-digit postal code and municipality | – |
| `nis_countries.json` | Statbel NIS country codes for Belcotax-on-web (a code list, not dated) | – |
| `stock_valuation.json` | accounts proposed for a valued product category: stock 340, input and output 6094 | – |
| `assets.json` | dated depreciation rules for companies, gain and loss accounts 7630 / 6630, suggested asset models with MAR accounts and durations | its own entries (`valid_from`, `valid_to`) |

## What the pack offers

Only companies in Belgium get these; the menu hides them for other
companies and their routes refuse them (`GET /api/countries/company` tells
the screens).

| What | Key |
|---|---|
| Reports | `vat_returns`, `vat_listings`, `fiches_28150`, `annual_accounts` |
| Bank statement format | `coda` |
| Chart of accounts template | `be_mar` |

Companies whose country is not known (the hidden `legacy` pack) keep CODA
and `be_mar`, as before the packs, but get no reports.

Lookups use the date of the document: the entry date or the start of the
period for the VAT return grids, the last day of the income year for the
281.50 threshold and boxes. The NBB taxonomy is the one valid on the day
of filing (today).

The VAT grids, the 281.50 rules and the legal mentions apply from 1 January
2010: an early date so that older documents are covered, not the legal
start (to verify, see the source notes). Before it, the VAT return and the
281.50 report say that Obvia has no rules for that date.

The screens still have the legal mentions in their language files
(`taxes.be_legal_text`) until step A5; a test checks that both say the same.
The database checks the 281.50 boxes with its own list (migration
20261213090000); a change of boxes needs a migration too.
