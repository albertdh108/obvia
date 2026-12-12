# Netherlands pack (phase D)

Design of phase D of `docs/risks-and-roadmap.md`: completing the Dutch
country pack on branch `land-nl`, so that a Dutch company can be set up,
invoice, post, and file its VAT return and ICP listing. The general design
of country packs is in `docs/country-pack.md`; this document only adds what
is Dutch.

Facts marked "to verify" have not been confirmed against an official
source and are not relied on until step D0 confirms them. No article
number or rubriek code in this document is invented: each one was read in
the source named next to it, or carries "to verify".

## Where we stand

State on 12 December 2026, branch `land-nl` (182f22f7), on top of `main`
(b16002ce).

| Piece | Where | State |
|---|---|---|
| Legislation for ERP software | `countries/nl/README.md` | written in A8, many "to verify" |
| VAT rates 21 % / 9 % / 0 % and categories, dated (19 % and 6 % before) | `countries/nl/vat_rates.json` | done, source Wet OB 1968 art. 9 |
| btw-id, KvK-nummer, OIN with Peppol EAS codes | `countries/nl/identifiers.json` | format only, "to verify" |
| Address form (street first, "1012 AB") | `countries/nl/address.json` | done, "to verify" |
| `pack.json` | `complete: false` | country cannot be chosen |
| Pack code (`backend/src/countries/nl.rs`), `setup.json`, chart | none | phase D |
| VAT return, ICP, Peppol NL, XAF, bank import, year-end | none | phase D |

## What "complete" means for NL

The criterion of `docs/risks-and-roadmap.md` (phase D), made concrete:

| # | A Dutch test company can... | Checked against |
|---|---|---|
| 1 | be created through onboarding, with the RGS-aligned chart, taxes and journals installed | the chart's RGS codes against the RGS release named in `versions.json` |
| 2 | issue invoices and credit notes with every mention of Wet OB art. 35a, and a payment reference | art. 35a, one fixture per mention |
| 3 | apply the KOR (no VAT on invoices, no deduction) when the owner chooses it | Wet OB art. 25a |
| 4 | post sales, purchases and bank lines (camt.053) | the existing accounting tests |
| 5 | produce the OB-aangifte figures per rubriek, in the order of the form, for manual entry in Mijn Belastingdienst Zakelijk | the current form and its explanation (Belastingdienst) |
| 6 | produce the ICP-opgaaf per customer and period | Wet OB art. 37a and the Belastingdienst explanation |
| 7 | send and receive Peppol invoices with NL identifiers that pass the NPa validation artefacts | the artefacts of the Nederlandse Peppol Autoriteit |
| 8 | export an XAF audit file that validates against the official XSD | the XSD of the Belastingdienst |
| 9 | show the micro or small balance sheet for the KvK deposit | BW Boek 2 art. 395a and 396 |
| 10 | pass a review by a Dutch accountant | the accountant's written remarks |

Not part of "complete" (later phases): filing through Digipoort, depositing
through SBR, OSS, income tax and corporate tax returns, payroll.

## Sources read

