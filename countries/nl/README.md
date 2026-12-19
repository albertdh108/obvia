# Netherlands

Not complete: a company cannot choose this country yet (`pack.json`,
`"complete": false`). This folder holds the legislation that bears on ERP
software and the basic data (step A8 of `docs/country-pack.md`), and since
step D1 of `docs/country-nl.md` the chart of accounts, the setup and the
pack code (`backend/src/countries/nl.rs`, not handed out while the pack is
not complete). The VAT return (D4b) and the ICP listing (D5) are built; no
e-invoicing yet.

Facts marked "to verify" are to be checked against the source before they
are relied on. The Wet op de omzetbelasting 1968 and the Algemene wet
inzake rijksbelastingen were read in their official XML
(repository.officiele-overheidspublicaties.nl, the source of
wetten.overheid.nl) in December 2026.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT rate 21 % since 1 October 2012 (19 % before) | [Wet OB 1968 art. 9 lid 1](https://wetten.overheid.nl/BWBR0002629) | data only (`vat_rates.json`) |
| Reduced rate 9 % since 1 January 2019 (6 % before), goods and services of tabel I | Wet OB 1968 art. 9 lid 2 onderdeel a | data only |
| Zero rate for the goods and services of tabel II | Wet OB 1968 art. 9 lid 2 onderdeel b | data only |
| Mentions on an invoice (date, sequential number, btw-id of seller and in some cases buyer, ...) | Wet OB 1968 art. 35a | the mentions per VAT category (`legal_mentions.json`, D3); the rest by the core invoice |
| Administration of supplies, acquisitions, import and export | Wet OB 1968 art. 34 | partly (journals) |
| Retention of the administration: 7 years, unless a tax law says otherwise | [AWR art. 52 lid 4](https://wetten.overheid.nl/BWBR0002320) | no |
| Retention of the OSS, IOSS and post-and-courier administration: ten years | Wet OB 1968 art. 28rl lid 2, 28sj lid 2, 28tn lid 2, 28w lid 2 (confirmed in D0) | no |
| Retention for electronic interfaces (platforms): ten years | Wet OB 1968 art. 34 lid 7 (D0) | no |
| Retention of data on immovable property: nine years following the year in which use began | Wet OB 1968 art. 34a (corrected in D0, was 10 years) | no |
| Invoice due by the 15th of the month after the supply | Wet OB 1968 art. 34g (D0) | no |
| VAT return (aangifte omzetbelasting) and ICP listing (opgaaf intracommunautaire prestaties) | ICP: Wet OB 1968 art. 37a; rubrieken: Belastingdienst, Toelichting bij de btw-aangifte 2026 (OB 073 - 1T63FD); see `docs/country-nl.md` (D0). Digipoort format not in scope (manual entry first) | VAT return: rubrieken 1a-5b in whole euros, screen and PDF to type over, closing with the settlement (`vat_return_grids.json`, D4b); ICP: per VAT number goods, services and ABC in whole euros, month or quarter by the 50,000 euro limit (Uitvoeringsbeschikking OB 1968 art. 33b), checked against 3b, screen and PDF; both refused for a period fully under the KOR (D5, issue #4) |
| Audit file for the tax authority (XAF) | XML Auditfile Financieel 4.0.3, Belastingdienst ([ODB](https://odb.belastingdienst.nl/documentatie/xml-auditfile-financieel-xaf-4-0-3/), confirmed in D0) | export per fiscal year or period, validated against the official XSD in tests (D8) |
| E-invoicing to public bodies | contracting authorities receive e-invoices since 18 April 2019 (Aanbestedingsbesluit art. 6 lid 1, [Stb. 2018, 321](https://zoek.officielebekendmakingen.nl/stb-2018-321.html), D0); standards SI-UBL 2.0 and BIS Billing 3.0, OIN towards central government, provinces, municipalities ([NPa](https://www.peppolautoriteit.nl/technische-specificaties)); suppliers' duty since 2017: open | no |
| E-invoicing B2B, ViDA | cabinet plan, not law: domestic e-invoicing 1 July 2030, reporting 1 July 2031, KOR exempt ([Rijksoverheid, 11 Sep 2026](https://www.rijksoverheid.nl/actueel/nieuws/2026/09/11/kabinet-kiest-voor-invoering-e-facturatie-en-rapportage-voor-bedrijven), D0) | no |
| Identifiers: btw-id, KvK-nummer, OIN | VAT directive art. 214-215; Belastingdienst, KvK, Logius: formats and EAS codes confirmed in D0 (see `docs/country-nl.md`); the notes in `identifiers.json` are updated in D2 | btw-id and KvK checked at onboarding (D2); Peppol endpoints KvK 0106, OIN 0190, btw-id 9944 (D6) |
| Address: street, house number with addition, postcode "1234 AB", place | to verify: PostNL | data only (`address.json`) |
| KOR: exemption up to € 20,000 jaaromzet in Nederland; registratiedrempel € 2,200; EU-KOR € 100,000; leaving by notice, no three-year minimum | Wet OB 1968 art. 25, 25a, 25b; Belastingdienst KOR pages (D0) | periods with a start and an end; no VAT and the mention on invoices; the turnover counted per line by VAT category (every supply taxed in the Netherlands, also 0 % and exempt); an invoice over the limit refused; a start on the first day of a return period; no intra-Community (K) line under the KOR (directive art. 139(1)); switch-on checks the previous year and the start year (from the books, or the owner's figures for what they do not hold, kept); no re-entry before 1 January of the second year after the end; a voluntary end on the last day of a return period; no VAT return or ICP listing for a period fully under the KOR (`small_business.json`, D3, review fixes, issue #4); mention to verify |
| Chart of accounts: RGS | RGS file not shipped; own chart aligned to RGS (owner decision, see below) | no |

## Files

| File | Content | Source |
|---|---|---|
| `pack.json` | country, `complete: false` | |
| `vat_rates.json` | 21 % (default) and 9 % with their earlier versions 19 % and 6 % under the keys `standard` and `reduced`, 0 %, intra-Community supply, reverse charge, export, exempt; dated | Wet OB 1968 art. 9 |
| `identifiers.json` | btw-id, KvK-nummer, OIN: format, Peppol EAS code | to verify per entry |
| `address.json` | the address form | to verify |
| `chart_nl.json` | own chart of accounts: 44 groups (one and two digits) and 244 posting accounts (four digits), names in Dutch, English and French, the RGS 3.9 reference code (level 4) of each posting account in `reference_code` (scheme "RGS 3.9" from the pack) | aligned to RGS 3.9; codes from the public RGS list; names our own |
| `versions.json` | which chart file applies from which date (`rgs`, from 11 December 2026, the release of RGS 3.9), and which VAT return grids (`ob_aangifte`, from 1 January 2026) | |
| `vat_return_grids.json` | the rubrieken of the aangifte omzetbelasting: rules per VAT category and region, the form grids, the form layout with its labels in nl, fr, en, hu, whole euros; 3b stored per kind (3bL goods, 3bT ABC, 3bS services) for the opgaaf ICP, with its quarterly limit; dated in `versions.json` (`ob_aangifte`) | Belastingdienst, Toelichting bij de btw-aangifte 2026 (OB 073); Toelichting bij de opgaaf ICP 2024 and Mapping ICP Opgaaf 2026; Wet OB 1968 art. 37a; Uitvoeringsbeschikking OB 1968 art. 33b |
| `legal_mentions.json` | invoice mention per VAT category (E, AE, K) in nl, fr, en, hu, dated | Wet OB 1968 art. 35a lid 1 onderdelen l and m; E and K wording ours |
| `small_business.json` | KOR: yearly limit (20000) and the invoice mention in nl, fr, en, hu, dated | Wet OB 1968 art. 25a; the mention is to verify, for the accountant (D10) |
| `setup.json` | what a new company gets once the pack is complete: EUR, Dutch and English, chart `nl_rgs`, default accounts (1300 debiteuren, 8000 omzet, 1500 btw, 1600 crediteuren, 1540 voorbelasting, 2000 vraagposten, 1010 bank, 1550 btw-afdracht as the settlement account of the VAT return) | Obvia's choice |

## RGS (Referentie GrootboekSchema): not shipped

Decision 10: ship RGS only if its terms of use allow it. Checked in
December 2026:

- [referentiegrootboekschema.nl](https://www.referentiegrootboekschema.nl)
  publishes RGS 3.9 (Excel, released 11 December 2026) and earlier
  versions. RGS is managed under SBR governance as a public-private
  partnership; releases are approved by the Taakgroep RGS.
- The site states no licence and no terms of use. The pages a licence
  would be on (`/gebruiksvoorwaarden`, `/licentie`, `/voorwaarden`,
  `/disclaimer`) do not exist.
- The Excel file of RGS 3.9 has no licence or copyright text either.

What blocks it: a published file without a licence may be downloaded and
used, but not redistributed in an AGPL project without permission. Obvia
therefore ships no RGS file. Owner decision (December 2026): Obvia writes
its own Dutch chart that follows the RGS structure and reference codes
(`docs/country-nl.md`, decisions 1 and 2).

To unblock: ask the Taakgroep RGS, through the form
[Stel een vraag](https://www.referentiegrootboekschema.nl/stel-een-vraag),
whether RGS may be redistributed in open-source software (AGPL-3.0), and
under which licence. With a written yes, RGS goes into this folder with
the licence and a `versions.json`, as the other charts.

## "Voorstel Licentievrij gebruik RGS" (read 12 Dec 2026)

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

## Missing before the pack can be marked complete

Steps D0 to D9 of `docs/country-nl.md` are built (chart, identifiers and
address, invoice mentions and KOR, VAT return, ICP listing, Peppol NL,
camt.053, XAF, KvK balance sheet). Left:

| What | Why |
|---|---|
| Test company end to end and review by a Dutch accountant (D10), then `complete: true` | no rule is relied on without the review |
| The open points of `docs/country-nl.md`: "Before D10 (from issue #4)" and the "Open" rows per step | to decide with the accountant, or to build first |
| Address: street and place from postcode and number (to decide: which source, licence) | Dutch addresses |
| Digipoort filing of the VAT return and the ICP listing (decision 3: manual entry first) | later |
