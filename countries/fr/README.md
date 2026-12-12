# France

Not complete: a company cannot choose this country yet (`pack.json`,
`"complete": false`). This folder holds the legislation that bears on ERP
software and the basic data (step A8 of `docs/country-pack.md`). There is
no French code in Obvia yet: no declarations, no e-invoicing.

Facts marked "to verify" are to be checked against the source before they
are relied on. Legifrance could not be read by Obvia's tools (it refuses
automated access); every article of the CGI, the LPF and the Code de
commerce below is therefore "to verify".

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT rates 20, 10, 5.5 and 2.1 % (metropolitan France) | CGI art. 278, 279, 278-0 bis, 281 quater and following (to verify the article per rate); [CGI on Legifrance](https://www.legifrance.gouv.fr/codes/texte_lc/LEGITEXT000006069577/) | data only (`vat_rates.json`) |
| Rates of Corsica and the overseas departments | CGI (to verify) | no |
| Chart of accounts: PCG | Règlement ANC n° 2014-03, art. 1121-1; [ANC list 2025](https://www.anc.gouv.fr/files/anc/files/1_Normes_fran%C3%A7aises/Plans%20comptables/Plan-de-comptes-PCG-2025.pdf) (public law) | data only (`pcg.json`) |
| E-invoicing reform: every company must be able to receive electronic invoices since 1 September 2026; large and mid-size companies (GE, ETI) issue through an approved platform (plateforme agréée, PA) since 1 September 2026; SMEs and micro-enterprises later (to verify: 1 September 2027) | [impots.gouv.fr, "Je passe à la facturation électronique"](https://www.impots.gouv.fr/professionnel/je-passe-la-facturation-electronique); CGI art. 289 bis (to verify) | no |
| E-reporting of B2C and international transactions to the tax authority | impots.gouv.fr (to verify: calendar) | no |
| Formats of the reform: Factur-X, UBL, CII (EN 16931) | to verify: the external specifications of the DGFiP | no |
| B2G invoices through Chorus Pro, buyer addressed by SIRET | to verify: the Chorus Pro documentation | no |
| FEC file (Fichier des écritures comptables) on a tax audit | LPF art. L47 A and art. A47 A-1 (to verify) | no |
| VAT return CA3 (monthly or quarterly), CA12 (simplified, yearly) | impots.gouv.fr (to verify) | no |
| Retention: 10 years for books and accounting documents; 6 years for the tax authority | Code de commerce art. L123-22 and LPF art. L102 B (to verify) | no |
| Mentions on an invoice (SIREN, VAT number, penalties for late payment, fixed recovery fee) | to verify: CGI annex II art. 242 nonies A and Code de commerce art. L441-9 | no |
| Identifiers SIREN, SIRET, TVA intracommunautaire | INSEE, Sirene ([insee.fr](https://www.insee.fr/fr/information/1401387)); VAT directive 2006/112/EC art. 214-215 | data only (`identifiers.json`) |
| Address: number, street, code postal of 5 digits, commune | to verify: norme AFNOR NF Z10-011 | data only (`address.json`) |

## Files

| File | Content | Source |
|---|---|---|
| `pack.json` | country, `complete: false` | |
| `vat_rates.json` | 20 % (default), 10 %, 5.5 %, 2.1 %, intra-Community supply, reverse charge, export, exempt; dated | CGI, to verify per article |
| `versions.json` | the chart and the date of its edition | ANC |
| `pcg.json` | the PCG: classes 1 to 7, 836 accounts with the official French name; `level` is the number of digits | ANC list "Plan de comptes" 2025, written by Obvia from the PDF |
| `identifiers.json` | SIREN, SIRET, VAT number: format, check, Peppol EAS code | INSEE; EAS list (to verify) |
| `address.json` | the address form | to verify |

About `pcg.json`:

- The PDF prints optional accounts in italics. The text extraction loses
  that, so the file does not say which accounts are optional (to do).
- The heading "61/62 Autres charges externes" is left out: it is no
  account.
- Class 8 (special accounts) is not in the 2025 list and not in the file.
- The ANC published a consolidated PCG on 1 January 2026; regulations
  2026-03 and 2026-04 were being homologated in December 2026. To verify:
  whether they change the list.
- Names are French only. The chart loader of Obvia
  (`backend/src/tenant/accounts/template.rs`) needs a Dutch name today; it
  must accept a chart in one language before this chart can be installed.

## Missing before the pack can be marked complete

| What | Why |
|---|---|
| Verify every "to verify" above against Legifrance and impots.gouv.fr | no article number is relied on without the source |
| French pack code (`backend/src/countries/fr.rs`) with `setup.json`: languages, identifiers, accounts for customers (411), suppliers (401), VAT (4457x, 4456x), bank (512) | onboarding installs the pack |
| Chart loader for a chart in French only; optional accounts marked | install the PCG |
| Address line with the number before the street | French addresses |
| Rates of Corsica and the overseas departments, or a decision to leave them out | correct rates |
| CA3 return, FEC export | the declarations a French company must file |
| E-invoicing through an approved platform (PA), e-reporting | compulsory under the reform |
| Legal mentions on the invoice | compulsory mentions |