| Source | Used for |
|---|---|
| Wet op de omzetbelasting 1968 (BWBR0002629), official XML of 1 January 2026 at repository.officiele-overheidspublicaties.nl | art. 9, 25, 25a, 25b, 34, 35a, 37a |
| Algemene wet inzake rijksbelastingen (BWBR0002320), official XML | art. 52 lid 4 |
| Burgerlijk Wetboek Boek 2 (BWBR0003045), official XML of 1 July 2026 | art. 394, 395a, 396 |
| [Belastingdienst, invullen rubrieken](https://stichtingenvereniging.belastingdienst.nl/aangifte/aangifte-omzetbelasting/invullen-rubrieken/) (updated 21 September 2026) and [Ik moet btw-aangifte doen](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/ik-moet-btw-aangifte-doen-hoe-vul-ik-die-in) | rubrieken 1a-1e, 2, 3, 4a, 4b, 5a, 5b |
| [Belastingdienst, btw-id en ob-nummer](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/btw-identificatienummer-en-omzetbelastingnummer) | btw-id versus OB-nummer |
| [Belastingdienst, tijdvak opgaaf ICP](https://www.belastingdienst.nl/wps/wcm/connect/bldcontentnl/belastingdienst/zakelijk/btw/zakendoen_met_het_buitenland/goederen_en_diensten_naar_andere_eu_landen/opgaaf_icp/tijdvak_opgaaf_icp/tijdvak_opgaaf_icp) | ICP periods and threshold |
| [Belastingdienst, KOR voorwaarden](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/kor-voorwaarden) | KOR practice |
| [Logius, aansluiten op Digipoort](https://www.logius.nl/domeinen/gegevensuitwisseling/digipoort/documentatie/handleiding-aansluiten-voor-bedrijven); [ODB test facilities](https://odb.belastingdienst.nl/en/test-facilities-for-software-developers/) | Digipoort requirements |
| [KvK, deponeren micro en klein](https://www.kvk.nl/deponeren/jaarrekening-deponeren-bedrijfsklasse-micro-en-klein/), [deponeren met SBR](https://www.kvk.nl/deponeren/deponeren-met-sbr/), [nummers in het handelsregister](https://www.kvk.nl/over-het-handelsregister/nummers-in-het-handelsregister/) | year-end, KvK numbers |
| [Betaalvereniging, payment reference](https://www.betaalvereniging.nl/en/knowledge-base/special-accounts-and-services/payment-reference/), [camt.053](https://www.betaalvereniging.nl/en/knowledge-base/standards-in-payments/camt-053/) | payment reference, bank statements |
| [Rabobank formats](https://www.rabobank.nl/bedrijven/service/online-bankieren/informatie-over-bestandsformaten), [ING formats](https://www.ing.nl/zakelijk/betalen/betalingen-doen/bestandsformaten/index.html), [ABN AMRO choice of format](https://www.abnamro.nl/nl/zakelijk/producten/betalen/sepa/rapportages/keuze-formaat.html) | bank export formats |
| [referentiegrootboekschema.nl](https://www.referentiegrootboekschema.nl) | RGS structure and versions |
| [SRA on XAF 4.0 consultation](https://www.sra.nl/nieuwsoverzicht/2024/consultatieversie-auditfile-financieel-4-xaf-beschikbaar) (4 Nov 2024) | XAF versions |

Vendor pages (Exact, AFAS, SnelStart, econnect) were read only to find
official sources; where a fact rests on a vendor page alone, it is marked
"to verify".

## Chart of accounts (RGS-aligned)

Owner decision (December 2026): Obvia writes its own Dutch chart that
follows the structure and reference codes of the RGS (Referentie
GrootboekSchema). The RGS file itself is not shipped (it has no licence,
see `countries/nl/README.md`).

What RGS is, as far as it matters here:

- A hierarchy of reference codes (for example a code starting with `B` for
  balance sheet and `W` for profit and loss) in levels; level 4 is the
  level of ledger accounts, level 5 holds movements (to verify the exact
  level definitions on referentiegrootboekschema.nl).
- RGS MKB is the subset for small and medium enterprises: RGS up to level 4,
  plus a five-digit account number and account name per code (to verify:
  the consultation documents of 2026 describe it so; the official RGS MKB
  description is to be read in D0).
- Releases: RGS 3.9 was published on 11 December 2026 (read in A8 on
  referentiegrootboekschema.nl); 3.8 is the version most software supports
  today (to verify).
- XAF 4.0 carries the RGS code per ledger account (to verify, see XAF
  below), so a chart with RGS codes is needed for the audit file too.

Our chart:

| Field | Content |
|---|---|
| account number | our own numbers, four digits, grouped as Dutch accountants expect (0 fixed assets ... 8 revenue, 9 results; to verify against common practice in D0) |
| name | our own Dutch names, plus English, French and Hungarian through the existing translation mechanism |
| `rgs_code` | the RGS reference code (level 4) the account maps to; one RGS code may have several of our accounts |
| type, VAT category default | as in the BE chart |

The subset: the accounts a small Dutch company needs (MKB subset, about
150 to 250 accounts; to size in D1), not all of RGS. The file
`countries/nl/chart_nl.json` states in its header and in `versions.json`:
"Own chart of Obvia. Structure and reference codes aligned to RGS version
3.9 (referentiegrootboekschema.nl). Not the RGS file." A test checks that
every `rgs_code` is a well-formed code and, against a local copy of the RGS
release that is not committed, that it exists in that release.

Whether using the reference codes themselves (not the file) needs
permission is not stated anywhere (to verify; decision 2).

## VAT rates

Already in `countries/nl/vat_rates.json` (A8), read in Wet OB 1968 art. 9:

| Key | Rate | From | Source |
|---|---|---|---|
| standard | 19 % | 2002-01-01 | art. 9 lid 1 (earlier text) |
| standard | 21 % | 2012-10-01 | art. 9 lid 1 |
| reduced | 6 % | 2002-01-01 | art. 9 lid 2 onderdeel a (earlier text) |
| reduced | 9 % | 2019-01-01 | art. 9 lid 2 onderdeel a |
| Z0 | 0 % | | art. 9 lid 2 onderdeel b |
| K, AE, G, E | intra-Community supply, reverse charge, export, exempt | | categories of `countries/eu/vat_categories.json` |

Nothing to add in phase D except the KOR (below), which is a company
setting, not a rate.

## VAT return (OB-aangifte)

### Rubrieken

The return has rubrieken 1 to 5 with letters. Labels as read on the
Belastingdienst pages named in the last column; the turnover column is
"Bedrag waarover omzetbelasting wordt berekend", the VAT column
"Omzetbelasting".

| Rubriek | Label | Columns | Read on |
|---|---|---|---|
| 1a | Leveringen/diensten belast met hoog tarief | turnover and VAT | Belastingdienst (both pages) |
| 1b | Leveringen/diensten belast met laag tarief | turnover and VAT | Belastingdienst |
| 1c | Leveringen/diensten belast met overige tarieven behalve 0% | turnover and VAT (to verify) | Belastingdienst |
| 1d | Privégebruik | VAT (to verify whether also turnover) | Belastingdienst |
| 1e | Leveringen/diensten belast met 0% of niet bij u belast | turnover | Belastingdienst |
| 2a | label to verify ("Verleggingsregeling binnenland"; the buyer reports VAT shifted to him) | turnover and VAT (to verify) | Belastingdienst (rubriek 2 heading only) |
| 3a | label to verify (export outside the EU) | turnover | Belastingdienst (text only) |
| 3b | label to verify (supplies to or services in EU countries; ties to the ICP) | turnover | Belastingdienst (text only) |
| 3c | Installatie/afstandsverkopen binnen de EU | turnover | search result, to verify |
| 4a | Leveringen/diensten uit landen buiten de EU | turnover and VAT (to verify) | Belastingdienst |
| 4b | Leveringen/diensten uit landen binnen de EU | turnover and VAT (to verify) | Belastingdienst |
| 5a | Verschuldigde btw (rubrieken 1 t/m 4) | VAT, computed | Belastingdienst |
| 5b | Voorbelasting | VAT | Belastingdienst |
| 5c | Subtotaal (5a minus 5b) | computed | vendor pages only, to verify |
| 5d | Vermindering volgens de kleineondernemersregeling | to verify; vendor pages say it no longer applies since 2020 | vendor pages only, to verify |
| 5e | Schatting vorige aangifte(n) | manual | vendor pages only, to verify |
| 5f | Schatting deze aangifte | manual | vendor pages only, to verify |
| 5g | Totaal te betalen / terug te vragen | computed | vendor pages only, to verify |

Other rules read on the Belastingdienst pages: amounts may be rounded to
whole euros in the taxpayer's favour; negative amounts get a minus sign;
1d only in the last return of the year. Periods (quarter by default, month
or year on request) and deadlines are to verify.

### Mapping by data

The same grid engine as Belgium (`docs/vat-return.md`): every posting line
gets its rubriek amounts at posting time, computed from
`countries/nl/vat_return_grids.json`, and the return sums them. Draft rules
(each to confirm in D0 against the official explanation):

| Line | Turnover rubriek | VAT rubriek |
|---|---|---|
| sale S 21 % | 1a | 1a |
| sale S 9 % | 1b | 1b |
| sale Z (0 %), and domestic sale under reverse charge (AE, region NL) | 1e | – |
| sale E (exempt) | none (to verify: exempt supplies are not reported) | – |
| sale K (intra-Community goods) and AE services to EU businesses | 3b | – |
| sale G (export) | 3a | – |
| distance sale / installation in another EU country | 3c | – |
| purchase with VAT shifted to us, domestic | 2a | 2a, and the deductible part in 5b |
| purchase from an EU supplier (goods or services, self-assessed) | 4b | 4b, and the deductible part in 5b |
| purchase from outside the EU with self-assessment (services; import with art. 23 permit, to verify) | 4a | 4a, and the deductible part in 5b |
| deductible VAT on domestic purchases | – | 5b |
| private use | manual 1d | manual 1d |

Differences with the Belgian engine, found in this design:

1. **Credit notes**: in NL a credit note lowers the same rubriek (negative
   amount), where Belgium has separate grids (49, 64, ...). The engine
   stores amounts "positive as reported in the grid". The NL pack needs
   signed amounts. This is a core change: per the phase D rule it is made
   in the core first (on `main`), with the Belgian output unchanged.
2. **Whole euros**: the return view rounds per rubriek in the taxpayer's
   favour; the stored line amounts stay in cents.
3. **Manual rubrieken**: 1d, 5e, 5f (and 5d if it still exists) are typed
   in, like Belgian grids 61, 62, 91.
4. **No XML** in phase D: the output is a screen and a PDF in the order of
   the form, for manual entry (see Filing).

## Filing

| Way | What it needs | Fit for phase D |
|---|---|---|
| Manual entry in Mijn Belastingdienst Zakelijk | the company logs in (eHerkenning or DigiD, to verify which for which legal form) and types the figures over; the Belastingdienst page names this as the digital return | yes: Obvia shows the rubrieken in form order with the totals |
| Digipoort (system to system) | XBRL message by the Nederlandse Taxonomie (Belastingdienst part); PKIoverheid services certificate from a certificate provider (costs money; Logius states two to three months minimum lead time for connecting); connection request with Logius; ODB support subscription (free) and tests on the Aansluit Suite Digipoort and pre-production; for a hosted service sending for its customers, an authorisation per customer (to verify) | no: later phase |

Proposal: manual entry first, Digipoort later, as decision 3. The ICP
listing follows the same choice.

## ICP-opgaaf

Read in Wet OB 1968 art. 37a:

- Who: the business that supplies goods to EU businesses (tabel II,
  onderdeel a, post 6), goods in triangulation (art. 17b), services taxed
  at the customer in another member state (art. 6 lid 1 with art. 196 of
  the VAT directive), and call-off stock (art. 3b). Not a KOR business
  (art. 25a lid 1 is named as an exception).
- Period: calendar month; a quarter at the business's choice when the
  goods supplies stay under the amount set by ministerial regulation, in
  the quarter and the four before it (lid 3); services may always be
  quarterly (lid 4). The Belastingdienst page names € 50,000 per quarter.
- Content: the data of art. 264 and 265 of the VAT directive: per customer
  the btw-id and the total, split by type (goods, triangulation, services).
- Deadline: the law says the last day of the month after the period; the
  Belastingdienst page speaks of two months (conflict, to verify).

In Obvia: built from the stored rubriek lines of 3b (the same lines the
Belgian intra-Community listing reads), per customer, with the customer's
btw-id recorded on the document. A check shows when the ICP total differs
from rubriek 3b. Output: screen and CSV for manual entry, filed with the
OB-nummer (see Identifiers).

## KOR (kleineondernemersregeling)

Read in Wet OB 1968 art. 25, 25a and 25b (text of 1 January 2026):

| Rule | Article |
|---|---|
| Established in NL, jaaromzet in Nederland at most € 20,000: may choose exemption | 25a lid 1 |
| What counts as jaaromzet in Nederland | 25 lid 1 onderdeel a, lid 2 |
| No deduction of input VAT; no VAT of any kind on the invoice | 25a lid 4 |
| Applies after notification, from the first period starting at least four weeks after receipt | 25a lid 5 |
| Below an amount set by ministerial regulation, and never registered: no notification needed, and exempt from art. 34, 34c-35b and 37a | 25b |
| EU-KOR for businesses established elsewhere in the EU (€ 100,000 in the Union) | 25a lid 2 |

To verify: the text that the invoice should carry (art. 35a lid 1 onderdeel
l asks for "enige aanduiding" of an exemption), whether a KOR business files
returns, and the minimum period before leaving the KOR (two Belastingdienst
pages disagree).

In Obvia: a dated company setting "KOR from ... to ...". While on: sales
get category E with the KOR mention, purchase VAT is booked as cost, the
VAT return and ICP menus are hidden, and a counter shows the jaaromzet in
Nederland of the year with a warning near € 20,000 (crossing it ends the
KOR at once, per the Belastingdienst).

## Invoice requirements (Wet OB art. 35a)

Art. 35a lid 1 lists the compulsory mentions, onderdelen a to p and
further (read in the 2026 text): date of issue; sequential number in one or
more series; btw-id of the supplier; btw-id of the buyer when the buyer
owes the VAT or for an intra-Community supply; full name and address of
both; quantity and nature of goods or extent and nature of services; date
of supply or advance payment when it differs from the invoice date; the
taxable amount per rate or exemption, the unit price without VAT, and
discounts; the rate; the VAT amount; "factuur uitgereikt door afnemer" for
self-billing; an indication of the exemption or intra-Community supply;
"btw verlegd" when the buyer owes the VAT; data of a new means of
transport; "bijzondere regeling reisbureaus"; the margin-scheme mentions.

Most are already printed by the core invoice. The NL pack adds the texts as
data (`countries/nl/legal_mentions.json`, as BE has), per VAT category, with
the article as source. To verify in D0: the rest of art. 35a (simplified
invoice) and the invoice deadline.

## Peppol NL

| Item | Value | State |
|---|---|---|
| KvK-nummer | EAS 0106 | in `identifiers.json`, to verify against the EAS code list |
| OIN (public bodies) | EAS 0190 | in `identifiers.json`, to verify |
| btw-id | EAS 9944 | in `countries/eu/identifier_schemes.json` |
| Dutch format | NLCIUS, the Dutch CIUS of EN 16931; SI-UBL 2.0 is its UBL form | managed by the Nederlandse Peppol Autoriteit (NPa), to verify on peppolautoriteit.nl |
| Is BIS Billing 3.0 enough? | an NLCIUS invoice is also a valid BIS 3.0 invoice; Dutch public buyers accept SI-UBL 2.0 or BIS Billing 3.0 (UWV's requirements say so) | to verify with the NPa for B2G in general |
| Validation | NPa published new validation artefacts for SI-UBL 2.0 and BIS 3 in May 2026, compulsory from 17 August 2026 | secondary source only, to verify |

Proposal (decision 11): send Peppol BIS Billing 3.0, as Obvia does for
Belgium, with the NL identifiers (KvK as legal entity, endpoint KvK or
OIN); add the NLCIUS customisation only if a receiver requires it. Tests
run the NPa artefacts on our output (if their licence allows using them in
tests; to verify). Receiving uses the existing access point.

## Payment reference

| Option | What | Fit |
|---|---|---|
| Betalingskenmerk | Dutch reference of 7 to 16 digits, may include a check digit and a length code (Betaalvereniging); legacy of the acceptgiro, which banks no longer process | old; not proposed |
| RF creditor reference | ISO 11649, "RF" + two check digits + up to 21 characters; the Betaalvereniging describes it and its standard Betaalinstructie allows it in place of the 16-digit reference | proposed; already in the EU level (`countries/eu`, A2) |
| None | invoice number in the free description | fallback |

To verify: that the business and personal banking apps of ING, Rabobank and
ABN AMRO accept an RF reference in the betalingskenmerk field. The
reference is recognised on bank lines through the structured remittance of
camt.053 (below).

## Address format

In `countries/nl/address.json` (A8): street, house number with addition,
postcode, place; postcode written "1234 AB" (four digits, space, two
letters). To verify against PostNL: the exact layout on an envelope,
capitals for the place, and the letter pairs that are not used.

Two additions:

1. **Huisnummertoevoeging** as its own field (for example "20" and "A"),
   because Dutch registers (BAG, KvK) keep it apart. The address interface
   of A5 already supports per-country fields (to confirm in D2 that no core
   change is needed).
2. **Lookup by postcode and number** from the BAG (Basisregistratie Adressen
   en Gebouwen, Kadaster); licence and terms of the open data to verify.
   Proposed for later (decision 12).

## Identifiers

| Number | Format | Check | Use |
|---|---|---|---|
| KvK-nummer | 8 digits | no published check digit; KvK only says "eight digits" | invoice (customary), Peppol 0106 |
| Vestigingsnummer | 12 digits, no longer derived from the KvK-nummer | none | not used in phase D |
| btw-id (btw-identificatienummer) | NL + 9 digits + B + 2 digits | no public algorithm found; format check plus VIES | invoice, ICP (customer's), Peppol 9944 |
| OB-nummer (omzetbelastingnummer) | the same number without "NL"; for a sole trader it contains the BSN | – | only towards the Belastingdienst: return and ICP |
| OIN | 20 digits (to verify) | – | public buyers, Peppol 0190 |

Since 1 January 2020 a sole trader has a btw-id that is not the OB-nummer;
the btw-id goes on invoices and to customers, the OB-nummer only to the
Belastingdienst (Belastingdienst page above). For a BV both are the same
number (to verify). Because the OB-nummer of a sole trader holds the BSN, it
is personal data: Obvia does not store it as long as filing is manual
(decision 7). The old elfproef on nine digits applied to the old numbers
and is not used, so that no valid new btw-id is refused.

## XAF audit file

| Version | State |
|---|---|
| XAF 3.2 | from 2014, adjustments in 2017 (SRA, relaying the Belastingdienst) |
| XAF 4.0 | consultation version published by the Belastingdienst in November 2024 (SRA); final version and XSD location to verify on odb.belastingdienst.nl |
| 1 January 2027 | "only XAF 4.0 accepted": stated by one vendor (AFAS) only, to verify |

Proposal (decision 8): build only XAF 4.0, after D0 confirms the final
XSD. It carries the RGS code per account (to verify), which the chart
provides. The export: header, company, ledger accounts with RGS codes,
customers and suppliers, VAT codes, periods, opening balance, journals and
transactions of one fiscal year. A test validates the export against the
XSD (the XSD is kept out of the repository until its terms are known).

## Retention

| Rule | Period | Source |
|---|---|---|
| Administration | 7 years | AWR art. 52 lid 4 (read) |
| Data on immovable property | 10 years | to verify: Wet OB art. 34a |
| OSS administration | 10 years | Wet OB, the articles on the special schemes (to verify the numbers) |

As data in `countries/nl/retention.json`; enforcement (blocking deletes)
comes later for all countries (decision 11 of `country-pack.md`).

## Bank import

| Bank | Formats | Note |
|---|---|---|
| Rabobank | camt.053 and MT940 | Rabobank states it ends support for MT formats on 15 November 2026 and advises camt.053.001.08; camt.053.001.02 stays supported until at least November 2029 |
| ING | CAMT.053, MT940, CSV, PDF | no end date for MT940 found |
| ABN AMRO | MT940 or CAMT.053, the customer chooses | advises camt.053 for its richer data (separate payment reference) |
| Betaalvereniging | guidelines for uniform camt.053 in NL | |

Proposal (decision 9): read camt.053 (versions .001.02 and .001.08) and not
MT940. camt.053 is ISO 20022 and used across the EU, so the reader belongs
to the EU level, next to CODA in the BE pack; the matching (structured
reference, RF) and the posting are the existing bank code of
`docs/banking.md`. A Dutch company has no CODA.

## Year-end

Read in BW Boek 2 (text of 1 July 2026):

| Rule | Article |
|---|---|
| The legal entity deposits its annual accounts at the handelsregister within eight days after adoption, in the way of Handelsregisterwet 2007 art. 19a | 394 lid 1 |
| Micro: two of three on two balance dates in a row: assets at most € 450,000, net turnover at most € 900,000 (amounts from 13 March 2024), fewer than 10 employees | 395a lid 1 |
| Small: assets at most € 7,500,000, net turnover at most € 15,000,000, fewer than 50 employees | 396 lid 1 |

KvK: micro, small and medium entities deposit digitally in XBRL (SBR),
micro and small since fiscal year 2016; a micro entity deposits a limited
balance sheet, a small one a shortened balance sheet with notes; deposit
through the KvK portal for micro and small, or through software with a
PKIoverheid certificate; KvK also names a limit of twelve months after the
fiscal year. Only legal entities deposit (BV, NV, cooperative, ...), not a
sole trader or partnership (to verify for the VOF and CV).

Proposal (decision 10): in phase D, Obvia shows the micro and small balance
sheet (and notes skeleton) from the RGS codes, for entry in the KvK portal
by hand. Producing and sending XBRL through SBR (KvK taxonomy in the
Nederlandse Taxonomie) is large and comes later, like Digipoort. To verify
in D0: what the KvK portal still accepts by hand.

## Steps

Each step is one commit series on `land-nl`; core changes go to `main`
first and `land-nl` is rebased on it.

| Step | Content | Size |
|---|---|---|
| D0 | Verify: every "to verify" of this document and `countries/nl/README.md`, with official sources (current OB form and explanation, ICP deadline, KOR invoice text, XAF 4.0 final XSD and date, RGS MKB description, NPa rules and artefacts licence, PostNL address rules, KvK portal); results into the READMEs and this document | small (research) |
| D1 | Chart: `countries/nl/chart_nl.json` (own numbers and names, RGS 3.9 codes), `versions.json`, `setup.json` (taxes, journals), `backend/src/countries/nl.rs`; test of the RGS codes against a local, uncommitted copy of the release | medium |
| D2 | Identifiers and address: KvK and btw-id checks in the pack, huisnummertoevoeging field, onboarding fields for NL; i18n in nl, fr, en, hu | small |
| D3 | Invoice: `legal_mentions.json` per art. 35a, RF reference for NL invoices, KOR setting with turnover counter | medium |
| D4a | Core (on `main`): signed amounts in the grid engine, Belgian golden files unchanged | small |
| D4b | OB-aangifte: `vat_return_grids.json` for NL, view and PDF in form order, whole euros, manual rubrieken | medium |
| D5 | ICP-opgaaf: per customer and period from the 3b lines, check against 3b, CSV | small |
| D6 | Peppol NL: KvK and OIN endpoints, NL fixtures, NPa validation in tests | medium |
| D7 | camt.053 reader at EU level, RF recognition, bank import for NL companies | medium |
| D8 | XAF 4.0 export with XSD validation | medium |
| D9 | Year-end: micro and small balance sheet from the RGS codes, for the KvK portal | small |
| D10 | Test company end to end, review by a Dutch accountant, `complete: true`, merge into `main` | small (plus the review) |

Order: D0 first (no code on unverified rules), then D1-D3, D4a before D4b,
then D5-D9 in any order, D10 last.

Later, not in phase D: Digipoort for the OB-aangifte and the ICP-opgaaf,
XBRL deposit through SBR, OSS, postcode lookup from the BAG, MT940.

## How we check

- Per step: cargo fmt, clippy, `cargo test --lib`, the database tests, the
  frontend checks; Belgian and Hungarian golden files byte-identical.
- NL golden files for the test company (invoice PDF, Peppol UBL, return
  view, ICP CSV, XAF) once D3-D8 stand.
- Every rule in the data files carries its source; `all_dated_data_is_valid`
  covers `countries/nl`.
- What the user sees: the return and ICP screens next to the official form,
  and the PDF invoice, checked by eye, not only by tests.

## Decisions for the owner

| Nr | Question | Recommendation |
|---|---|---|
| 1 | Align the chart to RGS 3.9 and move to each new release through `versions.json`? | yes |
| 2 | Own account numbers and names, with only the RGS reference codes taken over (not RGS's numbers, names or file)? Ask the Taakgroep RGS anyway whether that is fine? | yes, and yes: send the question, but do not wait for the answer |
| 3 | VAT return and ICP: figures for manual entry in Mijn Belastingdienst Zakelijk in phase D, Digipoort later? | yes: Digipoort needs a paid PKIoverheid certificate, months of connecting and authorisations per customer |
| 4 | Signed amounts in the grid engine (credit notes lower the same rubriek), as a core change on `main` first? | yes |
| 5 | Payment reference for NL invoices: RF? | yes: no Dutch betalingskenmerk |
| 6 | KOR supported in phase D (setting, counter, no VAT on invoices)? | yes: many small Dutch businesses use it |
| 7 | OB-nummer not stored while filing is manual (it contains the BSN of a sole trader)? | yes |
| 8 | XAF: only version 4.0? | yes, once D0 confirms the final version |
| 9 | Bank import: camt.053 at EU level, no MT940? | yes: Rabobank ends MT formats, the others offer camt.053 |
| 10 | Year-end: balance sheet for manual entry in the KvK portal now, XBRL through SBR later? | yes |
| 11 | Peppol: BIS Billing 3.0 with NL identifiers, NLCIUS only when a receiver requires it? | yes, after D0 confirms with the NPa |
| 12 | Postcode lookup from the BAG: later, not in phase D? | yes |
| 13 | Who is the Dutch accountant for the review of D10? | the owner looks for one before D9; without the review the pack stays `complete: false` |
