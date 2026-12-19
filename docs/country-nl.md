# Netherlands pack (phase D)

Design of phase D of `docs/risks-and-roadmap.md`: completing the Dutch
country pack on branch `land-nl`, so that a Dutch company can be set up,
invoice, post, and file its VAT return and ICP listing. The general design
of country packs is in `docs/country-pack.md`; this document only adds what
is Dutch.

Facts marked "to verify" have not been confirmed against an official
source and are not relied on until they are. No article number or rubriek
code in this document is invented: each one was read in the source named
next to it, or carries "to verify". Step D0 (12 December 2026) checked the
facts in its scope; the results are in the section "Verification (D0)" at
the end and are worked into the sections above it.

## Where we stand

State on 12 December 2026, branch `land-nl` (182f22f7), on top of `main`
(b16002ce).

| Piece | Where | State |
|---|---|---|
| Legislation for ERP software | `countries/nl/README.md` | written in A8, many "to verify" |
| VAT rates 21 % / 9 % / 0 % and categories, dated (19 % and 6 % before) | `countries/nl/vat_rates.json` | done, source Wet OB 1968 art. 9 |
| btw-id, KvK-nummer, OIN with Peppol EAS codes | `countries/nl/identifiers.json` | format only; formats and EAS codes confirmed in D0, notes updated in D2 |
| Address form (street first, "1012 AB") | `countries/nl/address.json` | done, "to verify" |
| `pack.json` | `complete: false` | country cannot be chosen |
| Pack code (`backend/src/countries/nl.rs`), `setup.json`, chart | none | phase D |
| VAT return (D4b), ICP (D5) | `countries/nl/vat_return_grids.json`, `tenant/vat_listings/icp.rs` | built, `complete: false` |
| Peppol NL (D6) | `countries/nl.rs` (`peppol_registration`, `peppol_rules`), `backend/testing/golden/nl/` | built, checked against the NPa and BIS 3.1.0 rules, `complete: false` |
| Bank import (D7) | `tenant/bank_statements/camt053.rs`, NL `bank_formats` | built, `complete: false` |
| XAF 4.0 audit file (D8) | `tenant/audit_file/`, NL report `xaf` | built, validated against the XSD, `complete: false` |
| KvK filing figures (D9) | `tenant/kvk_filing/`, `countries/nl/balance_sheet_nl.json`, `size_classes.json`, NL report `kvk_filing` | built, `complete: false` |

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
- XAF 4.0 carries the RGS code per ledger account (`RGScode`, optional;
  confirmed in D0, see XAF below), so a chart with RGS codes is needed for
  the audit file too.

Our chart:

| Field | Content |
|---|---|
| account number | our own numbers, four digits, grouped as Dutch accountants expect (0 fixed assets ... 8 revenue, 9 results; to verify against common practice in D0) |
| name | our own Dutch names, plus English, French and Hungarian through the existing translation mechanism |
| `reference_code` | the RGS reference code (level 4) the account maps to; one RGS code may have several of our accounts. The generic account field of the core (`accounting_accounts.reference_code`); the NL pack gives the scheme, "RGS 3.9" |
| type, VAT category default | as in the BE chart |

The subset: the accounts a small Dutch company needs (MKB subset, about
150 to 250 accounts; to size in D1), not all of RGS. The file
`countries/nl/chart_nl.json` states in its header and in `versions.json`:
"Own chart of Obvia. Structure and reference codes aligned to RGS version
3.9 (referentiegrootboekschema.nl). Not the RGS file." A test checks that
every `reference_code` is a well-formed code and, against a local copy of the RGS
release that is not committed, that it exists in that release.

Whether using the reference codes themselves (not the file) needs
permission is not stated anywhere (to verify; decision 2).

### Chart as built (D1)

`countries/nl/chart_nl.json`, version `rgs` from 11 December 2026 in
`countries/nl/versions.json`:

| | |
|---|---|
| Groups | 44: classes 0 (fixed assets, equity, provisions, long-term debt), 1 (cash, receivables, current liabilities, taxes), 2 (clearing), 3 (inventories), 4 (operating expenses), 7 (cost of sales), 8 (revenue), 9 (financial result, income tax); subgroups of two digits |
| Posting accounts | 244, four digits, each under its group; names in Dutch, English, French |
| RGS | each posting account has one RGS 3.9 code of level 4 (`reference_code`), each code once; all from the MKB sheet with the filter "Basis"; balance codes (B) on classes 0-3, profit and loss codes (W) on 4-9 |
| Revenue | per kind (goods, services, own products) and per rubriek of the VAT return (1a, 1b, 1e, 3a, 3b, 3c), following the RGS codes; exempt and margin sales apart |
| VAT accounts | one per rubriek with VAT (1a, 1b, 1c, 1d, 2a, 4a, 4b) and 5b, as RGS has them |
| Loader | the existing chart loader reads it (`name_fr` is required there, so the chart has French names); the loader copies `reference_code` to the account (checked as on the account form), where a user can change it and XAF reads it |
| Tests | `backend/src/countries/nl.rs`: structure, groups, uniqueness of codes, names and RGS codes, RGS code format, B/W per class, the loader, the version date, setup accounts in the chart, the rates; with `RGS_LEVEL4_CODES` set to a local list of the level-4 codes of RGS 3.9 (not committed), every code is checked against the release |

Open after D1:

- The RGS code is in the template only. Accounts in the database have no
  RGS field yet; XAF (D8) needs one (a column on accounts, a core change)
  or reads the template by account number, which misses accounts the user
  adds.
- English as second language of a Dutch company (setup.json) is Obvia's
  choice, not asked of the owner.
- The chart is not reviewed by a Dutch accountant (D10).

### "Voorstel Licentievrij gebruik RGS" (read 12 Dec 2026)

