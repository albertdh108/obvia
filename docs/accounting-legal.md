# Accounting: Belgian legal background

The rules of `docs/accounting.md` and where they come from. Status:
November 2026, official sources only. "Interpretation" marks a rule the law
does not state literally but that follows from it.

## Sources

| Short | Text | Link |
|---|---|---|
| WER | Code of Economic Law, book III, title 3, chapter 2 (art. III.82-III.95) | https://www.ejustice.just.fgov.be/cgi_loi/change_lg.pl?language=nl&la=N&cn=2013022819&table_name=wet |
| KB 2018 | Royal decree of 21 October 2018 executing art. III.82-III.95 WER (Belgian Official Gazette 29-10-2018), amended by art. 9:10 of the royal decree of 29 April 2019 | https://www.ejustice.just.fgov.be/eli/besluit/2018/10/21/2018014350/justel |
| WVV | Code of Companies and Associations | https://www.ejustice.just.fgov.be/cgi_loi/change_lg.pl?language=nl&la=N&cn=2019032309&table_name=wet |
| CBN 2010/10 | Advice of the Belgian Accounting Standards Board on the length of the financial year (update 2 April 2025) | https://www.cnc-cbn.be/sites/default/files/2025/draft/Update-2010-10_NL.pdf |

## Rules

| Rule | Reference |
|---|---|
| Double-entry bookkeeping is the standard. Simplified bookkeeping (financial, purchase and sales journals) is only for natural persons, organisations without legal personality, VOF and ordinary CommV with a turnover of at most EUR 500,000; a BV, NV or CV always keeps double-entry books. | art. III.84-III.85 WER; art. 1-3 KB 2018 |
| All transactions are recorded without delay, faithfully, completely and in chronological order, in one journal or in auxiliary journals, and posted methodically to the accounts. | art. III.84 WER |
| The chart of accounts follows the minimum chart of annex 1 of KB 2018; names may be adapted and unneeded accounts left out. | art. III.84 WER; art. 10-11 KB 2018 |
| Books are kept in chronological order, without blanks or omissions, each kind forming a continuous series. Gap-free numbering of posted entries per journal and financial year is the way Obvia meets this (interpretation). | art. III.87 § 1, III.88 WER |
| The material continuity, regularity and immutability of the entries must be guaranteed, also when the books are kept by computer; after a correction the original must stay readable. Obvia therefore never changes or deletes a posted entry and corrects with a reversal entry (interpretation). | art. III.87 § 2, III.88 WER; art. 4 KB 2018 |
| Every entry rests on a dated supporting document and refers to it. | art. III.86 WER |
| A financial year lasts 12 months; a longer or shorter year is exceptional and lasts at most 24 months minus one day. | art. 1:24 § 4 WVV; CBN 2010/10 |
| At least once a year an inventory is made, the accounts are reconciled with it and summarised in the annual accounts. | art. III.89-III.90 WER; art. 3:1 WVV |
| Books and supporting documents are kept for 7 years from 1 January of the year after the closing; the storage must keep the data unchanged and accessible for that whole period. The tax codes ask 10 years since the law of 20 November 2022 (books: WIB 92 art. 315; invoices: WBTW art. 60 §3); Obvia keeps the longer period (`countries/be/retention.json`, decision 35 in `country-pack.md`, approved by the owner on 26 Dec 2026; the accountant to confirm). | art. III.86, III.88 WER; art. 8 KB 2018; WIB 92 art. 315; WBTW art. 60 |

## Chart of accounts template

`countries/be/chart_mar.json` holds the minimum chart of
annex 1 of KB 2018 as amended in 2019: 479 accounts of classes 0 to 7 with
their official Dutch and French names. The official text was read from the
Belgian Official Gazette of 29-10-2018 (Dutch p. 82149-82178, French
p. 82179-82209) and compared with the Standards Board's consolidated version.

Changes to make the list usable as accounts:

- A range ("164 tot 165", "700 tot 707") becomes its first code (164, 700).
- The sub-accounts "...0", "...1" and "...9" under "550 tot 559" become 5500,
  5501 and 5509.
- 203 and 669 have no name in the decree and are left out.
- Footnote numbers are removed from the names.
- Four obvious errors in the official text are corrected: NL 444 "Te
  ontvangten" (now "Te ontvangen facturen"), NL 6631 (had the name of 6630),
  FR 7631 (now "immobilisations financières", as in the Dutch text) and FR
  643 "exploitations" (now "exploitation").

There is no official English version, so the template has no English names;
other languages get the Dutch names.
