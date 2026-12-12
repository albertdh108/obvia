# Netherlands

Not complete: a company cannot choose this country yet (`pack.json`,
`"complete": false`). This folder holds the legislation that bears on ERP
software and the basic data (step A8 of `docs/country-pack.md`). There is
no Dutch code in Obvia yet: no declarations, no e-invoicing, and no chart
of accounts (see RGS below).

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
| Mentions on an invoice (date, sequential number, btw-id of seller and in some cases buyer, ...) | Wet OB 1968 art. 35a | no |
| Administration of supplies, acquisitions, import and export | Wet OB 1968 art. 34 | partly (journals) |
| Retention of the administration: 7 years, unless a tax law says otherwise | [AWR art. 52 lid 4](https://wetten.overheid.nl/BWBR0002320) | no |
| Retention of the OSS administration: 10 years | Wet OB 1968, the articles of the special schemes (read in the 2026 text; to verify the article numbers) | no |
| Retention of data on immovable property: 10 years | to verify: Wet OB 1968 art. 34a | no |
| VAT return (aangifte omzetbelasting) and ICP listing (opgaaf intracommunautaire prestaties) | Wet OB 1968 and AWR; Belastingdienst (to verify: the articles and the Digipoort format) | no |
| Audit file for the tax authority (XAF) | to verify: XML Auditfile Financieel, version and publisher | no |
| E-invoicing to the central government via Peppol | to verify: date and rule (Logius, PIANOo) | no |
| E-invoicing B2B, ViDA | to verify: Dutch plans and dates | no |
| Identifiers: btw-id, KvK-nummer, OIN | VAT directive art. 214-215; KvK; Logius (formats to verify) | data only (`identifiers.json`) |
| Address: street, house number with addition, postcode "1234 AB", place | to verify: PostNL | data only (`address.json`) |
| Chart of accounts: RGS | not shipped, see below | no |

## Files

| File | Content | Source |
|---|---|---|
| `pack.json` | country, `complete: false` | |
| `vat_rates.json` | 21 % (default) and 9 % with their earlier versions 19 % and 6 % under the keys `standard` and `reduced`, 0 %, intra-Community supply, reverse charge, export, exempt; dated | Wet OB 1968 art. 9 |
| `identifiers.json` | btw-id, KvK-nummer, OIN: format, Peppol EAS code | to verify per entry |
| `address.json` | the address form | to verify |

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
therefore ships no Dutch chart.

To unblock: ask the Taakgroep RGS, through the form
[Stel een vraag](https://www.referentiegrootboekschema.nl/stel-een-vraag),
whether RGS may be redistributed in open-source software (AGPL-3.0), and
under which licence. With a written yes, RGS goes into this folder with
the licence and a `versions.json`, as the other charts.

## Missing before the pack can be marked complete

| What | Why |
|---|---|
| Verify every "to verify" above | no rule is relied on without the source |
| A chart of accounts: RGS after permission, or a decision on another chart | onboarding installs a chart |
| Dutch pack code (`backend/src/countries/nl.rs`) with `setup.json`: languages, identifiers, accounts | onboarding installs the pack |
| Address: huisnummertoevoeging as its own field; street and place from postcode and number (to decide: which source, licence) | Dutch addresses |
| VAT return and ICP listing via Digipoort | the declarations a Dutch company must file |
| XAF audit file | on request of the tax authority |
| Peppol e-invoicing with the NL identifiers (KvK, OIN) | B2G, and B2B when it comes |
| Legal mentions on the invoice (art. 35a) | compulsory mentions |