[Page](https://www.referentiegrootboekschema.nl/voorstel-licentievrij-gebruik-rgs)
with one document:
[Voorstel Licentievrij gebruik RGS v06092013.pdf](https://www.referentiegrootboekschema.nl/sites/default/files/kennisbank/Voorstel%20Licentievrij%20gebruik%20RGS%20v06092013.pdf).

| | |
|---|---|
| What | a proposal ("Voorstel m.b.t. licentievrijgebruik Referentie Grootboekschema"), two pages |
| From, to, date | Marc van Hilvoorde (member of the working group Beheer en Implementatie), to the participants of the RGS meeting of 23 September 2013; dated 6 September 2013 |
| Starting point | the standard "vrij is - en blijft - van licentiekosten"; the participants decided to work "expliciet onder een licentiemodel" |
| Proposal | Creative Commons Zero (CC0): "Je mag het werk zonder toestemming kopiëren, veranderen, verspreiden en uitvoeren, zelfs voor commerciële doeleinden"; no attribution required. GPL and CC BY were considered and not proposed |
| Asked | that the participants agree to CC0 and record their agreement in writing; CC0 to be part of the management when it moves to a manager |
| Status | not stated: the page and the document do not say whether CC0 was adopted. No CC0 mark is on the RGS 3.9 file or the download page (read in A8 and D1) |

Effect: none yet. It shows the intent of 2013 to put RGS under CC0, but
not that it was done. If the Taakgroep RGS confirms CC0, the RGS file
itself (codes and descriptions) may be shipped; decision 2 (own numbers
and names, RGS codes only) stays as it is until then.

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

The return has rubrieken 1 to 5 with letters. Source, unless stated
otherwise: Belastingdienst, "Toelichting bij de btw-aangifte
(omzetbelasting) 2026", OB 073 - 1T63FD, October 2026
([PDF](https://download.belastingdienst.nl/belastingdienst/docs/toelichting_bij_btw_aangifte_ob0731t63fd.pdf),
read 12 Dec 2026; below "the 2026 explanation"). It names the columns
"Omzet" and "Btw" (left and right column).

| Rubriek | Label (2026 explanation) | Columns | What goes in |
|---|---|---|---|
| 1a | Leveringen/diensten belast met hoog tarief | Omzet and Btw | 21 % supplies; margin scheme: VAT on the margin |
| 1b | Leveringen/diensten belast met laag tarief | Omzet and Btw | 9 % supplies |
| 1c | Leveringen/diensten belast met overige tarieven, behalve 0% | not stated | only the sports canteen flat rate (13 % on takings incl. VAT) |
| 1d | Privégebruik | the VAT ("Vermeld de btw") | last return of the year only (or the period of cessation) |
| 1e | Leveringen/diensten belast met 0% of niet bij u belast | Omzet | 0 % supplies in NL except export and ICP; supplies where the VAT is shifted to the customer |
| 2a | Leveringen/diensten waarbij de btw naar u is verlegd | Omzet and Btw (to verify: columns not named for 2a) | domestic purchases with VAT shifted to us; also EU services on immovable property |
| 3a | Leveringen naar landen buiten de EU (uitvoer) | Omzet | export, also goods placed in customs warehouse |
| 3b | Leveringen naar of diensten in landen binnen de EU | Omzet | intra-Community goods (by invoice date) and services (by period of supply); specified in the ICP |
| 3c | Installatie/afstandsverkopen binnen de EU | Omzet | installation in another EU country; distance sales not under OSS |
| 4a | Leveringen/diensten uit landen buiten de EU | left value, right VAT, not split by rate | import with "vergunning artikel 23"; services from non-EU suppliers with VAT shifted |
| 4b | Leveringen/diensten uit landen binnen de EU | left value, right VAT, not split by rate | intra-Community acquisitions; EU services with VAT shifted (except immovable property: 2a) |
| 5a | Verschuldigde btw (rubrieken 1 t/m 4) | computed | from the [Belastingdienst page](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/ik-moet-btw-aangifte-doen-hoe-vul-ik-die-in) (the 2026 explanation has no section for 5a) |
| 5b | Voorbelasting | Btw | deductible VAT, including VAT reported in 2a, 4a, 4b |
| – | Totaal te betalen of terug te vragen | computed by the return program | |

Corrected in D0: the 2026 explanation has no rubrieken 5c to 5g. The
earlier version of this table took 5c "Subtotaal", 5d (KOR reduction), 5e
and 5f (estimates) and 5g "Totaal" from vendor pages; the official 2026
explanation only names "Totaal te betalen of terug te vragen", computed by
the program. Obvia shows 5a, 5b and that total, and no estimate fields.
Still open: whether the paper form still prints codes 5c-5g (the paper
form itself was not read).

Other rules in the 2026 explanation: round all amounts to whole euros, in
the taxpayer's favour if wished; negative amounts with a minus sign;
supplies under an exemption are not reported ("hoeft u niet aan te
geven"); OSS turnover is not reported in this return. Periods and deadlines
are given per company in the yearly "aangiftebrief" and in Mijn
Belastingdienst Zakelijk; the explanation names no fixed rule, so Obvia
takes the period as a company setting.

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
| sale E (exempt) | none (confirmed: exempt supplies are not reported) | – |
| sale K (intra-Community goods) and AE services to EU businesses | 3b | – |
| sale G (export) | 3a | – |
| distance sale / installation in another EU country | 3c | – |
| purchase with VAT shifted to us, domestic | 2a | 2a, and the deductible part in 5b |
| purchase from an EU supplier (goods or services, self-assessed), except services on immovable property | 4b | 4b, and the deductible part in 5b |
| EU services on immovable property with VAT shifted to us | 2a | 2a, and the deductible part in 5b |
| purchase from outside the EU with self-assessment (services; import with "vergunning artikel 23", confirmed in the 2026 explanation) | 4a | 4a, and the deductible part in 5b |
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
3. **Manual rubrieken**: 1d (and 1c, which a sports canteen alone uses) is
   typed in, like Belgian grids 61, 62, 91. No estimate fields: the 2026
   explanation has no 5c-5g (see above).
4. **No XML** in phase D: the output is a screen and a PDF in the order of
   the form, for manual entry (see Filing).

### As built (D4b, 13 Dec 2026)

| Part | What |
|---|---|
| Data | `countries/nl/vat_return_grids.json`, dated in `versions.json` (`ob_aangifte`, from 1 January 2026, the year of the 2026 explanation; earlier periods not checked) |
| Stored codes | the rubriek for the Omzet column (`1a`), the rubriek with `B` for the Btw column (`1aB`); `form_grids` maps every stored code to its form grid (`1a_omzet`, `1a_btw`, ..., `5b_btw`), a unit test checks that each code of the rules is mapped and shown once in the layout |
| Sales | S 21 % (19 % before October 2012) 1a; S 9 % (6 % before 2019) 1b; Z 1e; AE at home 1e; AE to an EU business 3b; K to the EU 3b; G 3a; E not reported. Credit notes lower the same rubriek (negative). Since D5, 3b is stored per kind (`3bL`, `3bT`, `3bS`, all in form grid `3b_omzet`), see ICP-opgaaf |
| Purchases | deductible VAT 5b; VAT shifted to us at home 2a, from the EU 4b, from outside the EU 4a (turnover and VAT, and the VAT again in 5b); purchases are otherwise not on the return |
| Manual | 1c (turnover and VAT), 1d (VAT), 3c (turnover), typed in |
| Totals | 5a = the VAT of 1a-1d, 2a, 4a, 4b; 5b; total = 5a - 5b, positive to pay |
| Whole euros | "Rond alle bedragen af op hele euro's. Dit mag u in uw voordeel doen. Zet bij negatieve bedragen een minteken (-) voor het bedrag." (2026 explanation, p. 10, "Bedragen afronden"). Obvia rounds every VAT due amount down, 5b up, a turnover to the nearest euro, and computes 5a and the total from the rounded amounts, as "Het aangifteprogramma berekent automatisch het bedrag dat u moet betalen of terugvraagt" (p. 16). The stored amounts and the settlement entry stay in cents; the rounding difference stays on 1550 |
| Screen and PDF | the form in its order with the Dutch labels (also in fr, en, hu), the whole euros to type with the exact amount below, a click on an amount shows the documents; PDF `GET /api/vat_returns/pdf?id=` in the same order. No XML button |
| Closing | without a file: settlement entry and period lock as for Belgium |
| Settlement | `setup.json`: 1550 btw-afdracht (RGS BSchBepBaf) for both what is owed and what is reclaimed: one current account with the Belastingdienst |
| KOR | while the KOR applies, `vat_returns` is not in the company's reports (menu hidden); creating or closing a return is refused for a period the KOR covers whole, a period in which it starts or ends is filed (issue #4) |
| Test | `ob_aangifte_on_a_database`: an NL company with sales at 21, 9 and 0 %, an intra-Community supply, a domestic reverse charge, a credit note, a domestic purchase and one from the EU with reverse charge; every rubriek, 5a, 5b and the total in cents and in whole euros, a typed 1d, the drill-down, the PDF, closing without file with the settlement on 1550 and the lock, and the refusal under the KOR |
| Open, for the accountant (D10) | AE services to customers outside the EU are put in 1e; EU services on immovable property (2a, not 4b) are not told apart from other EU services; 2a's columns are not named in the explanation; whether rounding the turnover to the nearest euro (not "in your favour") is what the accountant wants |

## Filing

| Way | What it needs | Fit for phase D |
|---|---|---|
| Manual entry in Mijn Belastingdienst Zakelijk | the company logs in with DigiD, eHerkenning or a European recognised means (2026 explanation) and types the figures over; the 2026 explanation names Mijn Belastingdienst Zakelijk as the way for businesses, with software or an adviser as alternative | yes: Obvia shows the rubrieken in form order with the totals |
| Digipoort (system to system) | XBRL message by the Nederlandse Taxonomie (Belastingdienst part); PKIoverheid services certificate from a certificate provider (costs money; Logius states two to three months minimum lead time for connecting); connection request with Logius; ODB support subscription (free) and tests on the Aansluit Suite Digipoort and pre-production; for a hosted service sending for its customers, an authorisation per customer (to verify) | no: later phase |

Decided (decision 3): manual entry first, Digipoort later. The ICP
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
- Deadline: the last day of the month after the period (art. 37a lid 1);
  confirmed in D5 by the table of the Toelichting bij de opgaaf ICP 2024
  (quarter 1: 30 April). The "two months" of a search summary in D0 was
  wrong.
- Filing: in Mijn Belastingdienst Zakelijk, without invitation (2026
  explanation).

Verified in D5 (13 Dec 2026):

| Point | Source | Rule |
|---|---|---|
| Quarterly limit | Uitvoeringsbeschikking omzetbelasting 1968 (BWBR0002634, version 2026-04-01, official XML) art. 33b: "Het bedrag, bedoeld in artikel 37a, derde lid, van de wet, is € 50.000." | goods (a and b of lid 1) above 50,000 euro in the quarter or one of the four before: per month |
| Crossing in a quarter | art. 37a lid 3 ("vanaf het einde van de maand waarin dit bedrag wordt overschreden"); Toelichting bij de opgaaf ICP 2024 p. 5 | crossed in month 1: three monthly lists; in month 2: one list for months 1-2 and one for month 3; in month 3: the whole quarter, then monthly |
| Goods and services together | Toelichting ICP 2024 p. 5 | one listing for both follows the rules for goods |
| Content per customer | Mapping ICP Opgaaf 2026 (odb.belastingdienst.nl): per country code and VAT number `SuppliesAmount` (goods), `ServicesAmount` (services), `ABCSuppliesAmount` (simplified ABC), type `monetaryNoDecimalsNoZero10`; Toelichting ICP 2024 rubriek 3 | whole euros, no zero; goods and services under question 3a, simplified ABC under 3b of the listing |
| Which date | Toelichting ICP 2024 p. 4 | goods by invoice date, services by the period of supply |
| Credit notes | Toelichting ICP 2024 rubriek 2 ("Let op") | in rubriek 3 of the period, netted; rubriek 2 only corrects earlier listings |
| Check against the return | Toelichting ICP 2024 p. 4 and rubriek 3 | the total of rubriek 3 equals rubriek 3b of the VAT return of the same period |
| KOR | Wet OB 1968 art. 37a lid 1 excepts the business of art. 25a lid 1; art. 25b lid 2 also frees the business under the registratiedrempel | no listing under the KOR |

### As built (D5, 13 Dec 2026)

| Part | What |
|---|---|
| Data | `vat_return_grids.json`: rubriek 3b stored per kind, `3bL` (K, AE goods), `3bT` (K with supply kind triangular), `3bS` (AE services), all three in form grid `3b_omzet`; `intra_listing` maps them to L, T, S as the Belgian listing does; `intra_quarter_limit` 50000.00 |
| Listing | `GET /api/icp/view?period_start=&period_end=` (`tenant/vat_listings/icp.rs`), built on the Belgian `intra_on`: per VAT number as copied on the document, goods, services and ABC in whole euros (nearest euro), credit notes netted; a customer without a VAT number, with a Dutch one or one outside the EU is shown with the reason and left off the total |
| Period | a calendar month, a quarter or its first two months; a quarter is refused when the goods (L and T) went over the limit in it or one of the four quarters before, with the message to file per month or in two lists (two months and the third); two months only when the limit was crossed in the second month |
| Check | the total of the rows on the form against rubriek 3b of the same period in whole euros (the same grid lines as the VAT return), and the difference with its causes (rounding, rows off the form, 3b booked without an invoice) |
| Deadline | the last day of the month after the period, on screen and PDF |
| Screen and PDF | menu "Opgaaf ICP" (report `icp`, NL only), the table to type over, the check, the PDF `GET /api/icp/pdf`. No XML |
| KOR | while the KOR applies, `icp` is not in the company's reports (menu hidden); the listing is refused for a period the KOR covers whole (issue #4) |
| Test | `opgaaf_icp_on_a_database`: goods to BE with a credit note, services to DE, an ABC supply, goods to FR, a German customer without a VAT number; the rows per kind, the difference with 3b (-9: one euro of rounding, ten of the customer without a number), 3b equal to the VAT return, a month, the refused period shapes, the 50,000 limit crossed in April (Q2 and Q3 refused, April allowed), the PDF in Dutch, and the refusal under the KOR |
| Open, for the accountant (D10) | services are listed by invoice date (Obvia has no date of supply), the Belastingdienst asks the period of supply; rounding per amount to the nearest euro (the form asks whole euros, the rule is not written); separate periods for goods and services (allowed) are not offered: one listing follows the goods rules; corrections of earlier listings (rubriek 2) are not made, a credit note of an earlier period lowers the current one; call-off stock (art. 37a lid 1 d) and own goods moved to another member state are not in Obvia; the annual listing (natural persons with a permit) is not offered |
| Open, core | one tax per rate, country and category (taxes key): an ABC supply needs the K 0 % tax with supply kind triangular, so it cannot sit next to a goods K tax; the test switches the tax for that invoice. Belgium has the same limit |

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
| Leaving: by notice; effective the first day of the next calendar quarter starting at least four weeks after the notice; no return to the KOR in the rest of that year and the next year | 25a lid 7 |
| Crossing € 20,000 in Nederland ends the exemption | 25a lid 9 |

Checked in D0 (12 Dec 2026):

| Item | Result | Source |
|---|---|---|
| Threshold € 20,000, for the year of registration and the year before | confirmed | art. 25a lid 1; [KOR voorwaarden](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/kor-voorwaarden) |
| Registratiedrempel (art. 25b): € 2,200 jaaromzet, and not obliged to register with KvK | confirmed on the Belastingdienst page; the ministerial regulation itself not read | [registratiedrempel](https://www.belastingdienst.nl/wps/wcm/connect/bldcontentnl/belastingdienst/zakelijk/btw/hoe_werkt_de_btw/kleineondernemersregeling/registratiedrempel-voor-kleine-ondernemers) |
| EU-KOR € 100,000 in the Union | confirmed | art. 25a lid 2 |
| Minimum stay of three years | corrected: not in the 2026 law text; leaving works by notice (lid 7), with a block on re-entry for the rest of the year and the next year; the Belastingdienst [afmelden page](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/afmelden-kor) says the same and names no minimum | art. 25a lid 7 |
| A KOR business files no VAT return (except incidental EU cases) | confirmed | [KOR page](https://www.belastingdienst.nl/wps/wcm/connect/bldcontentnl/belastingdienst/zakelijk/btw/hoe_werkt_de_btw/kleineondernemersregeling/kleineondernemersregeling) |
| Crossing € 20,000: deregister at once; the supply that crosses it is fully taxed | confirmed | art. 25a lid 9; afmelden page |
| Text on the invoice | open: the law forbids any VAT mention (25a lid 4); no Belastingdienst page read prescribes a text; whether art. 35a lid 1 onderdeel l ("enige aanduiding" of an exemption) applies to the KOR is for the accountant (D10) | |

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

### As built (D3, 12 Dec 2026)

| Part | What |
|---|---|
| Mentions | `countries/nl/legal_mentions.json`, per VAT category, in nl, fr, en, hu, source art. 35a lid 1: E "Vrijgesteld van btw" (onderdeel l; wording ours), AE "Btw verlegd" (onderdeel m, the law's words), K "Intracommunautaire levering, 0% btw" (onderdeel l). No mention for export (G): art. 35a asks none. They reach the invoice like the Belgian ones: onboarding copies them to `taxes.legal_text` |
| RF reference | `payment_reference` of the NL pack: `eu::rf_reference` of year and number (`RF` + check digits + `YYYYNNNNNN`, number modulo a million), stored compact (also the Peppol PaymentID), printed in groups of four under "Betalingskenmerk" on the PDF and the invoice screen. BE references print as before; golden files unchanged |
| KOR setting | table `small_business_exemption` (one row: on/off, start date; on needs a date); `GET /api/countries/small_business?year=` gives the setting, the limit, the year's turnover, what is left and `limit_reached`; `PUT` saves it (on: start date required, and the pack must have the scheme). Panel "Kleineondernemersregeling (KOR)" in the settings when `CompanyPack.small_business_limit` is set |
| At finalize | when the pack has the scheme and the setting applies on the invoice date: every line must be category E and the VAT nil, else refused; an invoice (not a credit note) that brings the year's turnover over € 20,000 is refused (art. 25a lid 9: that supply is taxed; turn the KOR off). Otherwise the mention goes into the invoice's seller copy and the PDF shows it instead of the VAT table and the VAT total |
| Turnover | final invoices minus credit notes of the calendar year, net, per line by VAT category (art. 25 lid 1): every supply taxed in the Netherlands counts, also K, G and E; O and AE to a customer abroad do not (issue #4, below) |
| KOR data | `countries/nl/small_business.json`: limit 20000 from 1 January 2020; the mention is marked "TO VERIFY, FOR THE ACCOUNTANT (D10)" (no official text found in D0), and so is the start date |
| Not yet | (as built in D3; since then the KOR has periods with an end date, purchase VAT is booked as cost and the VAT return and ICP menus are hidden: see the review fixes and issue #4 below.) The jaaromzet counts no other turnover than the invoices. While the pack is not complete, an NL company gets the legacy pack, so none of this is visible yet |

## Peppol NL

Checked in D0 (12 Dec 2026):

| Item | Value | Result and source |
|---|---|---|
| KvK-nummer | EAS 0106 | confirmed: "Vereniging van Kamers van Koophandel en Fabrieken in Nederland" in the [EAS code list](https://docs.peppol.eu/poacc/billing/3.0/codelist/eas/) (BIS Billing 3.0, May 2026 release) |
| OIN | EAS 0190 | confirmed: "Organisatie-identificatienummer (OIN)", same list |
| btw-id | EAS 9944 | confirmed: "Netherlands VAT number", same list |
| Dutch format | SI-UBL 2.0 (NLCIUS) | confirmed: the NPa lists Peppol BIS Billing 3.0 and SI-UBL 2.0 as the compulsory document standards ([technische specificaties](https://www.peppolautoriteit.nl/technische-specificaties)) |
| Identifiers towards Dutch receivers | KvK (0106), btw-id (9944), OIN (0190) | confirmed: "Het OIN is verplicht voor rijksoverheden, provincies en gemeenten. Bij andere organisaties kan gekozen worden voor ID's op basis van KVK- of BTW-nummer." (same page) |
| Is BIS Billing 3.0 enough? | both standards are compulsory to support on the Dutch Peppol network | partly confirmed: the NPa page says both "verplicht ondersteund moeten worden"; it states no separate receiver rule; the NPa document on the differences between NLCIUS and BIS 3 was not read (open) |
| Validation artefacts | November 2026 releases of SI-UBL 2 (2026-11-27) and BIS 3 (2026-Q4), compulsory from 22 February 2027; until then the current versions | corrected (was: May 2026 release, 17 August 2026): [NPa news of 30 Nov 2026](https://www.peppolautoriteit.nl/actueel/nieuws/2026/11/30/november-release-van-si-ubl-2-en-peppol-bis-3-gepubliceerd); the new releases check the format of KvK, btw-id, OIN and vestigingsnummer |
| Licence of the SI-UBL artefacts | MIT | confirmed as shown on [github.com/peppolautoriteit-nl/validation](https://github.com/peppolautoriteit-nl/validation); the LICENSE text itself not read |

Decided (decision 11): send Peppol BIS Billing 3.0, as Obvia does for
Belgium, with the NL identifiers (KvK as legal entity, endpoint KvK, or
OIN towards central government, provinces and municipalities); add the
NLCIUS customisation only if a receiver requires it. Tests run the NPa
artefacts (MIT) on our output. Receiving uses the existing access point.

### As built (D6, 16 Dec 2026)

| Part | What |
|---|---|
| Identifiers | `CountryPack::peppol_registration`: the legal registration and preferred endpoint of a party, from its VAT number or register number. Belgium: 0208 from the VAT number (as before). NL: the register number by the formats in `identifiers.json`, KvK (8 digits) 0106, OIN (20 digits) 0190; without one, the btw-id under 9944 |
| Customers | new column `customers.registration_number` (migration 20261224120000), same check as the company's own number; on the customer form when the pack of the company's or the customer's country asks it, or when the customer has one; copied onto the final invoice only when present, so Belgian copies stay the same |
| UBL | the writer did not change: KvK or OIN goes to `PartyLegalEntity/CompanyID` with its scheme and to `EndpointID`; the RF reference (D3) to `PaymentMeans/PaymentID` with code 30; the btw-id to `PartyTaxScheme/CompanyID`. Customer lookup and sending try 0106/0190 first, then 9944 |
| Own checks | `CountryPack::peppol_rules`: a Dutch seller needs its KvK or OIN (NL-R-003, BR-NL-1); a Dutch buyer of a Dutch seller needs street, postal code and city (NL-R-004); messages in nl, fr, en, hu |
| Golden files | `backend/testing/golden/nl/invoice.ubl.xml` (21 % and 9 %, KvK on both sides) and `nl/credit_note.ubl.xml` (to a municipality by OIN); fictitious numbers. Belgian files unchanged |
| Tests | `test_netherlands_uses_kvk_or_oin` (identifiers), `test_dutch_seller_rules` (own checks), `golden_peppol_ubl_nl`; in `ob_aangifte_on_a_database`: the KvK of company and customer in the copies of a final invoice and 0106 from them, a Belgian customer still 0208, and an OIN saved and cleared through the customer repository; the customer form shows the field for an NL company and for a number already there |
| Validation | see below; not run in CI: the artefacts are not committed |

Validation of the golden files (16 Dec 2026), with Saxon-HE 13.1 and
SchXslt 1.10.1 as in `docs/status.md`:

| Rule set | Release and sha256 of the download | Invoice | Credit note |
|---|---|---|---|
| OpenPeppol BIS Billing 3.0 (with the NL-R rules) | peppol-bis-invoice-3 3.1.0, "2026 November Release", `a47bb325ca6681e1f779975e34fab2ad891bd5a29f68f68a589d7af3cd0d3d2f` | 0 messages | 0 messages |
| CEN EN 16931 UBL | eInvoicing-EN16931 1.3.17, `bf02a0e3f6cbe692a4a28e70be7bdcaded5612b4169b543e13d6cb4f33c29e92` | 0 messages | 0 messages |
| NPa SI-UBL 2.0 (NLCIUS) | peppolautoriteit-nl/validation tag 2026-11-27 (commit 3e61a0b7ff89142e0844a5a1e6bb312b8c0dab15), SI-UBL 2.0.3.14, MIT, `f0f41150f31fc68771091a8386c252154c6d32c0acf548b3ee1fea4c7a8df7f3` | only SI-V20-INV-R000: the file is BIS 3.0, not NLCIUS (expected) | same |
| NPa SI-UBL 2.0, on a copy with the NLCIUS CustomizationID | same | 0 messages | 1 warning, BR-NL-24: the issue date of the credited invoice is "not recommended" |

A copy with a wrong scheme for the KvK, no street for the buyer and no
payment reference gave NL-R-003, NL-R-004 and PEPPOL-COMMON-R043 on the BIS
set, so the Dutch rules are live in the compiled files. The Belgian golden
invoice still gives 0 messages; the Belgian credit note fixture has no
recipient, so BIS gives R010 and R150 there (known, not changed).

SI-UBL 2.0 output: not built (decision 11). The NPa requires every party
on the Dutch network to support both BIS 3.0 and SI-UBL 2.0, so a Dutch
receiver accepts BIS 3.0. The NPa rules only check NLCIUS documents; our
BIS file passes them with only the CustomizationID changed, apart from one
warning. Build it when a receiver requires it: the CustomizationID, and
leaving out the credited invoice's issue date (BR-NL-24). The new
BR-NL-36..39 format checks are warnings in this release.

Open: the Dutch "vestigingsnummer" (12 digits) is not stored; Obvia does
not receive NLCIUS documents differently from BIS 3.0 (the reader takes
both, the CustomizationID is not checked on receipt); the NPa artefacts
are run by hand, not in CI.

### E-invoicing dates

| Rule | Date | Result and source |
|---|---|---|
| Contracting authorities receive and process e-invoices (Aanbestedingsbesluit art. 6 lid 1, directive 2014/55/EU) | 18 April 2019 | confirmed: [Stb. 2018, 321](https://zoek.officielebekendmakingen.nl/stb-2018-321.html), art. III. The decree obliges the authority to receive; it does not oblige suppliers to send ("Dit volgt echter niet uit dit besluit") |
| Suppliers of the central government send e-invoices for new contracts | 1 January 2017 | open: named by secondary sources only; not in Stb. 2018, 321; no official page found |
| Domestic B2B e-invoicing compulsory; KOR businesses exempt | 1 July 2030 (plan) | confirmed as a cabinet plan, not law: [Rijksoverheid news of 11 Sep 2026](https://www.rijksoverheid.nl/actueel/nieuws/2026/09/11/kabinet-kiest-voor-invoering-e-facturatie-en-rapportage-voor-bedrijven); draft bill for internet consultation in autumn 2026, to the Tweede Kamer before summer 2027 |
| Domestic digital reporting | 1 July 2031 (plan) | same source |
| Cross-border B2B e-invoicing and reporting (EU directive "Btw in het digitale tijdperk", ViDA) | July 2030 | same source; the directive itself not read for NL |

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

Checked in D0 (12 Dec 2026):

| Number | Format | Check | Use | Result and source |
|---|---|---|---|---|
| KvK-nummer | 8 digits | none published | invoice (customary), Peppol 0106 | confirmed: "een KVK-nummer van acht cijfers"; one per business ([KvK](https://www.kvk.nl/over-het-handelsregister/nummers-in-het-handelsregister/)); no check digit named |
| Vestigingsnummer | 12 digits | none | not used in phase D | confirmed ([KvK, vestigingsnummer](https://www.kvk.nl/over-het-handelsregister/vestigingsnummer/)) |
| RSIN | not given on the page | – | not used in phase D | KvK: every registered business gets one, except sole traders ([KvK, RSIN](https://www.kvk.nl/over-het-handelsregister/rsin-nummer/)) |
| btw-id | NL + 9 digits + B + 2 digits ("subnummer"), e.g. NL123456789B01 | no public algorithm; format check plus VIES | invoice, website, customers; Peppol 9944 | confirmed ([Belastingdienst, btw-id en ob-nummer](https://www.belastingdienst.nl/wps/wcm/connect/nl/btw/content/btw-identificatienummer-en-omzetbelastingnummer)) |
| OB-nummer | 9 digits + B + 2 digits, e.g. 111234567B01; for a sole trader the 9 digits are the BSN | – | only towards the Belastingdienst: return, ICP, letters | confirmed (same page; 2026 explanation) |
| OIN | 20 digits: prefix of 8 positions, main number of 8 or 9, suffix of 4 or 3 zeros; new OINs are derived from the KvK-nummer (else the RSIN) | none named | Peppol 0190 towards central government, provinces, municipalities | confirmed: length and derivation from the KvK-nummer in Logius, [OIN Stelsel 2.2.2](https://gitdocumentatie.logius.nl/publicatie/dk/oin/2.2.2/) (version of 10 June 2025) and [Wat is een OIN](https://www.logius.nl/onze-dienstverlening/toegang/organisatie-identificatienummer/wat-is-het); the prefix table (e.g. 00000003 for the KvK-nummer) was read only in a summary: open |

Since 2020 a sole trader has a btw-id that is not the OB-nummer; the btw-id
goes on invoices and to customers, the OB-nummer only to the
Belastingdienst. Still open: whether for a BV the btw-id is always the
OB-nummer with "NL" in front (the Belastingdienst page describes only the
sole trader). Because the OB-nummer of a sole trader holds the BSN, Obvia
does not store it while filing is manual (decision 7). No check-digit test
on the btw-id, so that no valid number is refused; VIES checks it.

`countries/nl/identifiers.json` carries these results in its notes (D2).

### As built (D2, 12 Dec 2026)

| Part | What |
|---|---|
| btw-id | `CountryPack::check_vat_number`: the NL pack checks the format of `identifiers.json` (key `vat`) in onboarding, after the common check (two letters and 2-13 characters) and the country check. No VIES call: Obvia has no online VIES path yet (planned in the EU layer, `docs/architecture.md`); the check is format only |
| KvK-nummer | stored as the company's `owner_profile.registration_number` (generic column, varchar 30, capitals, digits and `-`, spaces and dots removed); `CountryPack::check_registration_number` checks eight digits (key `kvk`) in onboarding. On the owner profile screen the field shows when the company's pack asks it (setup `identifiers`) or a number is stored; absent in a request keeps it, "" clears it |
| Onboarding | `setup.json` asks `vat_number`, `registration_number` and `iban`; the screen shows the register number field when the setup lists it |
| Huisnummertoevoeging | `address.json` field `building` with label `address.house_number_addition`, and `house_number_addition: "building"`: the one-line address and the UBL street write it after the number ("Kerkstraat 20 A"). Core change: the street-first formats had no such field. Whether PostNL writes 20 A, 20-A or 20A: to verify |
| Not yet | the owner profile screen does not apply the pack check of the register number (only onboarding does); the btw-id check is not applied to customers' VAT numbers (the common format check is) |

## XAF audit file

Checked in D0 (12 Dec 2026) on odb.belastingdienst.nl:

| Item | Result | Source |
|---|---|---|
| Current version | XAF 4.0.3, the only "Actueel" Auditfile Financieel product (listed 19-08-2025; package of 10-04-2025) | [ODB documentation list](https://odb.belastingdienst.nl/documentatie/?_sfm_status=Actueel&_sfm_doelgroep=Auditfiles&_sfm_berichtstroom=Auditfile%20Financieel&sort_order=date+desc), [XAF v4.0.3](https://odb.belastingdienst.nl/documentatie/xml-auditfile-financieel-xaf-4-0-3/) |
| Schema | `XmlAuditfileFinancieel4.0.xsd` in the ZIP of that page (with explanation, VTS description and a test file); namespace `http://www.odb.belastingdienst.nl/Belastingdienst/BCPP/1.1/structures/XmlauditfileXAF_4.0` | read in the downloaded ZIP (not committed) |
| RGS | `header/RGSVersion` and `generalLedger/ledgerAccount/RGScode`, both optional; one RGS code may be linked to several accounts (a wrong VTS check was removed) | the XSD; [ODB news XAF4.03 aangepaste VTS, 22 Oct 2026](https://odb.belastingdienst.nl/xaf4-03-aangepaste-vts/) |
| XAF 3.2 | from 2014; the ODB still calls for 3.2 with RGS on a page last updated 04-01-2024 | [ODB, oproep XAF3.2 met RGS](https://odb.belastingdienst.nl/auditfiles/oproep-tot-implementeren-van-auditfile-financieel-xaf3-2-met-rgs/) |
| "Only 4.0 accepted from 1 January 2027" | open: on no ODB page read; only the vendor AFAS says so | |
| Terms of use of the XSD | open: no licence on the pages; the general [copyright page](https://odb.belastingdienst.nl/copyright/) (updated 22-05-2023, read in D8) puts CC0 on "de tekst van deze website" unless stated otherwise, which does not clearly cover the downloads; the functional PDF in the ZIP says "© XML Platform" | |

Decided (decision 8): build only XAF 4.0 (4.0.3). The chart provides
`RGScode` per account and the release in `RGSVersion`. The export:
header, company, ledger accounts with RGS codes, customers and suppliers,
VAT codes, periods, opening balance, journals and transactions of one
fiscal year. A test validates the export against the XSD; the XSD stays
out of the repository until its terms are known (the test then reads it
from a local path and is skipped without it).

### As built (D8, 16 Dec 2026)

Package read: `XMLAuditfile-Financieel-XAF-v-4.0.3.zip` from the
[XAF v4.0.3 page](https://odb.belastingdienst.nl/documentatie/xml-auditfile-financieel-xaf-4-0-3/)
(sha256 `49ba39862d10277130b170002933bfdfe804b33c145a5b4f975341c7578c9f1c`),
with `XmlAuditfileFinancieel4.0.xsd` (sha256
`a6f35d4639deb3c4a4dc1b060cbf946558c8d3291a84ff6a75de2a0f6590dd82`), the
explanation (Toelichting), the functional description, the VTS
description and a test file. Not committed: the terms above do not say the
downloads may be redistributed.

The explanation names the namespace `http://www.odb.belastingdienst.nl/XAF/4.0`;
the XSD's `targetNamespace` and the ODB's own test file use
`http://www.odb.belastingdienst.nl/Belastingdienst/BCPP/1.1/structures/XmlauditfileXAF_4.0`.
Obvia writes the latter, the one that validates.

| Element | From |
|---|---|
| `header` | `fiscalYear` "2027", or "2026-2027" for a year over two calendar years (the XSD pattern); start and end of the fiscal year; `curCode` of the pack setup (EUR); `softwareDesc` "Obvia" and the backend version; `RGSVersion` "3.9" from the pack's reference scheme |
| `company` | owner profile: KvK number (`Commercenr`), name, btw-id (`taxRegIdent`, its country from the prefix), the billing address with the house-number addition in `numberExtension` |
| `customersSuppliers` | every customer and supplier not deleted, and any deleted one with entry lines; `custSupID` the id (32 hex characters), type B, C or S; opening and closing balance from the entry lines that carry the customer |
| `generalLedger` | posting accounts and every account with lines; `accTp` B or P from the RGS code (B or W), else the Dutch classes 0-3 as balance; `RGScode` the account's `reference_code` |
| `vatCodes` | the taxes (not deleted, or used on a document): `vatID` category and rate (`S21`, `S9`, `Z0`, `AE`), with the country for a foreign tax; to pay: the tax account or the VAT account of the settings; to claim: the deductible VAT account |
| `periods` | one per calendar month of the fiscal year |
| `openingBalance` | balance per account at the start of the export by the rule of the annual accounts (`entry_date` before the start, or an `opening_balance` entry from earlier software; never the `opening` entries of the year-end closing); zero balances left out |
| `transactions` | all journals (`jrnTp` S, P, B with the bank account as `offsetAccID`, M otherwise); the posted entries of the period except the opening kinds; `nr` the entry number, `User` who posted it; per line `docRef` the document number (or the entry number), `effDate` the document date, the customer or supplier and `invRef` (our invoice number, the supplier's number for a purchase) on its line, with one `vat` element per tax of the document: a sale credit (C), a purchase debit (D), credit notes the other way round |

Amounts: two decimals, a point, no thousands separator, the side in the
`...Tp` element. UTF-8; texts longer than the schema allows are cut. A
period of the year is possible (`period_start`, `period_end`): the header
keeps the fiscal year, the opening balance is that at the period's start.

| Part | What |
|---|---|
| Route | `GET /api/audit_file/xaf?fiscal_year_id=&period_start=&period_end=`, report key `xaf` (`Feature::Report`), in the NL pack only; kept under the KOR (the books stay) |
| Who | the owner or the accountant of the company (`user_tenants.role` "owner" or "accountant"), others get 403; the same check as the onboarding until RBAC exists. No user has the role "accountant" yet |
| Screen | "Auditfile (XAF)" in the menu for NL companies (`/auditfajl`): fiscal year, optional period, download |
| Tests | writer tests; `test_xaf_validates_against_the_official_xsd` and the database test `xaf_on_a_database` (sales, a credit note, a purchase, an opening balance, the second quarter) validate against the XSD when `OBVIA_XAF_XSD` names the file, with `java` (`testing/xsd/XsdValidate.java`) or `xmllint`; the database test also checks the rules [0004]-[0010] (opening and transaction totals, each entry balanced); handler tests for the role and the pack |
| Open | no NL golden file yet (the creation date changes per run); multi-currency (`currency` per line) not written, Obvia books in EUR; `settDate`, `bankAccNr` not filled; the file has not yet been read by an auditor's tool |

## Retention

Checked in D0 (12 Dec 2026) in the official XML of the Wet OB 1968
(version of 1 January 2026) and the AWR:

| Rule | Period | Source | Result |
|---|---|---|---|
| Administration | 7 years | AWR art. 52 lid 4 | confirmed |
| Data on immovable property | nine years following the year in which the business began to use the property | Wet OB art. 34a | corrected (was: 10 years) |
| OSS administration, non-Union scheme | ten years after the end of the year of the transaction | Wet OB art. 28rl lid 2 | confirmed, article found |
| OSS administration, Union scheme | ten years | Wet OB art. 28sj lid 2 | confirmed, article found |
| Import scheme (IOSS) | ten years | Wet OB art. 28tn lid 2 | confirmed, article found |
| Post and courier scheme | ten years after the year of the returns | Wet OB art. 28w lid 2 | new |
| Electronic interfaces (platforms) facilitating supplies | ten years | Wet OB art. 34 lid 7 | new |
| Invoices: authenticity, integrity and readability until the end of the retention period | – | Wet OB art. 35b lid 2 | new |

As data in `countries/nl/retention.json`; enforcement (blocking deletes)
comes later for all countries (decision 11 of `country-pack.md`).

## Bank import

| Bank | Formats | Note |
|---|---|---|
| Rabobank | camt.053 and MT940 | Rabobank states it ends support for MT formats on 15 November 2026 and advises camt.053.001.08; camt.053.001.02 stays supported until at least November 2029 |
| ING | CAMT.053, MT940, CSV, PDF | no end date for MT940 found |
| ABN AMRO | MT940 or CAMT.053, the customer chooses | advises camt.053 for its richer data (separate payment reference) |
| Betaalvereniging | guidelines for uniform camt.053 in NL | |

Decided (decision 9): read camt.053 (versions .001.02 and .001.08) and not
MT940. camt.053 is ISO 20022 and used across the EU, so the reader belongs
to the EU level, next to CODA in the BE pack; the matching (structured
reference, RF) and the posting are the existing bank code of
`docs/banking.md`. A Dutch company has no CODA.

### As built (D7, 16 Dec 2026)

Checked against the banks' own format descriptions (16 Dec 2026):

| Bank | Versions | Statement id and number | References | Source |
|---|---|---|---|---|
| ING | camt.053.001.02 (CGI-based), all ING countries; Multibank derived from MT940, with less information | `Stmt/Id` unique per statement; `ElctrncSeqNb` mandatory, "Reset on the 1st target day of the year" | `CdtrRefInf/Tp/CdOrPrtry/Cd` SCOR with `Issr` "CUR" (Dutch betalingskenmerk), "BBA" (Belgian), "ISO" (RF); batch (`Btch`) only for a batch booking, transaction details then only with "global entry enrichment" | [ING Format Description (CGI version) CAMT.053.001.02](https://assets.ing.com/m/db4c6ca1e0e59abb/original/ING-Format-Description-CGI-version-CAMT-053-001-02.pdf), 19 March 2025 |
| Rabobank | 001.02 described; 001.08 (2019) recommended, 001.02 supported until at least November 2029 (D0, Rabobank support page) | `Stmt/Id` such as `CAMT05300000000012600001`; `ElctrncSeqNb` [0..1], `<yearyear><book date number>`, five digits | Issr "CUR", "ISO", "BBA" or own; a SEPA batch with BatchBooking true is one entry without the payments | [Format description CAMT.053, v1.5.4, Feb 2021](https://media.rabobank.com/m/79d3f353c8cb9d39/original/Format-description-CAMT-053.pdf) |
| ABN AMRO | camt.053 next to MT940 (D0) | not verified: the ABN AMRO pages and addendum could not be opened (HTTP 503) | not verified | open |

Built (details in `docs/banking.md`, "camt.053"):

| Part | What |
|---|---|
| Reader | `tenant/bank_statements/camt053.rs`, at EU level (any `camt.053.001.NN`), into the shared `statement_file.rs` shape (was CODA's); format key `camt053` in the NL pack's `bank_formats` |
| Import | the format by the file (XML or CODA), refused when the pack lacks it; the route needs any bank format (`Feature::BankImport`) |
| Read once | statement number and year as for CODA, and the bank's `Stmt/Id` per journal (`bank_statements.bank_id`, migration 20261224130000) |
| Matching | RF in `CdtrRefInf/Ref` or typed in the text; matched with the invoice's RF reference and the amount like CODA with the OGM; line column `structured_reference` widened to 25 characters |
| Screen | button "Rekeningafschrift inlezen (camt.053)" for a pack with camt.053; RF shown in groups of four |
| Tests | parser tests on hand-written files (001.02 and 001.08, batches, references), handler test per country, `camt053_on_a_database`, golden `be/coda_import.txt` written before the change and unchanged |
| Open | ABN AMRO's addendum not read; a Dutch betalingskenmerk (CUR, 16 digits) is kept as text and matches nothing (Obvia uses RF, decision 5); no sample file of a bank was tested (their samples are not free to reuse); camt.052 (intraday) and camt.054 are not read |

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

Decided (decision 10): in phase D, Obvia shows the micro and small balance
sheet (and notes skeleton) from the RGS codes, for entry in the KvK portal
by hand. Producing and sending XBRL through SBR (KvK taxonomy in the
Nederlandse Taxonomie) is large and comes later, like Digipoort. To verify
in D0: what the KvK portal still accepts by hand.

### As built (D9, 17 Dec 2026)

Read on 17 Dec 2026 (official XML from repository.officiele-overheidspublicaties.nl):

| Rule | Where | Source |
|---|---|---|
| Micro: assets at most € 450,000, net turnover at most € 900,000, fewer than 10 employees on average; two of three on two consecutive balance dates, the class kept until two consecutive balance dates fail ("zonder onderbreking nadien") | BW 2:395a lid 1 | BW Boek 2, version of 1 July 2026 (BWBR0003045); amounts per 13 March 2024 (Stb. 2024, 52), for fiscal years from 1 January 2024, optional for 2023 |
| Before: micro € 350,000 / € 700,000; small € 6,000,000 / € 12,000,000 | 395a, 396 lid 1 | BW Boek 2, version of 1 January 2024 |
| Small: € 7,500,000 / € 15,000,000 / fewer than 50 | BW 2:396 lid 1 | version of 1 July 2026 |
| First and second fiscal year: the first balance date decides | BW 2:398 lid 1 | idem |
| Micro balance sheet: fixed and current assets, equity as one item, provisions, debts as one item with the parts due within and after one year | BW 2:395a lid 4 | idem |
| The Besluit modellen jaarrekening does not apply to micro entities; small entities may use model C or D | BMJ art. 1 lid 2 and 3 | Besluit modellen jaarrekening (BWBR0003648), version of 1 November 2015 |
| Model C (vertical): A vaste activa I-IV, B vlottende activa I-V, C kortlopende schulden en overlopende passiva, D and E results, F langlopende schulden, G voorzieningen, H eigen vermogen I-VI. Model D is an image in the official text | BMJ model C | idem |
| Last year's figures next to this year's; items without an amount left out; the result not appropriated is stated | BMJ art. 3, 4 lid 3, 11 | idem |
| Micro files the beperkte balans, small the verkorte balans and the toelichting; filing in the portal Zelf Deponeren (eHerkenning only from 1 March 2027) | kvk.nl | [Jaarrekening deponeren micro en klein](https://www.kvk.nl/deponeren/jaarrekening-deponeren-bedrijfsklasse-micro-en-klein/) (4 Dec 2025), [Zelf deponeren](https://www.kvk.nl/deponeren/zelf-deponeren-jaarrekening/) (8 Dec 2026) |
| Small notes: the average number of employees; the fiscal valuation rules when used | BW 2:396 lid 5 and 6 | BW Boek 2 |

Built:

| Part | What |
|---|---|
| Data | `countries/nl/size_classes.json` (dated limits micro and small, by the start of the fiscal year); `countries/nl/balance_sheet_nl.json` (versioned in `versions.json`, key `balance_sheet`): the lines of both layouts, the RGS prefixes per line (longest prefix wins), totals, the check and the asset lines |
| Mapping | balance accounts by their RGS code: BIva, BMva, BFva, BVrd, BVor, BEff, BLim, BSch, BLas, BVrz, BEiv (BEivGok, BEivAgi, BEivOre on their own lines in model C, the other BEiv codes under overige reserves); accounts with a W code, or without a code in classes 4-9, are the result, put under equity (onverdeelde winst) |
| Check | micro: total assets = total liabilities; small: E = F + G + equity; a balance account on no line is listed and the balance sheet is not "balanced" |
| Size class | assets (all asset lines), net turnover (WOmz in the year), average employees typed in (not in the books); the class of this and the previous balance date; "two years", "first year" and, in the second year, "the first balance date still decides" (art. 398 lid 1) confirmed, otherwise the screen asks to confirm: previous year not in Obvia, the two dates differ (the previous year's class stays until two balance dates in a row are of another class), or the number of employees decides |
| Route | `GET /api/kvk_filing/view` and `/pdf` (`fiscal_year_id`, `model` micro or small, `employees`, `previous_employees`), report key `kvk_filing`, NL only, kept under the KOR |
| Screen | "KvK-deponering (balans)" (`/kvk-deponering`): fiscal year, layout, employees, the size class with the figures and limits, the balance sheet with the Dutch names, the check, the notes skeleton for small, PDF |
| Tests | layout, mapping and size class unit tests; the view and PDF payload; handler tests; `kvk_filing_on_a_database` (two fiscal years, micro and small, first year, the PDF in Dutch) |
| Open | the RGS mapping per line is Obvia's, for the accountant (D10); herwaarderingsreserve and wettelijke reserves have no account in the chart; the micro statement of art. 395a lid 3 (no accruals) and the NV data of lid 4 are not produced; the profit and loss account is not filed by micro and small and is not built; the portal fields were not compared one by one with the KvK portal (no account); the 2016 start of the old amounts is to verify |

### Review fixes (17 Dec 2026)

The review of D2-D9 found twelve problems; all fixed on `land-nl`.

| # | Problem | Fix |
|---|---|---|
| 1 | KOR: a credit note of an invoice with VAT from before the KOR could not be finalized | the credited invoice decides: issued without the KOR mention (or before the KOR), the credit note corrects its VAT |
| 2 | VAT typed into 1c and 1d was never booked; 1550 took less than the return | `setup.json` `manual_vat_accounts` (1c on 1510, 1d on 1515): the settlement books the typed amount on that account; what was not booked there stays as a difference on screen and a balance on the account; without the account the return does not close |
| 3 | XAF opening balance carried result accounts of earlier years | result accounts open with this fiscal year only; the results of earlier years go to equity (the carried-forward account of the settings, else the first BEivOre account; neither: refused) |
| 4 | KvK: a bank in overdraft stayed an asset, a VAT receivable a debt | `reclassify` rules per model in `balance_sheet_nl.json`: BLim in credit to the short-term debts; the VAT accounts netted, a net debit to the receivables; each year apart, before the totals and the assets of the size class |
| 5 | KOR limit counted the net of foreign customers; AE, K and G lines refused | E, AE, K and G allowed. The count by customer country of this fix was wrong; since issue #4 the count goes per line by category (below) |
| 6 | KOR switch open to everyone and to any date | owner or accountant only (now the permission `vat_returns:administer`); not from a day of a closed return or on or before a final invoice with VAT, not over an earlier period; the limit check was tightened by issue #4 (below); the screen names the four-week notice of art. 25a lid 5 (the owner's to do) |
| 7 | Turning the KOR off rewrote history | table `small_business_periods` (migration 20261224140000, replaces `small_business_exemption`): start and optional end, the date of a document decides; off ends the open period (default yesterday, or the last KOR invoice), not before the last KOR invoice; under the KOR purchase VAT is cost, no 5b |
| 8 | `rf_valid` panicked on non-ASCII text | false unless ASCII |
| 9 | Two finalizes at once could both pass the KOR limit | the check runs after the counter lock |
| 10 | Size class: the larger of two different years | art. 398 lid 1: the second year keeps the first balance date's class; later the previous class stays until two balance dates in a row differ, with the confirmation |
| 11 | Typed-in grids refused negative corrections | signed amounts in a pack with negative credit notes (`signed_manual` in the view); Belgium unchanged |
| 12 | camt.053 without a sequence numbered by the day (could collide); Rabobank yy wrong at the turn of the year | without a sequence the import gives the next number of the journal and recognises the statement by `Stmt/Id`; a Rabobank number of the year before the closing date keeps its own year |

For the accountant (D10): AE, K and G sales under the KOR keep their own
treatment (no Dutch VAT) and are allowed as above; 1c and 1d booked on 1510
and 1515; the reclassification rules and the VAT codes netted.

### Issue #4 (19 Dec 2026)

Issue #4 reviewed the KOR again against Wet OB art. 25 and 25a. Fixed on
`land-nl`:

| # | Problem | Fix |
|---|---|---|
| 1 | The KOR turnover was counted by the customer's country | `turnover_on` counts per sales line by VAT category (`counts_towards_limit`): every supply taxed in the Netherlands counts (art. 25 lid 1), also 0 % intra-Community (K), export (G) and exempt (E: the exempt property, financial and insurance supplies count too) and domestic reverse charge (AE to a domestic customer); outside the scope (O) and AE to a customer abroad (place of supply there) do not. The check at finalize counts the lines of the document the same way |
| 2 | The previous calendar year was not checked at switch-on | the switch also takes the turnover of the year before the start (art. 25a lid 1). From the books when they cover that whole year (they start at the first fiscal year, or at an opening balance from earlier software when that is later); else the owner enters it, and it is never taken as 0. The figure is kept with who entered it and when, in the append-only table `small_business_prior_turnover` (migration 20261224150000); the screen asks it and shows the last one |
| 3 | No block on re-entry | a start before 1 January of the second year after the last end is refused, with that date (art. 25a lid 7 and 9) |
| 4 | The switch refused at exactly € 20,000 | "niet meer dan": refused only above the limit, at switch-on and for the previous year; at finalize € 20,000.00 passes and € 20,000.01 is refused (tests at 19,999.99, 20,000.00 and 20,000.01) |
| 5 | A KOR ending in a period blocked that period's VAT return and ICP listing | refused only when a KOR period covers the whole return or listing period (`covers_period`); a period in which the KOR starts or ends is filed. A voluntary end falls on the last day of a VAT return period (month or quarter, as the settings), so it takes effect on the first day of the next; the default end is the end of the current period. When the limit is crossed the owner ticks "limit crossed" and the KOR ends at once (art. 25a lid 9) |
| 6 | `countries/README.md` and `countries/nl/README.md` lagged behind this file | brought in line |

Tests: `the_limit_counts_every_supply_taxed_at_home`,
`the_limit_is_not_more_than`, `the_previous_year_comes_from_the_books_or_the_owner`,
`the_scheme_starts_again_in_the_second_year`,
`a_voluntary_end_falls_on_the_end_of_a_return_period`,
`only_a_period_the_scheme_covers_whole_is_not_filed`, and on a database
`small_business_on_a_database` (K counts, AE abroad does not, the owner's
figure stored and append-only, refusals), `ob_aangifte_on_a_database`
(the figure for 2026, the end on a month end refused for a quarterly filer)
and `opgaaf_icp_on_a_database` (a KOR ending on 15 November: October
refused, November and the fourth-quarter return filed, a fully covered
quarter refused).

### Review of the issue #4 fixes (19 Dec 2026)

| # | Problem | Fix |
|---|---|---|
| 1 | Tenant migration version 20261218100000 was used twice (`access_audit_events` on `main`, `small_business_exemption` here): sqlx refuses the second file on a new database and skips it on one that has main's | the seven NL migrations are now 20261224090000-20261224150000, in their order, after main's latest. A unit test (`common::database::migration_versions`) fails on a version used twice in `migrations/main` or `migrations/tenant`. The database tests passed because their scratch database was built file by file with psql, which never compares versions; it is now built through sqlx (`tenant_migrations_on_a_database`), as the server does |
| 2 | K lines were allowed under the KOR | a supplier under the exemption has no intra-community exemption (directive 2006/112 art. 139(1), second subparagraph): a K line is refused with that message (the supply falls under the KOR exemption, category E). K still counts towards the limit |
| 3 | The start year could be undercounted when the books start after 1 January | as for the previous year: the owner enters the turnover from 1 January to the day before the books (part `before_books` of `small_business_prior_turnover`, append-only); it is added to the year's turnover at switch-on and at each invoice check. Without it the switch and the invoice are refused, never 0 |
| 4 | The same start date returned "unchanged" before the figure check, and the figure was stored | a figure the switch carries is checked against the limit in every path; a refused switch stores nothing |
| 5 | The KOR could start on any day | from the first day of a VAT return period (art. 25a lid 5), else refused with the next such day |
| 6 | Small points | the default voluntary end is the end of the current period (never one already over); the domestic test is one SQL rule for the draft (customer address) and the final invoice (its copy); amounts with more than two decimals are refused, not cut |
| 7 | `GET /api/countries/small_business` for every member | `vat_returns:view` (see docs/access-control.md) |

### Before D10 (from issue #4)

For the accountant, or still to build before the pack is complete. The
issue's examples are not taken over as they stand (a voluntary end on
15 September is not possible: it takes effect at the start of a period).

| Subject | Open |
|---|---|
| KOR turnover | the sale of business assets (left out of the jaaromzet) and the exemptions that do not count cannot be told from the VAT category: they count now; services to customers outside the EU booked as G count, booked as O do not |
| KOR re-entry | which year counts when the KOR ends on 31 December (the stop takes effect on 1 January): Obvia takes the year of the last day under the KOR |
| KOR categories | domestic reverse charge (AE) is allowed under the KOR and counts towards the limit; the refusal of K under the KOR (art. 139(1)) and its message: both to confirm |
| KOR turnover sources | sales booked as plain journal entries, without an invoice, are not counted; the VAT category is the line's tax as it is now (lines keep no copy of it) |
| KOR periods | the end of a return period follows the company's current month or quarter setting: Obvia keeps no history of it, so a change of period type is not seen in older dates |
| KOR returns | incidental returns under the KOR (e.g. intra-Community acquisitions, reverse charge received) are not made: a period fully under the KOR has no return |
| ICP services | services by the period of supply, not the invoice date: needs a supply date (and service period) on the invoice in the core; existing invoices are not given invented dates |
| ICP corrections | a correction of an earlier listing kept apart from a credit note, with the original period, number and amounts, and its history |
| XAF | an injected creation date so a Dutch golden file can be made; opening balances over several fiscal years, partial years and large data sets tested; the XSD check in CI where the licence allows |
| KvK | negative equity, several bank accounts with an overdraft, size classes over several years tested; incomplete earlier years shown as such; a place for SBR/XBRL later |
| camt.053 | several statements in one file, the turn of the year, batch payments, reversals and returned payments tested; bank sample files that may be reused |
| Peppol NL | BIS Billing 3.0 and SI-UBL 2.0 told apart and chosen per receiver; validation per profile in CI where the licence allows |
| Wish list | a fiscal transaction context in the core (countries of seller, buyer, dispatch and destination, place of supply, supply date), from which each pack takes its rules |

## Steps

Each step is one commit series on `land-nl`; core changes go to `main`
first and `land-nl` is rebased on it.

Core changes kept on `land-nl`, to `main` with the pack at D10 (owner's
coordinator, 12 Dec 2026): D2 `owner_profile.registration_number`
(migration 20261224090000), `CountryPack::check_vat_number` and
`check_registration_number`, identifier `registration_number` in the
setup, `AddressFormat.house_number_addition` (one-line address, UBL street).
D3: `CountryPack::small_business_exemption` and the module
`countries/small_business.rs` (setting, check, turnover), table
`small_business_exemption` (migration 20261224100000), the check at invoice
finalize (`FinalizeOutcome::VatUnderExemption`, `ExemptionLimitCrossed`), the
seller key `small_business_exemption` read by `invoice_view.typ` (no VAT
table, the mention), the RF label and groups of four on the PDF and the
invoice screen, `GET`/`PUT /api/countries/small_business`,
`CompanyPack.small_business_limit`, the settings panel.
D4b: closing a return of a pack without a filing (no XML; migration
20261224110000 drops the "closed needs xml" check), optional listing fields
and the new `form` fields `layout`, `whole_euros` (`Pack::whole_euros`) and
`not_booked` (Belgium: 61, 62, was hard-coded) in
`tenant/vat_return/pack.rs`; the view fields `country`, `filing`,
`manual_codes`, `layout`, `whole_euros`; manual grids by code (`grids`)
and form grid codes beyond two digits in the update and the drill-down;
`GET /api/vat_returns/pdf` (`vat_returns/print.rs`,
`templates/vat_return_view.typ`); no return under the small business
exemption (create and close refused, `vat_returns` left out of
`CompanyPack.reports`); setup accounts `vat_settlement_payable` and
`vat_settlement_recoverable`; the test-only `WITH_UNFINISHED` override of
`countries::pack`; the screen `vat_returns/FormView.tsx`.
D5: the `form` field `intra_quarter_limit`; the report key `icp` in
`countries::REPORTS` (Belgium now lists its own four reports), left out of
`CompanyPack.reports` under the small business exemption; `GET
/api/icp/view` and `GET /api/icp/pdf` (`tenant/vat_listings/icp.rs`,
`templates/icp_view.typ`); the screen `vat_returns/IcpListing.tsx` and the
helper `wholeEuros`.
D6: `CountryPack::peppol_registration` and `peppol_rules` (`PeppolRules`),
`PartyIds` in `tenant/peppol/identifiers.rs`, `UblParty.registration_number`,
the column `customers.registration_number` (migration 20261224120000) and
the key `registration_number` in the seller and customer copies, the field
on the customer form and view.
D7: `tenant/bank_statements/camt053.rs` and `statement_file.rs`
(`FileStatement`, `FileLine`, was `CodaStatement`, `CodaLine`), the format
key `CAMT053`, `Feature::BankImport`, the format choice in the import
service, `bank_statements.bank_id` and the wider line
`structured_reference` (migration 20261224130000), RF matching and the
posting text in `bank_statements/repository.rs`, the import button and RF
display on the bank screens.
D8: the module `tenant/audit_file/` (XAF writer, repository, the role
check owner or accountant), the report key `xaf` in `countries::REPORTS`
and the frontend `PACK_REPORTS`, kept under the small business exemption;
`GET /api/audit_file/xaf`; the screen `audit_file/AuditFile.tsx`.
D9: the module `tenant/kvk_filing/` (layout engine, size class, view,
PDF `templates/kvk_filing_view.typ`, `PdfTemplates::KvkFilingView`), the
data files `countries/nl/size_classes.json` and `balance_sheet_nl.json`,
the report key `kvk_filing`; `GET /api/kvk_filing/view` and `/pdf`; the
screen `kvk_filing/KvkFiling.tsx`.
Review fixes: table `small_business_periods` (migration 20261224140000,
drops `small_business_exemption`), `small_business::{Period, Switch,
SwitchPlan, plan, switch}`, the role check and the body `Switch` (with
`end_date`) of `PUT /api/countries/small_business`, the KOR check after the
counter lock, purchase VAT as cost under the KOR
(`purchase_invoices::repository::vat_lines_on`); `Setup.manual_vat_accounts`
and `setup::of_country`, the settlement booking of typed-in VAT grids
(`CloseOutcome::ManualGridAccount`), `VatReturnView.signed_manual` and
`parse_signed_grid_amount`; `XafOutcome::NoResultAccount`; `rf_valid` on
non-ASCII; `FileStatement.sequence` 0 (numbered at import) and the
Rabobank year rule; `KvkBooks.previous_is_first`,
`ClassReason::FirstBalanceDate` and the `reclassify` rules of the layout.
Issue #4: `small_business::{counts_towards_limit, counted_net, covers_period,
Setting::covers_whole, Books, books_on, reentry_from, return_period_end}`,
`SwitchPlan::RefusedUntil`, the `Switch` fields `previous_year_turnover`
and `limit_crossed`, `Status.books`, the table
`small_business_prior_turnover` (migration 20261224150000); the VAT return
(create, close) and the ICP listing refused only for a period the KOR
covers whole.

| Step | Content | Size |
|---|---|---|
| D0 | Verify the facts in scope (rubrieken, XAF, NLCIUS, KvK and btw-id, retention, e-invoicing dates, KOR) against official sources; results in "Verification (D0)" below and in `countries/nl/README.md`. Done 12 Dec 2026; the open points are listed there | small (research) |
| D1 | Chart: `countries/nl/chart_nl.json` (own numbers and names, RGS 3.9 codes), `versions.json`, `setup.json` (taxes, journals), `backend/src/countries/nl.rs`; test of the RGS codes against a local, uncommitted copy of the release. Done 12 Dec 2026: 244 posting accounts, see "Chart as built (D1)" | medium |
| D2 | Identifiers and address: KvK and btw-id checks in the pack, huisnummertoevoeging field, onboarding fields for NL; i18n in nl, fr, en, hu | small |
| D3 | Invoice: `legal_mentions.json` per art. 35a, RF reference for NL invoices, KOR setting with turnover counter | medium |
| D4a | Core (on `main`): signed amounts in the grid engine, Belgian golden files unchanged | small |
| D4b | OB-aangifte: `vat_return_grids.json` for NL, view and PDF in form order, whole euros, manual rubrieken | medium |
| D5 | ICP-opgaaf: per customer and period from the 3b lines, check against 3b, screen and PDF. Done 13 Dec 2026, see "As built (D5)" | small |
| D6 | Peppol NL: KvK and OIN endpoints, NL fixtures, NPa validation in tests. Done 16 Dec 2026, see "As built (D6)" | medium |
| D7 | camt.053 reader at EU level, RF recognition, bank import for NL companies. Done 16 Dec 2026, see "As built (D7)" | medium |
| D8 | XAF 4.0 export with XSD validation. Done 16 Dec 2026, see "As built (D8)" | medium |
| D9 | Year-end: micro and small balance sheet from the RGS codes, for the KvK portal. Done 17 Dec 2026, see "As built (D9)" | small |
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

| Nr | Question | Decision |
|---|---|---|
| 1 | Align the chart to RGS 3.9 and move to each new release through `versions.json`? | decided (owner, 12 Dec 2026): yes |
| 2 | Own account numbers and names, with only the RGS reference codes taken over (not RGS's numbers, names or file)? Ask the Taakgroep RGS anyway whether that is fine? | decided (owner, 12 Dec 2026): yes, and yes: send the question, but do not wait for the answer |
| 3 | VAT return and ICP: figures for manual entry in Mijn Belastingdienst Zakelijk in phase D, Digipoort later? | decided (owner, 12 Dec 2026): yes: Digipoort needs a paid PKIoverheid certificate, months of connecting and authorisations per customer |
| 4 | Signed amounts in the grid engine (credit notes lower the same rubriek), as a core change on `main` first? | decided (owner, 12 Dec 2026): yes |
| 5 | Payment reference for NL invoices: RF? | decided (owner, 12 Dec 2026): yes: no Dutch betalingskenmerk |
| 6 | KOR supported in phase D (setting, counter, no VAT on invoices)? | decided (owner, 12 Dec 2026): yes: many small Dutch businesses use it |
| 7 | OB-nummer not stored while filing is manual (it contains the BSN of a sole trader)? | decided (owner, 12 Dec 2026): yes |
| 8 | XAF: only version 4.0? | decided (owner, 12 Dec 2026): yes; D0 found XAF 4.0.3 as the current version |
| 9 | Bank import: camt.053 at EU level, no MT940? | decided (owner, 12 Dec 2026): yes: Rabobank ends MT formats, the others offer camt.053 |
| 10 | Year-end: balance sheet for manual entry in the KvK portal now, XBRL through SBR later? | decided (owner, 12 Dec 2026): yes |
| 11 | Peppol: BIS Billing 3.0 with NL identifiers, NLCIUS only when a receiver requires it? | decided (owner, 12 Dec 2026): yes; D0 confirmed with the NPa that both BIS 3.0 and SI-UBL 2.0 are compulsory standards |
| 12 | Postcode lookup from the BAG: later, not in phase D? | decided (owner, 12 Dec 2026): yes |
| 13 | Who is the Dutch accountant for the review of D10? | decided (owner, 12 Dec 2026): the owner looks for a Dutch accountant before D9; without the review the pack stays `complete: false` |

## Verification (D0)

Done on 12 December 2026, on the scope set for D0. No code and no data
files changed; the results are worked into the sections above and into
`countries/nl/README.md`.

| Fact | Result | Where |
|---|---|---|
| Rubrieken 1a-4b: labels, columns | confirmed in the 2026 explanation (OB 073 - 1T63FD) | VAT return |
| Rubrieken 5c-5g | corrected: not in the 2026 explanation; only 5a, 5b and a computed total. No estimate fields in Obvia | VAT return |
| Exempt supplies not on the return; art. 23 import in 4a; shifted sales in 1e; rounding | confirmed | VAT return |
| XAF version | confirmed: 4.0.3 is current; XSD in the ODB package; `RGScode` per ledger account and `RGSVersion` in the header | XAF |
| NLCIUS / SI-UBL 2.0 and BIS 3.0 | confirmed: both compulsory standards (NPa); OIN compulsory towards central government, provinces, municipalities | Peppol NL |
| Validation artefacts | corrected: November 2026 release, compulsory from 22 February 2027; SI-UBL artefacts under MIT | Peppol NL |
| EAS 0106, 0190, 9944 | confirmed (Peppol EAS list) | Peppol NL |
| KvK-nummer, vestigingsnummer | confirmed: 8 and 12 digits, no check digit published | Identifiers |
| btw-id, OB-nummer | confirmed: formats and use | Identifiers |
| OIN | confirmed: 20 digits, derived from the KvK-nummer | Identifiers |
| Retention | confirmed (7 years; OSS ten years, articles found); corrected: immovable property nine years after the year of first use (art. 34a) | Retention |
| B2G receiving | confirmed: 18 April 2019 (Stb. 2018, 321) | E-invoicing dates |
| B2B | confirmed as a plan: domestic e-invoicing 1 July 2030, reporting 1 July 2031, KOR exempt; no bill yet | E-invoicing dates |
| KOR | confirmed: € 20,000, € 2,200 registratiedrempel, EU-KOR € 100,000, no return; corrected: no three-year minimum | KOR |

Still open, with the reason:

| Point | Why open |
|---|---|
| Codes 5c-5g on the paper form | only the 2026 explanation was read, not the paper form |
| Columns of 2a and 1c | the explanation names no columns for them |
| "Only XAF 4.0 accepted from 1 January 2027" | on no ODB page; one vendor only |
| Terms of use of the XAF XSD | no licence on the ODB pages; copyright page not read |
| Whether a Dutch receiver must accept both BIS 3.0 and SI-UBL 2.0 | the NPa page speaks of support "vanuit OpenPeppol en/of de NPa", not of receivers |
| Suppliers of the central government send e-invoices since 1 January 2017 | secondary sources only |
| OIN prefix table | read only in a summary of the Logius document |
| btw-id of a BV equals "NL" + OB-nummer | the Belastingdienst page describes only the sole trader |
| KOR text on the invoice | no official text found; for the accountant (D10) |
| ICP deadline (law: end of the following month) against "two months" | the Belastingdienst page itself not read; outside the D0 scope |
| Outside the D0 scope, unchanged: RGS level structure and MKB description, PostNL address rules, RF acceptance by Dutch banking apps, BAG licence, KvK portal by hand, VOF and CV deposit | not in the list for D0; checked when the step that needs them starts |
